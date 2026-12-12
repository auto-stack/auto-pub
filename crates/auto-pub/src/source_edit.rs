//! Source-preserving changes for native AutoDown views and mode-independent undo.
use autodown_core::block_model::{BlockNode, BlockType};
use std::ops::Range;

/// The generated parser currently leaves most source ranges at 0..0. Match
/// the engine's actual inline spans, in document order, from *both* ends.
/// Hidden syntax and unknown nodes never become editable text by inference.
#[derive(Default, Debug)]
pub struct LeafMap {
    pub leaves: Vec<Vec<(Range<usize>, Range<usize>)>>,
    // Byte ranges in emit_document() paired with their original source.
    projection: Vec<(Range<usize>, Range<usize>)>,
}

pub(super) fn collect<'a>(nodes: &'a [BlockNode], leaves: &mut Vec<&'a BlockNode>) {
    for node in nodes {
        use BlockType::*;
        match node.kind {
            Blockquote | Callout | Details | ListBlock | ListItem | Table | TableRow => {
                collect(&node.children, leaves)
            }
            ThematicBreak | QueryBlock | BlockEmbed => (),
            _ => leaves.push(node),
        }
    }
}

// Only trust occurrences fixed by both alignments. The same word can occur
// in two different list items or in a URL as well as its label.
fn align(text: &str, start: usize, parts: &[(usize, usize, &str)]) -> Vec<Option<usize>> {
    let mut cursor = start;
    let mut result: Vec<_> = parts
        .iter()
        .map(|&(_, _, value)| {
            let from = cursor + text[cursor..].find(value)?;
            cursor = from + value.len();
            Some(from)
        })
        .collect();
    let mut right = text.len();
    for (&(_, _, value), slot) in parts.iter().zip(&mut result).rev() {
        if slot.is_none() {
            continue;
        }
        let Some(pos) = text[start..right].rfind(value) else {
            *slot = None;
            continue;
        };
        right = start + pos;
        if Some(right) != *slot {
            *slot = None;
        }
    }
    result
}

impl LeafMap {
    pub fn build(source: &str, shown: &str) -> Self {
        let start = body_start(source);
        let root = autodown_core::markdown_parser::parse_blocks(&source[start..], true);
        let mut blocks = Vec::new();
        collect(&root.children, &mut blocks);
        let mut leaves = vec![Vec::new(); blocks.len()];
        let mut parts = Vec::new();
        for (index, block) in blocks.iter().enumerate() {
            let mut byte = 0;
            for inline in &block.inlines {
                let value = inline.text.as_str();
                if value.is_empty() {
                    continue;
                }
                parts.push((index, byte, value));
                byte += value.len();
            }
        }
        let mut projection = Vec::new();
        let original = align(source, start, &parts);
        let visible = align(shown, 0, &parts);
        for (((index, byte, value), from), pos) in parts.into_iter().zip(original).zip(visible) {
            let Some(from) = from else { continue };
            let raw = from..from + value.len();
            leaves[index].push((byte..byte + value.len(), raw.clone()));
            if let Some(pos) = pos {
                projection.push((pos..pos + value.len(), raw));
            }
        }
        Self { leaves, projection }
    }

    pub fn change<'a>(
        &self,
        source: &str,
        shown: &str,
        edited: &'a str,
    ) -> Option<(Range<usize>, &'a str)> {
        let (old, inserted) = splice(shown, edited);
        // A maximal prefix places an edit at the rightmost compatible
        // occurrence. Slide it left through repeated characters. All possible
        // placements must be contiguous in the original, too.
        let overlap: usize = shown[..old.end]
            .chars()
            .rev()
            .zip(edited[..old.start + inserted.len()].chars().rev())
            .take_while(|(a, b)| a == b)
            .map(|(c, _)| c.len_utf8())
            .sum();
        let target = self.source_range(source, shown, old.clone())?;
        if overlap > 0 {
            let left = old.start.checked_sub(overlap)?;
            let all = self.source_range(source, shown, left..old.end)?;
            if all.start + overlap != target.start || all.end != target.end {
                return None;
            }
        }
        Some((target, inserted))
    }

    pub fn source_range(
        &self,
        source: &str,
        shown: &str,
        range: Range<usize>,
    ) -> Option<Range<usize>> {
        let selected = shown.get(range.clone())?;
        let start = body_start(source);
        if source[start..].trim_end_matches('\n') == shown {
            return Some(start + range.start..start + range.end);
        }
        let mut answer = None;
        for (view, raw) in &self.projection {
            if view.start <= range.start && range.end <= view.end {
                let at = raw.start + range.start - view.start;
                // A caret between two differently marked spans has no affinity.
                if answer.is_some_and(|prev| prev != at) {
                    return None;
                }
                answer = Some(at);
            }
        }
        let from = answer?;
        let target = from..from + selected.len();
        (source.get(target.clone())? == selected).then_some(target)
    }

    pub fn selection(&self, a: (usize, usize), b: (usize, usize)) -> Option<Range<usize>> {
        let ((i, lo), (j, hi)) = (a.min(b), a.max(b));
        let start = self.position(i, lo)?;
        if a == b {
            return Some(start..start);
        }
        // A selection ending before an opening/closing delimiter must not
        // accidentally include the delimiter or the following link target.
        let end = self
            .leaves
            .get(j)?
            .iter()
            .find(|(view, _)| view.end == hi)
            .map(|(_, raw)| raw.end)
            .or_else(|| self.position(j, hi))?;
        Some(start..end)
    }

    pub fn visible_segments(&self, range: Range<usize>) -> Vec<(usize, Range<usize>)> {
        let mut runs = Vec::new();
        for (block, spans) in self.leaves.iter().enumerate() {
            for (view, raw) in spans {
                let lo = raw.start.max(range.start);
                let hi = raw.end.min(range.end);
                if lo < hi {
                    runs.push((block, view.start + (lo - raw.start)..view.start + (hi - raw.start)));
                }
            }
        }
        runs
    }

    pub fn visible_match(&self, range: Range<usize>) -> Option<(usize, usize, usize)> {
        for (index, spans) in self.leaves.iter().enumerate() {
            for (view, raw) in spans {
                if raw.start <= range.start && range.end <= raw.end {
                    let lo = view.start + range.start - raw.start;
                    return Some((index, lo, lo + range.len()));
                }
            }
        }
        None
    }

    pub fn position(&self, block: usize, byte: usize) -> Option<usize> {
        let spans = self.leaves.get(block)?;
        for (view, source) in spans {
            if view.contains(&byte) {
                return Some(source.start + byte - view.start);
            }
        }
        spans
            .iter()
            .find(|(view, _)| view.end == byte)
            .map(|(_, source)| source.end)
    }

    pub fn locate(&self, source: &str, byte: usize) -> Option<(usize, usize)> {
        for (index, spans) in self.leaves.iter().enumerate() {
            for (view, raw) in spans {
                if raw.contains(&byte) || raw.end == byte {
                    return Some((index, view.start + byte - raw.start));
                }
                if byte < raw.start
                    && view.start == 0
                    && source
                        .get(byte..raw.start)?
                        .chars()
                        .all(|ch| matches!(ch, '#' | ' ' | '\t' | '>' | '-' | '*' | '+'))
                {
                    return Some((index, view.start));
                }
            }
        }
        None
    }
}

// DocumentState has already normalized CRLF. Keep metadata and trailing line
// endings outside the editor projection, including the blank line after YAML.
pub fn body_start(source: &str) -> usize {
    let text = source.strip_prefix('\u{feff}').unwrap_or(source);
    let bom = source.len() - text.len();
    let Some(rest) = text.strip_prefix("---\n") else {
        return bom;
    };
    let mut offset = bom + 4;
    for line in rest.split_inclusive('\n') {
        offset += line.len();
        if line.trim_end() == "---" {
            return source.len() - source[offset..].trim_start_matches('\n').len();
        }
    }
    bom
}

pub fn splice<'a>(before: &str, after: &'a str) -> (Range<usize>, &'a str) {
    let start: usize = before
        .chars()
        .zip(after.chars())
        .take_while(|(x, y)| x == y)
        .map(|(c, _)| c.len_utf8())
        .sum();
    let end: usize = before[start..]
        .chars()
        .rev()
        .zip(after[start..].chars().rev())
        .take_while(|(x, y)| x == y)
        .map(|(c, _)| c.len_utf8())
        .sum();
    (start..before.len() - end, &after[start..after.len() - end])
}

#[cfg(test)]
fn source_range(source: &str, shown: &str, range: Range<usize>) -> Option<Range<usize>> {
    LeafMap::build(source, shown).source_range(source, shown, range)
}

#[derive(Default)]
pub struct History {
    undo: std::collections::VecDeque<Edit>,
    redo: Vec<Edit>,
}

struct Edit {
    start: usize,
    removed: String,
    inserted: String,
}

impl History {
    pub fn record(&mut self, before: &str, after: &str) {
        if before == after {
            return;
        }
        let (range, text) = splice(before, after);
        self.redo.clear();
        if self.undo.len() == 256 {
            self.undo.pop_front();
        }
        self.undo.push_back(Edit {
            start: range.start,
            removed: before[range].to_owned(),
            inserted: text.to_owned(),
        });
    }

    pub fn step(&mut self, source: &str, redo: bool) -> Option<(String, usize)> {
        let edit = if redo {
            self.redo.last()?
        } else {
            self.undo.back()?
        };
        let (from, to) = if redo {
            (&edit.removed, &edit.inserted)
        } else {
            (&edit.inserted, &edit.removed)
        };
        let range = edit.start..edit.start + from.len();
        if source.get(range.clone())? != from {
            return None;
        }
        let mut updated = source.to_owned();
        updated.replace_range(range, to);
        let caret = edit.start + to.len();
        if redo {
            self.undo.push_back(self.redo.pop()?);
        } else {
            self.redo.push(self.undo.pop_back()?);
        }
        Some((updated, caret))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_autodown_positions_keep_utf8_and_hidden_prefixes_distinct() {
        let source = "---\ntitle: 标题\n---\n\n# 标题 ^intro\n\n段落🙂甲。\n\n- 列表\n- 列表\n";
        let map = LeafMap::build(source, &source[body_start(source)..]);
        assert_eq!(map.leaves.len(), 4);
        assert_eq!(map.locate(source, source.find('#').unwrap()), Some((0, 0)));
        let byte = source.find('甲').unwrap();
        assert_eq!(map.locate(source, byte), Some((1, 10)));
        assert_eq!(map.position(1, 10), Some(byte));
        assert_eq!(map.position(2, 0), source.find("列表"));
        assert_eq!(map.position(3, 0), source.rfind("列表"));
        assert_eq!(map.locate(source, 0), None);
    }

    #[test]
    fn preserve_markup_around_chinese_insertion() {
        let source =
            "\u{feff}---\ntitle: 原始🙂\n---\n\n# 研究\n\n**重点** 和 [[笔记]]\n\n方法🙂\n";
        let shown = "# 研究\n\n重点 和 笔记\n\n方法🙂";
        let offset = body_start(source);
        let (old, inserted) = splice(shown, "# 研究\n\n重点 和 笔记\n\n方法甲🙂");
        let range = source_range(&source[offset..], shown, old).unwrap();
        let mut actual = source.to_owned();
        actual.replace_range(offset + range.start..offset + range.end, inserted);
        assert_eq!(actual, source.replace("方法🙂", "方法甲🙂"));
    }

    #[test]
    fn hidden_or_ambiguous_text_is_not_replaced() {
        assert_eq!(source_range("**甲**\n\n甲", "甲\n\n甲", 0..3), Some(2..5));
        assert_eq!(source_range("**甲**\n\n甲", "甲\n\n甲", 5..8), Some(9..12));
        assert_eq!(
            source_range("[链接](local) 在这里", "链接 在这里", 0..10),
            None
        );
        assert_eq!(source_range("<!-- private -->", "", 0..0), None);
        assert_eq!(source_range("**重点**", "重点", 0..6), Some(2..8));
        assert_eq!(source_range("🙂", "🙂", 1..2), None);
    }

    #[test]
    fn never_use_a_hidden_destination_as_visible_context() {
        let source = "[ab](abc)**c**";
        let map = LeafMap::build(source, "abc");
        assert_eq!(map.source_range(source, "abc", 0..3), None);
        assert_eq!(map.locate(source, source.find("abc").unwrap()), None);
        assert_eq!(map.visible_match(5..8), None);
        let source = "[点此](方法)\n\n方法";
        let map = LeafMap::build(source, "点此\n\n方法");
        assert_eq!(map.source_range(source, "点此\n\n方法", 8..14), None);
    }

    #[test]
    fn selection_and_insertion_respect_adjacent_mark_boundaries() {
        let source = "**甲🙂**乙";
        let shown = "甲🙂乙";
        let map = LeafMap::build(source, shown);
        assert_eq!(map.selection((0, 7), (0, 0)), Some(2..9));
        assert_eq!(map.selection((0, 7), (0, 10)), Some(11..14));
        assert_eq!(map.visible_match(2..9), Some((0, 0, 7)));
        assert_eq!(map.visible_segments(2..14), vec![(0, 0..7), (0, 7..10)]);
        assert_eq!(map.source_range(source, shown, 7..7), None);
        assert_eq!(map.source_range(source, shown, 3..3), Some(5..5));
    }

    #[test]
    fn repeated_characters_across_a_hidden_mark_do_not_guess_the_edit() {
        for after in ["甲", "甲甲甲"] {
            let shown = "甲甲";
            let marked = "甲**甲**";
            assert_eq!(
                LeafMap::build(marked, shown).change(marked, shown, after),
                None
            );
            let contiguous = "**甲甲**";
            let (span, new) = LeafMap::build(contiguous, shown)
                .change(contiguous, shown, after)
                .unwrap();
            let mut updated = contiguous.to_string();
            updated.replace_range(span, new);
            assert_eq!(updated, format!("**{after}**"));
        }
    }

    #[test]
    fn grouped_commit_undo_redo_across_modes() {
        let mut h = History::default();
        let (a, b, c) = ("中🙂", "中文🙂", "**中文**🙂");
        h.record(a, b);
        h.record(b, b);
        h.record(b, c);
        assert_eq!(h.step(c, false), Some((b.to_owned(), 6)));
        assert_eq!(h.step(b, false), Some((a.to_owned(), 3)));
        assert_eq!(h.step(a, true), Some((b.to_owned(), 6)));
        h.record(b, "中文新🙂");
        assert!(h.step("中文新🙂", true).is_none());
    }
}
