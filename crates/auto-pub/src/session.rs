//! 出版会话旁车的 stdio 客户端。所有请求非阻塞：`send` 写一行 JSON 并返回
//! 请求号，应答由读线程收进队列，UI 线程在 tick 里 `drain` 取走。

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct HostError {
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub details: serde_json::Value,
}

impl std::fmt::Display for HostError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

/// 解析一行旁车应答：`{id, ok, result}` 或 `{id, ok: false, error}`。
fn parse_reply(line: &str) -> Option<Reply> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    let id = u64::try_from(value.get("id")?.as_i64()?).ok()?;
    let result = if value["ok"].as_bool()? {
        Ok(value.get("result").cloned().unwrap_or(serde_json::Value::Null))
    } else {
        Err(serde_json::from_value(value.get("error").cloned()?).unwrap_or_default())
    };
    Some(Reply { id, result })
}

#[derive(Debug, Clone)]
pub struct Reply {
    pub id: u64,
    pub result: Result<serde_json::Value, HostError>,
}

pub struct SessionClient {
    child: Child,
    stdin: Mutex<Option<ChildStdin>>,
    next: AtomicU64,
    replies: Arc<Mutex<Vec<Reply>>>,
    stderr_tail: Arc<Mutex<Vec<String>>>,
    alive: Arc<AtomicBool>,
    /// 旁车进程号，供探针核对工作进程回收。
    pub pid: u32,
}

impl SessionClient {
    /// 启动旁车：`node tools/session-host.mjs`，继承 `extra_env`。
    pub fn spawn(node: &str, script: &std::path::Path, extra_env: &[(String, String)]) -> std::io::Result<Self> {
        let mut command = Command::new(node);
        command
            .arg(script)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env("AUTOPUB_SESSION_HOST", "1");
        for (key, value) in extra_env {
            command.env(key, value);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW：GUI 进程没有控制台，避免为旁车弹出控制台窗口。
            command.creation_flags(0x0800_0000);
        }
        let mut child = command.spawn()?;
        let stdin = child.stdin.take().expect("stdin piped");
        let stdout = child.stdout.take().expect("stdout piped");
        let stderr = child.stderr.take().expect("stderr piped");
        let pid = child.id();
        let alive = Arc::new(AtomicBool::new(true));
        let replies: Arc<Mutex<Vec<Reply>>> = Arc::new(Mutex::new(Vec::new()));
        let tail: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        {
            let replies = Arc::clone(&replies);
            let alive = Arc::clone(&alive);
            std::thread::Builder::new()
                .name("autopub-session-reader".into())
                .spawn(move || {
                    let lines = BufReader::new(stdout).lines();
                    for line in lines {
                        let line = match line {
                            Ok(line) => line,
                            Err(_) => break,
                        };
                        if let Some(reply) = parse_reply(&line) {
                            replies.lock().expect("replies lock").push(reply);
                        }
                    }
                    alive.store(false, Ordering::SeqCst);
                })?
        };
        let _err_thread = std::thread::Builder::new()
            .name("autopub-session-stderr".into())
            .spawn({
                let tail = Arc::clone(&tail);
                move || {
                    for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                        let mut tail = tail.lock().expect("stderr lock");
                        if tail.len() >= 40 {
                            tail.remove(0);
                        }
                        tail.push(line);
                    }
                }
            })?;
        Ok(Self {
            child,
            stdin: Mutex::new(Some(stdin)),
            next: AtomicU64::new(1),
            replies,
            stderr_tail: tail,
            alive,
            pid,
        })
    }

    /// 发送请求并返回请求号。
    pub fn send(&self, op: &str, args: serde_json::Value) -> u64 {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let line = serde_json::json!({ "id": id, "op": op, "args": args }).to_string() + "\n";
        if let Some(stdin) = self.stdin.lock().expect("stdin lock").as_mut() {
            let _ = stdin.write_all(line.as_bytes()).and_then(|_| stdin.flush());
        }
        id
    }

    /// 取走已到达的应答（保持到达顺序）。
    pub fn drain(&self) -> Vec<Reply> {
        std::mem::take(&mut *self.replies.lock().expect("replies lock"))
    }

    pub fn is_alive(&self) -> bool {
        self.alive.load(Ordering::SeqCst)
    }

    pub fn stderr_tail(&self) -> Vec<String> {
        self.stderr_tail.lock().expect("stderr lock").clone()
    }

    /// 关闭输入并等待旁车退出；超时则终止进程。返回旁车是否自行退出。
    pub fn shutdown(&mut self) -> bool {
        // 关闭 stdin 即向旁车发出 EOF，旁车随即回收会话并退出。
        self.stdin.get_mut().expect("stdin lock").take();
        for _ in 0..100 {
            if let Ok(Some(_)) = self.child.try_wait() {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        false
    }
}

impl Drop for SessionClient {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}
