//! Source-preserving changes for native AutoDown views and mode-independent undo.
use autodown_core::block_model::{BlockNode, BlockType};
use std::ops::Range;

/// The generated parser currently leaves most source ranges at 0..0. Match
/// the engine's actual inline spans, in document order, from *both* ends.
/// Hidden syntax and unknown nodes never become editable text by inference.
#[derive(Default, Debug)]
pub struct LeafMap {
    pub leaves: Vec<Vec<(Range<usize>, Range<usize>)>>,
}

fn collect<'a>(nodes: &'a [BlockNode], leaves: &mut Vec<&'a BlockNode>) {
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

impl LeafMap {
    pub fn build(source: &str) -> Self {
        let start = body_start(source);
        let root = autodown_core::markdown_parser::parse_blocks(&source[start..], true);
        let mut blocks = Vec::new();
        collect(&root.children, &mut blocks);
        let mut leaves = vec![Vec::new(); blocks.len()];
        let mut forward = start;
        let mut spans = Vec::new();
        for (index, block) in blocks.iter().enumerate() {
            let mut byte = 0;
            for inline in &block.inlines {
                let value = inline.text.as_str();
                if value.is_empty() {
                    continue;
                }
                if let Some(pos) = source[forward..].find(value) {
                    let from = forward + pos;
                    forward = from + value.len();
                    spans.push((index, byte, value, from));
                }
                byte += value.len();
            }
        }
        let mut right = source.len();
        for (index, byte, value, from) in spans.into_iter().rev() {
            let Some(pos) = source[start..right].rfind(value) else {
                continue;
            };
            right = start + pos;
            if right == from {
                leaves[index].push((byte..byte + value.len(), from..from + value.len()));
            }
        }
        for row in &mut leaves {
            row.reverse();
        }
        Self { leaves }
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
                if byte < raw.start && !source.get(byte..raw.start)?.contains('\n') {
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

pub fn unique(haystack: &str, needle: &str) -> Option<usize> {
    let first = haystack.find(needle)?;
    (haystack.rfind(needle)? == first).then_some(first)
}

// Exact projection is the common case. Otherwise only accept contiguous,
// uniquely identifiable text. Never replace a span across hidden markup.
pub fn source_range(source: &str, shown: &str, range: Range<usize>) -> Option<Range<usize>> {
    let selected = shown.get(range.clone())?;
    // The widget may be empty even though the source contains a non-editable node.
    if shown.is_empty() && !source.trim_end_matches('\n').is_empty() {
        return None;
    }
    if source.trim_end_matches('\n') == shown {
        return Some(range);
    }
    let line = shown[..range.start].rfind('\n').map_or(0, |n| n + 1);
    let stop = shown[range.end..]
        .find('\n')
        .map_or(shown.len(), |n| range.end + n);
    let area = &shown[line..stop];
    if !area.is_empty() {
        if let (Some(pos), Some(_)) = (unique(source, area), unique(shown, area)) {
            let start = pos + range.start - line;
            return Some(start..start + selected.len());
        }
    }
    let left = &shown[line..range.start];
    let right = &shown[range.end..stop];
    // Find context on either side without consuming markup such as ** or
    // a link destination. If both sides match different locations, refuse.
    let mut answer = None;
    for (snippet, offset) in [
        (&shown[line..range.end], left.len()),
        (&shown[range.start..stop], 0),
    ] {
        if snippet.is_empty()
            || (left.is_empty() && right.is_empty())
            || unique(shown, snippet).is_none()
        {
            continue;
        }
        let Some(pos) = unique(source, snippet) else {
            continue;
        };
        let start = pos + offset;
        if answer.is_some_and(|old| old != start) {
            return None;
        }
        answer = Some(start);
    }
    answer.map(|start| start..start + selected.len())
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
        let map = LeafMap::build(source);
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
        assert_eq!(source_range("**甲**\n\n甲", "甲\n\n甲", 0..3), None);
        assert_eq!(
            source_range("[链接](local) 在这里", "链接 在这里", 0..10),
            None
        );
        assert_eq!(source_range("<!-- private -->", "", 0..0), None);
        assert_eq!(source_range("**重点**", "重点", 0..6), Some(2..8));
        assert_eq!(source_range("🙂", "🙂", 1..2), None);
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
