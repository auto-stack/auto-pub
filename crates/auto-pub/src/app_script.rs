//! 取证脚本线程：只向自己的窗口投递消息（`PostMessage`），不移动用户光标、
//! 不抢前台；原生对话框由本线程应答。结果写入证据，失败项如实记录。
//!
//! 阶段：`main`（AP-01～05）、`crash`（留下未保存草稿后退出）、
//! `recover` / `discard`（重开后恢复或丢弃草稿）。

use super::*;

fn get<T: Clone>(shared: &Arc<Mutex<Shared>>, f: impl Fn(&Shared) -> T) -> T {
    shared.lock().map(|s| f(&s)).unwrap_or_else(|e| f(&e.into_inner()))
}

fn wait(shared: &Arc<Mutex<Shared>>, ready: impl Fn(&Shared) -> bool, timeout_ms: u64) -> bool {
    let started = Instant::now();
    while !get(shared, &ready) {
        if started.elapsed().as_millis() as u64 > timeout_ms {
            return false;
        }
        std::thread::sleep(Duration::from_millis(30));
    }
    true
}



fn count(shared: &Arc<Mutex<Shared>>, kind: &str) -> usize {
    get(shared, |s| s.events.iter().filter(|e| e["kind"] == kind).count())
}

fn last(shared: &Arc<Mutex<Shared>>, kind: &str) -> Option<Value> {
    get(shared, |s| s.events.iter().filter(|e| e["kind"] == kind).last().map(|e| e["data"].clone()))
}

fn children(pid: u32) -> Vec<String> {
    std::process::Command::new("powershell")
        .args(["-NoProfile", "Command", &format!(
            "Get-CimInstance Win32_Process -Filter \"ParentProcessId={pid}\" | ForEach-Object {{ \"$($_.Name):$($_.ProcessId)\" }}",
        )])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().map(str::to_string).collect())
        .unwrap_or_default()
}

fn sha256_file(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    use sha2::{Digest, Sha256};
    Some(Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect())
}

fn normalized(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// 用出版环境里的 Python 核对 PDF 栏结构（`tests/pdfgeom.py`）。
fn pdf_columns(pdf: &Path) -> Value {
    let root = auto_pub::resources::repo_root().unwrap_or_else(|| PathBuf::from("."));
    let output = std::process::Command::new(auto_pub::resources::python())
        .arg(root.join("tests/pdfgeom.py"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            child.stdin.take().unwrap().write_all(&std::fs::read(pdf)?)?;
            child.wait_with_output()
        });
    match output {
        Ok(output) if output.status.success() => serde_json::from_slice(&output.stdout).unwrap_or_else(|e| json!({ "error": e.to_string() })),
        Ok(output) => json!({ "error": String::from_utf8_lossy(&output.stderr) }),
        Err(error) => json!({ "error": error.to_string() }),
    }
}

struct Ctx {
    shared: Arc<Mutex<Shared>>,
    commands: Arc<Mutex<Vec<Cmd>>>,
    evidence: Option<Arc<Evidence>>,
    out: PathBuf,
}

impl Ctx {
    fn log(&self, kind: &str, data: Value) {
        if let Some(evidence) = &self.evidence {
            evidence.log(kind, data);
        }
    }
    fn command(&self, command: Cmd) {
        self.commands.lock().map(|mut q| q.push(command)).unwrap_or(());
    }
    fn shot(&self, name: &str) {
        if let Some(hwnd) = get(&self.shared, |s| s.hwnd) {
            let script = auto_pub::resources::repo_root().map(|r| r.join("tools/shot.ps1")).unwrap_or_else(|| PathBuf::from("tools/shot.ps1"));
            let result = wininput::capture(hwnd, &script, &self.out.join(name));
            self.log("screenshot", json!({ "file": name, "result": format!("{result:?}") }));
        }
        std::thread::sleep(Duration::from_millis(1200));
    }
    fn abort(&self, reason: &str) {
        self.log("script.abort", json!({ "reason": reason, "state": get(&self.shared, |s| s.state.clone()), "events": get(&self.shared, |s| s.events.len()) }));
        self.command(Cmd::Exit);
    }
    fn open(&self, path: &Path) -> bool {
        let before = count(&self.shared, "layout.settled");
        self.command(Cmd::Open(path.to_path_buf()));
        let opened = self.wait_settled_since(before, 180_000);
        // 以前运行留下的恢复草稿：主流程不测它，丢弃后继续（恢复/丢弃在单独阶段验证）。
        if wait(&self.shared, |s| s.state["notice"]["kind"] == json!("recovery"), 1500) {
            if let Some(index) = self.notice_choice("丢弃草稿") {
                self.command(Cmd::Notice(index));
                wait(&self.shared, |s| s.state["notice"].is_null(), 5000);
                self.log("script.draft-discarded", json!({ "path": path }));
            }
        }
        opened
    }
    /// 提示条上某个选项的序号。
    fn notice_choice(&self, label: &str) -> Option<usize> {
        get(&self.shared, |s| s.state["notice"]["choices"].as_array().and_then(|c| c.iter().position(|x| x == label)))
    }
    /// 等待出现第 `before` 个之后的排版结束事件，且页图与大纲就绪。
    fn wait_settled_since(&self, before: usize, timeout_ms: u64) -> bool {
        let settled = wait(&self.shared, move |s| s.events.iter().filter(|e| e["kind"] == "layout.settled").count() > before, timeout_ms);
        settled && wait(&self.shared, |s| s.pages_loaded && Ctx::settled(s), timeout_ms)
    }
    /// 等待当前文档的页图与大纲就绪（排版已结束）。
    fn wait_loaded(&self, timeout_ms: u64) -> bool {
        let ok = wait(&self.shared, |s| s.pages_loaded && Ctx::settled(s), timeout_ms);
        std::thread::sleep(Duration::from_millis(400));
        ok
    }
    fn layout_revision(&self) -> u64 {
        get(&self.shared, |s| s.state["layoutRevision"].as_u64().unwrap_or(0))
    }
    /// 等待排版修订号超过 `rev` 的那一版结束，返回它的 `layout.settled` 记录。
    fn wait_settled_after(&self, rev: u64, timeout_ms: u64) -> Option<Value> {
        wait(&self.shared, |s| s.state["layoutRevision"].as_u64().unwrap_or(0) > rev && Self::settled(s), timeout_ms);
        std::thread::sleep(Duration::from_millis(600));
        last(&self.shared, "layout.settled")
    }
    fn settled(s: &Shared) -> bool {
        matches!(s.state["status"].as_str(), Some("Success") | Some("Warning") | Some("Error"))
    }
    /// 提交完整快照并等待该版排版结束。
    fn edit(&self, text: String) -> Option<Value> {
        let rev = self.layout_revision();
        self.command(Cmd::SetText(text));
        self.wait_settled_after(rev, 180_000)
    }
    /// 切换方案并等待新版排版结束。
    fn switch(&self, id: &str) -> Option<Value> {
        let rev = self.layout_revision();
        self.command(Cmd::Preset(id.to_string()));
        self.wait_settled_after(rev, 180_000)
    }
    /// 等待大纲就绪。
    fn wait_outline(&self) -> bool {
        wait(&self.shared, |s| s.state["outline"]["headings"].is_array() && s.state["outline"]["headings"].as_array().is_some_and(|h| !h.is_empty()), 60_000)
    }
}

pub fn run(shared: Arc<Mutex<Shared>>, commands: Arc<Mutex<Vec<Cmd>>>, evidence: Option<Arc<Evidence>>, out: PathBuf, stage: &str) {
    // 对话框里要键入绝对路径：相对路径会相对对话框的当前目录解析。
    let out = std::path::absolute(&out).unwrap_or(out);
    let ctx = Ctx { shared, commands, evidence, out };
    if !wait(&ctx.shared, |s| s.hwnd.is_some(), 120_000) {
        ctx.abort("window not found");
        return;
    }
    match stage {
        "crash" => stage_crash(&ctx),
        "recover" | "discard" => stage_recover(&ctx, stage == "recover"),
        "overwrite" => stage_overwrite(&ctx),
        "scroll" => stage_scroll(&ctx),
        "pointer" => stage_pointer(&ctx),
        "memory" => stage_memory(&ctx),
        _ => stage_main(&ctx),
    }
}

fn sample_dir() -> PathBuf {
    auto_pub::resources::autodown().map(|p| p.join("samples")).unwrap_or_else(|| PathBuf::from("samples"))
}

fn stage_crash(ctx: &Ctx) {
    let paper = ctx.out.join("paper").join("paper.ad");
    if !ctx.open(&paper) {
        ctx.abort("open failed");
        return;
    }
    let text = get(&ctx.shared, |s| s.editor_text.clone());
    let draft_text = format!("{text}\n# 崩溃前未保存的小节 ^sec-crash\n\n这一段只在恢复草稿里。\n");
    ctx.command(Cmd::SetText(draft_text.clone()));
    let written = wait(&ctx.shared, |s| s.events.iter().any(|e| e["kind"] == "draft.written"), 30_000);
    let _ = std::fs::write(ctx.out.join("draft-text.txt"), &draft_text);
    ctx.log("crash.draft", json!({ "written": written, "diskHash": sha256_file(&paper), "dirty": get(&ctx.shared, |s| s.state["dirty"].clone()),
        "recoveryRoot": get(&ctx.shared, |s| s.state["recoveryRoot"].clone()) }));
    ctx.command(Cmd::Exit);
}

fn draft_key(path: &Path) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(path.to_string_lossy().as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn stage_recover(ctx: &Ctx, restore: bool) {
    let paper = ctx.out.join("paper").join("paper.ad");
    let disk_hash = sha256_file(&paper);
    let pending = wait(&ctx.shared, |s| s.state["draftPending"] == json!(true) && s.state["notice"]["kind"] == json!("recovery"), 30_000);
    let before = json!({ "pending": pending, "diskHash": disk_hash, "editorMatchesDisk": get(&ctx.shared, |s| s.state["saveStatus"].as_str().unwrap_or("") == "已保存"),
        "notice": get(&ctx.shared, |s| s.state["notice"].clone()) });
    let choices = get(&ctx.shared, |s| s.state["notice"]["choices"].as_array().cloned().unwrap_or_default());
    let wanted = if restore { "恢复未保存的修改" } else { "丢弃草稿" };
    let Some(index) = choices.iter().position(|c| c == wanted) else {
        ctx.abort("recovery choice missing");
        return;
    };
    let root = PathBuf::from(get(&ctx.shared, |s| s.state["recoveryRoot"].as_str().unwrap_or("").to_string()));
    let key = draft_key(&paper);
    let draft_path = root.join(format!("{key}.draft.json"));
    let draft_existed = draft_path.exists();
    let draft_text = std::fs::read_to_string(ctx.out.join("draft-text.txt")).unwrap_or_default();
    ctx.command(Cmd::Notice(index));
    let after = wait(&ctx.shared, |s| s.state["notice"].is_null(), 10_000);
    std::thread::sleep(Duration::from_millis(400));
    let editor = get(&ctx.shared, |s| s.editor_text.clone());
    let mut record = json!({ "restore": restore, "before": before, "choiceIndex": index, "noticeClosed": after, "draftExisted": draft_existed,
        "diskUnchanged": sha256_file(&paper) == disk_hash, "editorIsDraft": normalized(&editor) == normalized(&draft_text), "draftFileAfter": draft_path.exists(),
        "dirty": get(&ctx.shared, |s| s.state["dirty"].clone()) });
    if restore {
        let ok = record["editorIsDraft"] == json!(true) && record["diskUnchanged"] == json!(true) && record["dirty"] == json!(true);
        record["pass"] = json!(ok);
        ctx.shot(&format!("10-recover-{}.png", if restore { "restore" } else { "discard" }));
        ctx.command(Cmd::Save);
        let saved = wait(&ctx.shared, |s| s.state["saveStatus"] == json!("已保存"), 20_000);
        record["savedAfterRestore"] = json!(saved && normalized(&std::fs::read_to_string(&paper).unwrap_or_default()) == normalized(&draft_text));
    } else {
        record["pass"] = json!(record["draftFileAfter"] == json!(false) && record["diskUnchanged"] == json!(true) && record["editorIsDraft"] == json!(false));
    }
    ctx.log("ap01.recovery", record);
    ctx.shot("11-recovery-done.png");
    ctx.command(Cmd::Exit);
}

fn stage_main(ctx: &Ctx) {
    let samples = sample_dir();
    let paper_dir = ctx.out.join("paper");
    let other_dir = ctx.out.join("other");
    let conflict_dir = ctx.out.join("conflict");
    let export_dir = ctx.out.join("export");
    for dir in [&paper_dir, &other_dir, &conflict_dir, &export_dir] {
        let _ = std::fs::create_dir_all(dir.join("assets"));
        let _ = std::fs::create_dir_all(dir);
    }
    let paper = paper_dir.join("paper.ad");
    if std::fs::copy(samples.join("paper.ad"), &paper).is_err() {
        ctx.abort("sample not found");
        return;
    }
    let _ = std::fs::copy(samples.join("assets/fusion.svg"), paper_dir.join("assets/fusion.svg"));
    let _ = std::fs::write(other_dir.join("assets/fusion.svg"), "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><rect width=\"10\" height=\"10\" fill=\"red\"/></svg>");

    if !ctx.open(&paper) {
        ctx.abort("open failed");
        return;
    }
    ctx.wait_outline();
    let hwnd = get(&ctx.shared, |s| s.hwnd.unwrap());
    let thread = wininput::thread_of(hwnd);
    let scale = get(&ctx.shared, |s| s.dpi) as f32 / 96.0;
    wininput::post_set_focus(hwnd);
    ctx.log("app.ready", json!({ "dpi": get(&ctx.shared, |s| s.dpi), "scale": scale, "client": get(&ctx.shared, |s| s.client), "state": get(&ctx.shared, |s| s.state.clone()),
        "workers": children(get(&ctx.shared, |s| s.sidecar_pid)) }));
    ctx.shot("01-open.png");

    // ---- AP-01：大纲定位、键入/撤销/重做、保存、重开、另存换根、外部冲突、对话框取消 ----
    let headings = get(&ctx.shared, |s| s.state["outline"]["headings"].as_array().cloned().unwrap_or_default());
    let method = headings.iter().position(|h| h["id"] == "sec-method");
    let method_line = headings.get(method.unwrap_or(0)).and_then(|h| h["line"].as_u64());
    ctx.command(Cmd::OutlinePick(method.unwrap_or(0)));
    wait(&ctx.shared, |s| s.cursor.map(|(l, _, _)| Some(l as u64) == method_line) == Some(true), 5000);
    let outline_cursor = get(&ctx.shared, |s| s.cursor);
    ctx.log("ap01.outline", json!({ "heading": "sec-method", "expectedLine0": method_line, "cursor": outline_cursor, "pass": outline_cursor.map(|(l, _, _)| Some(l as u64) == method_line) == Some(true) }));

    // 真实按键：点进编辑器，键入两个字符，撤销两次，重做两次。
    let (cw, ch) = get(&ctx.shared, |s| s.client);
    wininput::post_click(hwnd, ((LEFT_W + 220.0) * scale) as i32, ((ch as f32 / scale - 160.0) * scale) as i32);
    std::thread::sleep(Duration::from_millis(800));
    let len0 = get(&ctx.shared, |s| s.editor_text.chars().count());
    for vk in [0x41u16, 0x42] {
        let before = get(&ctx.shared, |s| s.editor_text.chars().count());
        wininput::post_key(hwnd, vk, false);
        if !wait(&ctx.shared, move |s| s.editor_text.chars().count() > before, 3000) {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let len_typed = get(&ctx.shared, |s| s.editor_text.chars().count());
    if len_typed == len0 {
        ctx.command(Cmd::FocusEditor);
        std::thread::sleep(Duration::from_millis(400));
        for vk in [0x41u16, 0x42] {
            let before = get(&ctx.shared, |s| s.editor_text.chars().count());
            wininput::post_key(hwnd, vk, false);
            wait(&ctx.shared, move |s| s.editor_text.chars().count() > before, 3000);
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    let len_typed = get(&ctx.shared, |s| s.editor_text.chars().count());
    let mut undo_presses = 0;
    while get(&ctx.shared, |s| s.editor_text.chars().count()) > len0 && undo_presses < 8 {
        let before = get(&ctx.shared, |s| s.editor_text.chars().count());
        std::thread::sleep(Duration::from_millis(500));
        wininput::post_ctrl_key(hwnd, 0x5A);
        undo_presses += 1;
        wait(&ctx.shared, move |s| s.editor_text.chars().count() < before, 2500);
    }
    let len_undo = get(&ctx.shared, |s| s.editor_text.chars().count());
    let mut redo_presses = 0;
    while get(&ctx.shared, |s| s.editor_text.chars().count()) < len_typed && redo_presses < 8 {
        let before = get(&ctx.shared, |s| s.editor_text.chars().count());
        std::thread::sleep(Duration::from_millis(500));
        wininput::post_ctrl_key(hwnd, 0x59);
        redo_presses += 1;
        wait(&ctx.shared, move |s| s.editor_text.chars().count() > before, 2500);
    }
    let len_redo = get(&ctx.shared, |s| s.editor_text.chars().count());
    ctx.log("ap01.typing", json!({ "lenBefore": len0, "lenTyped": len_typed, "lenUndo": len_undo, "lenRedo": len_redo, "undoPresses": undo_presses, "redoPresses": redo_presses,
        "pass": len_typed == len0 + 2 && len_undo == len0 && len_redo == len_typed }));

    // Ctrl+S 保存；按键未被组件收到时退回命令并如实记录。
    let saved_before = count(&ctx.shared, "doc.saved");
    wininput::post_ctrl_key(hwnd, 0x53);
    let via_keyboard = wait(&ctx.shared, |s| s.events.iter().filter(|e| e["kind"] == "doc.saved").count() > saved_before, 4000);
    if !via_keyboard {
        ctx.command(Cmd::Save);
        wait(&ctx.shared, |s| s.events.iter().filter(|e| e["kind"] == "doc.saved").count() > saved_before, 20_000);
    }
    wait(&ctx.shared, |s| s.state["dirty"] == json!(false), 5000);
    let disk = std::fs::read_to_string(&paper).unwrap_or_default();
    let editor = get(&ctx.shared, |s| s.editor_text.clone());
    ctx.log("ap01.save", json!({ "viaKeyboard": via_keyboard, "diskMatchesEditor": normalized(&disk) == normalized(&editor), "dirty": get(&ctx.shared, |s| s.state["dirty"].clone()), "diskSha256": sha256_file(&paper) }));

    // 重开：编辑器内容与磁盘一致。
    let saved_text = get(&ctx.shared, |s| s.editor_text.clone());
    ctx.open(&paper);
    ctx.wait_outline();
    let reopened = get(&ctx.shared, |s| s.editor_text.clone());
    ctx.log("ap01.reopen", json!({ "matchesSaved": reopened == saved_text, "dirty": get(&ctx.shared, |s| s.state["dirty"].clone()) }));
    ctx.shot("02-edited-saved.png");

    // 另存到含不同同名图片的目录：资源根切换，原文件不变。
    let origin_hash = sha256_file(&paper);
    let other = other_dir.join("paper.ad");
    ctx.command(Cmd::SaveAs);
    let mut found = false;
    for _ in 0..80 {
        std::thread::sleep(Duration::from_millis(100));
        if wininput::find_dialog(thread).is_some() {
            found = true;
            break;
        }
    }
    std::thread::sleep(Duration::from_millis(900));
    let outcome = if found { wininput::answer_dialog(thread, true, Some(&other.to_string_lossy())) } else { "not-found".into() };
    let moved = wait(&ctx.shared, |s| s.state["docPath"].as_str().is_some_and(|p| Path::new(p) == other), 20_000);
    ctx.wait_loaded(180_000);
    ctx.log("ap01.save_as", json!({ "dialogFound": found, "outcome": outcome, "docPathSwitched": moved, "resourceRoot": get(&ctx.shared, |s| s.state["docPath"].clone()),
        "previewSource": get(&ctx.shared, |s| s.state["sourcePath"].clone()), "originUntouched": sha256_file(&paper) == origin_hash, "pass": found && moved && sha256_file(&paper) == origin_hash }));
    ctx.shot("03-saved-elsewhere.png");

    // 外部改写 + 未保存修改 → 冲突；取消后两边都保留；另存可用。
    let local = format!("{}补记：本地修改。\n", get(&ctx.shared, |s| s.editor_text.clone()));
    ctx.command(Cmd::SetText(local.clone()));
    std::fs::write(&other, "# 外部改写\n").expect("external write");
    ctx.command(Cmd::Save);
    wait(&ctx.shared, |s| s.state["notice"]["kind"] == json!("conflict"), 10_000);
    std::thread::sleep(Duration::from_millis(200));
    let conflict_notice = get(&ctx.shared, |s| s.state["notice"].clone());
    let cancel_index = conflict_notice["choices"].as_array().and_then(|c| c.iter().position(|x| x == "取消"));
    if let Some(index) = cancel_index {
        ctx.command(Cmd::Notice(index));
    }
    wait(&ctx.shared, |s| s.state["notice"].is_null(), 5000);
    let after_cancel = json!({ "disk": std::fs::read_to_string(&other).unwrap_or_default(), "editorKept": normalized(&get(&ctx.shared, |s| s.editor_text.clone())) == normalized(&local) });
    ctx.shot("04-conflict.png");
    let conflict_copy = conflict_dir.join("paper-local.ad");
    let notices = count(&ctx.shared, "notice");
    ctx.command(Cmd::SaveAs);
    let mut found = false;
    for _ in 0..80 {
        std::thread::sleep(Duration::from_millis(100));
        if wininput::find_dialog(thread).is_some() {
            found = true;
            break;
        }
    }
    std::thread::sleep(Duration::from_millis(900));
    let outcome = if found { wininput::answer_dialog(thread, true, Some(&conflict_copy.to_string_lossy())) } else { "not-found".into() };
    let saved_copy = wait(&ctx.shared, |s| s.state["docPath"].as_str().is_some_and(|p| Path::new(p) == conflict_copy), 20_000);
    ctx.wait_loaded(180_000);
    ctx.log("ap01.conflict", json!({ "notice": conflict_notice, "afterCancel": after_cancel, "externalKept": std::fs::read_to_string(&other).unwrap_or_default() == "# 外部改写\n",
        "saveAsOutcome": outcome, "saveAsSwitched": saved_copy, "copyHasLocalEdits": normalized(&std::fs::read_to_string(&conflict_copy).unwrap_or_default()).contains("本地修改"),
        "pass": conflict_notice["kind"] == "conflict" && after_cancel["editorKept"] == json!(true) && saved_copy }));

    // 外部移走：保存冲突可见，编辑内容保留。
    let edited = format!("{}再改一行。\n", get(&ctx.shared, |s| s.editor_text.clone()));
    ctx.command(Cmd::SetText(edited.clone()));
    std::fs::remove_file(&conflict_copy).expect("external remove");
    ctx.command(Cmd::Save);
    wait(&ctx.shared, |s| s.state["notice"]["kind"] == json!("conflict"), 10_000);
    std::thread::sleep(Duration::from_millis(200));
    let removed_notice = get(&ctx.shared, |s| s.state["notice"].clone());
    if let Some(index) = removed_notice["choices"].as_array().and_then(|c| c.iter().position(|x| x == "取消")) {
        ctx.command(Cmd::Notice(index));
    }
    let zooms_before = count(&ctx.shared, "zoom");
    ctx.command(Cmd::Zoom(1.25));
    let alive = wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "zoom").count() > zooms_before, 5000);
    ctx.command(Cmd::Zoom(1.0));
    ctx.log("ap01.removed", json!({ "notice": removed_notice, "editorKept": normalized(&get(&ctx.shared, |s| s.editor_text.clone())) == normalized(&edited),
        "workspaceContinues": alive, "pass": removed_notice["kind"] == "conflict" && alive }));

    // ---- AP-02：双栏 ↔ 单栏，导出两份 PDF 核对栏结构；方案文件保存并恢复 ----
    if !ctx.open(&paper) {
        ctx.abort("reopen paper failed");
        return;
    }
    ctx.wait_outline();
    let ad_hash = sha256_file(&paper);
    let mut geometry = Vec::new();
    for (id, name) in [("academic-2col", "paper-2col.pdf"), ("academic-1col", "paper-1col.pdf")] {
        ctx.switch(id);
        let written = export_pdf(ctx, thread, &export_dir.join(name));
        let _ = written;
        geometry.push(json!({ "preset": id, "pdf": name, "geometry": pdf_columns(&export_dir.join(name)) }));
    }
    ctx.log("ap02.columns", json!({ "runs": geometry, "adUnchanged": sha256_file(&paper) == ad_hash,
        "pass": sha256_file(&paper) == ad_hash && geometry.iter().all(|g| g["geometry"]["pages"].is_array()) }));
    ctx.shot("05-one-column.png");
    // 方案文件：保存当前选中项，重开后恢复。
    ctx.switch("academic-1col".into());
    ctx.command(Cmd::SavePresets);
    wait(&ctx.shared, |s| s.events.iter().any(|e| e["kind"] == "presets.saved"), 10_000);
    let presets_file = paper.with_file_name("paper.autopub.json");
    ctx.switch("academic-2col".into());
    ctx.open(&paper);
    ctx.wait_outline();
    let restored = get(&ctx.shared, |s| s.state["preset"].clone());
    ctx.log("ap02.presets", json!({ "file": presets_file, "fileExists": presets_file.exists(), "restoredSelected": restored,
        "fileContent": std::fs::read_to_string(&presets_file).unwrap_or_default(), "adUnchanged": sha256_file(&paper) == ad_hash,
        "pass": presets_file.exists() && restored == "academic-1col" && sha256_file(&paper) == ad_hash }));

    // ---- AP-03：缩放、键盘与鼠标定位、跨页、重复出现、旧页 ----
    let revision = get(&ctx.shared, |s| s.display_revision);
    let tags = get(&ctx.shared, |s| s.page_tags.clone());
    for zoom in [0.8f32, 1.3, 1.0] {
        ctx.command(Cmd::Zoom(zoom));
        std::thread::sleep(Duration::from_millis(500));
    }
    ctx.log("ap03.zoom", json!({ "sameRevision": get(&ctx.shared, |s| s.display_revision) == revision, "sameTags": get(&ctx.shared, |s| s.page_tags.clone()) == tags, "tags": tags.len() }));

    // 键盘：光标放到 sec-time 行首，Ctrl+B 跳到页面；滚轮闭环把页面滚到目标。
    let headings = get(&ctx.shared, |s| s.state["outline"]["headings"].as_array().cloned().unwrap_or_default());
    let time_line = headings.iter().find(|h| h["id"] == "sec-time").and_then(|h| h["line"].as_u64()).unwrap_or(27);
    ctx.command(Cmd::SetCursor(time_line as usize, 0));
    std::thread::sleep(Duration::from_millis(400));
    let jumps = count(&ctx.shared, "jump.page");
    let requests = count(&ctx.shared, "scroll.request");
    wininput::post_ctrl_key(hwnd, 0x42);
    let jumped = wait(&ctx.shared, |s| s.events.iter().filter(|e| e["kind"] == "jump.page").count() > jumps, 5000);
    let reached = wait(&ctx.shared, |s| s.events.iter().filter(|e| e["kind"] == "scroll.request").count() > requests, 5000);
    let request = last(&ctx.shared, "scroll.request");
    let target = request.as_ref().and_then(|r| r["target"].as_f64()).unwrap_or(0.0) as f32;
    let scrolled = wait(&ctx.shared, move |s| (s.scroll_y - target).abs() <= 2.5, 15_000);
    let scroll_at_reach = get(&ctx.shared, |s| s.scroll_y);
    let jump_page = last(&ctx.shared, "jump.page");
    let sources = count(&ctx.shared, "jump.source");
    let selects = count(&ctx.shared, "select.keyboard");
    wininput::post_ctrl_key(hwnd, 0x4A);
    let stepped = wait(&ctx.shared, |s| s.events.iter().filter(|e| e["kind"] == "select.keyboard").count() > selects, 5000);
    let next = last(&ctx.shared, "select.keyboard");
    wininput::post_ctrl_key(hwnd, 0x47);
    let back = wait(&ctx.shared, |s| s.events.iter().filter(|e| e["kind"] == "jump.source").count() > sources, 5000);
    std::thread::sleep(Duration::from_millis(300));
    let source_jump = last(&ctx.shared, "jump.source");
    let expected_line = next.as_ref().and_then(|n| n["node"].as_str()).and_then(|node| headings.iter().find(|h| h["id"] == node)).and_then(|h| h["line"].as_u64());
    ctx.log("ap03.keyboard", json!({ "jumpedToPage": jumped, "jumpPage": jump_page, "scrollRequested": reached, "scrollTarget": target, "scrollReached": scrolled,
        "scrollMeasured": scroll_at_reach, "stepped": stepped, "next": next, "backToSource": back, "jumpSource": source_jump, "expectedLine0": expected_line,
        "cursor": get(&ctx.shared, |s| s.cursor), "pass": jumped && scrolled && stepped && back && jump_page.as_ref().map(|j| j["node"] == "sec-time") == Some(true)
            && source_jump.as_ref().map(|j| j["consistent"] == json!(true)) == Some(true) && get(&ctx.shared, |s| s.cursor.map(|(l, _, _)| Some(l as u64) == expected_line)) == Some(true) }));
    ctx.shot("06-keyboard-jump.png");

    // 鼠标：按已知布局换算屏幕点，读回页内 pt 修正残差后点击第 2 页的 sec-related。
    let page_h = 841.89f32;
    let click_page_pt = |ctx: &Ctx, page: u32, px: f32, py: f32| -> (Option<(f32, f32)>, Option<Value>) {
        // 先把目标页滚到视口里，再等滚轮闭环停稳。
        let reveals = count(&ctx.shared, "scroll.request");
        ctx.command(Cmd::Reveal(page, py));
        wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "scroll.request").count() > reveals, 5000);
        wait(&ctx.shared, |s| s.state["scroll"]["target"].is_null(), 15_000);
        std::thread::sleep(Duration::from_millis(300));
        let scroll = get(&ctx.shared, |s| s.scroll_y);
        // 移到一个点并等界面报告新的页内 pt（位置不变时界面不会重复报告）。
        let aim = |cx: i32, cy: i32| -> Option<(u32, f32, f32)> {
            let previous = get(&ctx.shared, |s| s.pointer);
            let _ = wininput::post_mouse_move(hwnd, cx, cy);
            let started = Instant::now();
            loop {
                let seen = get(&ctx.shared, |s| s.pointer);
                if seen.is_some() && seen != previous {
                    std::thread::sleep(Duration::from_millis(120));
                    return get(&ctx.shared, |s| s.pointer);
                }
                if started.elapsed() > Duration::from_millis(2500) {
                    return seen;
                }
                std::thread::sleep(Duration::from_millis(30));
            }
        };
        // 初值按已知布局估算；再用读回的页内 pt 反推页面视口原点，修正后复核。
        let (guess_x, guess_y) = (LEFT_W + EDITOR_W + 40.0 + px, 24.0 + (page - 1) as f32 * (page_h + PAGE_GAP) + py - scroll);
        let (mut cx, mut cy) = ((guess_x * scale) as i32, (guess_y * scale) as i32);
        let mut aimed = None;
        let mut trace = Vec::new();
        for _ in 0..5 {
            aimed = aim(cx, cy);
            let Some((seen_page, x, y)) = aimed else { break };
            trace.push(json!({ "physical": [cx, cy], "reported": aimed }));
            if seen_page == page && (x - px).abs() <= 1.5 && (y - py).abs() <= 1.5 {
                break;
            }
            let (origin_x, origin_y) = (cx as f32 / scale - x, cy as f32 / scale - y - (seen_page - 1) as f32 * (page_h + PAGE_GAP));
            cx = ((origin_x + px) * scale).round() as i32;
            cy = ((origin_y + (page - 1) as f32 * (page_h + PAGE_GAP) + py) * scale).round() as i32;
        }
        let hits = count(&ctx.shared, "hit") + count(&ctx.shared, "hit.miss");
        let _ = wininput::post_click(hwnd, cx, cy);
        wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "hit" || e["kind"] == "hit.miss").count() > hits, 6000);
        std::thread::sleep(Duration::from_millis(150));
        let hit = get(&ctx.shared, |s| s.events.iter().filter(|e| e["kind"] == "hit" || e["kind"] == "hit.miss").last().and_then(|e| e["data"].as_object().map(|_| e["data"].clone())));
        let hit = match hit {
            Some(mut h) => {
                if let Some(object) = h.as_object_mut() {
                    object.insert("aim".into(), json!({ "target": [page, px, py], "physical": [cx, cy], "trace": trace, "scroll": get(&ctx.shared, |s| s.scroll_y) }));
                }
                Some(h)
            }
            None => Some(json!({ "miss": "no click event", "aim": { "target": [page, px, py], "physical": [cx, cy], "trace": trace } })),
        };
        (aimed.filter(|(p, _, _)| *p == page).map(|(_, x, y)| (x, y)), hit)
    };
    // 鼠标：点击第 2 页「相关工作」标题行，坐标取自当前显示版本的来源映射。
    let origins = get(&ctx.shared, |s| s.state["origins"].as_array().cloned().unwrap_or_default());
    let related = origins.iter().find(|o| o["node"] == "sec-related").cloned();
    let related_line = get(&ctx.shared, |s| s.state["outline"]["headings"].as_array().and_then(|h| h.iter().find(|h| h["id"] == "sec-related")).and_then(|h| h["line"].as_u64()));
    let (tx, ty) = related.as_ref().map(|o| (o["x"].as_f64().unwrap_or(0.0) as f32 + 40.0, o["y"].as_f64().unwrap_or(0.0) as f32 + 6.0)).unwrap_or((102.36, 235.73));
    let jumps_before = count(&ctx.shared, "jump.source");
    let (aimed, hit) = click_page_pt(ctx, 2, tx, ty);
    wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "jump.source").count() > jumps_before, 6000);
    std::thread::sleep(Duration::from_millis(300));
    let related_jump = last(&ctx.shared, "jump.source");
    let aimed_ok = aimed.map(|(x, y)| (x - tx).abs() <= 3.0 && (y - ty).abs() <= 3.0).unwrap_or(false);
    ctx.log("ap03.mouse", json!({ "target": [tx, ty], "aimedPagePt": aimed, "hit": hit, "jump": related_jump, "expectedLine0": related_line, "scroll": get(&ctx.shared, |s| s.scroll_y),
        "pass": aimed_ok && hit.as_ref().map(|h| h["occurrence"] == "sec-related") == Some(true)
            && related_jump.as_ref().map(|j| j["consistent"] == json!(true) && j["line0"].as_u64() == related_line) == Some(true) }));
    ctx.shot("07-mouse-jump.png");

    // 跨页：当前显示版本里第 3 页及以后的第一个块，定位并滚过去。
    let origins = get(&ctx.shared, |s| s.state["origins"].as_array().cloned().unwrap_or_default());
    let cross = origins.iter().find(|o| o["page"].as_u64().is_some_and(|p| p >= 3)).cloned();
    let cross_record = if let Some(origin) = &cross {
        let (page, x, y) = (origin["page"].as_u64().unwrap_or(3) as u32, origin["x"].as_f64().unwrap_or(0.0) as f32 + 20.0, origin["y"].as_f64().unwrap_or(0.0) as f32 + 6.0);
        let sources = count(&ctx.shared, "jump.source");
        ctx.command(Cmd::PageClick(page, x, y));
        wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "jump.source").count() > sources, 8000);
        std::thread::sleep(Duration::from_millis(400));
        let jump = last(&ctx.shared, "jump.source");
        json!({ "origin": origin, "jump": jump, "pass": jump.as_ref().map(|j| j["page"] == json!(page) && j["consistent"] == json!(true)) == Some(true) })
    } else {
        json!({ "skipped": "no origin on page >= 3" })
    };
    ctx.log("ap03.crosspage", cross_record);

    // 重复出现的锚点：Ctrl+J 逐个步进，同一节点的多次出现各自成站。
    let total = origins.len();
    let mut stops = Vec::new();
    let mut seen_wrap = false;
    let first = get(&ctx.shared, |s| s.selected.clone());
    for _ in 0..=total {
        let selects = count(&ctx.shared, "select.keyboard");
        wininput::post_ctrl_key(hwnd, 0x4A);
        if !wait(&ctx.shared, |s| s.events.iter().filter(|e| e["kind"] == "select.keyboard").count() > selects, 5000) {
            break;
        }
        let stop = last(&ctx.shared, "select.keyboard");
        if stop.as_ref().map(|s| s["occurrence"].as_str().map(str::to_string)) == first.clone().map(Some) && !stops.is_empty() {
            seen_wrap = true;
            break;
        }
        stops.push(stop.unwrap_or(Value::Null));
    }
    let mut by_node: std::collections::BTreeMap<String, Vec<String>> = std::collections::BTreeMap::new();
    for stop in &stops {
        if let (Some(node), Some(key)) = (stop["node"].as_str(), stop["key"].as_str()) {
            by_node.entry(node.to_string()).or_default().push(key.to_string());
        }
    }
    let repeated: Vec<_> = by_node.iter().filter(|(_, v)| v.len() > 1).map(|(k, v)| json!({ "node": k, "occurrences": v })).collect();
    ctx.log("ap03.occurrences", json!({ "total": total, "stops": stops.len(), "wrapped": seen_wrap, "repeated": repeated, "distinctKeys": by_node.values().flatten().collect::<std::collections::BTreeSet<_>>().len() == stops.len() }));

    // 旧页：改掉 sec-related 标题后，在新版排版完成前点击旧页 → 源范围已变，拒绝定位；新版出来后可定位。
    let text = get(&ctx.shared, |s| s.editor_text.clone());
    let changed = text.replacen("# 相关工作 Related Work ^sec-related", "# 相关工作（已修改） Related Work ^sec-related", 1);
    let sources = count(&ctx.shared, "jump.source");
    let reveals = count(&ctx.shared, "scroll.request");
    ctx.command(Cmd::Reveal(2, ty));
    wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "scroll.request").count() > reveals, 5000);
    wait(&ctx.shared, |s| s.state["scroll"]["target"].is_null(), 15_000);
    std::thread::sleep(Duration::from_millis(300));
    let stale_at = Instant::now();
    let rev = ctx.layout_revision();
    ctx.command(Cmd::SetText(changed.clone()));
    std::thread::sleep(Duration::from_millis(100));
    let stale_hit = click_page_pt(ctx, 2, tx, ty).1;
    let stale_jump = wait(&ctx.shared, |s| s.events.iter().filter(|e| e["kind"] == "jump.source").count() > sources, 8000);
    std::thread::sleep(Duration::from_millis(300));
    let stale = get(&ctx.shared, |s| s.events.iter().filter(|e| e["kind"] == "jump.source").last().map(|e| e["data"].clone()));
    let notice = get(&ctx.shared, |s| s.state["notice"].clone());
    ctx.shot("08-stale-page.png");
    let settled = ctx.wait_settled_after(rev, 180_000);
    let hits = count(&ctx.shared, "hit");
    let (_, fresh_hit) = click_page_pt(ctx, 2, tx, ty);
    let _ = hits;
    let fresh = get(&ctx.shared, |s| s.events.iter().filter(|e| e["kind"] == "jump.source").last().map(|e| e["data"].clone()));
    ctx.log("ap03.oldpage", json!({ "staleHit": stale_hit, "staleJump": stale, "staleSeen": stale_jump, "notice": notice, "settled": settled,
        "freshHit": fresh_hit, "freshJump": fresh, "staleClickMs": stale_at.elapsed().as_millis(), "pass": stale.as_ref().map(|j| j["consistent"] == json!(false)) == Some(true) && fresh.as_ref().map(|j| j["consistent"] == json!(true)) == Some(true) }));
    ctx.command(Cmd::Notice(0));

    // ---- 002 T-02：查找与语法着色 ----
    ctx.command(Cmd::Find("sec-calib".into()));
    std::thread::sleep(Duration::from_millis(500));
    let finds = count(&ctx.shared, "find.next");
    ctx.command(Cmd::FindNext);
    wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "find.next").count() > finds, 5000);
    std::thread::sleep(Duration::from_millis(300));
    let found = last(&ctx.shared, "find.next");
    ctx.log("editor.find", json!({ "result": found, "lang": "markdown", "state": get(&ctx.shared, |s| json!({ "findOpen": s.state["findOpen"], "query": s.state["query"] })),
        "pass": found.as_ref().map(|f| f["found"] == json!(true) && f["lineHasQuery"] == json!(true)) == Some(true) }));
    ctx.shot("12-find.png");
    ctx.command(Cmd::FindNext);

    // ---- AP-04：悬空引用 → 错误可见、导出关闭；快速再次编辑并修复 ----
    let good_revision = get(&ctx.shared, |s| s.display_revision);
    let broken = get(&ctx.shared, |s| s.editor_text.clone()).replace("(#sec-calib)", "(#sec-nope)");
    let rev = ctx.layout_revision();
    ctx.command(Cmd::SetText(broken.clone()));
    let error_settled = ctx.wait_settled_after(rev, 180_000);
    let error_state = get(&ctx.shared, |s| s.state.clone());
    let dialog_open = count(&ctx.shared, "export.opened");
    ctx.command(Cmd::ExportStart);
    wait(&ctx.shared, |s| s.events.iter().filter(|e| e["kind"] == "export.opened").count() > dialog_open, 5000);
    let blocked = last(&ctx.shared, "export.opened");
    let finds = wininput::find_dialog(thread);
    let _ = finds;
    ctx.shot("09-dangling-ref.png");
    ctx.command(Cmd::ExportClose);
    // 当前错误可定位：点诊断条目，光标落到悬空引用所在的源稿行。
    ctx.command(Cmd::Diagnostics);
    std::thread::sleep(Duration::from_millis(300));
    let diag_index = get(&ctx.shared, |s| s.state["diagnostics"].as_array().and_then(|d| d.iter().position(|x| x["code"] == "E_REF_DANGLING"))).unwrap_or(0);
    let expected_diag_line = get(&ctx.shared, |s| s.editor_text.lines().position(|l| l.contains("sec-nope")));
    let locates = count(&ctx.shared, "diag.locate");
    ctx.command(Cmd::DiagPick(diag_index));
    wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "diag.locate").count() > locates, 5000);
    let located = last(&ctx.shared, "diag.locate");
    ctx.log("ap04.locate", json!({ "diagnostic": located, "expectedLine0": expected_diag_line, "cursor": get(&ctx.shared, |s| s.cursor),
        "pass": located.as_ref().map(|l| l["located"] == json!(true)) == Some(true) && get(&ctx.shared, |s| s.cursor.map(|(l, _, _)| Some(l)) == Some(expected_diag_line)) }));
    ctx.command(Cmd::Diagnostics);
    // 快速连续两次提交：最终显示必须对应最后一次编辑。
    let fixed = broken.replace("(#sec-nope)", "(#sec-calib)");
    let rev = ctx.layout_revision();
    ctx.command(Cmd::SetText(fixed.clone()));
    std::thread::sleep(Duration::from_millis(60));
    ctx.command(Cmd::SetText(format!("{fixed}\n\n补记：修复之后。\n")));
    let fixed_settled = ctx.wait_settled_after(rev, 180_000);
    wait(&ctx.shared, |s| s.state["layoutStatus"].as_str().is_some_and(|t| t.contains("Success")) && s.state["dirty"] == json!(true), 180_000);
    let exportable = last(&ctx.shared, "layout.settled");
    let dialog_open = count(&ctx.shared, "export.opened");
    ctx.command(Cmd::ExportStart);
    wait(&ctx.shared, |s| s.events.iter().filter(|e| e["kind"] == "export.opened").count() > dialog_open, 5000);
    let reopened = last(&ctx.shared, "export.opened");
    ctx.command(Cmd::ExportClose);
    ctx.log("ap04", json!({ "goodRevision": good_revision, "errorSettled": error_settled, "errorState": { "layoutStatus": error_state["layoutStatus"], "diagnostics": error_state["diagnostics"],
        "displayIsCurrent": error_state["displayIsCurrent"], "displayRevision": error_state["displayRevision"], "notice": error_state["notice"] },
        "exportWhileBroken": blocked, "fixedSettled": fixed_settled, "exportAfterFix": reopened,
        "pass": error_settled.as_ref().map(|e| e["status"].as_str().unwrap_or("").contains("Error")) == Some(true)
            && error_state["diagnostics"].as_array().is_some_and(|d| d.iter().any(|x| x["code"] == "E_REF_DANGLING"))
            && blocked.as_ref().map(|b| b["blocked"].is_string()) == Some(true) && reopened.as_ref().map(|b| b["blocked"].is_null()) == Some(true)
            && fixed_settled.as_ref().map(|e| e["status"].as_str().unwrap_or("").contains("Success")) == Some(true) }));
    let _ = exportable;

    // ---- AP-05：导出、取消覆盖、确认覆盖、导出确认前被编辑 ----
    let target = export_dir.join("paper.pdf");
    let _ = std::fs::remove_file(&target);
    let written = export_pdf(ctx, thread, &target);
    let file_hash = sha256_file(&target);
    let display_hash = get(&ctx.shared, |s| s.state["layoutStatus"].clone());
    let _ = display_hash;
    ctx.log("ap05.export", json!({ "written": written, "fileSha256": file_hash, "bytes": std::fs::metadata(&target).map(|m| m.len()).unwrap_or(0),
        "pass": written.as_ref().map(|w| w["ok"] == json!(true) && w["sha256"] == json!(file_hash)) == Some(true) && pdf_columns(&target)["pages"].is_array() }));
    ctx.shot("10-exported.png");

    // 取消覆盖：目标已存在（单栏内容），换成双栏后在覆盖提示里选「否」再取消，文件字节不变。
    ctx.switch("academic-2col");
    let before_hash = sha256_file(&target);
    let cancel = export_pdf_overwrite(ctx, thread, &target, false);
    ctx.log("ap05.cancel_overwrite", json!({ "outcome": cancel, "fileUnchanged": sha256_file(&target) == before_hash,
        "pass": sha256_file(&target) == before_hash && cancel["promptSeen"] == json!(true) }));
    // 确认覆盖：选「是」，文件换成新内容，散列与当前预览一致。
    let confirm = export_pdf_overwrite(ctx, thread, &target, true);
    let after_hash = sha256_file(&target);
    ctx.log("ap05.confirm_overwrite", json!({ "outcome": confirm, "before": before_hash, "after": after_hash, "written": last(&ctx.shared, "export.written"),
        "pass": confirm["promptSeen"] == json!(true) && after_hash.is_some() && after_hash != before_hash && last(&ctx.shared, "export.written").map(|w| w["sha256"] == json!(after_hash.clone())) == Some(true) }));

    // 导出确认前被编辑：重新核对失败，保存对话框不弹出，目标不被写入。
    let raced = export_dir.join("raced.pdf");
    let _ = std::fs::remove_file(&raced);
    ctx.command(Cmd::ExportStart);
    wait(&ctx.shared, |s| s.state["export"]["pdfReady"] == json!(true), 30_000);
    let stopped_before = count(&ctx.shared, "export.stopped");
    let dialogs_before = count(&ctx.shared, "dialog");
    ctx.edit(format!("{}{}", get(&ctx.shared, |s| s.editor_text.clone()), EDIT_TAIL));
    ctx.command(Cmd::ExportConfirm);
    let stopped_seen = wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "export.stopped").count() > stopped_before, 8000);
    let reason = last(&ctx.shared, "export.stopped");
    let no_dialog = count(&ctx.shared, "dialog") == dialogs_before;
    ctx.log("ap05.raced", json!({ "stopped": stopped_seen, "reason": reason, "targetExists": raced.exists(), "noDialog": no_dialog,
        "pass": stopped_seen && !raced.exists() && no_dialog }));

    ctx.shot("11-final.png");
    ctx.log("script.done", json!({ "events": get(&ctx.shared, |s| s.events.len()), "state": get(&ctx.shared, |s| s.state.clone()) }));
    std::thread::sleep(Duration::from_millis(300));
    ctx.command(Cmd::Exit);
}

/// 打开导出面板、确认并在系统对话框里键入路径。
#[allow(clippy::too_many_arguments)]
fn export_pdf(ctx: &Ctx, thread: u32, target: &Path) -> Option<Value> {
    ctx.command(Cmd::ExportStart);
    wait(&ctx.shared, |s| s.state["export"]["pdfReady"] == json!(true), 30_000);
    ctx.command(Cmd::ExportConfirm);
    let mut found = false;
    for _ in 0..80 {
        std::thread::sleep(Duration::from_millis(100));
        if wininput::find_dialog(thread).is_some() {
            found = true;
            break;
        }
    }
    std::thread::sleep(Duration::from_millis(900));
    let outcome = if found { wininput::answer_dialog(thread, true, Some(&target.to_string_lossy())) } else { "not-found".into() };
    let wanted = target.to_path_buf();
    wait(&ctx.shared, move |s| {
        s.events.iter().any(|e| matches!(e["kind"].as_str(), Some("export.written") | Some("export.failed") | Some("export.stopped") | Some("export.cancelled"))
            && e["data"]["path"] == json!(wanted) || e["kind"] == "export.stopped" || e["kind"] == "export.cancelled")
    }, 20_000);
    let mut result = get(&ctx.shared, |s| s.events.iter().filter(|e| matches!(e["kind"].as_str(), Some("export.written") | Some("export.failed"))).last().map(|e| e["data"].clone()));
    if let Some(result) = result.as_mut() {
        result["dialogFound"] = json!(found);
        result["dialogOutcome"] = json!(outcome);
    }
    result
}

/// 目标已存在时的覆盖确认。
fn export_pdf_overwrite(ctx: &Ctx, thread: u32, target: &Path, confirm: bool) -> Value {
    ctx.command(Cmd::ExportStart);
    wait(&ctx.shared, |s| s.state["export"]["pdfReady"] == json!(true), 30_000);
    ctx.command(Cmd::ExportConfirm);
    for _ in 0..80 {
        std::thread::sleep(Duration::from_millis(100));
        if wininput::find_dialog(thread).is_some() {
            break;
        }
    }
    std::thread::sleep(Duration::from_millis(900));
    let dialogs_before = count(&ctx.shared, "dialog");
    let (prompt_seen, outcome) = wininput::answer_save_dialog(thread, &target.to_string_lossy(), confirm);
    let mut final_outcome = outcome;
    if !confirm {
        // 「否」之后保存对话框仍在，取消它。
        std::thread::sleep(Duration::from_millis(500));
        if wininput::find_dialog(thread).is_some() {
            final_outcome = format!("{final_outcome} + {}", wininput::answer_dialog(thread, false, None));
        }
    }
    wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "dialog").count() > dialogs_before && s.state["export"].is_null(), 20_000);
    json!({ "promptSeen": prompt_seen, "outcome": final_outcome, "dialog": last(&ctx.shared, "dialog") })
}

/// 诊断用：观察「文件已存在」覆盖提示的窗口结构，并把每一步结果写进证据。
fn stage_overwrite(ctx: &Ctx) {
    let paper = ctx.out.join("paper").join("paper.ad");
    if !ctx.open(&paper) {
        ctx.abort("open failed");
        return;
    }
    let hwnd = get(&ctx.shared, |s| s.hwnd.unwrap());
    let thread = wininput::thread_of(hwnd);
    let target = ctx.out.join("probe.pdf");
    let _ = std::fs::remove_file(&target);
    ctx.command(Cmd::ExportStart);
    wait(&ctx.shared, |s| s.state["export"]["pdfReady"] == json!(true), 30_000);
    ctx.command(Cmd::ExportConfirm);
    for _ in 0..80 {
        std::thread::sleep(Duration::from_millis(100));
        if wininput::find_dialog(thread).is_some() {
            break;
        }
    }
    std::thread::sleep(Duration::from_millis(900));
    let outcome = wininput::answer_dialog(thread, true, Some(&target.to_string_lossy()));
    wait(&ctx.shared, |s| s.events.iter().any(|e| e["kind"] == "export.written"), 20_000);
    ctx.log("overwrite.first", json!({ "outcome": outcome, "exists": target.exists() }));
    // 第二次导出到同一路径：出现覆盖提示。
    ctx.command(Cmd::ExportStart);
    wait(&ctx.shared, |s| s.state["export"]["pdfReady"] == json!(true), 30_000);
    ctx.command(Cmd::ExportConfirm);
    for _ in 0..80 {
        std::thread::sleep(Duration::from_millis(100));
        if wininput::find_dialog(thread).is_some() {
            break;
        }
    }
    std::thread::sleep(Duration::from_millis(900));
    let (seen, outcome) = wininput::answer_save_dialog(thread, &target.to_string_lossy(), false);
    std::thread::sleep(Duration::from_millis(800));
    ctx.log("overwrite.prompt", json!({ "seen": seen, "outcome": outcome, "dialogs": wininput::dialogs(thread), "described": wininput::describe_dialogs(thread),
        "stillOpen": wininput::find_dialog(thread).is_some(), "lastDialogEvent": last(&ctx.shared, "dialog") }));
    std::thread::sleep(Duration::from_millis(1500));
    ctx.log("overwrite.after", json!({ "dialogs": wininput::dialogs(thread), "described": wininput::describe_dialogs(thread), "lastDialogEvent": last(&ctx.shared, "dialog"),
        "cancelled": last(&ctx.shared, "export.cancelled"), "written": last(&ctx.shared, "export.written") }));
    // 若对话框仍在，关闭它以免界面线程卡住。
    for _ in 0..3 {
        if wininput::find_dialog(thread).is_none() {
            break;
        }
        let _ = wininput::answer_dialog(thread, false, None);
        std::thread::sleep(Duration::from_millis(500));
    }
    ctx.command(Cmd::Exit);
}

/// 诊断用：验证滚轮闭环在上下两个方向、连续多次请求下是否收敛。
fn stage_scroll(ctx: &Ctx) {
    let paper = ctx.out.join("paper").join("paper.ad");
    if !ctx.open(&paper) {
        ctx.abort("open failed");
        return;
    }
    let hwnd = get(&ctx.shared, |s| s.hwnd.unwrap());
    let scale = get(&ctx.shared, |s| s.dpi) as f32 / 96.0;
    for (index, (page, y)) in [(2u32, 100.0f32), (2, 300.0), (2, 50.0), (3, 100.0), (2, 700.0), (2, 100.0)].iter().enumerate() {
        let before = count(&ctx.shared, "scroll.reached") + count(&ctx.shared, "scroll.failed");
        let steps = count(&ctx.shared, "scroll.step");
        if index == 2 {
            // 点进编辑器并键入，模拟用户正在编辑时的定位。
            let (_, ch) = get(&ctx.shared, |s| s.client);
            wininput::post_click(hwnd, ((LEFT_W + 220.0) * scale) as i32, ((ch as f32 / scale - 160.0) * scale) as i32);
            std::thread::sleep(Duration::from_millis(800));
            wininput::post_key(hwnd, 0x41, false);
            std::thread::sleep(Duration::from_millis(500));
        }
        let started = Instant::now();
        ctx.command(Cmd::Reveal(*page, *y));
        let done = wait(&ctx.shared, move |s| s.events.iter().filter(|e| matches!(e["kind"].as_str(), Some("scroll.reached") | Some("scroll.failed"))).count() > before, 30_000);
        let steps: Vec<Value> = get(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "scroll.step").skip(steps).map(|e| { let mut d = e.clone(); d.as_object_mut().map(|o| { o.remove("ts"); o.remove("kind"); }); d }).collect());
        ctx.log("scroll.test", json!({ "request": [page, y], "done": done, "ms": started.elapsed().as_millis(), "scroll": get(&ctx.shared, |s| s.scroll_y), "steps": steps,
            "last": (["scroll.reached", "scroll.failed"].iter().copied().filter_map(|k| last(&ctx.shared, k)).last()) }));
        std::thread::sleep(Duration::from_millis(600));
    }
    ctx.command(Cmd::Exit);
}

/// 诊断用：在页面视口上打一组点，读回界面报告的（页号，页内 pt），用来标定
/// 客户区物理坐标 ↔ 页内 pt 的映射。
fn stage_pointer(ctx: &Ctx) {
    let paper = ctx.out.join("paper").join("paper.ad");
    if !ctx.open(&paper) {
        ctx.abort("open failed");
        return;
    }
    let hwnd = get(&ctx.shared, |s| s.hwnd.unwrap());
    ctx.command(Cmd::Reveal(1, 0.0));
    wait(&ctx.shared, |s| s.scroll_y <= 2.5, 30_000);
    std::thread::sleep(Duration::from_millis(800));
    let mut points = Vec::new();
    for y in (200..=1400).step_by(200) {
        for x in (1620..=2500).step_by(110) {
            let before = count(&ctx.shared, "zoom");
            let _ = before;
            let moved = get(&ctx.shared, |s| s.moves);
            let _ = wininput::post_mouse_move(hwnd, x, y);
            let seen = wait(&ctx.shared, move |s| s.moves > moved, 1500);
            std::thread::sleep(Duration::from_millis(120));
            let pointer = get(&ctx.shared, |s| s.pointer);
            points.push(json!({ "physical": [x, y], "seen": seen, "pointer": pointer }));
        }
    }
    ctx.log("pointer.grid", json!({ "scroll": get(&ctx.shared, |s| s.scroll_y), "dpi": get(&ctx.shared, |s| s.dpi), "client": get(&ctx.shared, |s| s.client), "points": points }));
    ctx.shot("pointer-grid.png");
    ctx.command(Cmd::Exit);
}

/// T-05 峰值占用：打开 `--file` 指定的稿件并等待首轮排版，期间每 0.5 s 采样
/// 本进程与旁车子进程的工作集，记录最大值。只量测，不断言。
fn working_set_kib(pid: u32) -> Option<u64> {
    let output = std::process::Command::new("tasklist").args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"]).output().ok()?;
    let text = String::from_utf8_lossy(&output.stdout);
    let memory = text.trim().trim_end_matches('"').rsplit('"').next()?.replace([',', 'K', ' '], "");
    memory.trim().parse().ok()
}

fn stage_memory(ctx: &Ctx) {
    let path = flag_path();
    let Some(path) = path else {
        ctx.abort("memory stage needs --file");
        return;
    };
    let started = Instant::now();
    let mut app_max = 0u64;
    let mut tree_max = 0u64;
    let mut samples = 0u64;
    let me = std::process::id();
    let opened = ctx.open(&path);
    let mut since_settle = None;
    loop {
        let app = working_set_kib(me).unwrap_or(0);
        let sidecar = get(&ctx.shared, |s| s.sidecar_pid);
        let mut tree = app;
        for child in children(sidecar) {
            if let Some(pid) = child.rsplit(':').next().and_then(|p| p.parse::<u32>().ok()) {
                tree += working_set_kib(pid).unwrap_or(0);
            }
        }
        tree += working_set_kib(sidecar).unwrap_or(0);
        app_max = app_max.max(app);
        tree_max = tree_max.max(tree);
        samples += 1;
        if get(&ctx.shared, |s| s.pages_loaded) && get(&ctx.shared, |s| s.state["status"] != json!("Pending")) {
            since_settle.get_or_insert(Instant::now());
            if since_settle.is_some_and(|at| at.elapsed() > Duration::from_secs(6)) {
                break;
            }
        }
        if started.elapsed() > Duration::from_secs(400) {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    ctx.log("memory.peak", json!({ "file": path, "opened": opened, "pages": get(&ctx.shared, |s| s.state["layoutStatus"].clone()), "seconds": started.elapsed().as_secs(),
        "appPeakKiB": app_max, "appPlusSidecarPeakKiB": tree_max, "samples": samples, "note": "working set sampled every 0.5s; app peak and tree peak may occur at different moments" }));
    ctx.command(Cmd::Exit);
}

fn flag_path() -> Option<PathBuf> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == "--file").and_then(|i| args.get(i + 1)).map(|p| PathBuf::from(p))
}
