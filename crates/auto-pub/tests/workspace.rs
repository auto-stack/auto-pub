//! PLAN-002 验收 E-01～E-05：文档状态、相对资源根、外部冲突、方案持久化与
//! 恢复草稿。全部在临时目录里执行，不触碰真实文档。

use auto_pub::doc::{DiskStamp, DocumentState, SaveResult};
use auto_pub::presets::{PresetError, PresetsFile, ACADEMIC_ONE_COLUMN};
use auto_pub::recover::{Draft, RestoreChoice, RecoveryStore, DRAFT_SCHEMA};
use auto_pub::session::SessionClient;
use std::path::{Path, PathBuf};
use std::time::Duration;

const SAMPLE: &str = "---\r\ntitle: 中文样稿\r\nauthors: 张三，李四\r\nlang: zh\r\n---\r\n\r\n# 引言 ^intro\r\n\r\n自动驾驶感知系统。\r\n\r\n# 方法 ^method\r\n\r\n![融合示意](assets/fusion.svg)\r\n";

fn temp_dir() -> PathBuf {
    tempfile::tempdir().expect("tempdir").keep()
}

fn hash_of(path: &Path) -> String {
    DiskStamp::of(path).expect("stamp").hash
}

/// E-01：打开中文样稿，编辑后保存并重开；往返不改写文本与换行；保存结果能被 AutoDown 解析。
#[test]
fn e01_open_edit_save_reopen_round_trip() {
    let dir = temp_dir();
    let path = dir.join("中文样稿.ad");
    std::fs::write(&path, SAMPLE.as_bytes()).expect("write sample");
    let mut doc = DocumentState::open(&path).expect("open");
    assert!(!doc.text.contains('\r'), "editor text is normalised to LF");
    assert!(!doc.is_dirty());

    doc.set_text(&format!("{}# 结论 ^conclusion\n", doc.text));
    assert!(doc.is_dirty());
    assert_eq!(doc.save(), SaveResult::Saved(path.clone()));
    assert!(!doc.is_dirty());
    // CRLF 文件保存后仍是 CRLF，且只有新增的一行是新内容。
    let bytes = std::fs::read(&path).expect("read back");
    let text = String::from_utf8(bytes).expect("utf8");
    assert!(text.starts_with("---\r\ntitle: 中文样稿\r\n"), "line endings preserved");
    assert_eq!(text.replace("\r\n", "\n"), doc.text);

    let reopened = DocumentState::open(&path).expect("reopen");
    assert_eq!(reopened.text, doc.text);
    assert!(!reopened.is_dirty());

    // AutoDown 引擎解析（经旁车）：真实标题与范围，未落入行扫描回退。
    if let Some(script) = auto_pub::resources::session_host() {
        let mut client = SessionClient::spawn(&auto_pub::resources::node(), &script, &auto_pub::resources::sidecar_env()).expect("sidecar");
        let id = client.send("outline", serde_json::json!({ "source": reopened.text, "filename": "中文样稿.ad" }));
        let deadline = std::time::Instant::now() + Duration::from_secs(60);
        let reply = loop {
            if let Some(reply) = client.drain().into_iter().find(|r| r.id == id) {
                break reply;
            }
            assert!(std::time::Instant::now() < deadline, "outline timed out");
            std::thread::sleep(Duration::from_millis(50));
        };
        let result = reply.result.expect("outline ok");
        eprintln!("outline.reply {result}");
        assert_eq!(result["fallback"], false, "{result}");
        let ids: Vec<&str> = result["headings"].as_array().expect("headings").iter().map(|h| h["id"].as_str().expect("id")).collect();
        assert_eq!(ids, ["intro", "method", "conclusion"]);
        client.shutdown();
    } else {
        panic!("sidecar not found; AutoDown parse check skipped");
    }
}

/// E-02：另存后快照返回新的资源根，原文件保持不变。
#[test]
fn e02_save_as_switches_resource_root() {
    let dir = temp_dir();
    let origin_dir = dir.join("origin");
    let other_dir = dir.join("other");
    let empty_dir = dir.join("empty");
    for d in [&origin_dir, &other_dir, &empty_dir] {
        std::fs::create_dir_all(d.join("assets")).expect("mkdir");
    }
    std::fs::write(origin_dir.join("assets/fusion.svg"), "<svg>original</svg>").expect("image a");
    std::fs::write(other_dir.join("assets/fusion.svg"), "<svg>different</svg>").expect("image b");
    let origin = origin_dir.join("paper.ad");
    std::fs::write(&origin, SAMPLE.replace("\r\n", "\n")).expect("sample");
    let origin_hash = hash_of(&origin);

    let mut doc = DocumentState::open(&origin).expect("open");
    let resolve = |root: &Path| root.join("assets/fusion.svg");
    assert_eq!(std::fs::read_to_string(resolve(&doc.resource_root().unwrap())).unwrap(), "<svg>original</svg>");

    let in_other = other_dir.join("paper.ad");
    assert_eq!(doc.save_as(&in_other, false), SaveResult::Saved(in_other.clone()));
    assert_eq!(doc.resource_root(), Some(other_dir.clone()));
    // 同名图片按新根解析到另一张图。
    assert_eq!(std::fs::read_to_string(resolve(&doc.resource_root().unwrap())).unwrap(), "<svg>different</svg>");

    let in_empty = empty_dir.join("paper.ad");
    assert_eq!(doc.save_as(&in_empty, true), SaveResult::Saved(in_empty.clone()));
    assert_eq!(doc.resource_root(), Some(empty_dir.clone()));
    assert!(!resolve(&doc.resource_root().unwrap()).exists(), "missing resource resolves against the new root");

    assert_eq!(hash_of(&origin), origin_hash, "original file untouched");
    assert_eq!(std::fs::read_to_string(&in_other).unwrap(), doc.text);
}

/// E-03：外部改写或移走原文件后保存 → 冲突可见且双方内容都保留；另存可用；写入失败不损坏原文件。
#[test]
fn e03_external_change_conflicts_without_losing_either_side() {
    let dir = temp_dir();
    let path = dir.join("paper.ad");
    std::fs::write(&path, "# 原稿\n").expect("sample");
    let mut doc = DocumentState::open(&path).expect("open");
    doc.set_text("# 本地修改\n");

    // 外部改写。
    std::fs::write(&path, "# 外部改写\n").expect("external write");
    assert_eq!(doc.save(), SaveResult::Conflict(auto_pub::doc::Conflict::Modified(DiskStamp::of(&path).unwrap())));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# 外部改写\n", "disk keeps the external version");
    assert_eq!(doc.text, "# 本地修改\n", "editor keeps local edits");
    assert!(doc.is_dirty());

    // 取消：什么都不做，双方仍保留。
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# 外部改写\n");
    assert_eq!(doc.text, "# 本地修改\n");

    // 另存到新路径可用，原文件保持外部版本。
    let copy = dir.join("paper-local.ad");
    assert_eq!(doc.save_as(&copy, false), SaveResult::Saved(copy.clone()));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# 外部改写\n");
    assert_eq!(std::fs::read_to_string(&copy).unwrap(), "# 本地修改\n");

    // 外部移走。
    let second = dir.join("second.ad");
    let mut doc = DocumentState::open(&second).unwrap_or_else(|_| {
        std::fs::write(&second, "# 二稿\n").expect("sample");
        DocumentState::open(&second).expect("open")
    });
    doc.set_text("# 二稿修改\n");
    std::fs::remove_file(&second).expect("external remove");
    assert_eq!(doc.save(), SaveResult::Conflict(auto_pub::doc::Conflict::Removed));

    // 写入失败：目标保持原样，且没有残留临时文件。
    let third = dir.join("third.ad");
    std::fs::write(&third, "# 三稿\n").expect("sample");
    let before = hash_of(&third);
    let mut doc = DocumentState::open(&third).expect("open");
    doc.set_text("# 三稿修改\n");
    doc.fail_writes = true;
    match doc.save() {
        SaveResult::Failed(message) => assert!(message.contains("失败"), "{message}"),
        other => panic!("expected failure, got {other:?}"),
    }
    assert_eq!(hash_of(&third), before);
    assert!(doc.is_dirty(), "edits are kept after a failed save");
    let leftovers: Vec<String> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".tmp")).collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

/// E-04：两套方案可保存、切换并重开；切换不改 `.ad`；损坏的方案文件可见且可回退。
#[test]
fn e04_presets_round_trip_and_corrupt_file() {
    let dir = temp_dir();
    let doc_path = dir.join("paper.ad");
    std::fs::write(&doc_path, "# 标题\n").expect("sample");
    let doc_hash = hash_of(&doc_path);

    // 文件缺省：内置默认方案，且读取不写盘。
    let mut presets = PresetsFile::load(&doc_path).expect("defaults");
    assert_eq!(presets, PresetsFile::defaults());
    assert!(!PresetsFile::path_for(&doc_path).exists(), "loading must not create the file");

    // 保存两套方案并把选中项切到单栏报告。
    presets.presets[1].params.insert("fontSize".into(), "11pt".into());
    presets.select(ACADEMIC_ONE_COLUMN).then_some(()).expect("select");
    presets.save(&doc_path).expect("save presets");
    let reloaded = PresetsFile::load(&doc_path).expect("reload");
    assert_eq!(reloaded.selected, ACADEMIC_ONE_COLUMN);
    assert_eq!(reloaded.selected().unwrap().params["fontSize"], "11pt");
    assert_eq!(hash_of(&doc_path), doc_hash, "switching presets never touches the .ad");

    // 损坏文件：原样保留并给出可定位的错误；默认方案仍可用；保存须由用户发起。
    let presets_path = PresetsFile::path_for(&doc_path);
    std::fs::write(&presets_path, "{ \"schema\": 1, \"selected\": ").expect("corrupt");
    match PresetsFile::load(&doc_path) {
        Err(PresetError::Corrupt { line, column, raw, .. }) => {
            assert!(line >= 1 && column >= 1);
            assert!(raw.starts_with("{ \"schema\": 1"));
        }
        other => panic!("expected corrupt, got {other:?}"),
    }
    assert_eq!(std::fs::read_to_string(&presets_path).unwrap(), "{ \"schema\": 1, \"selected\": ", "corrupt file is kept as-is");
    let fallback = PresetsFile::defaults();
    assert_eq!(fallback.selected, "academic-2col");

    // 不兼容版本同样保留原文。
    std::fs::write(&presets_path, "{\"schema\":99,\"selected\":\"x\",\"presets\":[]}").expect("future");
    assert!(matches!(PresetsFile::load(&doc_path), Err(PresetError::Incompatible { schema: 99, .. })));
}

/// E-05：异常退出后重开，恢复与丢弃都是明确选择，选择之前不覆盖已保存正文。
#[test]
fn e05_recovery_offers_restore_or_discard() {
    let dir = temp_dir();
    let store = RecoveryStore::new(dir.join("recovery"));
    let path = dir.join("paper.ad");
    std::fs::write(&path, "# 已保存\n").expect("sample");
    let saved_hash = hash_of(&path);

    // 模拟：打开后继续编辑并写了恢复草稿，然后进程异常退出（未保存）。
    let draft = Draft {
        schema: DRAFT_SCHEMA,
        path: Some(path.clone()),
        text: "# 已保存\n# 未保存的修改\n".into(),
        saved_text: Some("# 已保存\n".into()),
        disk: Some((&DiskStamp::of(&path).unwrap()).into()),
        updated_ms: RecoveryStore::now_ms(),
    };
    store.write(&draft).expect("write draft");
    assert_eq!(hash_of(&path), saved_hash, "crash left the saved file untouched");

    // 重开：磁盘稿是已保存版本；草稿可见；两者明确不同。
    let mut doc = DocumentState::open(&path).expect("open");
    assert_eq!(doc.text, "# 已保存\n");
    let found = store.find(Some(&path)).expect("draft found");
    assert_eq!(found.text, draft.text);
    assert_ne!(found.text, doc.text, "恢复稿与磁盘稿有明确区分");
    assert_eq!(hash_of(&path), saved_hash, "nothing is overwritten before the choice");

    // 选择恢复：编辑器拿到草稿文本并处于未保存状态；磁盘仍是已保存版本。
    let restored = store.resolve(Some(&path), RestoreChoice::Restore).expect("resolve").expect("draft");
    doc.set_text(&restored.text);
    assert!(doc.is_dirty());
    assert_eq!(hash_of(&path), saved_hash);
    assert!(store.find(Some(&path)).is_some(), "restoring keeps the draft until it is saved or discarded");

    // 显式保存后，磁盘才是恢复的内容。
    assert_eq!(doc.save(), SaveResult::Saved(path.clone()));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "# 已保存\n# 未保存的修改\n");

    // 丢弃：草稿删除，磁盘保持。
    store.write(&draft).expect("write draft again");
    assert_eq!(store.resolve(Some(&path), RestoreChoice::Discard).expect("discard"), None);
    assert!(!store.find(Some(&path)).is_some());
    assert_eq!(store.discard(Some(&path)).expect("discard twice"), false);

    // 未命名稿的草稿按固定键存放，与有路径的稿互不串扰。
    let untitled = Draft { path: None, text: "# 未命名\n".into(), ..draft.clone() };
    store.write(&untitled).expect("untitled draft");
    assert!(store.find(None).is_some());
    assert!(store.find(Some(&path)).is_none());
}
