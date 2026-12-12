//! Adapter for the AutoDown editor used by the native projection. The editor
//! emits a *projection* (e.g. no inline delimiters). Never save it as source.
use super::*;
use auto_ui_runtime::ui::autodown_editor::{autodown_editor, autodown_editor_dispose, DocInput};
use auto_ui_runtime::ui::code_editor::core::{with_font_system, EditorClipboard};
#[path = "source_edit.rs"]
mod source_edit;
use auto_ui_runtime::ui::autodown_editor::SelAnchor;
use source_edit::{body_start, splice, unique, History, LeafMap};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Default)]
pub(super) struct Writing {
    epoch: u64,
    instance: Option<u64>,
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
    select_to: Option<usize>,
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
        format!(
            "autopub-writing-{}",
            self.instance.expect("mounted visual editor")
        )
    }

    pub fn reset(&mut self, source: &str) {
        self.release();
        self.history = History::default();
        self.shared_history = self.visual;
        self.composing = false;
        self.mount(source, self.visual);
    }

    fn mount(&mut self, source: &str, visual: bool) {
        self.map.take();
        self.jump = None;
        self.select_to = None;
        self.last_find = None;
        self.scroll = 0.;
        self.epoch = NEXT.fetch_add(1, Ordering::Relaxed);
        self.visual = visual;
        self.body = body_start(source);
        self.seed.clear();
        self.projection.clear();
        if visual {
            // Keep one native core per manuscript. AutoUI's registry returns
            // static references, so disposing on every undo retains full buffers.
            // Each remount still invalidates all older on_change callbacks.
            self.instance.get_or_insert(self.epoch);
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

    fn release(&mut self) {
        if self.instance.is_some() {
            autodown_editor_dispose(&self.key());
            self.instance = None;
        }
    }

    fn changed(&mut self, source: &str) -> Result<Option<String>, ()> {
        let editor = autodown_editor(&self.key());
        let current = editor.emit_document();
        if current == self.projection {
            return Ok(None);
        }
        let (old, inserted) = splice(&self.projection, &current);
        let target = self
            .map
            .get_or_init(|| LeafMap::build(source, &self.projection))
            .source_range(source, &self.projection, old)
            .ok_or(())?;
        let mut updated = source.to_owned();
        updated.replace_range(target, inserted);
        self.projection = current;
        if editor.doc_selection().is_some_and(|(a, b)| a == b) {
            editor.clear_doc_selection();
        }
        Ok(Some(updated))
    }
}

impl Drop for Writing {
    fn drop(&mut self) {
        self.release();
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
#[path = "visual_tests.rs"]
mod tests;

// All App instances use the same native source editor registry key.
#[cfg(test)]
pub(super) static EDITOR: Mutex<()> = Mutex::new(());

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
            if self.writing.visual {
                self.writing.jump = self.leaf_map().locate(&self.doc.text, caret);
            } else {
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
    pub(super) fn sync_source(&self) {
        // Visual-first startup may not have rendered a source control yet.
        // Register it before applying an outline or diagnostic cursor target.
        if code_editor::code_editor_with(EDITOR_KEY, |_| ()).is_none() {
            code_editor::ensure_font_system_call();
            code_editor::core::code_editor(
                &code_editor::storage_key(EDITOR_KEY),
                &code_editor::CodeEditorConfig {
                    lang: "markdown".to_owned(),
                    font_size: 13.,
                    ..Default::default()
                },
            );
        }
        if code_editor::code_editor_text(EDITOR_KEY).as_deref() != Some(&self.doc.text) {
            code_editor::code_editor_set_text(EDITOR_KEY, &self.doc.text);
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
        self.writing.select_to = None;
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
            .get_or_init(|| LeafMap::build(&self.doc.text, &self.writing.projection))
    }

    // New blocks are allocated at the end of the editor arena even when
    // Enter splits a paragraph in the middle. Its geometry carries DFS order.
    fn block_order(&self) -> Option<Vec<usize>> {
        let rects = autodown_editor(&self.writing.key()).block_rects();
        if rects.len() != self.leaf_map().leaves.len() {
            return None;
        }
        let mut order = (0..rects.len()).collect::<Vec<_>>();
        order.sort_by(|&a, &b| {
            rects[a]
                .y
                .total_cmp(&rects[b].y)
                .then_with(|| rects[a].x.total_cmp(&rects[b].x))
        });
        Some(order)
    }

    fn selected_source(&self, a: SelAnchor, b: SelAnchor) -> Option<std::ops::Range<usize>> {
        let order = self.block_order()?;
        let rank = |i| order.iter().position(|&id| id == i);
        self.leaf_map()
            .selection((rank(a.block)?, a.offset), (rank(b.block)?, b.offset))
    }

    pub(super) fn writing_cursor(&self) -> Option<(usize, usize, usize)> {
        if !self.writing.visual {
            return code_editor::code_editor_cursor(EDITOR_KEY);
        }
        let editor = autodown_editor(&self.writing.key());
        let map = self.leaf_map();
        let (start, end) = if let Some((a, b)) = editor.doc_selection() {
            let range = self.selected_source(a, b)?;
            (range.start, range.end)
        } else {
            let id = editor.focused_block()?;
            let block = self.block_order()?.iter().position(|&block| block == id)?;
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
        let range = self.selected_source(a, b)?;
        if range.is_empty() {
            return None;
        }
        Some(EditorRange {
            start: editor_position(&self.doc.text, range.start as u64)?,
            end: editor_position(&self.doc.text, range.end as u64)?,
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
                self.writing.select_to = None;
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
        let Some((ordinal, byte)) = self.writing.jump else {
            return;
        };
        let editor = autodown_editor(&self.writing.key());
        let rects = editor.block_rects();
        if rects.is_empty() {
            return;
        }
        let Some(block) = self.block_order().and_then(|o| o.get(ordinal).copied()) else {
            return;
        };
        let Some(prefix) = self.leaf_map().text[ordinal].get(..byte) else {
            return;
        };
        let steps = prefix.graphemes(true).count();
        self.writing.jump = None;
        let end = self.writing.select_to.take().unwrap_or(byte);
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
            // A collapsed SelAnchor alone does not move the native editing
            // caret. Use the control's own grapheme motion for text entry.
            for key in
                std::iter::once(EditorKey::Home).chain(std::iter::repeat_n(EditorKey::Right, steps))
            {
                editor.handle_input(
                    fs,
                    DocInput::KeyPressed {
                        key,
                        text: None,
                        modifiers: EditorModifiers::none(),
                    },
                    &mut clip,
                );
            }
        });
        if editor.focused_block() != Some(block) {
            return;
        }
        editor.set_anchor_block(block as i32);
        if byte > 0 || end != byte {
            let pos = SelAnchor {
                block,
                offset: byte,
            };
            editor.set_doc_selection(pos, SelAnchor { block, offset: end });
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
        let map = self.leaf_map();
        let matches = || {
            re.find_iter(source)
                .filter(|m| !m.is_empty() && m.start() >= self.writing.body)
                .filter_map(|m| Some((m, map.visible_match(m.range())?)))
        };
        let Some((found, (i, lo, hi))) = matches()
            .find(|(m, _)| m.start() >= start)
            .or_else(|| matches().next())
        else {
            return false;
        };
        self.writing.last_find = Some((self.query.clone(), found.end()));
        self.writing.jump = Some((i, lo));
        self.writing.select_to = Some(hi);
        self.drive_visual_jump();
        true
    }

    // A Shift+Arrow selection within one paragraph belongs to its native
    // text buffer. Limit the copied text search to that leaf; the same phrase
    // in a different paragraph or a hidden URL must never capture this edit.
    fn local_selection(&self) -> Option<std::ops::Range<usize>> {
        let editor = autodown_editor(&self.writing.key());
        let id = editor.focused_block()?;
        let ordinal = self.block_order()?.iter().position(|&i| i == id)?;
        let map = self.leaf_map();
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
        let selected = copied.0.filter(|s| !s.is_empty())?;
        let from = unique(&map.text[ordinal], &selected)?;
        let range = map.selection((ordinal, from), (ordinal, from + selected.len()))?;
        (self.doc.text.get(range.clone())? == selected).then_some(range)
    }

    pub(super) fn action_selection(&self) -> Option<EditorRange> {
        if !self.writing.visual
            || autodown_editor(&self.writing.key())
                .doc_selection()
                .is_some()
        {
            return self.writing_selection();
        }
        let range = self.local_selection()?;
        Some(EditorRange {
            start: editor_position(&self.doc.text, range.start as u64)?,
            end: editor_position(&self.doc.text, range.end as u64)?,
        })
    }

    pub(super) fn bold_selection(&mut self) {
        if !self.writing.visual || self.writing.composing {
            return;
        }
        let editor = autodown_editor(&self.writing.key());
        let body = &self.doc.text;
        let target = match editor.doc_selection() {
            Some((a, b)) if a.block == b.block => self
                .selected_source(a, b)
                .filter(|r| self.leaf_map().visible_match(r.clone()).is_some()),
            Some(_) => None,
            None => self.local_selection(),
        };
        let Some(range) = target.filter(|r| {
            body.get(r.clone())
                .is_some_and(|s| !s.trim().is_empty() && !s.contains('\n'))
        }) else {
            self.notice(
                "editor",
                "请在同一段落内选择能唯一定位的文字。跨标记的格式请在源码中调整。",
                vec![("知道了", Action::Cancel)],
            );
            return;
        };
        let selected = &body[range.clone()];
        let mut text = self.doc.text.clone();
        let caret;
        if body[..range.start].ends_with("**") && body[range.end..].starts_with("**") {
            caret = range.end - 2;
            text.replace_range(range.start - 2..range.end + 2, selected);
        } else {
            caret = range.end + 2;
            text.replace_range(range, &format!("**{selected}**"));
        }
        self.apply_writing(text);
        self.writing.mount(&self.doc.text, true);
        self.writing.jump = self.leaf_map().locate(&self.doc.text, caret);
    }
}
