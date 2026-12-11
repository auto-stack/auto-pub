//! 定位 AutoPub 运行所需的本机资源：仓库根、旁车脚本、Node、Python 排版环境、
//! AutoDown 原型目录与样稿。环境变量优先，其次自当前目录与可执行文件目录
//! 向上查找仓库标记。

use std::path::{Path, PathBuf};

fn find_up(marker: &str, starts: &[PathBuf]) -> Option<PathBuf> {
    for start in starts {
        for dir in start.ancestors() {
            let candidate = dir.join(marker);
            if candidate.exists() {
                return Some(candidate);
            }
        }
    }
    None
}

fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf))
}

/// 含 `tools/session-host.mjs` 的 AutoPub 仓库根。
pub fn repo_root() -> Option<PathBuf> {
    let mut starts = vec![];
    starts.extend(std::env::current_dir().ok());
    starts.extend(exe_dir());
    find_up("tools/session-host.mjs", &starts).and_then(|p| p.parent().and_then(Path::parent).map(Path::to_path_buf))
}

fn env_or(name: &str, fallback: Option<PathBuf>) -> Option<String> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(|v| v.to_string_lossy().into_owned())
        .or_else(|| fallback.map(|p| p.to_string_lossy().into_owned()))
}

/// Node 可执行文件。
pub fn node() -> String {
    env_or("AUTOPUB_NODE", None).unwrap_or_else(|| "node".to_string())
}

/// 旁车脚本路径。
pub fn session_host() -> Option<PathBuf> {
    env_or("AUTOPUB_SESSION_HOST_FILE", None).map(PathBuf::from).or_else(|| {
        let mut starts = vec![];
        starts.extend(std::env::current_dir().ok());
        starts.extend(exe_dir());
        find_up("tools/session-host.mjs", &starts)
    })
}

/// 装有 typst-py / pypdfium2 / Pillow 的 Python。
pub fn python() -> String {
    let pinned = repo_root().map(|root| root.join(".tools/venv").join(if cfg!(windows) { "Scripts/python.exe" } else { "bin/python" }));
    env_or("AUTOPUB_PYTHON", None)
        .or_else(|| env_or("PLAN085_PYTHON", None))
        .or_else(|| pinned.filter(|p| p.exists()).map(|p| p.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "python".to_string())
}

/// AutoDown 出版原型目录（`autodown/prototypes/publishing`）。
pub fn autodown() -> Option<PathBuf> {
    if let Some(explicit) = env_or("AUTOPUB_AUTODOWN", None) {
        let path = PathBuf::from(explicit);
        if path.join("host/preview-session.mjs").exists() {
            return Some(path);
        }
    }
    let root = repo_root()?;
    let candidate = root.parent().map(|parent| parent.join("auto-down/autodown/prototypes/publishing"))?;
    candidate.exists().then_some(candidate)
}

/// AutoDown 出版样稿。
pub fn sample(name: &str) -> Option<PathBuf> {
    let path = autodown()?.join("samples").join(name);
    path.exists().then_some(path)
}

/// 传给旁车的环境：Python 与 `auto` 可执行文件。
pub fn sidecar_env() -> Vec<(String, String)> {
    let mut env = vec![
        ("AUTOPUB_PYTHON".to_string(), python()),
        ("PLAN085_PYTHON".to_string(), python()),
    ];
    if std::env::var_os("PLAN082_AUTO").is_none() {
        if let Some(root) = repo_root() {
            let exe = if cfg!(windows) { "auto.exe" } else { "auto" };
            let auto = root.parent().and_then(|p| {
                ["auto-man/target/release", "auto-man/target/debug"]
                    .into_iter()
                    .map(|rel| p.join(rel).join(exe))
                    .find(|candidate| candidate.exists())
            });
            if let Some(auto) = auto {
                env.push(("PLAN082_AUTO".to_string(), auto.to_string_lossy().into_owned()));
            }
        }
    }
    if let Some(autodown) = autodown() {
        env.push(("AUTOPUB_AUTODOWN".to_string(), autodown.to_string_lossy().into_owned()));
    }
    env
}
