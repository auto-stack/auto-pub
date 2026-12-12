//! Adapter for the AutoDown editor used by the native projection. The editor
//! emits a *projection* (e.g. no inline delimiters). Never save it as source.
use super::*;
use auto_ui_runtime::ui::autodown_editor::{autodown_editor, autodown_editor_dispose, DocInput};
use auto_ui_runtime::ui::code_editor::core::{with_font_system, EditorClipboard};
#[path = "source_edit.rs"]
mod source_edit;
use auto_ui_runtime::ui::autodown_editor::SelAnchor;
use source_edit::{body_start, source_range, splice, unique, History, LeafMap};

#[derive(Default)]
pub(super) struct Writing {
    epoch: u64,
    visual: bool,
    seed: String,
    projection: String,
    body: usize,
    history: History,
    shared_history: bool,
    pub(super) composing: bool,
    map: std::sync::OnceLock<LeafMap>,
    pub(super) scroll: f32,
    jump: Option<(usize, usize)>,
    last_find: Option<(String, usize)>,
}

static NEXT: AtomicU64 = AtomicU64::new(1);

impl Writing {
    pub fn visual(&self) -> bool {
        self.visual
    }
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
    pub fn seed(&self) -> &str {
        &self.seed
    }
    pub fn key(&self) -> String {
        format!("autopub-writing-{}", self.epoch)
    }

    pub fn reset(&mut self, source: &str) {
        self.history = History::default();
        self.shared_history = self.visual;
        self.composing = false;
        self.mount(source, self.visual);
    }

    fn mount(&mut self, source: &str, visual: bool) {
        self.map.take();
        self.jump = None;
        self.last_find = None;
        self.scroll = 0.;
        if self.visual {
            autodown_editor_dispose(&self.key());
        }
        self.epoch = NEXT.fetch_add(1, Ordering::Relaxed);
        self.visual = visual;
        self.body = body_start(source);
        self.seed.clear();
        self.projection.clear();
        if visual {
            self.shared_history = true;
            self.seed.push_str(&source[self.body..]);
            let editor = autodown_editor(&self.key());
            code_editor::ensure_font_system_call();
            // Initial sync skips an empty value. Even an empty document needs
            // a paragraph to receive pointer, keyboard and IME input.
            with_font_system(|fs| editor.rebuild(&self.seed, fs));
            self.projection = editor.emit_document();
        }
    }

    fn changed(&mut self, source: &str) -> Result<Option<String>, ()> {
        let current = autodown_editor(&self.key()).emit_document();
        if current == self.projection {
            return Ok(None);
        }
        let (old, inserted) = splice(&self.projection, &current);
        let target = source_range(&source[self.body..], &self.projection, old).ok_or(())?;
        let mut updated = source.to_owned();
        updated.replace_range(self.body + target.start..self.body + target.end, inserted);
        self.projection = current;
        Ok(Some(updated))
    }
}

impl Drop for Writing {
    fn drop(&mut self) {
        if self.visual {
            autodown_editor_dispose(&self.key());
        }
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use auto_ui_runtime::ui::autodown_editor::SelAnchor;
    use auto_ui_runtime::ui::code_editor::{core::EditorButton, theme::Rgba};

    // Real editor core, input and frame, without an OS window or publication process.
    #[test]
    fn native_ime_paste_and_selection() {
        let mut app = App::default();
        let initial = "# 标题\n\n方法\n\n- 第一项\n";
        app.doc.set_text(initial);
        app.push_editor_text();
        app.on(Msg::SwitchEditor);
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
        let source =
            include_str!("../../../tests/fixtures/editor-roundtrip.ad").replace("\r\n", "\n");
        let mut app = App::default();
        app.doc.set_text(&source);
        app.push_editor_text();
        let rev = app.doc.revision;
        for _ in 0..3 {
            app.on(Msg::SwitchEditor);
            assert!(app.writing.visual());
            app.on(Msg::SwitchEditor);
            assert!(!app.writing.visual());
            assert_eq!(app.doc.revision, rev);
            assert_eq!(app.editor_text, source);
        }
        app.on(Msg::SwitchEditor);
        let stale = app.writing.epoch;
        app.doc.set_text("另稿");
        app.push_editor_text();
        app.on(Msg::EditorChanged(stale));
        assert_eq!(app.doc.text, "另稿");
        assert_eq!(app.editor_text, app.doc.text);
    }
}

impl App {
    pub(super) fn writing_history_active(&self) -> bool {
        self.writing.shared_history
            && !self.writing.composing
            && !self.is_export_open()
            && self.notice.is_none()
            && !self.workspace_layout
            && !self.find_open
            && !(self.was_narrow && self.narrow_preview)
    }

    pub(super) fn history_step(&mut self, redo: bool) {
        if let Some((text, caret)) = self.writing.history.step(&self.doc.text, redo) {
            let pos = line_col(&text, text[..caret].encode_utf16().count());
            self.commit_writing(text);
            self.writing.mount(&self.doc.text, self.writing.visual);
            if !self.writing.visual {
                self.sync_source();
                code_editor::code_editor_set_cursor(EDITOR_KEY, pos.0, pos.1);
            }
            self.age_dirty = true;
            self.record(
                "editor.history",
                json!({"redo":redo,"revision":self.doc.revision}),
            );
        }
    }

    // set_text's normal external echo guard cannot distinguish an undo
    // to the last external value from a delayed re-render of that value.
    fn sync_source(&self) {
        if code_editor::code_editor_text(EDITOR_KEY).as_deref() != Some(&self.doc.text) {
            code_editor::code_editor_with(EDITOR_KEY, |core| {
                with_font_system(|fs| core.set_text(&self.doc.text, fs));
            });
        }
    }

    fn apply_writing(&mut self, text: String) {
        if self.editor_text == text {
            return;
        }
        self.writing.history.record(&self.editor_text, &text);
        self.commit_writing(text);
    }

    fn commit_writing(&mut self, text: String) {
        self.writing.map.take();
        self.writing.last_find = None;
        self.writing.jump = None;
        self.doc.set_text(&text);
        self.preview.edit(&text);
        self.draft_dirty = true;
        self.editor_text = text;
    }

    pub(super) fn editor_changed(&mut self, epoch: u64) {
        if epoch != self.writing.epoch {
            return;
        }
        if !self.writing.visual {
            if let Some(text) = code_editor::code_editor_text(EDITOR_KEY) {
                self.apply_writing(text);
            }
            return;
        }
        match self.writing.changed(&self.doc.text) {
            Ok(Some(text)) => self.apply_writing(text),
            Ok(None) => (),
            Err(()) => {
                self.writing.mount(&self.doc.text, false);
                self.sync_source();
                self.notice(
                    "editor",
                    "选区涉及无法安全回写的标记。本次修改未应用，已保留原稿并转到源码。",
                    vec![("知道了", Action::Cancel)],
                );
            }
        }
    }

    pub(super) fn switch_editor(&mut self) {
        if self.writing.composing {
            return;
        }
        let visual = !self.writing.visual;
        let cursor = self.writing_cursor();
        if !visual {
            self.editor_changed(self.writing.epoch);
            if !self.writing.visual {
                return;
            }
            self.sync_source();
        }
        self.writing.mount(&self.doc.text, visual);
        if let Some((line, col, _)) = cursor {
            if visual {
                // Source mode can have a cursor inside YAML or a separator.
                // An explicit switch must still open the visible document.
                let start = self
                    .doc
                    .text
                    .split_inclusive('\n')
                    .take(line)
                    .map(str::len)
                    .sum::<usize>();
                let at = start
                    + self.doc.text[start..]
                        .chars()
                        .take_while(|c| *c != '\n')
                        .take(col)
                        .map(char::len_utf8)
                        .sum::<usize>();
                self.writing.jump = self
                    .leaf_map()
                    .locate(&self.doc.text, at)
                    .or_else(|| self.leaf_map().locate(&self.doc.text, self.writing.body));
            } else {
                self.focus_source(line, col);
            }
        }
        self.record(
            "editor.mode",
            json!({"visual":visual,"epoch":self.writing.epoch,"revision":self.doc.revision}),
        );
    }

    fn leaf_map(&self) -> &LeafMap {
        self.writing
            .map
            .get_or_init(|| LeafMap::build(&self.doc.text))
    }

    pub(super) fn writing_cursor(&self) -> Option<(usize, usize, usize)> {
        if !self.writing.visual {
            return code_editor::code_editor_cursor(EDITOR_KEY);
        }
        let editor = autodown_editor(&self.writing.key());
        let map = self.leaf_map();
        let (start, end) = if let Some((a, b)) = editor.doc_selection() {
            let a = map.position(a.block, a.offset)?;
            let b = map.position(b.block, b.offset)?;
            (a.min(b), a.max(b))
        } else {
            let block = editor.focused_block()?;
            let byte = map.leaves.get(block)?.first()?.1.start;
            (byte, byte)
        };
        let (line, col) = line_col(
            &self.doc.text,
            self.doc.text.get(..start)?.encode_utf16().count(),
        );
        Some((line, col, end - start))
    }

    pub(super) fn writing_selection(&self) -> Option<EditorRange> {
        if !self.writing.visual {
            return code_editor::code_editor_selection(EDITOR_KEY);
        }
        let (a, b) = autodown_editor(&self.writing.key()).doc_selection()?;
        let map = self.leaf_map();
        let a = map.position(a.block, a.offset)?;
        let b = map.position(b.block, b.offset)?;
        if a == b {
            return None;
        }
        Some(EditorRange {
            start: editor_position(&self.doc.text, a.min(b) as u64)?,
            end: editor_position(&self.doc.text, a.max(b) as u64)?,
        })
    }

    pub(super) fn focus_source(&mut self, line: usize, col: usize) {
        if self.writing.visual {
            let start = self
                .doc
                .text
                .split_inclusive('\n')
                .take(line)
                .map(str::len)
                .sum::<usize>();
            let byte = start
                + self.doc.text[start..]
                    .chars()
                    .take_while(|c| *c != '\n')
                    .take(col)
                    .map(char::len_utf8)
                    .sum::<usize>();
            if let Some((block, offset)) = self.leaf_map().locate(&self.doc.text, byte) {
                self.writing.jump = Some((block, offset));
                self.drive_visual_jump();
                return;
            }
            // Metadata or an opaque node can only be shown faithfully in source.
            self.writing.mount(&self.doc.text, false);
            self.sync_source();
        }
        let _ = code_editor::code_editor_with(EDITOR_KEY, |core| core.set_focused(true));
        code_editor::code_editor_set_cursor(EDITOR_KEY, line, col);
        self.follow_caret();
    }

    pub(super) fn drive_visual_jump(&mut self) {
        let Some((block, byte)) = self.writing.jump else {
            return;
        };
        let editor = autodown_editor(&self.writing.key());
        let rects = editor.block_rects();
        if rects.is_empty() {
            return;
        }
        self.writing.jump = None;
        if rects.len() != self.leaf_map().leaves.len() || block >= rects.len() {
            return;
        }
        let r = rects[block];
        if editor.slash_menu_visible() {
            return;
        }
        // Native hit testing owns wrapping and indentation. Move the caret to
        // the beginning of the requested visual block, then use byte anchors.
        with_font_system(|fs| {
            let button = code_editor::core::EditorButton::Left;
            let (x, y) = (r.x + 4., r.y + 5.);
            let mut clip = NullClipboard;
            editor.handle_input(
                fs,
                DocInput::ModifiersChanged(EditorModifiers::none()),
                &mut clip,
            );
            editor.handle_input(fs, DocInput::MousePressed { button, x, y }, &mut clip);
            editor.handle_input(fs, DocInput::MouseReleased { button, x, y }, &mut clip);
            editor.handle_input(
                fs,
                DocInput::KeyPressed {
                    key: EditorKey::Home,
                    text: None,
                    modifiers: EditorModifiers::none(),
                },
                &mut clip,
            );
        });
        if editor.focused_block() != Some(block) {
            return;
        }
        editor.set_anchor_block(block as i32);
        if byte > 0 {
            let pos = SelAnchor {
                block,
                offset: byte,
            };
            editor.set_doc_selection(pos, pos);
        }
        self.writing.scroll = (r.y - 48.).max(0.);
        self.age_dirty = true;
    }

    pub(super) fn visual_find_next(&mut self) -> bool {
        if self.query.is_empty() {
            return false;
        }
        let Ok(re) = regex::RegexBuilder::new(&self.query)
            .case_insensitive(true)
            .build()
        else {
            return false;
        };
        let start = self
            .writing
            .last_find
            .as_ref()
            .filter(|(q, _)| q == &self.query)
            .map_or(self.writing.body, |(_, pos)| *pos);
        let source = &self.doc.text;
        let Some(found) = re
            .find_at(source, start)
            .or_else(|| re.find_at(source, self.writing.body))
        else {
            return false;
        };
        if found.is_empty() {
            return false;
        }
        let map = self.leaf_map();
        let Some((i, lo)) = map.locate(source, found.start()) else {
            return false;
        };
        let Some((j, hi)) = map.locate(source, found.end()) else {
            return false;
        };
        self.writing.last_find = Some((self.query.clone(), found.end()));
        self.writing.jump = Some((i, lo));
        self.drive_visual_jump();
        autodown_editor(&self.writing.key()).set_doc_selection(
            SelAnchor {
                block: i,
                offset: lo,
            },
            SelAnchor {
                block: j,
                offset: hi,
            },
        );
        true
    }

    pub(super) fn bold_selection(&mut self) {
        if !self.writing.visual || self.writing.composing {
            return;
        }
        let editor = autodown_editor(&self.writing.key());
        let mut copied = Selection::default();
        with_font_system(|fs| {
            editor.handle_input(
                fs,
                DocInput::KeyPressed {
                    key: EditorKey::Char('c'),
                    text: None,
                    modifiers: EditorModifiers {
                        control: true,
                        ..EditorModifiers::none()
                    },
                },
                &mut copied,
            );
            editor.handle_input(
                fs,
                DocInput::ModifiersChanged(EditorModifiers::none()),
                &mut copied,
            );
        });
        let Some(selected) = copied
            .0
            .filter(|s| !s.trim().is_empty() && !s.contains('\n'))
        else {
            self.notice(
                "editor",
                "请先在同一段落中选择需要加粗的文字。",
                vec![("知道了", Action::Cancel)],
            );
            return;
        };
        let body = &self.doc.text[self.writing.body..];
        let target = if let Some((a, b)) = editor.doc_selection() {
            let map = self.leaf_map();
            map.position(a.block, a.offset)
                .zip(map.position(b.block, b.offset))
                .filter(|_| a.block == b.block)
                .map(|(a, b)| a.min(b) - self.writing.body..a.max(b) - self.writing.body)
                .filter(|range| body.get(range.clone()) == Some(selected.as_str()))
        } else {
            unique(&self.writing.projection, &selected).and_then(|start| {
                source_range(
                    body,
                    &self.writing.projection,
                    start..start + selected.len(),
                )
            })
        };
        let Some(range) = target else {
            self.notice(
                "editor",
                "选区无法唯一定位，请切换到源码调整格式。",
                vec![("知道了", Action::Cancel)],
            );
            return;
        };
        let mut text = self.doc.text.clone();
        let offset = self.writing.body;
        if body[..range.start].ends_with("**") && body[range.end..].starts_with("**") {
            text.replace_range(offset + range.start - 2..offset + range.end + 2, &selected);
        } else {
            text.replace_range(
                offset + range.start..offset + range.end,
                &format!("**{selected}**"),
            );
        }
        self.apply_writing(text);
        self.writing.mount(&self.doc.text, true);
    }
}
