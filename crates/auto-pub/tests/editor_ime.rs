//! 编辑器核心的输入法契约：合成（preedit）期间正文不变，提交（commit）作为
//! 一次编辑进入正文。AutoUI 的 iced 适配层把系统的 IME 事件原样转成这些
//! `EditorInput`，所以这里验证的正是原生窗口实际走的代码路径。
//! PLAN-001 N-03 的机器可复核部分；真实输入法的人工合成见 001 结果文档。

use auto_ui_runtime::ui::code_editor::{
    self as ce, CodeEditorConfig, EditorInput, EditorKey, EditorModifiers, NullClipboard,
};

const NONE: EditorModifiers = EditorModifiers { shift: false, control: false, alt: false, logo: false };
const CTRL: EditorModifiers = EditorModifiers { shift: false, control: true, alt: false, logo: false };

/// 每个用例用自己的编辑器实例（注册表按 key 存放，用例并行运行）。
struct Editor(String);

impl Editor {
    fn new(key: &str) -> Self {
        ce::ensure_font_system_call();
        let key = ce::storage_key(key);
        Self::core(&key).set_focused(true);
        Self(key)
    }

    fn core(key: &str) -> &'static ce::CodeEditorCore {
        ce::code_editor(key, &CodeEditorConfig { lang: "none".into(), ..Default::default() })
    }

    /// 载入正文并把光标移到末尾。
    fn start_with(&self, source: &str) {
        // 先取实例再进字体系统闭包：闭包内再查注册表会与字体系统锁重入。
        let core = Self::core(&self.0);
        ce::with_font_system(|fs| core.set_text(source, fs));
        self.feed(EditorInput::KeyPressed { key: EditorKey::End, text: None, modifiers: NONE });
    }

    /// 投递一条输入，返回（正文是否变化，当前合成串）。
    fn feed(&self, input: EditorInput) -> (bool, Option<String>) {
        let core = Self::core(&self.0);
        let mut clipboard = NullClipboard;
        let output = ce::with_font_system(|fs| core.handle_input(fs, input, &mut clipboard));
        (output.text_changed, core.preedit())
    }

    fn ctrl(&self, key: char) {
        self.feed(EditorInput::KeyPressed { key: EditorKey::Char(key), text: None, modifiers: CTRL });
    }

    fn text(&self) -> String {
        Self::core(&self.0).text()
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        ce::code_editor_dispose(&self.0);
    }
}

#[test]
fn preedit_keeps_text_and_commit_inserts_once() {
    let editor = Editor::new("autopub-ime-case-a");
    editor.start_with("正文。");
    let before = editor.text();

    assert_eq!(editor.feed(EditorInput::ImeOpened), (false, None));
    assert_eq!(editor.feed(EditorInput::ImePreedit("zhong".into())), (false, Some("zhong".into())));
    // 合成期间的原始字符键不得双重插入（无 text 载荷的回退臂有合成期守卫）。
    let (changed, preedit) = editor.feed(EditorInput::KeyPressed { key: EditorKey::Char('z'), text: None, modifiers: NONE });
    assert!(!changed, "raw key during composition must not change text");
    assert_eq!(preedit.as_deref(), Some("zhong"), "composition string survives the raw key");
    assert_eq!(editor.text(), before, "composition must not touch the buffer");
    assert_eq!(editor.feed(EditorInput::ImePreedit("中".into())), (false, Some("中".into())));
    assert_eq!(editor.text(), before, "composition must not touch the buffer");

    let (changed, preedit) = editor.feed(EditorInput::ImeCommit("中文".into()));
    assert!(changed, "commit is a typed edit");
    assert_eq!(preedit, None);
    assert_eq!(editor.text(), format!("{before}中文"));
    assert_eq!(editor.feed(EditorInput::ImeClosed), (false, None));
    assert_eq!(editor.text(), format!("{before}中文"), "closing must not insert again");

    let (changed, _) = editor.feed(EditorInput::KeyPressed { key: EditorKey::Char('a'), text: Some("a".into()), modifiers: NONE });
    assert!(changed, "typing resumes after composition ends");
    assert_eq!(editor.text(), format!("{before}中文a"));

    editor.ctrl('z');
    assert_eq!(editor.text(), format!("{before}中文"), "one undo removes only the typed character");
}

#[test]
fn ime_commit_undo_preserves_preceding_newline() {
    let editor = Editor::new("autopub-ime-case-b");
    editor.start_with("标题");
    editor.feed(EditorInput::KeyPressed { key: EditorKey::Enter, text: None, modifiers: NONE });
    assert_eq!(editor.text(), "标题\n");
    assert!(editor.feed(EditorInput::ImeCommit("中文".into())).0);
    assert_eq!(editor.text(), "标题\n中文");
    editor.ctrl('z');
    assert_eq!(editor.text(), "标题\n");
    editor.ctrl('y');
    assert_eq!(editor.text(), "标题\n中文");
}

#[test]
fn ime_commit_should_be_undoable() {
    let editor = Editor::new("autopub-ime-case-c");
    editor.start_with("abc");
    assert!(editor.feed(EditorInput::ImeCommit("中".into())).0);
    assert!(editor.feed(EditorInput::ImeCommit("文稿".into())).0);
    assert_eq!(editor.text(), "abc中文稿");
    editor.ctrl('z');
    assert_eq!(editor.text(), "abc中");
    editor.ctrl('z');
    assert_eq!(editor.text(), "abc");
    editor.ctrl('y');
    assert_eq!(editor.text(), "abc中");
    editor.ctrl('y');
    assert_eq!(editor.text(), "abc中文稿");
}

#[test]
fn ime_commit_undo_restores_replaced_selection() {
    let editor = Editor::new("autopub-ime-case-d");
    editor.start_with("原稿\n原文");
    editor.ctrl('a');
    let original_selection = ce::code_editor_selection(&editor.0).expect("selected source");
    assert!(editor.feed(EditorInput::ImeCommit("新稿".into())).0);
    assert_eq!(editor.text(), "新稿");
    assert!(ce::code_editor_selection(&editor.0).is_none());
    editor.ctrl('z');
    assert_eq!(editor.text(), "原稿\n原文");
    assert_eq!(ce::code_editor_selection(&editor.0), Some(original_selection));
    editor.ctrl('y');
    assert_eq!(editor.text(), "新稿");
    assert!(ce::code_editor_selection(&editor.0).is_none());
}
