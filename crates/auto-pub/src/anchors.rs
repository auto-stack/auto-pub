//! 页内坐标与块锚点的几何换算。所有函数是纯函数：输入以 pt 计的页内坐标，
//! DPI、倍率与滚动的换算由调用方在进入这里之前完成（见 `probe` 的标定）。

use serde::{Deserialize, Serialize};

/// 会话返回的一条来源映射：源稿块 ↔ 页内 pt 位置。
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Origin {
    pub key: String,
    pub node: String,
    pub occurrence: String,
    pub page: u32,
    pub x: f32,
    pub y: f32,
    #[serde(default)]
    pub origin: Option<SourceOrigin>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct SourceOrigin {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub precision: String,
    #[serde(default)]
    pub line: u32,
    #[serde(default)]
    pub start: Offset,
    #[serde(default)]
    pub end: Offset,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Default)]
pub struct Offset {
    #[serde(default)]
    pub utf16: u64,
    #[serde(default)]
    pub utf8: u64,
}

/// 控件局部逻辑像素 → 页内 pt。`zoom` 是每 pt 的逻辑像素数。
pub fn pt_from_widget(local_x: f32, local_y: f32, zoom: f32) -> (f32, f32) {
    (local_x / zoom, local_y / zoom)
}

/// 页内 pt → 控件局部逻辑像素。
pub fn widget_from_pt(pt_x: f32, pt_y: f32, zoom: f32) -> (f32, f32) {
    (pt_x * zoom, pt_y * zoom)
}

/// 屏幕物理像素 → 逻辑像素（`scale` = DPI / 96）。
pub fn logical_from_physical(px: f32, scale: f32) -> f32 {
    px / scale
}

/// 第 `page` 页（1 起）顶部在滚动内容中的逻辑像素位置。页间留 `gap`。
pub fn page_top(page: u32, page_h_pt: f32, zoom: f32, gap: f32) -> f32 {
    ((page - 1) as f32) * (page_h_pt * zoom + gap)
}

/// 让页内 `y_pt` 出现在视口 `anchor` 逻辑像素处所需的滚动偏移。
pub fn scroll_for(page: u32, y_pt: f32, page_h_pt: f32, zoom: f32, gap: f32, anchor: f32) -> f32 {
    (page_top(page, page_h_pt, zoom, gap) + y_pt * zoom - anchor).max(0.0)
}

/// 命中测试：页内 `(px, py)` pt 处的点击属于哪个块锚点。
///
/// 规则：同页、起点在点击左侧（`x <= px`）的锚点中取 `y <= py` 的最近一个；
/// 点击位于该页所有锚点之上（标题区）时取该列最靠上的锚点。返回锚点下标与
/// 点击点到锚点顶部的垂直 pt 距离。
pub fn hit_anchor(origins: &[Origin], page: u32, px: f32, py: f32) -> Option<(usize, f32)> {
    let column = origins.iter().enumerate().filter(|(_, o)| o.page == page && o.x <= px + 1.0);
    let mut below: Option<(usize, f32)> = None;
    let mut first: Option<(usize, f32)> = None;
    for (index, origin) in column {
        let dy = py - origin.y;
        if dy >= -1.0 && below.map_or(true, |(_, best)| dy < best) {
            below = Some((index, dy));
        }
        if first.map_or(true, |(_, best)| origin.y < best) {
            first = Some((index, dy));
        }
    }
    below.or(first)
}

/// 反向映射：源稿 UTF-16 偏移落在哪个块的范围内；不在任何范围内时取最近的
/// 前一个块，再不行取第一个块。
pub fn origin_for_offset(origins: &[Origin], utf16: u64) -> Option<usize> {
    let mut containing = None;
    let mut preceding = None;
    for (index, origin) in origins.iter().enumerate() {
        let Some(range) = &origin.origin else { continue };
        if range.start.utf16 <= utf16 && utf16 < range.end.utf16.max(range.start.utf16 + 1) {
            containing = Some(index);
            break;
        }
        let previous_start = preceding.map_or(u64::MIN, |i: usize| origins[i].origin.as_ref().map_or(u64::MIN, |o| o.start.utf16));
        if range.start.utf16 <= utf16 && range.start.utf16 >= previous_start {
            preceding = Some(index);
        }
    }
    containing.or(preceding).or_else(|| origins.iter().position(|o| o.origin.is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin(key: &str, node: &str, page: u32, x: f32, y: f32, start: u64, end: u64) -> Origin {
        Origin {
            key: key.into(),
            node: node.into(),
            occurrence: node.into(),
            page,
            x,
            y,
            origin: Some(SourceOrigin {
                kind: "source".into(),
                file: "paper.ad".into(),
                precision: "block".into(),
                line: 1,
                start: Offset { utf16: start, utf8: start },
                end: Offset { utf16: end, utf8: end },
            }),
        }
    }

    // 取自 paper.ad 双栏论文的真实来源映射（第 2 页）。
    fn paper() -> Vec<Origin> {
        vec![
            origin("0", "sec-intro", 2, 62.36, 62.36, 208, 236),
            origin("4", "sec-related", 2, 62.36, 229.73, 501, 533),
            origin("8", "sec-method", 2, 62.36, 423.35, 734, 757),
            origin("9", "sec-time", 2, 62.36, 450.42, 759, 786),
            origin("9-1", "sec-time", 2, 307.0, 100.0, 759, 786),
        ]
    }

    #[test]
    fn hits_method_then_second_position() {
        let origins = paper();
        let (index, dy) = hit_anchor(&origins, 2, 90.0, 428.0).unwrap();
        assert_eq!(origins[index].occurrence, "sec-method");
        assert!((dy - 4.65).abs() < 0.01, "{dy}");
        let (index, dy) = hit_anchor(&origins, 2, origins[3].x + 20.0, origins[3].y + 5.0).unwrap();
        assert_eq!(origins[index].occurrence, "sec-time");
        assert!((dy - 5.0).abs() < 0.001, "{dy}");
    }

    #[test]
    fn distinguishes_duplicate_occurrences_by_column() {
        let origins = paper();
        assert_eq!(origins[hit_anchor(&origins, 2, 320.0, 105.0).unwrap().0].key, "9-1");
        assert_eq!(origins[hit_anchor(&origins, 2, 80.0, 470.0).unwrap().0].key, "9");
    }

    #[test]
    fn title_area_falls_back_to_first_anchor_and_other_pages_miss() {
        let origins = paper();
        assert_eq!(hit_anchor(&origins, 2, 100.0, 20.0).unwrap().0, 0);
        assert_eq!(hit_anchor(&origins, 1, 100.0, 20.0), None);
    }

    #[test]
    fn offset_maps_to_containing_then_preceding_block() {
        let origins = paper();
        assert_eq!(origin_for_offset(&origins, 770).unwrap(), 3);
        assert_eq!(origin_for_offset(&origins, 600).unwrap(), 1);
        assert_eq!(origin_for_offset(&origins, 10).unwrap(), 0);
    }

    #[test]
    fn coordinate_conversions_round_trip_at_any_scale() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for zoom in [0.5, 1.0, 1.7] {
                // 屏幕物理 px → 逻辑 px → pt。
                let (px, py) = (logical_from_physical(1200.0, scale), logical_from_physical(900.0, scale));
                let (pt_x, pt_y) = pt_from_widget(px, py, zoom);
                let (wx, wy) = widget_from_pt(pt_x, pt_y, zoom);
                assert!((wx - px).abs() < 0.01 && (wy - py).abs() < 0.01, "scale {scale} zoom {zoom}");
            }
        }
    }

    #[test]
    fn scroll_targets_page_two_method_block() {
        let (page_h, zoom, gap) = (841.89, 1.0, 24.0);
        let top = scroll_for(2, 423.35, page_h, zoom, gap, 200.0);
        assert!((top - (page_h + gap + 423.35 - 200.0)).abs() < 0.01, "{top}");
        assert_eq!(scroll_for(1, 0.0, page_h, zoom, gap, 200.0), 0.0);
    }
}
