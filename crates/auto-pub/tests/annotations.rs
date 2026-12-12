use auto_pub::annotations::{Filter, Kind, Notebook};
use std::{
    fs,
    ops::Range,
    path::{Path, PathBuf},
};
const TEXT: &str = include_str!("../../../tests/fixtures/annotations.ad");
const QUOTE: &str = "风速保持稳定。";
fn second(text: &str) -> Range<usize> {
    let start = text.rfind(QUOTE).unwrap();
    start..start + QUOTE.len()
}
fn setup() -> (tempfile::TempDir, PathBuf, PathBuf, Notebook) {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("文章.ad");
    fs::write(&file, TEXT).unwrap();
    let data = temp.path().join("notes");
    let notes = Notebook::open(&data, &file, TEXT).unwrap();
    (temp, file, data, notes)
}
fn json(root: &Path) -> PathBuf {
    fs::read_dir(root)
        .unwrap()
        .filter_map(Result::ok)
        .map(|f| f.path())
        .find(|p| p.extension().is_some_and(|e| e == "json"))
        .unwrap()
}

#[test]
fn offline_create_edit_filter_resolve_reopen_and_remove() {
    let (_temp, file, data, mut store) = setup();
    let doc = store.add(Kind::Document, "整稿", TEXT, None).unwrap();
    let comment = store
        .add(Kind::Comment, "PRIVATE_SENTINEL", TEXT, Some(second(TEXT)))
        .unwrap();
    let range = TEXT.find("午后").unwrap()..TEXT.find("[^a]").unwrap();
    let mark = store.add(Kind::Highlight, "", TEXT, Some(range)).unwrap();
    assert_eq!(store.all().len(), 3);
    assert!(store.add(Kind::Highlight, "", TEXT, Some(1..1)).is_err());
    assert!(store
        .add(Kind::Highlight, "", TEXT, Some(105..106))
        .is_err());
    store.persist(TEXT).unwrap();
    drop(store);
    let mut store = Notebook::open(&data, &file, TEXT).unwrap();
    assert_eq!(
        store.get(comment).unwrap().anchor.as_ref().unwrap().range(),
        Some(second(TEXT))
    );
    store.resolve(comment, true).unwrap();
    store.update(doc, "整稿更新").unwrap();
    store.remove(mark).unwrap();
    store.persist(TEXT).unwrap();
    let mut reopened = Notebook::open(&data, &file, TEXT).unwrap();
    assert!(reopened.get(comment).unwrap().matches(Filter::Resolved));
    assert_eq!(reopened.get(doc).unwrap().body, "整稿更新");
    assert!(reopened.get(mark).is_none());
    reopened.resolve(comment, false).unwrap();
    assert!(reopened.get(comment).unwrap().matches(Filter::Open));
    assert!(reopened.add(Kind::Document, "后续", TEXT, None).unwrap() > mark);
    assert_eq!(fs::read_to_string(file).unwrap(), TEXT);
}

#[test]
fn remap_movement_rewrite_delete_undo_ambiguous_and_reconnect() {
    let (_temp, file, data, mut notes) = setup();
    let id = notes
        .add(Kind::Comment, "第二处", TEXT, Some(second(TEXT)))
        .unwrap();
    let before = format!("新增🙂\n\n{TEXT}");
    notes.remap(TEXT, &before);
    let range = |n: &Notebook| n.get(id).unwrap().anchor.as_ref().unwrap().range();
    assert_eq!(range(&notes), Some(second(&before)));
    let line = TEXT.lines().find(|l| l.starts_with("午后")).unwrap();
    let moved = format!("{line}\n\n{}", before.replace(line, ""));
    notes.remap(&before, &moved);
    assert_eq!(range(&notes).unwrap().start, moved.find(QUOTE).unwrap());
    for altered in [
        moved.replacen(QUOTE, "风速变化。", 1),
        moved.replacen(QUOTE, "", 1),
        moved.replacen(line, "", 1),
        format!("{moved}\n{line}\n"),
    ] {
        notes.remap(&moved, &altered);
        assert!(notes.get(id).unwrap().matches(Filter::Lost));
        assert_eq!(notes.get(id).unwrap().anchor.as_ref().unwrap().quote, QUOTE);
        notes.remap(&altered, &moved);
        assert_eq!(range(&notes).unwrap().start, moved.find(QUOTE).unwrap());
    }
    let duplicate = format!("{moved}\n{line}\n");
    notes.remap(&moved, &duplicate);
    notes.reconnect(id, &duplicate, second(&duplicate)).unwrap();
    fs::write(&file, &duplicate).unwrap();
    notes.persist(&duplicate).unwrap();
    let reopened = Notebook::open(&data, &file, &duplicate).unwrap();
    assert_eq!(range(&reopened), Some(second(&duplicate)));
}

#[test]
fn same_name_replacement_and_save_as_are_separate() {
    let (_temp, file, data, mut notes) = setup();
    notes.add(Kind::Document, "私人", TEXT, None).unwrap();
    notes.persist(TEXT).unwrap();
    let other = file.with_file_name("另存.ad");
    fs::copy(&file, &other).unwrap();
    assert!(Notebook::open(&data, &other, TEXT)
        .unwrap()
        .all()
        .is_empty());
    fs::write(&file, "新稿").unwrap();
    let mut replacement = Notebook::open(&data, &file, "新稿").unwrap();
    assert!(replacement.all().is_empty());
    replacement
        .add(Kind::Document, "新笔记", "新稿", None)
        .unwrap();
    replacement.persist("新稿").unwrap();
    fs::write(&file, TEXT).unwrap();
    assert_eq!(
        Notebook::open(&data, &file, TEXT).unwrap().all()[0].body,
        "私人"
    );
}

#[test]
fn write_failure_retries_conflicts_preserve_disk_and_corruption_recovers_backup() {
    let (_temp, file, data, mut store) = setup();
    fs::write(&data, "blocked").unwrap();
    let id = store.add(Kind::Document, "第一稿", TEXT, None).unwrap();
    assert!(store.persist(TEXT).is_err() && store.dirty);
    fs::remove_file(&data).unwrap();
    store.persist(TEXT).unwrap();
    let mut stale = Notebook::open(&data, &file, TEXT).unwrap();
    store.update(id, "第二稿").unwrap();
    store.persist(TEXT).unwrap();
    stale.update(id, "另一个窗口").unwrap();
    assert!(stale.persist(TEXT).is_err() && stale.dirty);
    assert_eq!(stale.get(id).unwrap().body, "另一个窗口");
    assert_eq!(
        Notebook::open(&data, &file, TEXT)
            .unwrap()
            .get(id)
            .unwrap()
            .body,
        "第二稿"
    );
    fs::write(json(&data), b"{").unwrap();
    let mut restored = Notebook::open(&data, &file, TEXT).unwrap();
    assert!(restored.recovered && restored.dirty);
    assert_eq!(restored.get(id).unwrap().body, "第一稿");
    restored.persist(TEXT).unwrap();
    assert!(!restored.recovered && !restored.dirty);
}
