//! 取证脚本线程：只向自己的窗口投递消息（`PostMessage`），不移动用户光标、
//! 不抢前台；原生对话框由本线程应答。结果写入证据，失败项如实记录。
//!
//! 阶段：`main`（AP-01～05）、`crash`（留下未保存草稿后退出）、
//! `recover` / `discard`（重开后恢复或丢弃草稿）。

use super::*;

mod long_manuscript;

/// 工作台几何（逻辑像素），取自界面在 `poll` 里登记的栏宽。
fn geometry(shared: &Arc<Mutex<Shared>>) -> (f32, f32, f32) {
    get(shared, |s| s.geometry.map(|(_, nav, editor, preview_x, _)| (nav, editor, preview_x))).unwrap_or((0.0, 470.0, 470.0))
}

fn editor_x(shared: &Arc<Mutex<Shared>>) -> f32 {
    geometry(shared).0
}

fn editor_w(shared: &Arc<Mutex<Shared>>) -> f32 {
    geometry(shared).1
}

fn preview_x(shared: &Arc<Mutex<Shared>>) -> f32 {
    geometry(shared).2
}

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
        "v01" => stage_v01(&ctx),
        "v05" => stage_v05(&ctx),
        "v02" => stage_v02(&ctx),
        "v03" => stage_v03(&ctx),
        "v04" => stage_v04(&ctx),
        "scrollkeep" => stage_scrollkeep(&ctx),
        "caret" => stage_caret(&ctx),
        "age_v02" => stage_age_v02(&ctx),
        "visual" => stage_visual(&ctx, false),
        "palette" => stage_visual(&ctx, true),
        "web" => stage_web(&ctx),
        "notes" => stage_notes(&ctx),
        "page-window" => stage_page_window(&ctx),
        "long-manuscript" => long_manuscript::run(&ctx),
        "source-syntax" => stage_source_syntax(&ctx),
        _ => stage_main(&ctx),
    }
}

fn stage_source_syntax(ctx: &Ctx) {
    use auto_ui_runtime::ui::code_editor::core::highlight::highlight_segments;
    let path = ctx.out.join("source-syntax.ad");
    if path.exists() || std::fs::copy(sample_dir().join("paper.ad"), &path).is_err() {
        return ctx.abort("source-syntax fixture copy");
    }
    ctx.command(Cmd::Open(path.clone()));
    if !wait(&ctx.shared, |s| s.editor_text.contains("sec-intro") && s.state["visual"].is_object(), 10_000) {
        if !wait(&ctx.shared, |s| s.editor_text.contains("sec-intro"), 10_000) { return ctx.abort("source-syntax open"); }
    }
    if get(&ctx.shared, |s| s.state["visual"].is_object()) {
        ctx.command(Cmd::SwitchEditor);
    }
    if !wait(&ctx.shared, |s| s.state["visual"].is_null(), 3000) { return ctx.abort("source-syntax switch"); }
    std::thread::sleep(Duration::from_millis(900));
    let sample = "引言 Introduction ^sec-intro $Delta t$ ==字=={fg=red}";
    let segs = highlight_segments(SOURCE_EDITOR_LANG, sample, false, "indigo");
    let colored_token = |needle: &str| segs.iter().any(|(s, c)| s.contains(needle) && c.is_some());
    let colored = segs.iter().filter(|(_, c)| c.is_some()).count();
    ctx.shot("source-syntax.png");
    let pass = colored >= 3 && colored_token("sec-intro") && colored_token("fg=red") && colored_token("Delta t")
        && ctx.out.join("source-syntax.png").exists();
    ctx.log("source.syntax", json!({ "lang": SOURCE_EDITOR_LANG, "coloredRuns": colored, "pass": pass }));
    ctx.command(Cmd::Exit);
}

fn sample_dir() -> PathBuf {
    auto_pub::resources::autodown().map(|p| p.join("samples")).unwrap_or_else(|| PathBuf::from("samples"))
}

// Only edit a newly created scratch manuscript. Observe the actual foreground
// widget and its on_change path, separately from the core input tests.
fn stage_notes(ctx: &Ctx) {
    use notes_panel::Action::*;
    use auto_pub::annotations::{Filter,Kind};
    let path = ctx.out.join("annotations.ad");
    let text = include_str!("../../../tests/fixtures/annotations.ad");
    if path.exists() || std::fs::write(&path,text).is_err() {return ctx.abort("fresh notes directory");}
    ctx.command(Cmd::Open(path.clone()));
    if !wait(&ctx.shared,|s|s.editor_text==text && s.state["layoutRevision"].as_u64().unwrap_or(0)>0
        && s.state["visual"]["blocks"].as_u64().unwrap_or(0)>2,2000) {return ctx.abort("notes fixture");}
    let note=|action|ctx.command(Cmd::Note(action));
    note(Begin(Kind::Document));
    note(Text("PRIVATE_DOCUMENT_012".into()));
    note(Commit);
    ctx.command(Cmd::Find("风速保持稳定。".into()));
    ctx.command(Cmd::FindNext);
    if !wait(&ctx.shared,|s|s.state["selection"]["start"][0]==7,900){return ctx.abort("first selection");}
    ctx.command(Cmd::FindNext);
    if !wait(&ctx.shared,|s|s.state["selection"]["start"][0]==9,900){return ctx.abort("second selection");}
    let revision=ctx.layout_revision();
    note(Begin(Kind::Comment));
    note(Text("PRIVATE_COMMENT_012".into()));
    note(Commit);
    note(Begin(Kind::Highlight));
    if !wait(&ctx.shared,|s|s.state["notes"]["painted"]==1 && s.state["notes"]["count"]==3
        && s.state["notes"]["dirty"]==false,1100) {return ctx.abort("note creation");}
    ctx.command(Cmd::SetCursor(11, 3));
    if !wait(&ctx.shared,|s|s.state["visual"]["range"]==json!([3,3,3,3])
        && s.state["selection"].is_null(),700){return ctx.abort("mixed block caret");}
    note(Begin(Kind::Highlight));
    if !wait(&ctx.shared,|s|s.state["notes"]["painted"]==2 && s.state["notes"]["count"]==4
        && s.state["notes"]["dirty"]==false,800){return ctx.abort("mixed block highlight");}
    note(Remove(4));
    note(ConfirmDelete(4));
    if !wait(&ctx.shared,|s|s.state["notes"]["painted"]==1 && s.state["notes"]["count"]==3,800){
        return ctx.abort("restore mixed block");
    }
    note(Resolve(2,true));
    note(Show(Filter::Resolved));
    if !wait(&ctx.shared,|s|s.state["notes"]["resolved"]==1,500){return ctx.abort("resolve");}
    note(Resolve(2,false));
    note(Edit(2));
    note(Text("PRIVATE_COMMENT_012_EDIT".into()));
    note(Commit);
    note(Show(Filter::Open));
    ctx.command(Cmd::FindNext);
    if !wait(&ctx.shared,|s|s.state["selection"]["start"][0]==7 && s.state["notes"]["resolved"]==0,700)
        || revision!=ctx.layout_revision() {return ctx.abort("notes changed layout");}
    let closes=count(&ctx.shared,"session.closed");
    ctx.command(Cmd::Open(path.clone()));
    if !wait(&ctx.shared,|s|s.events.iter().filter(|e|e["kind"]=="session.closed").count()>closes
        && s.state["notes"]["count"]==3 && s.state["notes"]["painted"]==1,1600){return ctx.abort("notes reopen");}
    note(Visit(2));
    if !wait(&ctx.shared,|s|s.state["selection"]["start"][0]==9,900){return ctx.abort("notes revisit");}
    ctx.command(Cmd::FindNext);
    #[cfg(feature = "ui-age")]
    if age_host::is_active() {
        let _=age_host::VISUAL_CAPTURE.set(ctx.out.join("notes.png"));
        note(Open);
        if !wait(&ctx.shared,|s|s.events.iter().any(|e|e["kind"]=="age.frame" && e["data"]["visualSnapshot"]==true),2300) {
            return ctx.abort("notes frame");
        }
    }
    note(Remove(1));
    note(ConfirmDelete(1));
    let pass=wait(&ctx.shared,|s|s.state["notes"]["count"]==2 && s.state["notes"]["dirty"]==false
        && s.state["dirty"]==false && s.editor_text==text,700)
        && std::fs::read_to_string(&path).as_deref().ok()==Some(text);
    ctx.log("notes.roundtrip",json!({"pass":pass,"originalLayout":revision}));
    ctx.command(Cmd::Exit);
}

fn stage_page_window(ctx: &Ctx) {
    let path = ctx.out.join("geometry.ad");
    if path.exists() || std::fs::write(&path,"# 页图几何检查\n").is_err() { return ctx.abort("geometry fixture"); }
    ctx.command(Cmd::Open(path.clone()));
    let focused = |s:&Shared,n:u32| s.state["pageWindow"]["total"] == 30
        && s.state["pageWindow"]["visible"] == json!([n])
        && s.page_tags.iter().any(|p|p.0 == n)
        && s.pages_loaded && s.state["ui"]["pageIndex"] == n;
    if !wait(&ctx.shared, |s|s.state["engine"] == "geometry-only" && s.pages_loaded
        && s.state["ui"]["viewportH"].as_f64().unwrap_or(0.) > 0., 2600) { return ctx.abort("geometry open"); }
    #[cfg(feature = "ui-age")]
    if age_host::is_active() {
        let _ = age_host::VISUAL_CAPTURE.set(ctx.out.join("page15.png"));
        age_host::PAGE_CAPTURE.store(15,Ordering::Relaxed);
    }
    ctx.command(Cmd::Reveal(15,0.));
    if !wait(&ctx.shared,|s| focused(s,15) && s.state["pageWindow"]["wanted"]==json!([15,14,16])
        && s.state["pageWindow"]["cached"].as_array().is_some_and(|v|v.len()<3),3000) {
        return ctx.abort("visible page before neighbours");
    }
    ctx.log("window.visible",get(&ctx.shared,|s|s.state["pageWindow"].clone()));
    if !wait(&ctx.shared,|s|focused(s,15) && s.state["pageWindow"]["cached"]==json!([14,15,16])
        && s.events.iter().any(|e|e["kind"]=="age.frame" && e["data"]["visualSnapshot"]==true),1800) {
        return ctx.abort("stable window or capture");
    }
    ctx.command(Cmd::Reveal(30,0.));
    if !wait(&ctx.shared,|s|focused(s,30) && s.state["pageWindow"]["cached"]==json!([29,30]),2700) {
        return ctx.abort("last page");
    }
    ctx.log("window.last",get(&ctx.shared,|s|s.state["pageWindow"].clone()));
    let zoom = get(&ctx.shared,|s|s.state["zoom"].clone());
    ctx.command(Cmd::Zoom(1.2));
    if !wait(&ctx.shared,|s|s.state["zoom"] != zoom && s.pages_loaded && s.page_tags.len() <= 4,700) {
        return ctx.abort("zoom");
    }
    ctx.command(Cmd::Open(path));
    let pass = wait(&ctx.shared,|s|s.pages_loaded && !s.page_tags.is_empty()
        && s.page_tags.iter().all(|(_,tag)|tag.starts_with("fixture-2-"))
        && s.state["selection"].is_null(),1400);
    ctx.log("window.result",json!({"pass":pass,"window":get(&ctx.shared,|s|s.state["pageWindow"].clone())}));
    ctx.command(Cmd::Exit);
}

fn stage_web(ctx: &Ctx) {
    use web::Action::*;
    let path = ctx.out.join("blog.ad");
    let target = ctx.out.join("blog-web");
    let source = include_str!("../../../tests/fixtures/blog.ad");
    if path.exists() || target.exists() || ctx.out.join("diagram.svg").exists() { return ctx.abort("fresh web output required"); }
    if std::fs::write(&path,source).is_err() || std::fs::write(ctx.out.join("diagram.svg"),
        include_bytes!("../../../tests/fixtures/diagram.svg")).is_err() { return ctx.abort("web fixture"); }
    ctx.command(Cmd::Open(path));
    if !wait(&ctx.shared, |s|s.editor_text == source,1500) { return ctx.abort("web open"); }
    #[cfg(feature = "ui-age")]
    if age_host::is_active() { let _ = age_host::VISUAL_CAPTURE.set(ctx.out.join("web.png")); }
    ctx.command(Cmd::Web(Toggle));
    ctx.command(Cmd::Web(Template("technical")));
    ctx.command(Cmd::Web(Preview(375)));
    if !wait(&ctx.shared, |s|s.state["web"]["key"].is_string(),2600) { return ctx.abort("web preview"); }
    let key = get(&ctx.shared,|s|s.state["web"]["key"].clone());
    #[cfg(feature = "ui-age")]
    if age_host::is_active() && !wait(&ctx.shared, |s| s.events.iter().any(|e|e["kind"]=="age.frame"
        && e["data"]["visualSnapshot"] == true), 3400) { return ctx.abort("web frame not presented"); }
    ctx.command(Cmd::Web(Export));
    if !wait(&ctx.shared, |s|s.events.iter().filter(|e|e["kind"] == "web.done").count() == 2,2200) {
        return ctx.abort("web export");
    }
    let index = target.join("index.html");
    let bytes = std::fs::read_to_string(&index).unwrap_or_default();
    if !bytes.contains("<nav ") || !bytes.contains("<math ") { return ctx.abort("web package"); }
    ctx.command(Cmd::Web(Export));
    if !wait(&ctx.shared, |s|s.state["web"]["confirm"] == true,1300) { return ctx.abort("web overwrite prompt"); }
    ctx.command(Cmd::Web(Cancel));
    ctx.command(Cmd::Web(Toggle));
    ctx.command(Cmd::Workspace(true));
    let pass = wait(&ctx.shared, |s|s.state["web"]["open"] == false && s.state["web"]["confirm"] == false
        && s.state["web"]["key"] == key && s.editor_text == source && s.state["ui"]["workspace"] == "layout"
        && s.events.iter().filter(|e|e["kind"]=="web.done").all(|e|e["data"]["key"]==key),800)
        && std::fs::read_to_string(index).ok() == Some(bytes);
    ctx.log("web.roundtrip",json!({"pass":pass,"key":key,"backend":active_backend_name()}));
    ctx.command(Cmd::Exit);
}

fn stage_visual(ctx: &Ctx, palette: bool) {
    let path = ctx.out.join("visual.ad");
    let original = if palette {
        "---\ntitle: 正文配色\n---\n\n研究🙂方法\n\n==实验记录=={fg=blue bg=yellow}。\n\n- 结果\n"
    } else {
        "---\ntitle: 原生编辑验证\n---\n\n# 研究🙂方法\n\n实验记录。\n\n- 结果\n"
    };
    let Ok(mut file) = std::fs::File::create_new(&path) else { return ctx.abort("fresh output directory required") };
    if std::io::Write::write_all(&mut file, original.as_bytes()).is_err() {
        return ctx.abort("fixture write failed");
    }
    drop(file);
    #[cfg(feature = "ui-age")]
    if age_host::is_active() {
        let _ = age_host::VISUAL_CAPTURE.set(ctx.out.join("visual.png"));
    }
    ctx.command(Cmd::Open(path.clone()));
    if !wait(&ctx.shared, |s| s.editor_text == original, 1200) { return ctx.abort("open") }
    let starts_visual = get(&ctx.shared, |s| !s.state["visual"].is_null());
    if !starts_visual {
        ctx.command(Cmd::SwitchEditor);
    }
    let age = active_backend_name() == "age";
    if !wait(&ctx.shared, |s| s.state["visual"]["blocks"].as_u64() == Some(3)
        && (!age || s.events.iter().any(|e| e["kind"] == "age.frame")), 6000) {
        return ctx.abort("native blocks not laid out");
    }
    let (hwnd, scale) = get(&ctx.shared, |s| (s.hwnd.unwrap(), s.dpi as f32 / 96.));
    // AGE's mouse press consumes the last CursorMoved position. Post that
    // position to this window without touching the user's physical cursor.
    let x = editor_x(&ctx.shared) + 30.;
    wininput::post_set_focus(hwnd);
    let rows = if palette { [164., 148., 181.] } else { [190., 235., 185.] };
    for y in rows {
        let (px, py) = ((x * scale) as i32, (y * scale) as i32);
        if wininput::post_mouse_move(hwnd, px, py).is_err() { return ctx.abort("pointer move") }
        wininput::post_click(hwnd, px, py);
        if wait(&ctx.shared, |s| if palette { s.state["visual"]["focus"] == 0 }
            else { s.state["visual"]["focus"].is_number() }, 260) { break; }
    }
    if !get(&ctx.shared, |s| s.state["visual"]["focus"].is_number()) { return ctx.abort("focus") }
    if palette {
        if !get(&ctx.shared, |s| s.state["visual"]["focus"] == 0) { return ctx.abort("first paragraph focus") }
        wininput::post_key(hwnd, 0x24, false);
        if !wait(&ctx.shared, |s| s.state["visual"]["range"] == json!([0,0,0,0]), 500) {
            return ctx.abort("first paragraph home");
        }
        wininput::post_shift_keys(hwnd, &[0x27, 0x27]);
        let expected = json!([0, 0, 0, 6]);
        if !wait(&ctx.shared, |s| s.state["visual"]["range"] == expected, 420) {
            return ctx.abort("first two characters");
        }
        wininput::post_ctrl_shift_key(hwnd, 0x48);
        if !wait(&ctx.shared, |s| s.state["visual"]["palette"] == 0, 700) {
            return ctx.abort("palette shortcut");
        }
        if !get(&ctx.shared, |s| s.state["visual"]["range"] == expected) {
            return ctx.abort("palette selection");
        }
        wininput::post_key(hwnd, 0x0D, false);
    } else {
        wininput::post_key(hwnd, 0x51, false);
    }
    if !wait(&ctx.shared, |s| s.editor_text != original, 750) { return ctx.abort("native typing") }
    let changed = get(&ctx.shared, |s| s.editor_text.clone());
    if palette {
        if changed != original.replace("研究", "==研究=={fg=red}") {
            return ctx.abort("unexpected palette range");
        }
    } else if changed.len() != original.len()+1 || changed.replace(['q','Q'],"") != original {
        return ctx.abort("unexpected edit");
    }
    if age {
        if !wait(&ctx.shared, |s| s.events.iter().any(|e| e["kind"] == "age.frame"
            && e["data"]["visualSnapshot"] == true), 3200) {
            return ctx.abort("typed frame not presented");
        }
    } else {
        ctx.shot("visual.png");
    }
    wininput::post_ctrl_key(hwnd, 0x5A);
    if !wait(&ctx.shared, |s| s.editor_text == original, 700) { return ctx.abort("undo") }
    ctx.command(Cmd::SwitchEditor);
    if !wait(&ctx.shared, |s| s.state["visual"].is_null(), 700) { return ctx.abort("source switch") }
    wininput::post_ctrl_key(hwnd, 0x59);
    if !wait(&ctx.shared, |s| s.editor_text == changed, 700) { return ctx.abort("redo") }
    ctx.command(Cmd::Save);
    if !wait(&ctx.shared, |s| s.state["dirty"] == false, 750) { return ctx.abort("save") }
    if std::fs::read_to_string(&path).ok().as_ref() != Some(&changed) { return ctx.abort("disk bytes") }
    if !wait(&ctx.shared, |s| s.events.iter().any(|e| e["kind"] == "session.opened"), 1200) {
        return ctx.abort("initial publication session");
    }
    let opens = count(&ctx.shared, "session.opened");
    let closes = count(&ctx.shared, "session.closed");
    ctx.command(Cmd::Open(path));
    // Reopening keeps the current source mode, regardless of the startup default.
    ctx.command(Cmd::SwitchEditor);
    let pass = wait(&ctx.shared, |s| {
        s.editor_text == changed && s.state["visual"]["blocks"] == 3
            && !s.events.iter().any(|e| e["kind"] == "session.failed")
            && s.events.iter().filter(|e| e["kind"] == "session.opened").count() > opens
            && s.events.iter().filter(|e| e["kind"] == "session.closed" && e["data"]["released"] == true).count() > closes
    }, 1800);
    if !pass { return ctx.abort("session cleanup or reopen") }
    ctx.log("visual.roundtrip",json!({"pass":pass,"palette":palette,"backend":active_backend_name(),"scale":scale,"startsVisual":starts_visual}));
    ctx.command(Cmd::Exit);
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
    let (_cw, ch) = get(&ctx.shared, |s| s.client);
    wininput::post_click(hwnd, ((editor_x(&ctx.shared) + editor_w(&ctx.shared) / 2.0) * scale) as i32, ((ch as f32 / scale - 160.0) * scale) as i32);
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
    let _notices = count(&ctx.shared, "notice");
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
        let (guess_x, guess_y) = (preview_x(&ctx.shared) + 40.0 + px, 24.0 + (page - 1) as f32 * (page_h + PAGE_GAP) + py - scroll);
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
        // 事件在同一轮轮询里先于状态写入：先让一轮结束，再等目标清空。
        std::thread::sleep(Duration::from_millis(150));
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
            wininput::post_click(hwnd, ((editor_x(&ctx.shared) + editor_w(&ctx.shared) / 2.0) * scale) as i32, ((ch as f32 / scale - 160.0) * scale) as i32);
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

/// 把样稿复制到 `<out>/paper` 并打开，等待大纲与页图就绪。返回 (hwnd, scale)。
fn open_sample(ctx: &Ctx) -> Option<(isize, f32)> {
    let samples = sample_dir();
    let paper_dir = ctx.out.join("paper");
    let _ = std::fs::create_dir_all(paper_dir.join("assets"));
    let paper = paper_dir.join("paper.ad");
    if std::fs::copy(samples.join("paper.ad"), &paper).is_err() {
        ctx.abort("sample not found");
        return None;
    }
    let _ = std::fs::copy(samples.join("assets/fusion.svg"), paper_dir.join("assets/fusion.svg"));
    if !ctx.open(&paper) || !ctx.wait_outline() || !ctx.wait_loaded(60_000) {
        ctx.abort("open failed");
        return None;
    }
    let hwnd = get(&ctx.shared, |s| s.hwnd.unwrap());
    wininput::post_set_focus(hwnd);
    Some((hwnd, get(&ctx.shared, |s| s.dpi) as f32 / 96.0))
}

/// 把客户区调到 `w` × `h` 逻辑像素，并等界面登记新的窗口宽度。
fn resize(ctx: &Ctx, hwnd: isize, scale: f32, w: f32, h: f32) -> Value {
    let _ = wininput::set_client_size(hwnd, (w * scale) as i32, (h * scale) as i32);
    wait(&ctx.shared, |s| (s.state["ui"]["windowW"].as_f64().unwrap_or(0.0) - w as f64).abs() < 2.0, 10_000);
    std::thread::sleep(Duration::from_millis(900));
    let ui = get(&ctx.shared, |s| s.state["ui"].clone());
    let client = get(&ctx.shared, |s| s.client);
    ctx.log("ui.resize", json!({ "requested": [w, h], "clientPhysical": client, "ui": ui.clone(), "displayRevision": get(&ctx.shared, |s| s.state["layoutRevision"].clone()) }));
    ui
}

/// 等一次定位结束：先等滚轮闭环登记目标，再等它到达。
fn scroll_done(ctx: &Ctx) {
        // 事件在同一轮轮询里先于状态写入：先让一轮结束，再等目标清空。
        std::thread::sleep(Duration::from_millis(150));
    wait(&ctx.shared, |s| s.state["scroll"]["target"].is_null(), 15_000);
    std::thread::sleep(Duration::from_millis(400));
}

/// 翻一页并等定位结束。
fn page_step(ctx: &Ctx, step: i32) {
    let before = count(&ctx.shared, "page.step");
    ctx.command(Cmd::PageStep(step));
    wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "page.step").count() > before, 8000);
    wait(&ctx.shared, |s| s.state["scroll"]["target"].is_null(), 15_000);
    std::thread::sleep(Duration::from_millis(300));
}

/// 等编辑器把光标滚进可见区域：出现本次的到达记录，或超时。
fn editor_follow_done(ctx: &Ctx, before: usize) -> Option<Value> {
    wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "editor.scroll.reached" || e["kind"] == "editor.scroll.failed").count() > before || s.state["ui"]["editorFollow"] == json!(false), 15_000);
    std::thread::sleep(Duration::from_millis(300));
    let reached = s_events_after(ctx, "editor.scroll.reached", before).pop();
    reached.or_else(|| last(&ctx.shared, "editor.scroll.failed"))
}

fn s_events_after(ctx: &Ctx, kind: &str, before: usize) -> Vec<Value> {
    let all = get(&ctx.shared, |s| s.events.iter().filter(|e| e["kind"] == kind).cloned().collect::<Vec<_>>());
    all.get(before..).unwrap_or(&[]).to_vec()
}

fn page_tags(ctx: &Ctx) -> Vec<(u32, String)> {
    get(&ctx.shared, |s| s.page_tags.clone())
}

/// V-01：写作工作台在宽、窄窗口下的导航、页码、缩放、适合宽度与键盘回跳。
fn stage_v01(ctx: &Ctx) {
    let Some((hwnd, scale)) = open_sample(ctx) else { return };
    let mut checks = Vec::new();

    let wide = resize(ctx, hwnd, scale, 1600.0, 1000.0);
    let three_panes = wide["navW"].as_f64().unwrap_or(0.0) > 0.0 && wide["editorW"].as_f64().unwrap_or(0.0) > 0.0 && wide["previewW"].as_f64().unwrap_or(0.0) > 0.0;
    let wide_narrow = wide["narrow"].as_bool().unwrap_or(true);
    checks.push(json!({ "check": "宽窗口三栏", "pass": three_panes && !wide_narrow, "ui": wide }));
    ctx.shot("v01-01-wide.png");
    let layout_before_drag = ctx.layout_revision();
    let divider = |ui: &Value| {
        ((ui["navW"].as_f64().unwrap_or(0.0) + ui["editorW"].as_f64().unwrap_or(0.0) - 4.0) * scale as f64) as i32
    };
    let old_divider = divider(&wide);
    let old_width = wide["editorW"].as_f64().unwrap_or(0.0);
    wininput::post_horizontal_drag(hwnd, old_divider, old_divider + (72.0 * scale) as i32, (260.0 * scale) as i32);
    let resized = wait(&ctx.shared, |s| s.state["ui"]["editorW"].as_f64().is_some_and(|width| (width - old_width - 72.0).abs() < 4.0), 3000);
    let dragged = get(&ctx.shared, |s| s.state["ui"].clone());
    checks.push(json!({ "check": "拖动分隔线调整编辑栏且不重排", "pass": resized && ctx.layout_revision() == layout_before_drag, "before": wide, "after": dragged }));
    wininput::post_horizontal_drag(hwnd, divider(&dragged), old_divider, (260.0 * scale) as i32);

    // 大纲 → 源稿：光标到标题行，导航里高亮当前项。
    let headings = get(&ctx.shared, |s| s.state["outline"]["headings"].as_array().cloned().unwrap_or_default());
    let Some(index) = headings.iter().position(|h| h["id"] == "sec-method") else { ctx.abort("no sec-method"); return };
    let line = headings[index]["line"].as_u64().unwrap_or_default();
    ctx.command(Cmd::OutlinePick(index));
    let outline_ok = wait(&ctx.shared, |s| s.cursor.map(|(l, _, _)| l as u64 == line) == Some(true) && s.state["caretHeading"]["id"] == "sec-method", 8000);
    checks.push(json!({ "check": "大纲选中对应源块", "pass": outline_ok, "line0": line, "cursor": get(&ctx.shared, |s| s.cursor), "caretHeading": get(&ctx.shared, |s| s.state["caretHeading"].clone()) }));
    scroll_done(ctx);
    ctx.shot("v01-02-outline.png");

    // 页码：下一页、上一页。
    let rev_before = ctx.layout_revision();
    let tags_before = page_tags(ctx);
    let total = get(&ctx.shared, |s| s.state["pageWindow"]["total"].as_u64().unwrap_or(0)).max(1);
    let start_page = get(&ctx.shared, |s| s.state["ui"]["pageIndex"].as_u64().unwrap_or(1)).clamp(1, total);
    page_step(ctx, 1);
    let page_after_next = get(&ctx.shared, |s| s.state["ui"]["pageIndex"].as_u64().unwrap_or(0));
    ctx.shot("v01-03-page-next.png");
    page_step(ctx, -1);
    let page_after_prev = get(&ctx.shared, |s| s.state["ui"]["pageIndex"].as_u64().unwrap_or(0));
    let last_step = last(&ctx.shared, "page.step");
    let last_reached = last(&ctx.shared, "scroll.reached");
    checks.push(json!({ "check": "页码翻页", "pass": page_after_next == (start_page + 1).min(total as u64) && page_after_prev == start_page && last_reached.is_some(), "start": start_page, "afterNext": page_after_next, "afterPrev": page_after_prev, "lastStep": last_step, "reached": last_reached,
        "scroll": get(&ctx.shared, |s| s.state["scroll"].clone()) }));

    // 缩放与适合宽度：不触发排版，页图不变。
    ctx.command(Cmd::Zoom(1.3));
    std::thread::sleep(Duration::from_millis(700));
    let zoom_13 = get(&ctx.shared, |s| json!({ "zoom": s.state["zoom"], "displayRevision": s.state["layoutRevision"] }));
    ctx.shot("v01-04-zoom.png");
    ctx.command(Cmd::FitWidth);
    std::thread::sleep(Duration::from_millis(900));
    let fit = get(&ctx.shared, |s| json!({ "zoom": s.state["zoom"], "previewW": s.state["ui"]["previewW"] }));
    let page_w = get(&ctx.shared, |s| s.state["scroll"]["viewport"].clone());
    ctx.shot("v01-05-fit-width.png");
    let same = rev_before == ctx.layout_revision() && tags_before == page_tags(ctx);
    checks.push(json!({ "check": "缩放与适合宽度不重排", "pass": same && (zoom_13["zoom"].as_f64().unwrap_or(0.0) - 1.3).abs() < 0.01 && (fit["zoom"].as_f64().unwrap_or(9.0) - 1.0).abs() > 0.01, "zoom": zoom_13, "fit": fit, "viewport": page_w, "layoutRevisionBefore": rev_before, "layoutRevisionAfter": ctx.layout_revision() }));
    ctx.command(Cmd::Zoom(1.0));

    // 键盘：源稿 → 页面 → 源稿。
    let time_index = headings.iter().position(|h| h["id"] == "sec-time").unwrap_or(0);
    ctx.command(Cmd::OutlinePick(time_index));
    std::thread::sleep(Duration::from_millis(500));
    let time_line = headings[time_index]["line"].as_u64().unwrap_or(0) as usize;
    ctx.command(Cmd::SetCursor(time_line as usize + 1, 0));
    let before = count(&ctx.shared, "jump.page");
    wininput::post_ctrl_key(hwnd, 0x42);
    wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "jump.page").count() > before, 8000);
    scroll_done(ctx);
    let jump_page = last(&ctx.shared, "jump.page");
    let reached = last(&ctx.shared, "scroll.reached");
    let before = count(&ctx.shared, "jump.source");
    wininput::post_ctrl_key(hwnd, 0x47);
    wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "jump.source").count() > before, 8000);
    let jump_source = last(&ctx.shared, "jump.source");
    checks.push(json!({ "check": "Ctrl+B 到页面并滚到可见", "pass": jump_page.as_ref().map(|j| j["node"] == "sec-time").unwrap_or(false) && reached.as_ref().map(|r| r["error"].as_f64().unwrap_or(99.0).abs() <= 2.5).unwrap_or(false), "jump": jump_page, "reached": reached }));
    checks.push(json!({ "check": "Ctrl+G 回到源稿", "pass": jump_source.as_ref().map(|j| j["consistent"] == true && j["range"]["highlight"] == true).unwrap_or(false), "jump": jump_source }));
    ctx.shot("v01-06-keyboard-source.png");
    let before = count(&ctx.shared, "select.keyboard");
    wininput::post_ctrl_key(hwnd, 0x4A);
    wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "select.keyboard").count() > before, 8000);
    scroll_done(ctx);
    let next_block = last(&ctx.shared, "select.keyboard");
    checks.push(json!({ "check": "Ctrl+J 下一块", "pass": next_block.is_some(), "select": next_block }));

    // 导航折叠、文件页签、版式工作区。
    ctx.command(Cmd::NavToggle);
    wait(&ctx.shared, |s| s.state["ui"]["navOpen"] == json!(false), 5000);
    std::thread::sleep(Duration::from_millis(500));
    let collapsed = get(&ctx.shared, |s| s.state["ui"].clone());
    ctx.shot("v01-07-nav-collapsed.png");
    ctx.command(Cmd::NavToggle);
    wait(&ctx.shared, |s| s.state["ui"]["navOpen"] == json!(true), 5000);
    ctx.command(Cmd::NavTab(true));
    std::thread::sleep(Duration::from_millis(600));
    ctx.shot("v01-08-nav-files.png");
    ctx.command(Cmd::NavTab(false));
    checks.push(json!({ "check": "导航可折叠", "pass": collapsed["navW"].as_f64() == Some(0.0) && collapsed["editorW"].as_f64().unwrap_or(0.0) > wide["editorW"].as_f64().unwrap_or(f64::MAX) }));
    ctx.command(Cmd::Workspace(true));
    std::thread::sleep(Duration::from_millis(700));
    let layout_ws = get(&ctx.shared, |s| s.state["ui"]["workspace"].clone());
    ctx.shot("v01-09-layout-workspace.png");
    ctx.command(Cmd::Workspace(false));
    std::thread::sleep(Duration::from_millis(400));
    checks.push(json!({ "check": "写作/版式切换", "pass": layout_ws == "layout" && get(&ctx.shared, |s| s.state["ui"]["workspace"].clone()) == "writing" }));

    // 窄窗口：导航折叠，正文与预览一次显示一个，切换控件可达。
    let narrow = resize(ctx, hwnd, scale, 860.0, 900.0);
    let only_editor = narrow["editorW"].as_f64().unwrap_or(0.0) > 0.0 && narrow["previewW"].as_f64() == Some(0.0);
    let nav_hidden = narrow["navW"].as_f64() == Some(0.0);
    checks.push(json!({ "check": "窄窗口折叠导航并只显示正文", "pass": narrow["narrow"] == true && nav_hidden && only_editor, "ui": narrow }));
    ctx.shot("v01-10-narrow-editor.png");
    ctx.command(Cmd::NarrowPane(true));
    wait(&ctx.shared, |s| s.state["ui"]["narrowPreview"] == json!(true), 5000);
    std::thread::sleep(Duration::from_millis(900));
    let preview_only = get(&ctx.shared, |s| json!({ "editorW": s.state["ui"]["editorW"], "previewW": s.state["ui"]["previewW"] }));
    checks.push(json!({ "check": "窄窗口切换到预览", "pass": preview_only["previewW"].as_f64().unwrap_or(0.0) > 0.0 && preview_only["editorW"].as_f64() == Some(0.0), "ui": preview_only }));
    ctx.shot("v01-11-narrow-preview.png");
    ctx.command(Cmd::NavToggle);
    std::thread::sleep(Duration::from_millis(700));
    let nav_in_narrow = get(&ctx.shared, |s| s.state["ui"].clone());
    ctx.shot("v01-12-narrow-nav.png");
    checks.push(json!({ "check": "窄窗口可展开导航", "pass": nav_in_narrow["navW"].as_f64().unwrap_or(0.0) > 0.0 && nav_in_narrow["previewW"].as_f64().unwrap_or(0.0) > 0.0 }));
    // 放回宽窗口，布局恢复三栏。
    ctx.command(Cmd::NarrowPane(false));
    let back = resize(ctx, hwnd, scale, 1600.0, 1000.0);
    checks.push(json!({ "check": "放回宽窗口恢复三栏", "pass": back["navW"].as_f64().unwrap_or(0.0) > 0.0 && back["editorW"].as_f64().unwrap_or(0.0) > 0.0 && back["previewW"].as_f64().unwrap_or(0.0) > 0.0 }));
    ctx.shot("v01-13-wide-again.png");

    let pass = checks.iter().all(|c| c["pass"] == true);
    ctx.log("v01.done", json!({ "pass": pass, "checks": checks, "dpi": get(&ctx.shared, |s| s.dpi), "docRevision": get(&ctx.shared, |s| s.state["docRevision"].clone()) }));
    ctx.command(Cmd::Exit);
}

/// V-05：单块双向联动，分别验证真实选区、重复出现和旧版本。
fn stage_v05(ctx: &Ctx) {
    let Some((hwnd, scale)) = open_sample(ctx) else { return };
    resize(ctx, hwnd, scale, 1600.0, 1000.0);
    let mut checks = Vec::new();
    let original = get(&ctx.shared, |s| s.editor_text.clone());
    let source = original.replace("时间基准 Time Base", "时间基准😀 Time Base");
    if ctx.edit(source.clone()).is_none() { ctx.abort("selection fixture did not settle"); return };
    let lines: Vec<&str> = source.split_inclusive('\n').collect();

    // 光标所在块 → 页面标记。
    let headings = get(&ctx.shared, |s| s.state["outline"]["headings"].as_array().cloned().unwrap_or_default());
    let time_index = headings.iter().position(|h| h["id"] == "sec-time").unwrap_or(0);
    let time_line = headings[time_index]["line"].as_u64().unwrap_or(0) as usize;

    let Some(line) = lines.get(time_line) else { ctx.abort("selection line missing"); return };
    let Some(emoji_byte) = line.find('😀') else { ctx.abort("selection emoji missing"); return };
    let emoji_col = line[..emoji_byte].chars().count();
    let revision = ctx.layout_revision();
    let mut selections = Vec::new();
    for (column, arrow) in [(emoji_col, EditorKey::Right), (emoji_col + 1, EditorKey::Left)] {
        ctx.command(Cmd::SetCursor(time_line, column));
        wait(&ctx.shared, |s| s.cursor.is_some_and(|(l, c, _)| l == time_line && c == column), 1000);
        ctx.command(Cmd::ExtendSelection(vec![arrow]));
        wait(&ctx.shared, |s| !s.state["selection"].is_null(), 1500);
        selections.push(get(&ctx.shared, |s| json!({
            "selection": s.state["selection"], "block": s.state["ui"]["caretBlock"], "marker": s.state["ui"]["caretMarkerShown"],
        })));
    }
    let expected = json!({ "start": [time_line, emoji_byte], "end": [time_line, emoji_byte + '😀'.len_utf8()] });
    checks.push(json!({ "check": "正反方向选中同一非 BMP 字符并联动页面",
        "pass": selections[0] == selections[1] && selections[0]["selection"] == expected
            && selections[0]["block"]["node"] == "sec-time" && selections[0]["marker"] == true
            && ctx.layout_revision() == revision,
        "observed": selections, "expected": expected }));
    ctx.command(Cmd::SetCursor(time_line, emoji_col));
    wait(&ctx.shared, |s| s.state["selection"].is_null(), 1000);
    ctx.command(Cmd::ExtendSelection(vec![EditorKey::Up, EditorKey::Up]));
    wait(&ctx.shared, |s| !s.state["selection"].is_null(), 1500);
    let cross = get(&ctx.shared, |s| json!({ "selection": s.state["selection"], "marker": s.state["ui"]["caretMarkerShown"] }));
    checks.push(json!({ "check": "跨块选区保留文本选区并清除页面标记",
        "pass": !cross["selection"].is_null() && cross["marker"] == false && ctx.layout_revision() == revision, "actual": cross }));
    let before = count(&ctx.shared, "link.block");
    ctx.command(Cmd::SetCursor(time_line + 1, 4));
    wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "link.block").count() > before, 8000);
    let block = last(&ctx.shared, "link.block");
    let ui = get(&ctx.shared, |s| s.state["ui"].clone());
    checks.push(json!({ "check": "光标所在块标记页面", "pass": block.as_ref().map(|b| b["cleared"] == false && b["page"].as_u64().is_some()).unwrap_or(false) && ui["caretMarkerShown"] == true, "block": block, "ui": ui }));
    ctx.shot("v05-01-caret-block.png");

    // Ctrl+B 把标记滚到可见。
    let before = count(&ctx.shared, "jump.page");
    wininput::post_ctrl_key(hwnd, 0x42);
    wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "jump.page").count() > before, 8000);
    scroll_done(ctx);
    let reached = last(&ctx.shared, "scroll.reached");
    let jump_page = last(&ctx.shared, "jump.page");
    checks.push(json!({ "check": "Ctrl+B 滚到标记所在页", "pass": jump_page.as_ref().zip(block.as_ref()).map(|(j, b)| j["key"] == b["key"]).unwrap_or(false) && reached.is_some(), "jump": jump_page, "reached": reached }));
    ctx.shot("v05-02-caret-block-visible.png");

    // 同一块的两次出现：分别点击，各映射到自己的源范围。
    let origins = get(&ctx.shared, |s| s.state["origins"].as_array().cloned().unwrap_or_default());
    let mut by_node: std::collections::BTreeMap<String, Vec<Value>> = Default::default();
    for o in &origins {
        by_node.entry(o["node"].as_str().unwrap_or("").to_string()).or_default().push(o.clone());
    }
    let Some((node, _)) = by_node.iter().find(|(n, v)| v.len() >= 2 && n.starts_with("block-")) else { ctx.abort("no repeated block"); return };
    let _ = node;
    let occurrences: Vec<Value> = origins.iter().filter(|o| o["node"] == *node).cloned().collect();
    let mut clicks = Vec::new();
    for (n, o) in occurrences.iter().take(2).enumerate() {
        let (page, x, y) = (o["page"].as_u64().unwrap_or(1) as u32, o["x"].as_f64().unwrap_or(0.0) as f32 + 8.0, o["y"].as_f64().unwrap_or(0.0) as f32 + 6.0);
        ctx.command(Cmd::Reveal(page, y));
        scroll_done(ctx);
        let before = count(&ctx.shared, "jump.source");
        let reached_before = count(&ctx.shared, "editor.scroll.reached");
        ctx.command(Cmd::PageClick(page, x, y));
        wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "jump.source").count() > before, 8000);
        std::thread::sleep(Duration::from_millis(500));
        let reached = editor_follow_done(ctx, reached_before);
        let jump = last(&ctx.shared, "jump.source");
        let hit = last(&ctx.shared, "hit");
        let cursor = get(&ctx.shared, |s| s.cursor);
        let ui = get(&ctx.shared, |s| s.state["ui"].clone());
        let line0 = jump.as_ref().and_then(|j| j["line0"].as_u64()).unwrap_or(usize::MAX as u64) as usize;
        let first_line = lines.get(line0).map(|l| l.trim().to_string()).unwrap_or_default();
        let range = jump.as_ref().map(|j| j["range"].clone());
        let on_line = range.as_ref().and_then(|r| r["firstLine"].as_str()).map(|f| !f.is_empty() && first_line.starts_with(f)).unwrap_or(false);
        clicks.push(json!({ "n": n, "clicked": o, "hit": hit, "jump": jump, "cursor": cursor, "highlighted": ui["rangeHighlight"], "query": ui["query"], "editorScroll": reached, "caretY": ui["caretY"],
            "pass": reached.as_ref().map(|r| r["kind"] != "editor.scroll.failed").unwrap_or(false) && hit.as_ref().map(|h| h["occurrence"] == o["occurrence"]).unwrap_or(false) && jump.as_ref().map(|j| j["consistent"] == true && j["occurrence"] == o["occurrence"]).unwrap_or(false)
                && cursor.map(|(l, _, _)| l) == Some(line0) && ui["rangeHighlight"] == true && on_line }));
        ctx.shot(&format!("v05-03-click-{}.png", n + 1));
    }
    // 同一块的两次页面出现各有自己的键和页内位置，点各自的那次都回到该块的源范围。
    let distinct = clicks.len() == 2 && clicks[0]["hit"]["key"] != clicks[1]["hit"]["key"] && clicks[0]["hit"]["anchorPt"] != clicks[1]["hit"]["anchorPt"];
    let same_block = clicks.len() == 2 && clicks[0]["jump"]["sourceStart"] == clicks[1]["jump"]["sourceStart"];
    checks.push(json!({ "check": "两次出现各自映射到自己的源范围", "sameSourceBlock": same_block, "pass": distinct && clicks.iter().all(|c| c["pass"] == true), "node": node, "clicks": clicks }));

    // 排版版本失效：改掉已点击块里的文字，旧页还在时联动清除；新版出来后按新页面再点恢复。
    let clicked_line = clicks[1]["jump"]["line0"].as_u64().unwrap_or(0) as usize;
    let mut changed = source.clone();
    let old_line = lines.get(clicked_line).map(|l| l.to_string()).unwrap_or_default();
    let new_line = format!("改过的段落。{}", old_line.trim_end());
    changed = changed.replacen(old_line.trim_end(), &new_line, 1);
    let before = count(&ctx.shared, "link.cleared");
    let doc_before = get(&ctx.shared, |s| s.state["docRevision"].as_u64().unwrap_or(0));
    let rev = ctx.layout_revision();
    ctx.command(Cmd::SetText(changed));
    let mut stale_seen = None;
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(30) {
        let s = get(&ctx.shared, |s| (s.state["displayIsCurrent"].clone(), s.state["status"].clone(), s.state["ui"].clone(), s.state["docRevision"].as_u64().unwrap_or(0)));
        if s.3 > doc_before && s.0 == json!(false) {
            stale_seen = Some(json!({ "status": s.1, "ui": s.2 }));
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let cleared = wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "link.cleared").count() > before, 15_000);
    let cleared_event = last(&ctx.shared, "link.cleared");
    ctx.shot("v05-04-stale-cleared.png");
    ctx.wait_settled_after(rev, 180_000);
    ctx.wait_loaded(60_000);
    let after = get(&ctx.shared, |s| json!({ "displayIsCurrent": s.state["displayIsCurrent"], "ui": s.state["ui"], "layoutRevision": s.state["layoutRevision"] }));
    checks.push(json!({ "check": "版本失效时清除联动", "pass": cleared && stale_seen.as_ref().map(|s| s["ui"]["rangeHighlight"] == false && s["ui"]["caretMarkerShown"] == false).unwrap_or(false)
        && after["ui"]["rangeHighlight"] == false && after["displayIsCurrent"] == true, "stale": stale_seen, "cleared": cleared_event, "after": after }));

    // 新版有效页面再点同一块：恢复联动，光标落在改过的行。
    let origins = get(&ctx.shared, |s| s.state["origins"].as_array().cloned().unwrap_or_default());
    let target = origins.iter().find(|o| o["occurrence"] == clicks[1]["clicked"]["occurrence"]).cloned();
    let mut again = json!(null);
    if let Some(o) = target {
        let (page, x, y) = (o["page"].as_u64().unwrap_or(1) as u32, o["x"].as_f64().unwrap_or(0.0) as f32 + 8.0, o["y"].as_f64().unwrap_or(0.0) as f32 + 6.0);
        let before = count(&ctx.shared, "jump.source");
        ctx.command(Cmd::PageClick(page, x, y));
        wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "jump.source").count() > before, 8000);
        std::thread::sleep(Duration::from_millis(400));
        let jump = last(&ctx.shared, "jump.source");
        again = json!({ "jump": jump, "ui": get(&ctx.shared, |s| s.state["ui"].clone()) });
    }
    checks.push(json!({ "check": "新版页面恢复联动", "pass": again["jump"]["consistent"] == true && again["ui"]["rangeHighlight"] == true && again["jump"]["range"]["firstLine"].as_str().is_some_and(|f| f.starts_with("改过的段落")), "again": again }));
    ctx.shot("v05-05-restored.png");

    // 文字选区与跨块选区：编辑器没有选区两端接口（G-04），保持待完成。
    let pass = checks.iter().all(|c| c["pass"] == true);
    ctx.log("v05.done", json!({ "pass": pass, "checks": checks, "dpi": get(&ctx.shared, |s| s.dpi) }));
    ctx.command(Cmd::Exit);
}

/// 调试：编辑器光标矩形的读数与滚轮对编辑器滚动的作用。
fn stage_caret(ctx: &Ctx) {
    let Some((hwnd, scale)) = open_sample(ctx) else { return };
    let snapshot = |tag: &str| -> Value {
        let (rect, offset_y) = code_editor::code_editor_with(EDITOR_KEY, |core| (core.caret_rect().map(|r| (r.x, r.y, r.w, r.h)), core.caret_offset_y())).unwrap_or((None, None));
        json!({ "tag": tag, "cursor": get(&ctx.shared, |s| s.cursor), "caretRect": rect, "caretOffsetY": offset_y, "editorFollow": get(&ctx.shared, |s| s.state["ui"]["editorFollow"].clone()) })
    };
    for line in [92usize, 40, 5] {
        ctx.command(Cmd::SetCursor(line, 0));
        std::thread::sleep(Duration::from_millis(1500));
        ctx.log("caret.probe", snapshot(&format!("set {line}")));
    }
    let (_, editor_w, _) = geometry(&ctx.shared);
    let h = get(&ctx.shared, |s| s.client.1) as f32 / scale;
    let steps = count(&ctx.shared, "editor.scroll.step");
    let _ = steps;
    let _ = wininput::post_mouse_move(hwnd, ((editor_w / 2.0) * scale) as i32, ((h / 2.0) * scale) as i32);
    std::thread::sleep(Duration::from_millis(200));
    wininput::post_wheel(hwnd, -600);
    std::thread::sleep(Duration::from_millis(1500));
    ctx.log("caret.probe", snapshot("wheel down 600 at editor centre"));
    ctx.shot("caret-1.png");
    wininput::post_wheel(hwnd, -1200);
    std::thread::sleep(Duration::from_millis(1500));
    ctx.log("caret.probe", snapshot("wheel down 1200"));
    ctx.shot("caret-2.png");
    ctx.command(Cmd::Exit);
}

/// 版式工作区的观测量：生效配置、页宽，以及落在页面右半边的块数（栏结构）。
fn layout_observed(ctx: &Ctx) -> Value {
    let state = get(&ctx.shared, |s| s.state.clone());
    let width = state["layout"]["pageWidth"].as_f64().unwrap_or(0.0);
    let origins = state["origins"].as_array().cloned().unwrap_or_default();
    let right = origins.iter().filter(|o| o["x"].as_f64().unwrap_or(0.0) > width / 2.0).count();
    json!({ "preset": state["preset"], "effective": state["layout"]["effective"], "params": state["layout"]["params"], "pageWidth": width, "blocksRightHalf": right,
        "layoutRevision": state["layoutRevision"], "status": state["status"], "errors": state["layout"]["errors"], "dirty": state["dirty"] })
}

/// 改一个版式字段；字段合法且改变了参数时等新版排版结束。
fn set_layout_field(ctx: &Ctx, key: &str, value: &str) -> Option<Value> {
    let before = count(&ctx.shared, "layout.field");
    let rev = ctx.layout_revision();
    ctx.command(Cmd::LayoutField(key.to_string(), value.to_string()));
    wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "layout.field").count() > before, 8000);
    std::thread::sleep(Duration::from_millis(300));
    let event = last(&ctx.shared, "layout.field");
    if event.as_ref().and_then(|e| e["changed"].as_bool()).unwrap_or(false) {
        ctx.wait_settled_after(rev, 180_000)?;
        ctx.wait_loaded(60_000);
    }
    event
}

/// V-02：单窗版式工作区。切换两套方案、改合法与非法字段、保存方案并重开。
fn stage_v02(ctx: &Ctx) {
    let Some((hwnd, scale)) = open_sample(ctx) else { return };
    resize(ctx, hwnd, scale, 1600.0, 1000.0);
    let paper = ctx.out.join("paper").join("paper.ad");
    let hash_before = sha256_file(&paper);
    let mut checks = Vec::new();
    ctx.command(Cmd::Workspace(true));
    std::thread::sleep(Duration::from_millis(900));
    ctx.shot("v02-01-layout-two-column.png");
    let two = layout_observed(ctx);

    let switched = ctx.switch("academic-1col");
    std::thread::sleep(Duration::from_millis(500));
    ctx.shot("v02-02-one-column.png");
    let one = layout_observed(ctx);
    checks.push(json!({ "check": "切换方案改变栏结构", "pass": two["blocksRightHalf"].as_u64().unwrap_or(0) > 0 && one["blocksRightHalf"].as_u64() == Some(0)
        && two["effective"]["columns"] != one["effective"]["columns"], "two": two, "one": one, "settled": switched.as_ref().map(|s| s["status"].clone()) }));

    let a5 = set_layout_field(ctx, "paper", "a5");
    let after_a5 = layout_observed(ctx);
    ctx.shot("v02-03-a5.png");
    checks.push(json!({ "check": "合法纸张 a5 改变页宽", "pass": after_a5["pageWidth"].as_f64().unwrap_or(0.0) > 400.0 && after_a5["pageWidth"].as_f64().unwrap_or(0.0) < 450.0
        && after_a5["effective"]["paper"] == "a5" && after_a5["status"] == "Success", "field": a5, "observed": after_a5 }));
    let font = set_layout_field(ctx, "fontSize", "11pt");
    let after_font = layout_observed(ctx);
    checks.push(json!({ "check": "合法字号 11pt", "pass": after_font["status"] == "Success" && after_font["effective"]["fontSize"] == "11pt", "field": font, "observed": after_font }));

    // 非法值：就地提示，不发起排版请求。
    let rev = ctx.layout_revision();
    let bad_paper = set_layout_field(ctx, "paper", "us-legal");
    std::thread::sleep(Duration::from_millis(1200));
    let after_bad = layout_observed(ctx);
    ctx.shot("v02-04-invalid-paper.png");
    let bad_columns = set_layout_field(ctx, "columns", "9");
    std::thread::sleep(Duration::from_millis(800));
    let after_bad_columns = layout_observed(ctx);
    checks.push(json!({ "check": "非法字段不发排版请求", "pass": bad_paper.as_ref().and_then(|e| e["valid"].as_bool()) == Some(false)
        && bad_columns.as_ref().and_then(|e| e["valid"].as_bool()) == Some(false)
        && after_bad["layoutRevision"].as_u64() == Some(rev) && after_bad_columns["layoutRevision"].as_u64() == Some(rev)
        && after_bad["errors"]["paper"].is_string() && after_bad_columns["errors"]["columns"].is_string(), "paper": bad_paper, "columns": bad_columns,
        "revisionBefore": rev, "observed": after_bad_columns }));

    // 留空回到模板默认值。
    let cleared = set_layout_field(ctx, "paper", "");
    let after_clear = layout_observed(ctx);
    checks.push(json!({ "check": "留空沿用模板默认", "pass": after_clear["pageWidth"].as_f64().unwrap_or(0.0) > 590.0 && after_clear["params"].get("paper").is_none()
        && after_clear["status"] == "Success", "field": cleared, "observed": after_clear }));

    // 源稿不被改写；切页签不写源稿。
    let dirty = get(&ctx.shared, |s| s.state["dirty"].clone());
    for layout in [false, true] {
        ctx.command(Cmd::Workspace(layout));
        std::thread::sleep(Duration::from_millis(400));
    }
    let hash_after = sha256_file(&paper);
    checks.push(json!({ "check": "源稿不被改写", "pass": hash_before.is_some() && hash_before == hash_after && dirty == json!(false), "before": hash_before, "after": hash_after, "dirty": dirty }));

    // 保存方案，切到另一套，重开后恢复。
    let columns = set_layout_field(ctx, "columns", "1");
    let _ = columns;
    ctx.command(Cmd::SavePresets);
    let saved = wait(&ctx.shared, |s| s.events.iter().any(|e| e["kind"] == "presets.saved"), 8000);
    let file = get(&ctx.shared, |s| s.state["layout"]["presetsFile"].as_str().map(str::to_string)).unwrap_or_default();
    let raw = std::fs::read_to_string(&file).unwrap_or_default();
    ctx.switch("academic-2col");
    let before_other = layout_observed(ctx);
    ctx.open(&paper);
    ctx.wait_loaded(60_000);
    ctx.command(Cmd::Workspace(true));
    std::thread::sleep(Duration::from_millis(700));
    let reopened = layout_observed(ctx);
    ctx.shot("v02-05-reopened.png");
    // 切到另一套方案后重开：恢复的是保存时选中的单栏方案及其参数，而不是重开前选中的双栏。
    let same_params = before_other["params"] == json!({}) && reopened["params"] == json!({ "columns": "1", "fontSize": "11pt" });
    checks.push(json!({ "check": "保存方案并重开可用", "pass": saved && file.ends_with("paper.autopub.json") && serde_json::from_str::<serde_json::Value>(&raw).ok().map(|v| v["selected"] == "academic-1col").unwrap_or(false)
        && reopened["preset"] == "academic-1col" && same_params && reopened["effective"]["columns"].to_string() == "1" && reopened["status"] == "Success",
        "file": file, "savedRaw": raw, "reopened": reopened }));

    let pass = checks.iter().all(|c| c["pass"] == true);
    ctx.log("v02.done", json!({ "pass": pass, "checks": checks, "dpi": get(&ctx.shared, |s| s.dpi) }));
    ctx.command(Cmd::Exit);
}


fn diag_state(ctx: &Ctx) -> Value {
    get(&ctx.shared, |s| json!({ "diag": s.state["diag"], "status": s.state["status"], "layoutRevision": s.state["layoutRevision"], "displayIsCurrent": s.state["displayIsCurrent"], "export": s.state["export"] }))
}

/// V-03：诊断抽屉、旧页提示与导出资格；修复后恢复，迟到的结果不覆盖。
fn stage_v03(ctx: &Ctx) {
    let Some((hwnd, scale)) = open_sample(ctx) else { return };
    resize(ctx, hwnd, scale, 1600.0, 1000.0);
    let mut checks = Vec::new();
    let source = get(&ctx.shared, |s| s.editor_text.clone());
    let expected_line = source.replace("](#sec-time)", "](#sec-nope)").lines().position(|l| l.contains("sec-nope")).map(|l| l as u64);

    // 悬空引用：当前修订排版失败，诊断抽屉自动展开，预览仍是上一成功版。
    let settled = ctx.edit(source.replace("](#sec-time)", "](#sec-nope)"));
    std::thread::sleep(Duration::from_millis(700));
    let error = diag_state(ctx);
    let drawer = last(&ctx.shared, "diag.drawer");
    let display_revision = get(&ctx.shared, |s| s.display_revision);
    ctx.shot("v03-01-drawer.png");
    let first = &error["diag"]["items"][0];
    checks.push(json!({ "check": "错误诊断进入抽屉并可定位", "pass": first["code"] == "E_REF_DANGLING" && first["level"] == "error" && first["locatable"] == true
        && error["diag"]["open"] == true && drawer.as_ref().and_then(|d| d["auto"].as_bool()) == Some(true), "settled": settled, "state": error, "drawer": drawer }));
    checks.push(json!({ "check": "预览标注旧页版本", "pass": error["displayIsCurrent"] == false && display_revision.is_some_and(|r| r < error["layoutRevision"].as_u64().unwrap_or(0)), "displayRevision": display_revision, "state": error }));

    // 点击按钮与快捷键走同一条路径：都不能进入保存。
    let confirmed_before = count(&ctx.shared, "export.written");
    ctx.command(Cmd::ExportStart);
    std::thread::sleep(Duration::from_millis(600));
    let by_click = diag_state(ctx);
    wininput::post_ctrl_key(hwnd, 0x45);
    std::thread::sleep(Duration::from_millis(700));
    let by_key = diag_state(ctx);
    checks.push(json!({ "check": "错误时按钮与快捷键都不能导出", "pass": error["diag"]["exportEligible"] == false && error["diag"]["exportReason"].is_string()
        && by_click["export"]["blocked"].is_string() && by_key["export"]["blocked"].is_string() && count(&ctx.shared, "export.written") == confirmed_before,
        "eligible": error["diag"]["exportEligible"], "reason": error["diag"]["exportReason"], "byClick": by_click["export"], "byKey": by_key["export"] }));

    // 定位：光标落到含 sec-nope 的行。
    let before = count(&ctx.shared, "editor.scroll.reached");
    ctx.command(Cmd::DiagPick(0));
    wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "diag.locate").count() > 0, 8000);
    editor_follow_done(ctx, before);
    let located = last(&ctx.shared, "diag.locate");
    ctx.shot("v03-02-located.png");
    checks.push(json!({ "check": "诊断定位到源稿", "pass": located.as_ref().map(|l| l["located"] == true && l["how"] == "token" && expected_line == l["line0"].as_u64()).unwrap_or(false), "expectedLine0": expected_line, "locate": located }));

    // 键盘：Ctrl+D 收起，再按展开。
    wininput::post_ctrl_key(hwnd, 0x44);
    wait(&ctx.shared, |s| s.state["diag"]["open"] == json!(false), 5000);
    wininput::post_ctrl_key(hwnd, 0x44);
    let reopened = wait(&ctx.shared, |s| s.state["diag"]["open"] == json!(true), 5000);
    checks.push(json!({ "check": "Ctrl+D 收起与展开抽屉", "pass": reopened, "open": get(&ctx.shared, |s| s.state["diag"]["open"].clone()) }));

    // 修复：新成功版恢复导出资格，抽屉显示无诊断。
    let fixed = ctx.edit(source.clone());
    std::thread::sleep(Duration::from_millis(600));
    let after_fix = diag_state(ctx);
    ctx.shot("v03-03-fixed.png");
    checks.push(json!({ "check": "修复后新修订恢复导出", "pass": after_fix["status"] == "Success" && after_fix["diag"]["items"].as_array().is_some_and(|a| a.is_empty())
        && after_fix["diag"]["exportEligible"] == true && after_fix["displayIsCurrent"] == true, "settled": fixed, "state": after_fix }));

    // 迟到的结果：连续提交两版，中间不等；最终显示的必须是最后一次提交。
    let warning = source.replace("date: 2026-11-22", "date: 2026-11-22\nzz_unknown_key: 1");
    let rev = ctx.layout_revision();
    ctx.command(Cmd::SetText(warning.clone()));
    std::thread::sleep(Duration::from_millis(60));
    ctx.command(Cmd::SetText(source.clone()));
    let last_settled = ctx.wait_settled_after(rev, 180_000);
    std::thread::sleep(Duration::from_millis(600));
    let after_rush = diag_state(ctx);
    checks.push(json!({ "check": "迟到的结果不覆盖最后一版", "pass": last_settled.as_ref().map(|e| e["status"] == "Success" && e["revision"] == after_rush["layoutRevision"]).unwrap_or(false)
        && after_rush["status"] == "Success" && after_rush["diag"]["items"].as_array().is_some_and(|a| a.is_empty()), "settled": last_settled, "state": after_rush }));

    // 可识别警告：级别为警告，没有可靠位置时说明原因；仍可导出。
    let warned = ctx.edit(warning);
    std::thread::sleep(Duration::from_millis(600));
    let after_warning = diag_state(ctx);
    ctx.shot("v03-04-warning.png");
    let item = &after_warning["diag"]["items"][0];
    let key_line = source.replace("date: 2026-11-22", "date: 2026-11-22
zz_unknown_key: 1").lines().position(|l| l.contains("zz_unknown_key")).map(|l| l as u64);
    ctx.command(Cmd::DiagPick(0));
    std::thread::sleep(Duration::from_millis(600));
    let warning_located = last(&ctx.shared, "diag.locate");
    checks.push(json!({ "check": "警告的级别、文字与按键定位", "pass": item["code"] == "W_FRONTMATTER_UNKNOWN_KEY" && item["level"] == "warning" && item["how"] == "key" && item["line0"].as_u64() == key_line
        && warning_located.as_ref().map(|l| l["located"] == true && l["how"] == "key" && l["line0"].as_u64() == key_line).unwrap_or(false)
        && after_warning["status"] == "Warning" && after_warning["diag"]["exportEligible"] == true && item["text"].as_str().is_some_and(|t| t.contains("zz_unknown_key")), "settled": warned, "state": after_warning }));

    // 没有可靠位置的错误：图片损坏时编译错误只带临时目录路径。定位不移动光标。
    let svg = ctx.out.join("paper").join("assets").join("fusion.svg");
    let original = std::fs::read(&svg).ok();
    let _ = std::fs::write(&svg, b"<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><rect width=\"10\" height=\"10\" fill=\"red\"/></svg>\nbroken");
    let broken = ctx.edit(format!("{source}\n"));
    std::thread::sleep(Duration::from_millis(600));
    let after_broken = diag_state(ctx);
    let cursor_before = get(&ctx.shared, |s| s.cursor);
    ctx.command(Cmd::DiagPick(0));
    std::thread::sleep(Duration::from_millis(500));
    let not_located = last(&ctx.shared, "diag.locate");
    let cursor_after = get(&ctx.shared, |s| s.cursor);
    ctx.shot("v03-05-unlocatable.png");
    if let Some(original) = original {
        let _ = std::fs::write(&svg, original);
    }
    let item = &after_broken["diag"]["items"][0];
    checks.push(json!({ "check": "无可靠位置时不编造行号", "pass": after_broken["status"] == "Error" && item["locatable"] == false && item["reason"].is_string()
        && not_located.as_ref().map(|l| l["located"] == false && l["how"] == "none").unwrap_or(false) && cursor_before == cursor_after, "settled": broken, "state": after_broken, "locate": not_located, "cursor": [cursor_before, cursor_after] }));

    let pass = checks.iter().all(|c| c["pass"] == true);
    ctx.log("v03.done", json!({ "pass": pass, "checks": checks, "dpi": get(&ctx.shared, |s| s.dpi) }));
    ctx.command(Cmd::Exit);
}

fn export_snapshot(ctx: &Ctx) -> Value {
    get(&ctx.shared, |s| json!({ "export": s.state["export"], "modalOpen": !s.state["export"].is_null() }))
}

/// 打开导出弹窗并等 PDF 与缩略图就绪。
fn open_export(ctx: &Ctx) -> Value {
    ctx.command(Cmd::ExportStart);
    wait(&ctx.shared, |s| s.state["export"]["pdfReady"] == json!(true) || s.state["export"]["blocked"].is_string(), 30_000);
    std::thread::sleep(Duration::from_millis(900));
    export_snapshot(ctx)
}

/// 点「保存 PDF…」并在系统对话框里应答。返回（是否出现对话框，应答结果）。
fn confirm_export(ctx: &Ctx, thread: u32, target: &Path, accept: bool) -> (bool, String) {
    ctx.command(Cmd::ExportConfirm);
    answer_export_dialog(thread, target, accept)
}

fn answer_export_dialog(thread: u32, target: &Path, accept: bool) -> (bool, String) {
    let mut found = false;
    for _ in 0..60 {
        std::thread::sleep(Duration::from_millis(100));
        if wininput::find_dialog(thread).is_some() {
            found = true;
            break;
        }
    }
    std::thread::sleep(Duration::from_millis(900));
    let outcome = if found {
        let path = target.to_string_lossy().into_owned();
        wininput::answer_dialog(thread, accept, accept.then_some(path.as_str()))
    } else {
        "not-found".into()
    };
    (found, outcome)
}

fn export_finished(ctx: &Ctx, before: usize) {
    wait(&ctx.shared, move |s| {
        let done = s.events.iter().filter(|e| matches!(e["kind"].as_str(), Some("export.written") | Some("export.failed") | Some("export.stopped") | Some("export.cancelled"))).count();
        done > before && s.state["export"].is_null()
    }, 20_000);
    std::thread::sleep(Duration::from_millis(300));
}

/// V-04：导出弹窗。成功、警告、阻塞、确认期间变化、取消与拒绝覆盖。
fn stage_v04(ctx: &Ctx) {
    let Some((hwnd, scale)) = open_sample(ctx) else { return };
    resize(ctx, hwnd, scale, 1600.0, 1000.0);
    let thread = wininput::thread_of(hwnd);
    let dir = ctx.out.join("export");
    let _ = std::fs::create_dir_all(&dir);
    let source = get(&ctx.shared, |s| s.editor_text.clone());
    let warning = source.replace("date: 2026-11-22", "date: 2026-11-22\nzz_unknown_key: 1");
    let missing = format!("{source}\n\n![缺图](assets/zz-not-there.svg)\n");
    let mut checks = Vec::new();

    // 成功：弹窗绑定当前方案、修订与产物；写出的文件与确认的预览 PDF 散列一致。
    let modal = open_export(ctx);
    ctx.shot("v04-01-modal.png");
    let states: Vec<String> = modal["export"]["checks"].as_array().map(|a| a.iter().filter_map(|c| c["state"].as_str().map(str::to_string)).collect()).unwrap_or_default();
    checks.push(json!({ "check": "成功时弹窗显示字段、检查与缩略图", "pass": modal["modalOpen"] == true && modal["export"]["blocked"].is_null() && modal["export"]["pdfReady"] == true
        && modal["export"]["thumbReady"] == true && states.iter().all(|s| s == "pass" || s == "unknown") && modal["export"]["preset"] == "academic-2col", "modal": modal }));
    let target = dir.join("paper.pdf");
    let _ = std::fs::remove_file(&target);
    let before = count(&ctx.shared, "export.written") + count(&ctx.shared, "export.failed") + count(&ctx.shared, "export.stopped") + count(&ctx.shared, "export.cancelled");
    let initial = last(&ctx.shared, "export.focus");
    wininput::post_key(hwnd, 0x09, false);
    let forward = wait(&ctx.shared, |s| s.state["export"]["saveFocused"] == true, 1500);
    wininput::post_shift_keys(hwnd, &[0x09]);
    let reverse = wait(&ctx.shared, |s| s.state["export"]["saveFocused"] == false, 1500);
    wininput::post_key(hwnd, 0x09, false);
    let returned = wait(&ctx.shared, |s| s.state["export"]["saveFocused"] == true, 1500);
    checks.push(json!({ "check": "初始焦点在取消，Tab 与 Shift+Tab 在弹窗内循环",
        "pass": initial.as_ref().is_some_and(|event| event["control"] == "cancel") && forward && reverse && returned,
        "initial": initial, "forward": forward, "reverse": reverse, "returned": returned }));
    wininput::post_key(hwnd, 0x0D, false);
    let (found, outcome) = answer_export_dialog(thread, &target, true);
    export_finished(ctx, before);
    let written = last(&ctx.shared, "export.written");
    let file_hash = sha256_file(&target);
    checks.push(json!({ "check": "写出的 PDF 与确认的预览一致", "pass": found && written.as_ref().and_then(|w| w["ok"].as_bool()).unwrap_or(false)
        && written.as_ref().map(|w| w["sha256"].as_str().map(str::to_string)).flatten() == file_hash.clone() && file_hash.as_deref() == modal["export"]["pdfHash"].as_str(),
        "dialogFound": found, "outcome": outcome, "written": written, "fileHash": file_hash, "confirmed": modal["export"]["pdfHash"], "outcome": outcome }));

    // Esc 关闭弹窗，等同取消。
    let modal = open_export(ctx);
    let before = count(&ctx.shared, "export.written");
    wininput::post_key(hwnd, 0x1B, false);
    let closed = wait(&ctx.shared, |s| s.state["export"].is_null(), 5000);
    std::thread::sleep(Duration::from_millis(500));
    checks.push(json!({ "check": "Esc 关闭弹窗且不写文件", "pass": modal["modalOpen"] == true && closed && count(&ctx.shared, "export.written") == before, "modal": modal }));

    // 取消路径选择：系统对话框返回空，不写文件。
    let cancelled_target = dir.join("cancelled.pdf");
    let _ = std::fs::remove_file(&cancelled_target);
    let modal = open_export(ctx);
    let before = count(&ctx.shared, "export.cancelled");
    let (found, outcome) = confirm_export(ctx, thread, &cancelled_target, false);
    wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "export.cancelled").count() > before, 10_000);
    std::thread::sleep(Duration::from_millis(400));
    checks.push(json!({ "check": "取消路径选择不写文件", "pass": found && !cancelled_target.exists() && get(&ctx.shared, |s| s.state["export"].is_null()),
        "dialogFound": found, "outcome": outcome, "exists": cancelled_target.exists(), "modal": modal }));

    // 拒绝覆盖：目标已存在，系统覆盖提示选「否」再取消，目标散列不变。
    let kept = dir.join("kept.pdf");
    let _ = std::fs::write(&kept, b"existing content that must survive\n");
    let kept_hash = sha256_file(&kept);
    let refused = export_pdf_overwrite(ctx, thread, &kept, false);
    let kept_after = sha256_file(&kept);
    checks.push(json!({ "check": "拒绝覆盖保持目标文件", "pass": refused["promptSeen"] == true && kept_hash.is_some() && kept_hash == kept_after, "refused": refused, "before": kept_hash, "after": kept_after }));
    // 同意覆盖：换成一个真实 PDF，散列等于当时的预览。
    let accepted = export_pdf_overwrite(ctx, thread, &kept, true);
    let kept_hash = sha256_file(&kept);
    let last_written = last(&ctx.shared, "export.written");
    checks.push(json!({ "check": "同意覆盖写出当前 PDF", "pass": accepted["promptSeen"] == true && kept_hash.is_some() && kept_hash.as_deref() == last_written.as_ref().and_then(|w| w["sha256"].as_str()),
        "accepted": accepted, "fileHash": kept_hash, "written": last_written }));

    let image = ctx.out.join("paper/assets/fusion.svg");
    if let Ok(original) = std::fs::read(&image) {
        let _modal = open_export(ctx);
        let mut changed = original.clone();
        changed.extend_from_slice(b"\n");
        let replacement = std::fs::write(&image, changed).is_ok();
        let stopped_before = count(&ctx.shared, "export.stopped");
        ctx.command(Cmd::ExportConfirm);
        let rejected = wait(&ctx.shared, move |s| s.events.iter().filter(|event| event["kind"] == "export.stopped").count() > stopped_before, 1500);
        let restored = std::fs::write(&image, original).is_ok();
        let stopped = last(&ctx.shared, "export.stopped");
        checks.push(json!({ "check": "确认期间图片变化关闭写入并保留目标", "pass": replacement && restored && rejected
            && stopped.as_ref().is_some_and(|event| event["reason"].as_str().is_some_and(|reason| reason.contains("图片已变化")))
            && sha256_file(&kept) == kept_hash, "stopped": stopped }));
    } else {
        checks.push(json!({ "check": "确认期间图片变化关闭写入并保留目标", "pass": false, "reason": "样稿图片缺失" }));
    }

    // 可识别警告：检查项列出警告，仍可确认导出。
    let warned = ctx.edit(warning);
    let modal = open_export(ctx);
    ctx.shot("v04-02-warning.png");
    let warn_item = modal["export"]["checks"].as_array().and_then(|a| a.iter().find(|c| c["state"] == "warn")).cloned();
    let target = dir.join("warn.pdf");
    let _ = std::fs::remove_file(&target);
    let before = count(&ctx.shared, "export.written") + count(&ctx.shared, "export.failed") + count(&ctx.shared, "export.stopped") + count(&ctx.shared, "export.cancelled");
    let (found, outcome) = confirm_export(ctx, thread, &target, true);
    export_finished(ctx, before);
    let file_hash = sha256_file(&target);
    checks.push(json!({ "check": "警告有真实来源且可确认", "pass": warned.as_ref().and_then(|w| w["status"].as_str()) == Some("Warning") && warn_item.is_some()
        && warn_item.as_ref().and_then(|w| w["detail"].as_str()).is_some_and(|d| d.contains("W_FRONTMATTER_UNKNOWN_KEY"))
        && found && file_hash.is_some() && file_hash.as_deref() == modal["export"]["pdfHash"].as_str(), "settled": warned, "warn": warn_item, "outcome": outcome, "fileHash": file_hash }));

    // 阻塞：缺图时当前修订没有成功排版，弹窗只有关闭。
    let blocked = ctx.edit(missing);
    let modal = open_export(ctx);
    ctx.shot("v04-03-blocked.png");
    let blocked_target = dir.join("blocked.pdf");
    let _ = std::fs::remove_file(&blocked_target);
    let before = count(&ctx.shared, "export.stopped");
    let (found, outcome) = confirm_export(ctx, thread, &blocked_target, true);
    wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "export.stopped").count() > before, 10_000);
    std::thread::sleep(Duration::from_millis(400));
    let image_check = modal["export"]["checks"].as_array().and_then(|a| a.iter().find(|c| c["name"] == "图片")).cloned();
    checks.push(json!({ "check": "阻塞时不写入", "pass": blocked.as_ref().and_then(|b| b["status"].as_str()) == Some("Error") && modal["export"]["blocked"].is_string()
        && image_check.as_ref().and_then(|c| c["state"].as_str()) == Some("blocked") && !found && !blocked_target.exists(), "settled": blocked, "modal": modal, "imageCheck": image_check, "dialogFound": found, "outcome": outcome }));

    // 确认期间改正文：核对失败，系统对话框不弹，目标不存在。
    let fixed = ctx.edit(source.clone());
    let raced = dir.join("raced.pdf");
    let _ = std::fs::remove_file(&raced);
    let modal = open_export(ctx);
    let rev = ctx.layout_revision();
    ctx.command(Cmd::SetText(format!("{source}\n\n补记：导出确认之前又改了。\n")));
    let after_edit = ctx.wait_settled_after(rev, 180_000);
    let before = count(&ctx.shared, "export.stopped");
    let (found, outcome) = confirm_export(ctx, thread, &raced, true);
    wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "export.stopped").count() > before, 10_000);
    std::thread::sleep(Duration::from_millis(400));
    let stopped = last(&ctx.shared, "export.stopped");
    checks.push(json!({ "check": "确认期间改正文则关闭本次写入", "pass": fixed.is_some() && after_edit.is_some() && !found && !raced.exists()
        && stopped.as_ref().and_then(|s| s["reason"].as_str()).is_some_and(|r| r.contains("稿件在确认前被修改")) && get(&ctx.shared, |s| s.state["export"].is_null()),
        "modal": modal, "stopped": stopped, "dialogFound": found, "outcome": outcome }));

    // 确认期间切方案：同样是身份失效。
    let modal = open_export(ctx);
    let before = count(&ctx.shared, "export.stopped");
    let switched = ctx.switch("academic-1col");

    let preset_target = dir.join("preset.pdf");
    let _ = std::fs::remove_file(&preset_target);
    let (found, outcome) = confirm_export(ctx, thread, &preset_target, true);
    wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "export.stopped").count() > before, 10_000);
    std::thread::sleep(Duration::from_millis(300));
    let stopped = last(&ctx.shared, "export.stopped");
    checks.push(json!({ "check": "确认期间切方案则关闭本次写入", "pass": modal["export"]["preset"] == "academic-2col" && switched.is_some() && !found && !preset_target.exists()
        && stopped.as_ref().and_then(|s| s["reason"].as_str()).is_some_and(|r| r.contains("版式方案已切换")), "modal": modal, "stopped": stopped, "dialogFound": found, "outcome": outcome }));

    let pass = checks.iter().all(|c| c["pass"] == true);
    ctx.log("v04.done", json!({ "pass": pass, "checks": checks, "dpi": get(&ctx.shared, |s| s.dpi) }));
    ctx.command(Cmd::Exit);
}

/// 诊断：改稿并重新排版后，页面视口的滚动位置是否保留。
fn stage_scrollkeep(ctx: &Ctx) {
    let Some((hwnd, scale)) = open_sample(ctx) else { return };
    resize(ctx, hwnd, scale, 1600.0, 1000.0);
    let source = get(&ctx.shared, |s| s.editor_text.clone());
    ctx.command(Cmd::Reveal(3, 100.0));
    std::thread::sleep(Duration::from_millis(1500));
    ctx.command(Cmd::Reveal(3, 100.0));
    std::thread::sleep(Duration::from_millis(150));
    wait(&ctx.shared, |s| s.state["scroll"]["target"].is_null(), 15_000);
    let before = get(&ctx.shared, |s| json!({ "y": s.scroll_y, "scroll": s.state["scroll"].clone() }));
    let rev = ctx.layout_revision();
    ctx.command(Cmd::SetText(format!("{source}

补一段。
")));
    let mut trace = Vec::new();
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(12) {
        trace.push(json!({ "ms": started.elapsed().as_millis() as u64, "y": get(&ctx.shared, |s| s.scroll_y), "status": get(&ctx.shared, |s| s.state["status"].clone()), "display": get(&ctx.shared, |s| s.display_revision) }));
        if get(&ctx.shared, |s| s.state["layoutRevision"].as_u64().unwrap_or(0)) > rev && Ctx::settled(&ctx.shared.lock().unwrap()) && get(&ctx.shared, |s| s.pages_loaded) {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    let after = get(&ctx.shared, |s| json!({ "y": s.scroll_y, "scroll": s.state["scroll"].clone() }));
    ctx.log("scrollkeep", json!({ "before": before, "after": after, "trace": trace }));
    ctx.shot("scrollkeep.png");
    ctx.command(Cmd::Exit);
}

/// V-02 (AGE): 缩放／适合宽度／宽窄窗口不触发重排、翻页滚动、页内命中与重复块分栏、旧帧事件拒绝、AGE 前台帧身份。
fn stage_age_v02(ctx: &Ctx) {
    let Some((hwnd, scale)) = open_sample(ctx) else { return };
    let mut checks = Vec::new();

    let wide = resize(ctx, hwnd, scale, 1600.0, 1000.0);
    let rev0 = ctx.layout_revision();
    let tags0 = page_tags(ctx);
    ctx.shot("age-v02-01-wide.png");

    // 缩放与适合宽度：排版修订和页图标签不变。
    ctx.command(Cmd::Zoom(0.8));
    std::thread::sleep(Duration::from_millis(350));
    ctx.command(Cmd::Zoom(1.3));
    std::thread::sleep(Duration::from_millis(350));
    ctx.command(Cmd::FitWidth);
    std::thread::sleep(Duration::from_millis(450));
    let zoom_fit = get(&ctx.shared, |s| s.state["zoom"].as_f64().unwrap_or(0.0));
    ctx.command(Cmd::Zoom(1.0));
    std::thread::sleep(Duration::from_millis(350));
    checks.push(json!({
        "check": "缩放与适合宽度复用既有排版",
        "pass": ctx.layout_revision() == rev0 && page_tags(ctx) == tags0 && zoom_fit > 0.2,
        "layoutRevision": ctx.layout_revision(),
        "fitZoom": zoom_fit,
    }));

    // 宽窄窗口切换：折叠导航与单栏预览切换不重排。
    let narrow = resize(ctx, hwnd, scale, 860.0, 900.0);
    ctx.command(Cmd::NarrowPane(true));
    std::thread::sleep(Duration::from_millis(350));
    ctx.shot("age-v02-02-narrow.png");
    let wide_back = resize(ctx, hwnd, scale, 1600.0, 1000.0);
    checks.push(json!({
        "check": "宽窄窗口切换与恢复三栏不重排",
        "pass": narrow["narrow"] == true && wide_back["narrow"] == false
            && wide_back["navW"].as_f64().unwrap_or(0.0) > 0.0
            && wide_back["editorW"].as_f64().unwrap_or(0.0) > 0.0
            && wide_back["previewW"].as_f64().unwrap_or(0.0) > 0.0
            && ctx.layout_revision() == rev0
            && page_tags(ctx) == tags0,
        "narrow": narrow,
        "wideBack": wide_back,
    }));

    // 滚动到第 2 页并验证双栏页内命中。
    let p2_left = get(&ctx.shared, |s| {
        s.state["origins"].as_array().and_then(|arr| {
            arr.iter().find(|o| o["page"] == 2 && o["x"].as_f64().unwrap_or(999.0) < 200.0).cloned()
        })
    });
    let p2_right = get(&ctx.shared, |s| {
        s.state["origins"].as_array().and_then(|arr| {
            arr.iter().find(|o| o["page"] == 2 && o["x"].as_f64().unwrap_or(0.0) > 250.0).cloned()
        })
    });
    ctx.command(Cmd::Reveal(2, 80.0));
    scroll_done(ctx);
    let scrolled_y = get(&ctx.shared, |s| s.scroll_y);

    let mut hit_left_ok = false;
    if let Some(o) = &p2_left {
        let before = count(&ctx.shared, "hit");
        let (x, y) = (o["x"].as_f64().unwrap_or(80.0) as f32 + 12.0, o["y"].as_f64().unwrap_or(100.0) as f32 + 4.0);
        ctx.command(Cmd::PageClick(2, x, y));
        wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "hit").count() > before, 5000);
        wait(&ctx.shared, |s| s.events.iter().filter(|e| e["kind"] == "jump.source").count() > 0, 5000);
        hit_left_ok = last(&ctx.shared, "hit").is_some_and(|h| h["key"] == o["key"]);
    }
    let mut hit_right_ok = false;
    if let Some(o) = &p2_right {
        let before = count(&ctx.shared, "hit");
        let (x, y) = (o["x"].as_f64().unwrap_or(320.0) as f32 + 12.0, o["y"].as_f64().unwrap_or(100.0) as f32 + 4.0);
        ctx.command(Cmd::PageClick(2, x, y));
        wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "hit").count() > before, 5000);
        hit_right_ok = last(&ctx.shared, "hit").is_some_and(|h| h["key"] == o["key"]);
    }
    checks.push(json!({
        "check": "第 2 页滚动与左右栏命中区分",
        "pass": scrolled_y > 100.0 && hit_left_ok && hit_right_ok,
        "scrollY": scrolled_y,
        "left": p2_left,
        "right": p2_right,
    }));

    // 旧帧事件拒绝：不改动当前选区与光标。
    let selected_before = get(&ctx.shared, |s| s.selected.clone());
    let cursor_before = get(&ctx.shared, |s| s.cursor);
    let current_rev = get(&ctx.shared, |s| s.display_revision);
    let current_epoch = get(&ctx.shared, |s| s.state["ui"]["viewportEpoch"].as_u64().unwrap_or(1));

    let rejected_before = count(&ctx.shared, "stale_frame.rejected");
    ctx.command(Cmd::StalePageClick {
        page: 2,
        x: 90.0,
        y: 240.0,
        stale_display_revision: Some(0),
        stale_epoch: current_epoch,
    });
    let rev_rejected = wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "stale_frame.rejected").count() > rejected_before, 4000);

    let rejected_before2 = count(&ctx.shared, "stale_frame.rejected");
    ctx.command(Cmd::StalePageClick {
        page: 2,
        x: 90.0,
        y: 240.0,
        stale_display_revision: current_rev,
        stale_epoch: current_epoch.saturating_sub(1),
    });
    let epoch_rejected = wait(&ctx.shared, move |s| s.events.iter().filter(|e| e["kind"] == "stale_frame.rejected").count() > rejected_before2, 4000);
    let selected_after = get(&ctx.shared, |s| s.selected.clone());
    let cursor_after = get(&ctx.shared, |s| s.cursor);
    checks.push(json!({
        "check": "旧显示修订与旧视口代次点击被拒绝且不改定位",
        "pass": rev_rejected && epoch_rejected && selected_before == selected_after && cursor_before == cursor_after,
        "currentRev": current_rev,
        "currentEpoch": current_epoch,
        "selectedBefore": selected_before,
        "selectedAfter": selected_after,
    }));

    // 核对 AGE 前台帧与缩放身份。
    let age_frame = get(&ctx.shared, |s| {
        s.events
            .iter()
            .rev()
            .find(|e| e["kind"] == "age.frame" && e["data"]["imageOps"].as_u64().unwrap_or(0) >= 2)
            .map(|e| e["data"].clone())
    });
    let age_ok = age_frame.as_ref().is_some_and(|f| {
        f["presentedFrames"].as_u64().unwrap_or(0) > 0
            && f["ageSceneCount"].as_u64().unwrap_or(0) >= 1
            && f["targetPngSha256"].as_str().is_some_and(|h| !h.is_empty())
            && (f["scale"].as_f64().unwrap_or(0.0) - scale as f64).abs() < 0.05
    });
    checks.push(json!({
        "check": "AGE 前台帧呈现真实页图与缩放一致",
        "pass": age_ok,
        "scale": scale,
        "ageFrame": age_frame,
        "wide": wide,
    }));

    let pass = checks.iter().all(|c| c["pass"] == true);
    ctx.log("age_v02.done", json!({ "pass": pass, "dpi": get(&ctx.shared, |s| s.dpi), "scale": scale, "checks": checks }));
    ctx.command(Cmd::Exit);
}
