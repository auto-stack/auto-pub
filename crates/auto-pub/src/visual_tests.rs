use super::*;
use auto_ui_runtime::ui::autodown_editor::DocInput;
use auto_ui_runtime::ui::code_editor::core::EditorClipboard;
// Native selection copy uses a private clipboard; never read or overwrite
// the user's clipboard when invoking a formatting command.
#[derive(Default)]
struct Selection(Option<String>);
impl EditorClipboard for Selection {
    fn read(&mut self) -> Option<String> {
        self.0.clone()
    }
    fn write(&mut self, text: &str) {
        self.0 = Some(text.to_owned());
    }
}

use auto_ui_runtime::ui::autodown_editor::SelAnchor;
use auto_ui_runtime::ui::code_editor::{core::EditorButton, theme::Rgba};

fn open_visual(app: &mut App) {
    app.push_editor_text();
    if !app.writing.visual {
        app.on(Msg::SwitchEditor);
    }
    assert!(app.writing.visual);
}

fn focus_block(app: &mut App, block: usize) {
    let editor = autodown_editor(&app.writing.key());
    with_font_system(|fs| {
        editor.render_frame(
            fs,
            460.,
            Rgba {
                r: 0.,
                g: 0.,
                b: 0.,
                a: 1.,
            },
            None,
        );
        let rect = editor.block_rects()[block];
        let (x, y, button) = (rect.x + 1., rect.y + 4., EditorButton::Left);
        editor.handle_input(
            fs,
            DocInput::MousePressed { button, x, y },
            &mut NullClipboard,
        );
        editor.handle_input(
            fs,
            DocInput::MouseReleased { button, x, y },
            &mut NullClipboard,
        );
        assert_eq!(editor.focused_block(), Some(block));
    });
}

fn type_key(app: &mut App, key: EditorKey) {
    let epoch = app.writing.epoch;
    let editor = autodown_editor(&app.writing.key());
    let out = with_font_system(|fs| {
        editor.handle_input(
            fs,
            DocInput::KeyPressed {
                key,
                text: None,
                modifiers: EditorModifiers::none(),
            },
            &mut NullClipboard,
        )
    });
    if out.text_changed {
        app.on(Msg::EditorChanged(epoch));
    }
    assert!(app.writing.visual);
}

#[test]
fn palette_keyboard_and_native_selection_survive_history_and_reopen() {
    use palette::Style;
    let _lock = EDITOR.lock().unwrap_or_else(|e| e.into_inner());
    let path = tempfile::tempdir().unwrap();
    let file = path.path().join("colors.ad");
    let mut app = App::default();
    let text = "---\ntitle: 文稿\n---\n\n甲**研究🙂**[说明](doc/read)甲\n";
    std::fs::write(&file, text).unwrap();
    app.doc = DocumentState::open(&file).unwrap();
    open_visual(&mut app);
    focus_block(&mut app, 0);
    let editor = autodown_editor(&app.writing.key());
    assert!(editor.focus_text_range(0, 3, 13));
    assert!(app.palette_key(0x48, 3));
    assert!(app.palette_key(0x27, 0));
    assert!(app.palette_key(0x1b, 0));
    assert_eq!(app.doc.text, text);
    let rev = app.doc.revision;
    assert!(app.palette_key(0x48, 3));
    assert!(app.palette_key(0x0d, 0));
    assert_eq!(app.doc.revision, rev + 1);
    assert!(app.palette_key(0x48, 3));
    assert!(app.palette_key(0x28, 0));
    assert!(app.palette_key(0x0d, 0));
    assert_eq!(
        app.doc.text,
        text.replace("**研究🙂**", "==**研究🙂**=={fg=red bg=yellow}")
    );
    let both = app.doc.text.clone();
    app.on(Msg::InlineStyle(Style::Ink("")));
    assert_eq!(app.doc.text, both.replace("fg=red ", ""));
    app.on(Msg::InlineStyle(Style::Paper("")));
    assert_eq!(app.doc.text, text);
    app.history_step(false);
    assert_eq!(app.doc.text, both.replace("fg=red ", ""));
    app.history_step(false);
    assert_eq!(app.doc.text, both);
    app.history_step(true);
    app.history_step(false);
    assert!(editor.focus_text_range(0, 13, 19));
    app.on(Msg::InlineStyle(Style::Paper("blue")));
    let saved = both.replace("[说明](doc/read)", "==[说明](doc/read)=={bg=blue}");
    assert_eq!(app.doc.text, saved);
    app.on(Msg::SwitchEditor);
    assert!(matches!(app.doc.save(), SaveResult::Saved(_)));
    app.doc = DocumentState::open(&file).unwrap();
    open_visual(&mut app);
    assert_eq!(app.doc.text, saved);
    assert_eq!(std::fs::read_to_string(file).unwrap(), saved);
}

#[test]
fn palette_fixture_edits_middle_run_and_keeps_code_language_separate() {
    use palette::Style;
    let _lock = EDITOR.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = App::default();
    let fixture = include_str!("../../../tests/fixtures/color.ad").replace("\r\n", "\n");
    let original = format!("{fixture}\n```rust\nlet n = 3;\n```");
    app.doc.set_text(&original);
    open_visual(&mut app);
    focus_block(&mut app, 3);
    let editor = autodown_editor(&app.writing.key());
    let lo = "相同文字　".len();
    assert!(editor.focus_text_range(3, lo, lo + "相同文字".len()));
    for (ink, bg) in [("red", "blue"), ("green", "pink"), ("blue", "yellow")] {
        app.on(Msg::InlineStyle(Style::Ink(ink)));
        app.on(Msg::InlineStyle(Style::Paper(bg)));
        assert_eq!(
            app.doc.text,
            original.replace("fg=blue bg=yellow", &format!("fg={ink} bg={bg}"))
        );
    }
    app.on(Msg::InlineStyle(Style::Italic));
    assert_eq!(
        app.doc.text,
        original.replace("==相同文字==", "==*相同文字*==")
    );
    app.on(Msg::InlineStyle(Style::Italic));
    app.on(Msg::InlineStyle(Style::Underline));
    assert_eq!(
        app.doc.text,
        original.replace("==相同文字==", "==__相同文字__==")
    );
    app.on(Msg::InlineStyle(Style::Underline));
    app.on(Msg::SwitchEditor);
    let python = original.replace("```rust", "```python");
    app.apply_writing(python.clone());
    app.sync_source();
    app.on(Msg::SwitchEditor);
    focus_block(&mut app, 3);
    assert_eq!(app.doc.text, python);
    assert!(app.doc.text.starts_with(&fixture));
    assert!(editor.focus_text_range(3, lo, lo + "相同文字".len()));
    app.on(Msg::InlineStyle(Style::Ink("")));
    assert_eq!(
        app.doc.text,
        python.replace("fg=blue bg=yellow", "bg=yellow")
    );
}

#[test]
fn palette_rejects_cross_block_and_fence_without_partial_edits() {
    let _lock = EDITOR.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = App::default();
    let text = "正文\n\n```rust\nlet n = 3;\n```";
    app.doc.set_text(text);
    open_visual(&mut app);
    focus_block(&mut app, 0);
    let editor = autodown_editor(&app.writing.key());
    let rev = app.doc.revision;
    editor.set_doc_selection(
        SelAnchor {
            block: 0,
            offset: 0,
        },
        SelAnchor {
            block: 1,
            offset: 3,
        },
    );
    app.on(Msg::InlineStyle(palette::Style::Paper("pink")));
    assert!(app.notice.take().is_some());
    assert_eq!(app.doc.text, text);
    assert!(editor.focus_text_range(1, 0, 3));
    app.on(Msg::InlineStyle(palette::Style::Ink("red")));
    assert!(app.notice.is_some());
    assert_eq!(app.doc.text, text);
    assert_eq!(app.doc.revision, rev);
}

#[test]
fn slash_keyboard_inserts_four_block_kinds_and_undo_cancels_each() {
    let _lock = EDITOR.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = App::default();
    let initial = "正文";
    app.doc.set_text(initial);
    open_visual(&mut app);
    for (query, prefix) in [
        ("h1", "# "),
        ("bullet", "- "),
        ("callout", "$callout("),
        ("code", "```"),
    ] {
        focus_block(&mut app, 0);
        type_key(&mut app, EditorKey::Home);
        type_key(&mut app, EditorKey::Char('/'));
        type_key(&mut app, EditorKey::Escape);
        assert_eq!(app.doc.text, initial);
        for ch in format!("/{query}").chars() {
            type_key(&mut app, EditorKey::Char(ch));
        }
        type_key(&mut app, EditorKey::Enter);
        assert!(
            app.doc.text.starts_with(prefix),
            "{query}: {:?}",
            app.doc.text
        );
        assert!(app.doc.text.contains(initial));
        let root = autodown_core::markdown_parser::parse_blocks(&app.doc.text, true);
        use autodown_core::block_model::BlockType;
        assert_eq!(
            root.children[0].kind,
            match query {
                "callout" => BlockType::Callout,
                "code" => BlockType::Fence,
                "h1" => BlockType::Heading,
                "bullet" => BlockType::ListBlock,
                _ => unreachable!(),
            }
        );
        app.history_step(false);
        assert_eq!(app.doc.text, initial);
    }
}

#[test]
fn visual_is_the_default_and_source_is_one_switch_away() {
    let _lock = EDITOR.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = App::default();
    assert!(app.writing.visual());
    assert!(app.doc.text.is_empty());
    app.on(Msg::SwitchEditor);
    assert!(!app.writing.visual());
    assert!(!app.doc.is_dirty());
    app.on(Msg::SwitchEditor);
    assert!(app.writing.visual());
    assert_eq!(app.doc.revision, 0);
}

#[test]
fn hidden_target_opens_source_and_places_the_first_cursor() {
    let _lock = EDITOR.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = App::default();
    app.doc.set_text("# 说明\n\n[链接](hidden-target)");
    open_visual(&mut app);
    app.focus_source(2, 6);
    assert!(!app.writing.visual());
    assert_eq!(app.writing_cursor(), Some((2, 6, 0)));
    assert_eq!(
        code_editor::code_editor_text(EDITOR_KEY).as_deref(),
        Some(app.doc.text.as_str())
    );
}

#[test]
fn native_shift_selection_formats_only_the_focused_occurrence() {
    let _lock = EDITOR.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = App::default();
    app.doc.set_text("甲乙\n\n甲乙");
    open_visual(&mut app);
    focus_block(&mut app, 1);
    type_key(&mut app, EditorKey::Home);
    let editor = autodown_editor(&app.writing.key());
    with_font_system(|fs| {
        editor.handle_input(
            fs,
            DocInput::KeyPressed {
                key: EditorKey::Right,
                text: None,
                modifiers: EditorModifiers {
                    shift: true,
                    ..EditorModifiers::none()
                },
            },
            &mut NullClipboard,
        );
    });
    let range = app.writing_selection().expect("native selection");
    assert_eq!(
        (range.start.line, range.start.byte, range.end.byte),
        (2, 0, 3)
    );
    app.on(Msg::Bold);
    assert_eq!(app.doc.text, "甲乙\n\n**甲**乙");
    focus_block(&mut app, 1);
    editor.set_doc_selection(
        SelAnchor {
            block: 1,
            offset: 3,
        },
        SelAnchor {
            block: 1,
            offset: 0,
        },
    );
    app.on(Msg::Bold);
    assert_eq!(app.doc.text, "甲乙\n\n甲乙");
}

#[test]
fn jump_moves_the_editing_caret_after_unicode_and_middle_split() {
    let _lock = EDITOR.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = App::default();
    app.doc.set_text("段落一\n\n甲🙂乙");
    open_visual(&mut app);
    focus_block(&mut app, 0);
    app.focus_source(2, 2);
    assert_eq!(app.writing_cursor(), Some((2, 2, 0)));
    type_key(&mut app, EditorKey::Char('丙'));
    assert_eq!(app.doc.text, "段落一\n\n甲🙂丙乙");
    app.focus_source(0, 1);
    type_key(&mut app, EditorKey::Enter);
    assert_eq!(app.doc.text, "段\n\n落一\n\n甲🙂丙乙");
    let editor = autodown_editor(&app.writing.key());
    with_font_system(|fs| {
        editor.render_frame(
            fs,
            460.,
            Rgba {
                r: 0.,
                g: 0.,
                b: 0.,
                a: 1.,
            },
            None,
        );
    });
    app.query = "落一".into();
    assert!(app.visual_find_next());
    assert_eq!(app.writing_cursor(), Some((2, 0, 6)));
    type_key(&mut app, EditorKey::Char('新'));
    assert_eq!(app.doc.text, "段\n\n新\n\n甲🙂丙乙");
}

#[test]
fn new_manuscript_uses_native_heading_and_list_rules() {
    let _lock = EDITOR.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = App::default();
    app.doc = DocumentState::new_untitled();
    open_visual(&mut app);
    focus_block(&mut app, 0);
    for ch in "# 研究🙂方法".chars() {
        type_key(&mut app, EditorKey::Char(ch));
    }
    type_key(&mut app, EditorKey::Enter);
    for ch in "- 步骤".chars() {
        type_key(&mut app, EditorKey::Char(ch));
    }
    assert_eq!(app.doc.text, "# 研究🙂方法\n\n- 步骤");
    assert_eq!(app.editor_text, app.doc.text);
    assert!(app.doc.is_dirty());
}

// Real editor core, input and frame, without an OS window or publication process.
#[test]
fn native_ime_paste_and_selection() {
    let _lock = EDITOR.lock().unwrap_or_else(|e| e.into_inner());
    let mut app = App::default();
    let initial = "# 标题\n\n方法\n\n- 第一项\n";
    app.doc.set_text(initial);
    open_visual(&mut app);
    let epoch = app.writing.epoch;
    let editor = autodown_editor(&app.writing.key());
    let mut clip = Selection::default();
    let ink = Rgba {
        r: 0.1,
        g: 0.1,
        b: 0.1,
        a: 1.,
    };
    with_font_system(|fs| {
        editor.render_frame(fs, 460., ink, None);
        let rects = editor.block_rects();
        assert_eq!(rects.len(), 3);
        let button = EditorButton::Left;
        let (x, y) = (rects[1].x + 1., rects[1].y + 5.);
        editor.handle_input(fs, DocInput::MousePressed { button, x, y }, &mut clip);
        editor.handle_input(fs, DocInput::MouseReleased { button, x, y }, &mut clip);
        assert_eq!(editor.focused_block(), Some(1));
        editor.handle_input(
            fs,
            DocInput::KeyPressed {
                key: EditorKey::Home,
                text: None,
                modifiers: EditorModifiers::none(),
            },
            &mut clip,
        );
        let out = editor.handle_input(fs, DocInput::ImePreedit("yanjiu".into()), &mut clip);
        assert!(!out.text_changed);
        assert!(
            editor
                .handle_input(fs, DocInput::ImeCommit("研究🙂".into()), &mut clip)
                .text_changed
        );
    });
    let rev = app.doc.revision;
    app.on(Msg::EditorChanged(epoch));
    app.on(Msg::EditorChanged(epoch));
    assert_eq!(app.doc.revision, rev + 1);
    assert_eq!(app.doc.text, initial.replace("方法", "研究🙂方法"));
    editor.set_doc_selection(
        SelAnchor {
            block: 0,
            offset: 0,
        },
        SelAnchor {
            block: 1,
            offset: 6,
        },
    );
    with_font_system(|fs| {
        let frame = editor.render_frame(fs, 460., ink, None);
        assert!(frame.list.selection.len() >= 2);
        editor.set_doc_selection(
            SelAnchor {
                block: 1,
                offset: 0,
            },
            SelAnchor {
                block: 1,
                offset: 6,
            },
        );
    });
    app.on(Msg::Bold);
    assert!(app.doc.text.contains("**研究**🙂方法"));
    app.history_step(false);
    assert!(app.doc.text.contains("研究🙂方法"));
    app.history_step(true);
    assert!(app.doc.text.contains("**研究**🙂方法"));
    let editor = autodown_editor(&app.writing.key());
    with_font_system(|fs| {
        editor.render_frame(fs, 460., ink, None);
        let rect = editor.block_rects()[0];
        let (x, y, button) = (rect.x + 1., rect.y + 4., EditorButton::Left);
        editor.handle_input(fs, DocInput::MousePressed { button, x, y }, &mut clip);
        editor.handle_input(fs, DocInput::MouseReleased { button, x, y }, &mut clip);
        clip.0 = Some("粘贴".to_owned());
        assert!(
            editor
                .handle_input(
                    fs,
                    DocInput::KeyPressed {
                        key: EditorKey::Char('v'),
                        text: None,
                        modifiers: EditorModifiers {
                            control: true,
                            ..EditorModifiers::none()
                        }
                    },
                    &mut clip
                )
                .text_changed
        );
    });
    app.on(Msg::EditorChanged(app.writing.epoch));
    assert_eq!(app.doc.text.matches("粘贴").count(), 1);
    app.history_step(false);
    assert!(app.doc.text.contains("**研究**🙂方法"));
    app.on(Msg::SwitchEditor);
    app.history_step(false);
    assert_eq!(app.doc.text, initial.replace("方法", "研究🙂方法"));
    app.history_step(false);
    assert_eq!(app.doc.text, initial);
}

#[test]
fn mode_switch_preserves_extensions_and_rejects_old_updates() {
    let _lock = EDITOR.lock().unwrap_or_else(|e| e.into_inner());
    let source = include_str!("../../../tests/fixtures/editor-roundtrip.ad").replace("\r\n", "\n");
    let mut app = App::default();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("roundtrip.ad");
    let disk = source.replace('\n', "\r\n");
    std::fs::write(&path, &disk).unwrap();
    app.doc = DocumentState::open(&path).unwrap();
    open_visual(&mut app);
    let rev = app.doc.revision;
    for _ in 0..3 {
        assert!(app.writing.visual());
        app.on(Msg::SwitchEditor);
        assert!(!app.writing.visual());
        assert_eq!(app.doc.revision, rev);
        assert_eq!(app.editor_text, source);
        assert!(!app.doc.is_dirty());
        assert_eq!(std::fs::read(&path).unwrap(), disk.as_bytes());
        app.on(Msg::SwitchEditor);
    }
    focus_block(&mut app, 1);
    type_key(&mut app, EditorKey::Home);
    type_key(&mut app, EditorKey::Char('新'));
    let edited = source.replace("可编辑段落。", "新可编辑段落。");
    assert_eq!(app.doc.text, edited);
    app.on(Msg::SwitchEditor);
    app.history_step(false);
    assert_eq!(app.doc.text, source);
    assert!(!app.doc.is_dirty());
    app.history_step(true);
    assert_eq!(app.doc.text, edited);
    assert!(matches!(app.doc.save(), SaveResult::Saved(_)));
    assert_eq!(
        std::fs::read(&path).unwrap(),
        edited.replace('\n', "\r\n").as_bytes()
    );
    app.doc = DocumentState::open(&path).unwrap();
    assert_eq!(app.doc.text, edited);
    open_visual(&mut app);
    let stale = app.writing.epoch;
    app.doc.set_text("另稿");
    app.push_editor_text();
    app.on(Msg::EditorChanged(stale));
    assert_eq!(app.doc.text, "另稿");
    assert_eq!(app.editor_text, app.doc.text);
}
