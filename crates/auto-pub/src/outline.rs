//! 源稿大纲：复用 AutoDown 解析（经旁车 `outline`）的真实标题与范围，不自行扫描。
//! 大纲项携带源范围，定位到源稿时以范围为准；编辑后范围失效则退回标题行。

use crate::doc::{line_of_offset, offset_of_line};
use serde::{Deserialize, Serialize};
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offset {
    #[serde(rename = "utf16")]
    pub utf16: usize,
    #[serde(rename = "utf8")]
    pub utf8: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceHeading {
    pub id: String,
    pub level: u8,
    pub text: String,
    /// 0 起的行号。
    pub line: usize,
    pub start: Offset,
    pub end: Offset,
}

/// 一次大纲请求的结果。`fallback` 为真表示旁车退回了行扫描（解析失败）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outline {
    pub revision: u64,
    pub fallback: bool,
    pub headings: Vec<SourceHeading>,
}

/// 大纲对应的源稿位置：优先用解析得到的 UTF-16 范围，失效时用标题行。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceRange {
    pub line: usize,
    pub range: Range<usize>,
}

impl Outline {
    pub fn parse(revision: u64, json: &serde_json::Value) -> Result<Self, String> {
        let fallback = json["fallback"].as_bool().ok_or("outline.fallback 缺失")?;
        let mut headings = Vec::new();
        for h in json["headings"].as_array().ok_or("outline.headings 缺失")? {
            headings.push(SourceHeading {
                id: h["id"].as_str().ok_or("heading.id")?.to_string(),
                level: h["level"].as_u64().ok_or("heading.level")? as u8,
                text: h["text"].as_str().unwrap_or_default().to_string(),
                line: h["line"].as_u64().ok_or("heading.line")? as usize,
                start: Offset { utf16: h["start"]["utf16"].as_u64().ok_or("heading.start")? as usize, utf8: h["start"]["utf8"].as_u64().unwrap_or(0) as usize },
                end: Offset { utf16: h["end"]["utf16"].as_u64().ok_or("heading.end")? as usize, utf8: h["end"]["utf8"].as_u64().unwrap_or(0) as usize },
            });
        }
        Ok(Self { revision, fallback, headings })
    }

    /// 标题在当前文本里的位置。范围必须落在同一行内且仍以 `#` 起头，否则视为过期。
    pub fn locate(&self, heading: &SourceHeading, text: &str) -> SourceRange {
        let valid = heading.end.utf16 > heading.start.utf16
            && text.get(..heading.start.utf8).is_some()
            && text.get(heading.end.utf8.min(text.len())..).is_some()
            && text[heading.start.utf8..].starts_with('#')
            && line_of_offset(text, heading.start.utf16) == line_of_offset(text, heading.end.utf16 - 1);
        if valid {
            SourceRange { line: line_of_offset(text, heading.start.utf16), range: heading.start.utf16..heading.end.utf16 }
        } else {
            let line = heading.line.min(text.split_inclusive('\n').count().saturating_sub(1));
            let bytes = text.split_inclusive('\n').take(line).map(str::len).sum::<usize>();
            let end_bytes = text[bytes..].find('\n').map(|n| bytes + n).unwrap_or_else(|| text.len());
            SourceRange { line, range: offset_of_line(text, line)..offset_of_line(text, line) + text[bytes..end_bytes].encode_utf16().count() }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "# 引言 ^intro\n\n正文\n\n# 方法 ^method\n内容\n";

    fn outline() -> Outline {
        let json = serde_json::json!({ "fallback": false, "headings": [
            { "id": "intro", "level": 1, "text": "引言", "line": 0, "start": {"utf16": 0, "utf8": 0}, "end": {"utf16": 13, "utf8": 15} },
            { "id": "method", "level": 1, "text": "方法", "line": 4, "start": {"utf16": 17, "utf8": 25}, "end": {"utf16": 29, "utf8": 41} }
        ] });
        Outline::parse(7, &json).unwrap()
    }

    #[test]
    fn parses_ranges_and_locates_in_untouched_text() {
        let outline = outline();
        assert_eq!((outline.revision, outline.fallback), (7, false));
        let found = outline.locate(&outline.headings[1], TEXT);
        assert_eq!(found, SourceRange { line: 4, range: 17..29 });
    }

    #[test]
    fn stale_range_falls_back_to_the_heading_line() {
        let outline = outline();
        // 标题前插入了四行：旧范围不再以 `#` 起头，退回按行号（行号随内容一起过期时仍给出有效位置）。
        let shifted = format!("新增\n新增\n新增\n新增\n{TEXT}");
        let found = outline.locate(&outline.headings[1], &shifted);
        assert_eq!(found.range.len(), 11, "falls back to the old line number's content");
        assert_eq!(found.line, 4);
        // 完全过期的行号：钳制到末行（末尾换行之后没有内容，不算一行）。
        let gone = outline.locate(&outline.headings[1], "# 只剩一行\n");
        assert_eq!(gone, SourceRange { line: 0, range: 0..6 });
        // 末尾换行之后还有空行时，钳制到该空行（零宽范围）。
        let blank = outline.locate(&outline.headings[1], "# 只剩一行\n\n");
        assert_eq!(blank, SourceRange { line: 1, range: 7..7 });
    }

    #[test]
    fn missing_fields_are_errors() {
        assert!(Outline::parse(0, &serde_json::json!({ "headings": [] })).is_err());
        assert!(Outline::parse(0, &serde_json::json!({ "fallback": true, "headings": [{ "id": "x" }] })).is_err());
    }
}
