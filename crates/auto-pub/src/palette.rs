use super::*;
use autodown_core::{
    block_model::{addMark, attrGetStr, delMark, withPalette, BlockType, InlineSpan, Mark},
    markdown_parser::parse_blocks,
    serializer::inlinesMd,
};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Style {
    Ink(&'static str),
    Paper(&'static str),
    Italic,
    Underline,
    Strong,
}

pub(crate) const TOOLS: [(&str, Style); 8] = [
    ("红字", Style::Ink("red")),
    ("绿字", Style::Ink("green")),
    ("蓝字", Style::Ink("blue")),
    ("默认字色", Style::Ink("")),
    ("黄底", Style::Paper("yellow")),
    ("粉底", Style::Paper("pink")),
    ("蓝底", Style::Paper("blue")),
    ("清除底色", Style::Paper("")),
];

fn leaf(source: &str, index: usize) -> Option<Vec<InlineSpan>> {
    let root = parse_blocks(&source[body_start(source)..], true);
    let mut blocks = Vec::new();
    source_edit::collect(&root.children, &mut blocks);
    let block = blocks.get(index)?;
    matches!(block.kind, BlockType::Paragraph | BlockType::Heading).then(|| block.inlines.clone())
}

fn compact(spans: Vec<InlineSpan>) -> Vec<InlineSpan> {
    let mut joined: Vec<InlineSpan> = Vec::new();
    for mut span in spans {
        // The link scanner can return an absent or an empty title depending
        // on the following delimiter. Both serialize without a title.
        span.attrs.retain(|attr| {
            !matches!(&attr.value,
            autodown_core::block_model::Value::Str(s) if attr.key == "title" && s.is_empty())
        });
        span.attrs.sort_by(|a, b| a.key.cmp(&b.key));
        span.marks.sort();
        if let Some(prev) = joined.last_mut() {
            if prev.attrs == span.attrs && prev.marks == span.marks {
                prev.text.push_str(&span.text);
                continue;
            }
        }
        joined.push(span);
    }
    joined
}

fn format_leaf(
    source: &str,
    map: &LeafMap,
    index: usize,
    range: Range<usize>,
    command: Style,
) -> Option<String> {
    let spans = leaf(source, index)?;
    let shown = spans.iter().map(|s| s.text.as_str()).collect::<String>();
    if shown.get(range.clone())?.trim().is_empty() || shown.contains('\n') {
        return None;
    }
    // Only replace a canonical, uniquely located run. Even an unchanged
    // extension or an alternative spelling must survive byte for byte.
    let old = inlinesMd(spans.clone());
    let raw = map.position(index, 0)?;
    let start = raw.checked_sub(old.find(&spans.first()?.text)?)?;
    if start < body_start(source) || !source.get(start..)?.starts_with(&old) {
        return None;
    }
    let mark = match command {
        Style::Strong => Some(Mark::Strong),
        Style::Italic => Some(Mark::Em),
        Style::Underline => Some(Mark::Underline),
        _ => None,
    };
    let mut offset = 0;
    let mut pieces = Vec::new();
    for span in spans {
        let n = span.text.len();
        let a = range.start.saturating_sub(offset).min(n);
        let b = range.end.saturating_sub(offset).min(n);
        offset += n;
        for (part, selected) in [(0..a, false), (a..b, true), (b..n, false)] {
            if part.is_empty() {
                continue;
            }
            let mut run = span.clone();
            run.text = span.text.get(part)?.to_owned();
            if selected
                && (run.marks.contains(&Mark::Image)
                    || run.marks.contains(&Mark::Code)
                    || run
                        .attrs
                        .iter()
                        .any(|a| !matches!(a.key.as_str(), "href" | "title" | "fg" | "bg")))
            {
                return None;
            }
            pieces.push((run, selected));
        }
    }
    let remove = mark.as_ref().is_some_and(|m| {
        pieces
            .iter()
            .all(|(run, selected)| !selected || run.marks.contains(m))
    });
    let mut changed = Vec::new();
    for (mut run, selected) in pieces {
        if selected {
            let fg = attrGetStr(run.attrs.clone(), "fg", "");
            let bg = attrGetStr(run.attrs.clone(), "bg", "");
            if let Some(m) = &mark {
                run.marks = if remove {
                    delMark(run.marks, m.clone())
                } else {
                    addMark(run.marks, m.clone())
                };
            } else {
                run = match command {
                    Style::Ink(ink) => withPalette(run, ink, &bg),
                    Style::Paper(paper) => withPalette(run, &fg, paper),
                    _ => unreachable!(),
                };
            }
        }
        changed.push(run);
    }
    let expected = compact(changed);
    let mut next = source.to_owned();
    next.replace_range(start..start + old.len(), &inlinesMd(expected.clone()));
    (compact(leaf(&next, index)?) == expected).then_some(next)
}

impl App {
    pub(crate) fn palette_key(&mut self, key: u32, mods: u32) -> bool {
        if !self.writing.visual() || self.writing.composing || !self.writing_history_active() {
            return false;
        }
        if key == 0x48 && mods & 15 == 3 {
            self.toggle_palette();
            return true;
        }
        let Some(index) = self.writing.palette else {
            return false;
        };
        match key {
            0x1b => self.writing.palette = None,
            0x0d => self.style_selection(TOOLS[index].1),
            0x25 => self.writing.palette = Some((index + 7) % 8),
            0x27 => self.writing.palette = Some((index + 1) % 8),
            0x26 | 0x28 => self.writing.palette = Some(index ^ 4),
            _ => {
                self.writing.palette = None;
                return false;
            }
        }
        self.age_dirty = true;
        true
    }

    pub(crate) fn toggle_palette(&mut self) {
        if self.writing.visual() && !self.writing.composing {
            self.writing.palette = self.writing.palette.is_none().then_some(0);
            self.age_dirty = true;
        }
    }

    pub(crate) fn style_selection(&mut self, style: Style) {
        if !self.writing.visual() || self.writing.composing {
            return;
        }
        let editor = autodown_editor(&self.writing.key());
        let action = editor.text_selection().and_then(|(a, b)| {
            if a.block != b.block || a.offset == b.offset {
                return None;
            }
            let i = self
                .block_order()?
                .iter()
                .position(|&block| block == a.block)?;
            let range = a.offset.min(b.offset)..a.offset.max(b.offset);
            let next = format_leaf(&self.doc.text, self.leaf_map(), i, range.clone(), style)?;
            Some((next, i, range))
        });
        let Some((next, index, range)) = action else {
            self.writing.palette = None;
            self.notice(
                "editor",
                "请选择同一段内可编辑的正文。跨段、代码和不能无损还原的标记未改动。",
                vec![("知道了", Action::Cancel)],
            );
            return;
        };
        self.writing.palette = None;
        if next == self.doc.text {
            return;
        }
        self.apply_writing(next);
        // The projection does not change for a style command. Keep focus,
        // selection, scroll and the current IME instance intact.
        let Some(&block) = editor.leaf_order().get(index) else {
            return;
        };
        if let Some(spans) = leaf(&self.doc.text, index) {
            editor.refresh_inline_styles(block, &spans);
        }
        editor.focus_text_range(block, range.start, range.end);
        self.age_dirty = true;
    }

    pub(super) fn refresh_focus_style(&self) {
        let editor = autodown_editor(&self.writing.key());
        let Some(block) = editor.focused_block() else {
            return;
        };
        let Some(index) = editor.leaf_order().iter().position(|&id| id == block) else {
            return;
        };
        if let Some(spans) = leaf(&self.doc.text, index) {
            editor.refresh_inline_styles(block, &spans);
        }
    }
}

impl App {
    // Build display-only intervals from a fresh parse. Formatting commands
    // always read the original source and cannot pick up the private tint.
    pub(crate) fn paint_private_marks(&mut self) {
        use auto_pub::annotations::{Filter, Kind};
        let ranges: Vec<_> = self
            .notes
            .store
            .iter()
            .flat_map(|s| s.all())
            .filter(|n| n.kind == Kind::Highlight && n.matches(Filter::Open))
            .filter_map(|n| n.anchor.as_ref()?.range())
            .collect();
        if ranges.is_empty() && self.notes.painted.is_empty() {
            self.notes.redraw = false;
            return;
        }
        let editor = autodown_editor(&self.writing.key());
        let order = editor.leaf_order();
        if order.is_empty() && !ranges.is_empty() {
            return;
        }
        let mut blocks: std::collections::BTreeMap<usize, Vec<Range<usize>>> = self
            .notes
            .painted
            .iter()
            .map(|i| (*i, Vec::new()))
            .collect();
        for r in ranges {
            for (i, segment) in self.leaf_map().visible_segments(r) {
                blocks.entry(i).or_default().push(segment);
            }
        }
        let mut painted = Vec::new();
        for (i, ranges) in blocks {
            let (Some(&block), Some(spans)) = (order.get(i), leaf(&self.doc.text, i)) else {
                continue;
            };
            let mut runs = Vec::new();
            let mut offset = 0;
            for span in spans {
                let end = offset + span.text.len();
                let mut stops = vec![offset, end];
                for range in &ranges {
                    stops.extend(
                        [range.start, range.end]
                            .into_iter()
                            .filter(|&n| n > offset && n < end),
                    );
                }
                stops.sort_unstable();
                stops.dedup();
                for pair in stops.windows(2) {
                    let mut run = span.clone();
                    let Some(slice) = span.text.get(pair[0] - offset..pair[1] - offset) else {
                        continue;
                    };
                    run.text = slice.into();
                    if ranges.iter().any(|r| r.contains(&pair[0])) {
                        let fg = attrGetStr(run.attrs.clone(), "fg", "");
                        run = withPalette(run, &fg, "pink");
                    }
                    runs.push(run);
                }
                offset = end;
            }
            if editor.refresh_inline_styles(block, &runs) && !ranges.is_empty() {
                painted.push(i);
            }
            self.age_dirty = true;
        }
        self.notes.painted = painted;
        self.notes.redraw = false;
    }
}
