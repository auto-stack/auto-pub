//! Web builds use a separate worker. The UI votes on the staged snapshot
//! immediately before delivery. Node rechecks resources and the current target.
use super::*;
use auto_pub::doc::EditSnapshot;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;

#[derive(Clone, Debug)]
pub enum Action {
    Toggle,
    Template(&'static str),
    Field(&'static str, String),
    Preview(u32),
    Export,
    Confirm,
    Cancel,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Options {
    pub template: &'static str,
    pub font: String,
    pub width: String,
    pub accent: String,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            template: "classic",
            font: "18".into(),
            width: "720".into(),
            accent: "#116559".into(),
        }
    }
}

enum Event {
    Ready(mpsc::Sender<bool>),
    Done(Result<Value, String>),
}

struct Job {
    input: EditSnapshot,
    options: Options,
    output: String,
    receiver: Mutex<mpsc::Receiver<Event>>,
    cancelled: bool,
    preview: bool,
}

#[derive(Default)]
pub(super) struct Panel {
    pub open: bool,
    pub options: Options,
    pub output: String,
    pub status: String,
    pub prior: Option<String>,
    last: Option<(EditSnapshot, Options, String)>,
    confirming: Option<EditSnapshot>,
    job: Option<Job>,
    scratch: Vec<PathBuf>,
}

impl Panel {
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
    pub fn state(&self) -> Value {
        json!({"open": self.open, "busy":self.busy(), "confirm":self.prior.is_some(),
            "status":self.status, "key":self.last.as_ref().map(|p| &p.2)})
    }
    pub fn reset(&mut self) {
        if let Some(job) = &mut self.job {
            job.cancelled = true;
        }
        self.output.clear();
        self.last = None;
        self.confirming = None;
        self.prior = None;
        self.status.clear();
    }
    fn preview_dir(&mut self) -> Result<PathBuf, String> {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("autopub-web-{}-{stamp}", std::process::id()));
        std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
        self.scratch.push(dir.clone());
        Ok(dir.join("article"))
    }
}

impl Drop for Panel {
    fn drop(&mut self) {
        for dir in &self.scratch {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

fn run(request: Value, tx: &mpsc::Sender<Event>) -> Result<Value, String> {
    let script = auto_pub::resources::session_host()
        .ok_or("找不到出版工具目录")?
        .with_file_name("web-export.mjs");
    let mut cmd = Command::new(auto_pub::resources::node());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let mut child = cmd
        .arg(script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("网页构建启动失败 {e}"))?;
    let response = (|| -> Result<Value, String> {
        let mut stdin = child.stdin.take().ok_or("网页输入不可用")?;
        writeln!(stdin, "{request}").map_err(|e| e.to_string())?;
        let stdout = child.stdout.take().ok_or("网页输出不可用")?;
        for line in BufReader::new(stdout).lines() {
            let value: Value = serde_json::from_str(&line.map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
            if value["ready"] != true {
                return Ok(value);
            }
            let (vote, answer) = mpsc::channel();
            let yes = tx.send(Event::Ready(vote)).is_ok()
                && answer
                    .recv_timeout(Duration::from_secs(10))
                    .unwrap_or(false);
            writeln!(stdin, "{}", if yes { "commit" } else { "cancel" })
                .map_err(|e| e.to_string())?;
        }
        Err("网页构建未返回结果，请检查 AutoDown、Node 与 KaTeX".into())
    })();
    let code = child.wait().map_err(|e| e.to_string())?;
    let reply = response?;
    if !code.success() && !reply["error"].is_string() {
        return Err(format!("构建失败 {code}"));
    }
    Ok(reply)
}

fn launch(file: &str) -> Result<(), String> {
    #[cfg(windows)]
    let mut cmd = Command::new("explorer.exe");
    #[cfg(target_os = "macos")]
    let mut cmd = Command::new("open");
    #[cfg(not(any(windows, target_os = "macos")))]
    let mut cmd = Command::new("xdg-open");
    cmd.arg(file)
        .spawn()
        .map(|mut child| {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        })
        .map_err(|e| format!("请手动打开 {file}（{e}）"))
}

impl App {
    pub(super) fn web_action(&mut self, action: Action) {
        let panel = &mut self.web;
        if matches!(action, Action::Toggle) {
            panel.open = !panel.open;
            panel.prior = None;
            if panel.output.is_empty() {
                if let Some(path) = &self.doc.path {
                    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
                    panel.output = path
                        .with_file_name(format!("{stem}-web"))
                        .to_string_lossy()
                        .into_owned();
                }
            }
            return;
        }
        if panel.busy() {
            return;
        }
        if !matches!(action, Action::Confirm) {
            panel.prior = None;
        }
        match action {
            Action::Toggle => unreachable!(),
            Action::Cancel => panel.status = "已取消，原目录保留".into(),
            Action::Template(t) => panel.options.template = t,
            Action::Field(k, v) => match k {
                "font" => panel.options.font = v,
                "width" => panel.options.width = v,
                "accent" => panel.options.accent = v,
                "output" => panel.output = v,
                _ => {}
            },
            Action::Preview(_) | Action::Export | Action::Confirm => {
                let viewport = if let Action::Preview(w) = action {
                    Some(w)
                } else {
                    None
                };
                let target = if viewport.is_some() {
                    match panel.preview_dir() {
                        Ok(path) => path,
                        Err(e) => {
                            panel.status = e;
                            return;
                        }
                    }
                } else {
                    if matches!(action, Action::Confirm)
                        && (panel.prior.is_none()
                            || panel.confirming.take().as_ref() != Some(&self.doc.snapshot()))
                    {
                        panel.prior = None;
                        panel.status = "稿件已变，请重新导出".into();
                        return;
                    }
                    PathBuf::from(&panel.output)
                };
                let input = self.doc.snapshot();
                let options = panel.options.clone();
                let expected = panel
                    .last
                    .as_ref()
                    .filter(|(doc, opt, _)| viewport.is_none() && doc == &input && opt == &options)
                    .map(|s| s.2.clone());
                let request = json!({
                    "source":input.text, "document":input.path, "revision":input.revision,
                    "target":target, "template":options.template, "viewport":viewport,
                    "font":options.font.parse::<u32>().ok(), "width":options.width.parse::<u32>().ok(),
                    "accent":options.accent, "expected":expected, "replace":panel.prior.take(),
                    "interactive":true
                });
                let (tx, rx) = mpsc::channel();
                panel.job = Some(Job {
                    input,
                    options,
                    output: panel.output.clone(),
                    receiver: Mutex::new(rx),
                    cancelled: false,
                    preview: viewport.is_some(),
                });
                panel.status = "正在生成网页…".into();
                std::thread::spawn(move || {
                    let _ = tx.send(Event::Done(run(request, &tx)));
                });
            }
        }
    }

    pub(super) fn poll_web(&mut self) {
        let panel = &mut self.web;
        let current = |doc: &EditSnapshot, opt: &Options| {
            doc.revision == self.doc.revision
                && doc.path == self.doc.path
                && *opt == panel.options
                && doc.text == self.doc.text
        };
        if panel.last.as_ref().is_some_and(|(d, o, _)| !current(d, o))
            || (panel.prior.is_some()
                && panel
                    .confirming
                    .as_ref()
                    .is_some_and(|d| !current(d, &panel.options)))
        {
            panel.last = None;
            panel.prior = None;
            panel.status = "稿件或设置已变，旧网页已过期".into();
            self.age_dirty = true;
        }
        let Some(job) = panel.job.as_ref() else {
            return;
        };
        let event = match job.receiver.lock().expect("web worker").try_recv() {
            Ok(e) => e,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(_) => Event::Done(Err("网页构建进程中断".into())),
        };
        let valid =
            !job.cancelled && current(&job.input, &job.options) && job.output == panel.output;
        match event {
            Event::Ready(vote) => {
                let _ = vote.send(valid);
            }
            Event::Done(reply) => {
                let job = panel.job.take().unwrap();
                self.age_dirty = true;
                if !valid {
                    panel.status = "构建对应旧稿，请重新生成".into();
                    return;
                }
                let result = match reply {
                    Ok(v) => v,
                    Err(err) => {
                        panel.status = err;
                        return;
                    }
                };
                if let Some(error) = result["error"].as_str() {
                    panel.status = error.to_owned();
                    panel.prior = result["prior"].as_str().map(str::to_owned);
                    panel.confirming = panel.prior.as_ref().map(|_| job.input);
                    if result["code"] == "E_STALE" {
                        panel.last = None;
                    }
                    return;
                }
                let Some(key) = result["key"].as_str() else {
                    panel.status = "缺少网页版本".into();
                    return;
                };
                panel.last = Some((job.input, job.options, key.into()));
                panel.status = if job.preview {
                    let Some(file) = result["frame"].as_str() else {
                        panel.status = "缺少预览文件".into();
                        return;
                    };
                    if std::env::args().any(|s| s == "--auto") {
                        format!("已生成 {file}")
                    } else {
                        launch(file)
                            .err()
                            .unwrap_or_else(|| "已在浏览器打开预览".to_owned())
                    }
                } else if let Some(path) = result["backup"].as_str() {
                    format!("导出完成，旧包暂存于 {path}")
                } else {
                    "导出完成，可离线打开 index.html".into()
                };
                self.record(
                    "web.done",
                    json!({"preview":job.preview,"key":key,"content":result["content"]}),
                );
            }
        }
    }
}
