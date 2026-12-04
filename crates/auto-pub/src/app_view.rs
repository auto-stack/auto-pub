//! 应用视图：左栏（文件操作、提示、导出面板、版式方案、诊断、大纲）、
//! 中栏（编辑器）与右侧页面视口。视图只读 `App` 状态。

use super::*;
use auto_ui_runtime::ui::code_editor;

impl App {
    pub(crate) fn app_view(&self) -> View<Msg> {
        let left = View::col()
            .style(&format!("w-[{LEFT_W:.0}px] shrink-0 h-full gap-2 p-3 border-r text-neutral-900"))
            .child(text("AutoPub", "text-sm font-bold text-neutral-900"))
            .child(text(self.title_line(), "text-xs text-neutral-800"))
            .child(
                View::row().spacing(6).child(btn("打开…", Msg::OpenDialog)).child(btn("新建", Msg::New)).child(btn("保存", Msg::Save)).child(btn("另存…", Msg::SaveAsDialog)).build(),
            )
            .child(View::row().spacing(6).child(btn("方案", Msg::LayoutToggle)).child(btn("诊断", Msg::DiagToggle)).child(btn("导出 PDF…", Msg::ExportStart)).build())
            .child(text(format!("保存：{}", self.save_status()), "text-xs text-neutral-800"))
            .child(text(format!("排版：{}", self.layout_status()), "text-xs text-neutral-800"))
            .children(self.notice_views())
            .children(self.export_views())
            .children(self.layout_panel())
            .children(self.diagnostics_panel())
            .child(text("大纲", "text-xs font-bold text-neutral-800 mt-2"))
            .child(self.outline_view())
            .build();

        let editor = View::col()
            .style(&format!("w-[{EDITOR_W:.0}px] shrink-0 h-full gap-1 min-h-0"))
            .child(
                View::row()
                    .spacing(6)
                    .style("items-center")
                    .child(btn("−", Msg::Zoom(0.8)))
                    .child(btn("+", Msg::Zoom(1.25)))
                    .child(btn("适合宽度", Msg::FitWidth))
                    .child(btn("100%", Msg::Actual))
                    .child(text(format!("{:.0}%", self.zoom * 100.0), "text-xs text-neutral-800"))
                    .build(),
            )
            .children(self.find_panel())
            .child(
                View::code_editor(EDITOR_KEY)
                    .value(self.editor_text.clone())
                    // AutoDown 没有专门的语法，先用 Markdown 的着色近似。
                    .lang("markdown")
                    .search(self.query.clone())
                    .line_numbers(true)
                    .font_size(13.0)
                    .on_change(Msg::EditorChanged)
                    .style("flex-1 min-h-0 border")
                    .build(),
            )
            .build();

        // 双轴滚动：页面保持自然宽度，不被视口横向压扁。
        let pages = View::scrollable(View::col().spacing(PAGE_GAP as u16).style("p-6 items-start").children(self.page_views()).build())
            .auto_scroll()
            .axes(auto_ui_runtime::ui::scroll::ScrollAxes::BOTH)
            .on_scroll(Msg::Scrolled)
            .style("flex-1 h-full min-w-0")
            .build();

        View::row().style("h-full").child(left).child(editor).child(pages).build()
    }

    fn title_line(&self) -> String {
        format!("{}{}", if self.doc.is_dirty() { "● " } else { "" }, self.doc.display_name())
    }

    fn find_panel(&self) -> Vec<View<Msg>> {
        if !self.find_open {
            return vec![];
        }
        let selection = code_editor::code_editor_cursor(EDITOR_KEY).filter(|(_, _, bytes)| *bytes > 0).map(|(line, col, bytes)| format!("选区：{} 行 {} 列起，{bytes} 字节", line + 1, col + 1));
        let mut items = vec![View::row()
            .spacing(6)
            .child(View::input("查找（正则）").value(self.query.clone()).on_text(Msg::Query).style("w-[220px] border text-neutral-900").build())
            .child(btn("下一个", Msg::FindNext))
            .child(btn("关闭", Msg::FindToggle))
            .build()];
        items.push(text(selection.unwrap_or_else(|| "没有选区".into()), "text-xs text-neutral-800"));
        vec![View::col().style("gap-1 p-2 border border-neutral-400").children(items).build()]
    }

    fn notice_views(&self) -> Vec<View<Msg>> {
        let Some(notice) = &self.notice else { return vec![] };
        let mut row = View::row().style("flex-wrap gap-2");
        for (index, (label, _)) in notice.choices.iter().enumerate() {
            row = row.child(btn(label, Msg::Notice(index)));
        }
        vec![View::col()
            .style("gap-2 p-2 border border-amber-500 bg-amber-50")
            .child(text(format!("[{}] {}", notice.kind, notice.text), "text-xs text-neutral-900"))
            .child(row.build())
            .build()]
    }

    fn export_views(&self) -> Vec<View<Msg>> {
        let Some(check) = &self.export else { return vec![] };
        let preset_name = self.presets.selected().map(|p| p.name.clone()).unwrap_or_default();
        let mut lines = vec![
            text("导出 PDF", "text-xs font-bold text-neutral-900"),
            text(format!("版式：{preset_name}（{}）", check.preset), "text-xs text-neutral-800"),
            text(format!("稿件：修订 {}{}", check.doc_revision, if check.dirty { " · 含未保存的修改" } else { " · 已保存" }), "text-xs text-neutral-800"),
            text(format!("页数：{}", check.pages), "text-xs text-neutral-800"),
            text("保存位置：确认后选择", "text-xs text-neutral-800"),
        ];
        match &check.blocked {
            Some(reason) => lines.push(text(format!("检查结果：不能导出 —— {reason}"), "text-xs text-red-700")),
            None => lines.push(text("检查结果：通过", "text-xs text-emerald-700")),
        }
        if !check.warnings.is_empty() {
            lines.push(text(format!("警告（{}）：{}", check.warnings.len(), check.warnings.join("；")), "text-xs text-amber-700"));
        }
        if check.blocked.is_none() && self.pdf.as_ref().map(|p| p.revision) != Some(check.display_revision) {
            lines.push(text("正在取回 PDF…", "text-xs text-neutral-500"));
        }
        let ready = check.blocked.is_none() && self.pdf.as_ref().map(|p| p.revision) == Some(check.display_revision);
        let mut row = View::row().style("gap-2");
        if ready {
            row = row.child(btn("选择位置并导出…", Msg::ExportConfirm));
        }
        row = row.child(btn("关闭", Msg::ExportClose));
        lines.push(row.build());
        vec![View::col().style("gap-1 p-2 border border-neutral-400").children(lines).build()]
    }

    fn layout_panel(&self) -> Vec<View<Msg>> {
        if !self.layout_open {
            return vec![];
        }
        let mut items = vec![text("版式方案", "text-xs font-bold text-neutral-900")];
        for preset in &self.presets.presets {
            let mark = if self.presets.selected == preset.id { "● " } else { "○ " };
            items.push(btn(&format!("{mark}{}", preset.name), Msg::Preset(preset.id.clone())));
        }
        let params = self.selected_preset().params;
        let shown = if params.is_empty() { "模板默认".to_string() } else { params.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("，") };
        items.push(text(format!("参数：{shown}"), "text-xs text-neutral-800"));
        items.push(btn("保存为默认方案", Msg::SavePresets));
        vec![View::col().style("gap-1 p-2 border border-neutral-400").children(items).build()]
    }

    fn diagnostics_panel(&self) -> Vec<View<Msg>> {
        if !self.diagnostics_open {
            return vec![];
        }
        let diagnostics = &self.preview.diagnostics;
        let mut items = vec![text(format!("诊断（{}）· 第 {} 版", diagnostics.len(), self.preview.revision), "text-xs font-bold text-neutral-900")];
        if diagnostics.is_empty() {
            items.push(text("无诊断", "text-xs text-emerald-700"));
        }
        for (index, diag) in diagnostics.iter().enumerate().take(8) {
            let style = if diag.is_error() { "text-xs text-red-700" } else { "text-xs text-amber-700" };
            items.push(btn(&format!("{} {}", diag.code, diag.message), Msg::DiagPick(index)));
        }
        items.push(text("点一条诊断跳到源稿里的对应位置；点页面回到正文。", "text-[11px] text-neutral-500"));
        vec![View::col().style("gap-1 p-2 border border-neutral-400").children(items).build()]
    }

    fn outline_view(&self) -> View<Msg> {
        let items: Vec<View<Msg>> = match &self.outline {
            None => vec![text("大纲解析中…", "text-xs text-neutral-500")],
            Some(outline) if outline.headings.is_empty() => vec![text("没有标题", "text-xs text-neutral-500")],
            Some(outline) => outline
                .headings
                .iter()
                .enumerate()
                .map(|(index, heading)| {
                    let indent = "  ".repeat(heading.level.saturating_sub(1) as usize);
                    btn(&format!("{indent}{}", heading.text), Msg::OutlinePick(index))
                })
                .collect(),
        };
        View::scrollable(View::col().spacing(2).children(items).build()).style("flex-1 min-h-0").build()
    }

    fn page_views(&self) -> Vec<View<Msg>> {
        let Some(display) = &self.preview.display else {
            return vec![text(if self.preview.status == Status::Idle { "打开一份 .ad 开始排版" } else { "等待首次排版…" }, "text-neutral-500 p-6")];
        };
        let stale = !self.preview.display_is_current();
        display
            .pages
            .iter()
            .map(|page| {
                let number = page.number;
                let (w, h) = (page.width * self.zoom, page.height * self.zoom);
                let marker_y = self
                    .selected
                    .and_then(|i| self.preview.origins().get(i))
                    .filter(|o| o.page == number)
                    .map(|o| o.y * self.zoom);
                let mut marker = View::col().style("w-2 shrink-0");
                if let Some(y) = marker_y {
                    marker = marker.child(View::SpacePx { width: 8.0, height: y.max(0.0) });
                    marker = marker.child(View::col().style("w-2 h-[3px] bg-emerald-600").build());
                }
                let content = match self.preview.page(number) {
                    Some(image) => View::image_styled(image.data_url.to_string(), &format!("w-[{w:.2}px] h-[{h:.2}px] bg-white shadow")),
                    None => View::col()
                        .style(&format!("w-[{w:.2}px] h-[{h:.2}px] bg-muted items-center justify-center"))
                        .child(text(format!("第 {} 页渲染中…", number), "text-xs text-neutral-500"))
                        .build(),
                };
                let hit = View::MouseArea {
                    content: Box::new(content),
                    on_enter: None,
                    on_exit: None,
                    on_double_click: None,
                    on_click: Some(Msg::PageClick(number)),
                    on_context_menu: None,
                    on_release: None,
                    on_move: Some(auto_ui_runtime::ui::view::PointerMoveHandler::new(move |x, y| Msg::PageMove(number, x, y))),
                    logical_extent: Some((page.width, page.height)),
                    style: None,
                };
                let mut col = View::row().style("items-start gap-2").child(marker.build()).child(hit);
                if stale {
                    col = col.child(View::col().style("w-14 shrink-0").child(text(format!("第 {} 版", display.revision), "text-[11px] text-amber-700")).build());
                }
                col.build()
            })
            .collect()
    }
}
