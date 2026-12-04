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
struct Editor(&'static str);

impl Editor {
    fn new(key: &'static str) -> Self {
        ce::ensure_font_system_call();
        Self::core(key).set_focused(true);
        Self(key)
    }

    fn core(key: &str) -> &'static ce::CodeEditorCore {
        ce::code_editor(key, &CodeEditorConfig { lang: "none".into(), ..Default::default() })
    }

    /// 载入正文并把光标移到末尾。
    fn start_with(&self, source: &str) {
        // 先取实例再进字体系统闭包：闭包内再查注册表会与字体系统锁重入。
        let core = Self::core(self.0);
        ce::with_font_system(|fs| core.set_text(source, fs));
        self.feed(EditorInput::KeyPressed { key: EditorKey::End, text: None, modifiers: NONE });
    }

    /// 投递一条输入，返回（正文是否变化，当前合成串）。
    fn feed(&self, input: EditorInput) -> (bool, Option<String>) {
        let core = Self::core(self.0);
        let mut clipboard = NullClipboard;
        let output = ce::with_font_system(|fs| core.handle_input(fs, input, &mut clipboard));
        (output.text_changed, core.preedit())
    }

    fn ctrl_z(&self) {
        self.feed(EditorInput::KeyPressed { key: EditorKey::Char('z'), text: None, modifiers: CTRL });
    }

    fn text(&self) -> String {
        Self::core(self.0).text()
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

    // 撤销能回到键入前的正文（提交文本本身的撤销见下方 G-02 用例）。
    let mut steps = 0;
    while editor.text() != format!("{before}中文") && steps < 8 {
        editor.ctrl_z();
        steps += 1;
    }
    assert_eq!(editor.text(), format!("{before}中文"), "undo removes the typed character (took {steps})");
    ce::code_editor_dispose("autopub-ime-case-a");
}

/// 观察到的当前行为（PLAN-001 缺口 G-02，交 AutoUI）：输入法提交的文本不在
/// 撤销历史里——提交后按 Ctrl+Z 没有任何效果，提交文本无法用撤销移除。
#[test]
fn ime_commit_is_not_undoable_current_behaviour() {
    let editor = Editor::new("autopub-ime-case-b");
    editor.start_with("abc");
    assert_eq!(editor.text(), "abc", "text loaded before the commit");
    assert!(editor.feed(EditorInput::ImeCommit("中".into())).0);
    assert_eq!(editor.text(), "abc中");
    editor.ctrl_z();
    assert_eq!(editor.text(), "abc中", "Ctrl+Z does not undo an IME commit");
    ce::code_editor_dispose("autopub-ime-case-b");
}

/// 期望行为（G-02 修复后去掉 ignore）：Ctrl+Z 撤销一次输入法提交。
#[test]
#[ignore = "G-02: IME commits are missing from the editor undo history (auto-ui code_editor/core/mod.rs ImeCommit arm)"]
fn ime_commit_should_be_undoable() {
    let editor = Editor::new("autopub-ime-case-c");
    editor.start_with("abc");
    assert!(editor.feed(EditorInput::ImeCommit("中".into())).0);
    assert_eq!(editor.text(), "abc中");
    editor.ctrl_z();
    assert_eq!(editor.text(), "abc");
}
