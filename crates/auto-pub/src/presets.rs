//! 版式方案持久化：可选的 `<稿名>.autopub.json`，记录 schema 版本、当前选中
//! 方案、方案名称、模板标识/版本与显式参数。文件缺省时使用内置默认方案；
//! 损坏或不兼容的文件保持原样并返回可定位的错误。

use crate::doc::write_atomic;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const PRESETS_SCHEMA: u32 = 1;

/// 内置方案标识：双栏论文与单栏报告，同一份 `academic` 模板。
pub const ACADEMIC_TWO_COLUMN: &str = "academic-2col";
pub const ACADEMIC_ONE_COLUMN: &str = "academic-1col";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub template: String,
    #[serde(default)]
    pub template_version: String,
    /// 模板允许的显式参数；缺省项沿用模板默认值。
    #[serde(default)]
    pub params: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetsFile {
    pub schema: u32,
    pub selected: String,
    pub presets: Vec<Preset>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PresetError {
    /// JSON 或结构损坏；`raw` 是磁盘上的原文，用于原样展示与保留。
    Corrupt { message: String, line: usize, column: usize, raw: String },
    /// schema 版本高于本应用支持的版本。
    Incompatible { schema: u32, raw: String },
    /// 方案参数不合法。
    InvalidParams { id: String, message: String },
    Io(String),
}

impl PresetsFile {
    pub fn defaults() -> Self {
        Self {
            schema: PRESETS_SCHEMA,
            selected: ACADEMIC_TWO_COLUMN.into(),
            presets: vec![
                Preset { id: ACADEMIC_TWO_COLUMN.into(), name: "学术论文".into(), template: "academic".into(), template_version: "085".into(), params: BTreeMap::new() },
                Preset { id: ACADEMIC_ONE_COLUMN.into(), name: "单栏报告".into(), template: "academic".into(), template_version: "085".into(), params: [("columns".to_string(), "1".to_string())].into_iter().collect() },
            ],
        }
    }

    /// `<稿名>.autopub.json` 的路径。
    pub fn path_for(document: &Path) -> PathBuf {
        let stem = document.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "untitled".to_string());
        document.with_file_name(format!("{stem}.autopub.json"))
    }

    /// 读取方案文件；不存在时返回内置默认方案，且不写盘。
    pub fn load(document: &Path) -> Result<Self, PresetError> {
        let path = Self::path_for(document);
        let raw = match std::fs::read_to_string(&path) {
            Ok(raw) => raw,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Self::defaults()),
            Err(error) => return Err(PresetError::Io(error.to_string())),
        };
        Self::parse(&raw)
    }

    pub fn parse(raw: &str) -> Result<Self, PresetError> {
        let file: PresetsFile = serde_json::from_str(raw).map_err(|error| PresetError::Corrupt {
            message: error.to_string(),
            line: error.line(),
            column: error.column(),
            raw: raw.to_string(),
        })?;
        if file.schema > PRESETS_SCHEMA {
            return Err(PresetError::Incompatible { schema: file.schema, raw: raw.to_string() });
        }
        if file.presets.is_empty() {
            return Err(PresetError::Corrupt { message: "方案列表为空".into(), line: 0, column: 0, raw: raw.to_string() });
        }
        for preset in &file.presets {
            validate_params(&preset.params, &preset.template).map_err(|message| PresetError::InvalidParams { id: preset.id.clone(), message })?;
        }
        let mut file = file;
        if !file.presets.iter().any(|p| p.id == file.selected) {
            file.selected = file.presets[0].id.clone();
        }
        Ok(file)
    }

    /// 由用户显式发起时才写盘；原子替换。
    pub fn save(&self, document: &Path) -> Result<(), PresetError> {
        let text = serde_json::to_string_pretty(self).map_err(|error| PresetError::Io(error.to_string()))?;
        write_atomic(&Self::path_for(document), (text + "\n").as_bytes()).map_err(|error| PresetError::Io(error.to_string()))
    }

    pub fn selected(&self) -> Option<&Preset> {
        self.presets.iter().find(|p| p.id == self.selected)
    }

    pub fn select(&mut self, id: &str) -> bool {
        if self.presets.iter().any(|p| p.id == id) {
            self.selected = id.to_string();
            true
        } else {
            false
        }
    }
}

/// 校验模板参数，规则与 AutoDown 出版规范一致（见 `tools/session-host.mjs`）。
pub fn validate_params(params: &BTreeMap<String, String>, template: &str) -> Result<(), String> {
    for (field, value) in params {
        if !["fontSize", "columns", "paper", "margin", "headerText", "colorMode"].contains(&field.as_str()) {
            return Err(format!("未知参数 {field}"));
        }
        if value.is_empty() || value.contains(['\r', '\n', '\0']) {
            return Err(format!("{field} 必须是非空单行字符串"));
        }
    }
    if params.get("colorMode").is_some_and(|value| !matches!(value.as_str(), "color" | "mono")) {
        return Err("colorMode 须为 color 或 mono".into());
    }
    if let Some(columns) = params.get("columns") {
        if !matches!(columns.as_str(), "1" | "2" | "3") {
            return Err("columns 取值为 1 到 3".into());
        }
        if template != "academic" && columns != "1" {
            return Err(format!("{template} 不支持多栏"));
        }
    }
    if let Some(paper) = params.get("paper") {
        if !["a4", "a5", "iso-b5", "us-letter", "16:9"].contains(&paper.as_str()) {
            return Err("paper 须为 a4、a5、iso-b5、us-letter 或 16:9".into());
        }
    }
    for field in ["fontSize", "margin"] {
        if let Some(value) = params.get(field) {
            let (number, unit) = value.split_at(value.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(value.len()));
            if number.is_empty() || !number.chars().all(|c| c.is_ascii_digit() || c == '.') || !["pt", "mm", "cm", "in", "em"].contains(&unit) {
                return Err(format!("{field} 须带单位（pt、mm、cm、in、em）"));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_select_two_column_and_validate() {
        let file = PresetsFile::defaults();
        assert_eq!(file.selected(), Some(&file.presets[0]));
        assert!(validate_params(&file.presets[1].params, "academic").is_ok());
        let bad = [("columns".to_string(), "9".to_string())].into_iter().collect();
        assert!(validate_params(&bad, "academic").is_err());
    }

    #[test]
    fn corrupt_and_incompatible_keep_raw_text() {
        let corrupt = PresetsFile::parse("{ not json").unwrap_err();
        match corrupt {
            PresetError::Corrupt { line, raw, .. } => {
                assert_eq!(line, 1);
                assert_eq!(raw, "{ not json");
            }
            other => panic!("{other:?}"),
        }
        let future = PresetsFile::parse(r#"{"schema":99,"selected":"x","presets":[]}"#).unwrap_err();
        assert!(matches!(future, PresetError::Incompatible { schema: 99, .. }));
    }
}
