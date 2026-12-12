//! 应用视图：顶栏、写作工作台（导航栏、编辑栏、页面视口）、版式工作区与状态栏。
//! 视图只读 `App` 状态；各栏宽度取自 [`App::geometry`]，与点击映射和滚轮投递共用。

use super::*;
use auto_ui_runtime::ui::view::{PopoverAnchor, PopoverPlacement};

/// 当前修订不能导出时的导出按钮样式；按钮仍可点，用来说明原因。
const PRIMARY_OFF: &str = "bg-neutral-300 text-neutral-600 rounded-md px-4 py-1.5 text-sm";
const PRIMARY: &str = "bg-[#0b6b4f] text-white rounded-md px-4 py-1.5 text-sm hover:bg-[#0a5a43]";
const TAB_ON: &str = "bg-[#0b6b4f] text-white rounded-md px-5 py-1.5 text-sm";
const TAB_OFF: &str = "text-neutral-800 rounded-md px-5 py-1.5 text-sm hover:bg-black/5";
const TOOL: &str = "text-neutral-800 rounded-md px-2 py-1 text-sm hover:bg-black/5";
const TOOL_ON: &str = "bg-[#dcebe3] text-neutral-900 rounded-md px-2 py-1 text-sm";
const ROW_ON: &str = "w-full text-left px-3 py-1.5 text-sm rounded-md bg-[#dcebe3]";
const ROW: &str = "w-full text-left px-3 py-1.5 text-sm rounded-md hover:bg-black/5";
const BORDER: &str = "border-neutral-300";

/// 占满行内剩余宽度的空白。
fn fill() -> View<Msg> {
    View::col().style("flex-1 h-0").build()
}

fn tab(label: &str, on: bool, msg: Msg) -> View<Msg> {
    View::button_styled(label.to_string(), msg, if on { TAB_ON } else { TAB_OFF })
}

fn tool(label: &str, on: bool, msg: Msg) -> View<Msg> {
    View::button_styled(label.to_string(), msg, if on { TOOL_ON } else { TOOL })
}

impl App {
    pub(crate) fn app_view(&self) -> View<Msg> {
        let geometry = self.geometry();
        let body = if self.workspace_layout { self.layout_view(geometry) } else { self.writing_view(geometry) };
        let mut base = View::col()
            .style("h-full gap-0 bg-[#f4f3ec] text-neutral-900")
            .child(self.top_bar());
        if self.web.open {
            base = base.child(self.web_panel());
        }
        let base = base
            .child(body)
            .child(self.status_bar())
            .build();
        // 导出弹窗：全窗口遮罩的模态层，Esc 或点遮罩关闭（等同取消）。
        if self.export.is_some() {
            View::Popover {
                anchor: PopoverAnchor::Widget(Box::new(base)),
                content: Box::new(self.export_modal()),
                placement: PopoverPlacement::ModalExplicit,
                open: true,
                on_dismiss: Some(Msg::ExportClose),
            }
        } else {
            base
        }
    }

    /// 导出弹窗：左侧是确认字段与出版检查，右侧是将要保存的 PDF 的真实首页。
    fn export_modal(&self) -> View<Msg> {
        let Some(check) = &self.export else { return View::col().style("w-0 h-0").build() };
        let preset_name = self.presets.selected().map(|p| p.name.clone()).unwrap_or_default();
        let stem = self.doc.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "未命名".into());
        let ready = self.export_ready();
        let field = |label: &str, value: &str| {
            View::row()
                .spacing(12)
                .style("items-center")
                .child(text(label, "w-16 shrink-0 text-xs text-neutral-600"))
                .child(text(value.to_string(), "flex-1 border border-neutral-300 rounded-md px-2 py-1 text-sm text-neutral-900"))
                .build()
        };
        let mut left: Vec<View<Msg>> = vec![
            text("确认导出的内容", "text-xs font-bold text-neutral-900"),
            field("版式", &preset_name),
            field("源稿版本", &format!("第 {} 版 · {}", check.doc_revision, if check.dirty { "含未保存的修改" } else { "已保存" })),
            field("页数", &format!("{} 页", check.pages)),
            field("文件名", &format!("{stem}.pdf")),
            text("保存位置在确认后用系统对话框选择。", "text-[11px] text-neutral-500"),
            text("出版检查", "text-xs font-bold text-neutral-900"),
        ];
        for item in &check.checks {
            let (mark, mark_style) = match item["state"].as_str() {
                Some("pass") => ("✓", "text-emerald-700"),
                Some("warn") => ("!", "text-amber-700"),
                Some("blocked") => ("×", "text-red-700"),
                _ => ("—", "text-neutral-500"),
            };
            left.push(View::row()
                .spacing(8)
                .style("items-start")
                .child(text(mark, &format!("w-4 shrink-0 text-sm font-bold {mark_style}")))
                .child(View::col()
                    .spacing(1)
                    .style("flex-1 min-w-0")
                    .child(text(item["name"].as_str().unwrap_or("").to_string(), "text-xs font-bold text-neutral-900"))
                    .child(text(item["detail"].as_str().unwrap_or("").to_string(), "text-[11px] text-neutral-600"))
                    .build())
                .build());
        }
        let (status, status_style) = match (&check.blocked, ready) {
            (Some(reason), _) => (format!("不能保存：{reason}"), "text-xs text-red-700"),
            (None, false) => ("正在取回 PDF…".to_string(), "text-xs text-neutral-500"),
            (None, true) => (format!("PDF 已就绪，散列 {}…", check.pdf_hash.chars().take(12).collect::<String>()), "text-xs text-emerald-800"),
        };
        left.push(text(status, status_style));

        let thumb = match self.preview.page(1).filter(|_| ready) {
            Some(image) => View::image_styled(image.data_url.to_string(), "w-[250px] border border-neutral-300 shadow"),
            None => View::col().style("w-[250px] h-[330px] bg-neutral-100 items-center justify-center").child(text("缩略图载入中…", "text-xs text-neutral-500")).build(),
        };
        let thumb_caption = if ready { format!("第 1 页，共 {} 页；与将要保存的 PDF 是同一产物", check.pages) } else { "将要保存的 PDF 的首页".to_string() };
        let right = View::col().spacing(6).style("items-center").child(thumb).child(text(thumb_caption, "text-[11px] text-neutral-600 w-[250px]")).build();

        let mut footer = View::row().spacing(8).style("items-center justify-end").child(fill());
        let cancel = View::button_styled(
            if check.blocked.is_some() { "关闭" } else { "取消" }.to_string(),
            Msg::ExportClose, "text-neutral-900 border border-neutral-400 rounded-md px-4 py-1.5 text-sm",
        );
        footer = footer.child(View::FocusTarget {
            id: EXPORT_CANCEL.to_owned(), activation: Some(Msg::ExportClose), keys: Vec::new(),
            on_focus: Some(Msg::ExportFocused(false)), on_blur: None, child: Box::new(cancel),
        });
        if ready {
            footer = footer.child(View::FocusTarget {
                id: EXPORT_SAVE.to_owned(), activation: Some(Msg::ExportConfirm), keys: Vec::new(),
                on_focus: Some(Msg::ExportFocused(true)), on_blur: None,
                child: Box::new(View::button_styled("保存 PDF…".to_string(), Msg::ExportConfirm, PRIMARY)),
            });
        } else if check.blocked.is_none() {
            footer = footer.child(text("保存 PDF…", PRIMARY_OFF));
        }
        View::col()
            .style("w-[760px] gap-0 bg-white rounded-lg border border-neutral-300 shadow-xl")
            .child(
                View::row().spacing(8).style("w-full items-center justify-between px-5 py-3 border-b border-neutral-300")
                    .child(text("导出 PDF", "text-base font-bold text-neutral-900"))
                    .child(tool("×", false, Msg::ExportClose))
                    .build(),
            )
            .child(View::row().spacing(20).style("items-start p-5").child(View::col().spacing(8).style("flex-1 min-w-0").children(left).build()).child(right).build())
            .child(View::col().style("px-5 py-3 border-t border-neutral-300").child(footer.build()).build())
            .build()
    }

    fn web_panel(&self) -> View<Msg> {
        use web::Action::*;
        let panel = &self.web;
        let opts = &panel.options;
        let field = |key: &'static str, label: &'static str, value: &str, style: &str| {
            View::input(label).value(value.to_owned())
                .on_text(move |v| Msg::Web(Field(key,v))).style(style).build()
        };
        let mut templates = View::row().spacing(6).style("items-center");
        for (label,id) in [("经典随笔","classic"),("现代博客","modern"),("技术文章","technical")] {
            templates = templates.child(tool(label,opts.template == id, Msg::Web(Template(id))));
        }
        let first = templates.child(fill())
            .child(tool("手机 375", false, Msg::Web(Preview(375))))
            .child(tool("桌面 1280", false, Msg::Web(Preview(1280)))).build();
        let small = "w-[60px] border border-neutral-300 rounded px-2 py-1 text-sm bg-white";
        let params = View::row().spacing(8).style("items-center")
            .child(text("字号", "text-xs")).child(field("font","18",&opts.font,small))
            .child(text("栏宽", "text-xs")).child(field("width","720",&opts.width,small))
            .child(text("强调色", "text-xs")).child(field("accent","#116559",&opts.accent,
                "w-[104px] border border-neutral-300 rounded px-2 py-1 text-sm bg-white"))
            .build();
        let mut export = View::row().spacing(8).style("items-center")
            .child(text("输出目录", "text-xs"))
            .child(field("output","输入新目录的完整路径",&panel.output,
                "flex-1 min-w-0 border border-neutral-300 rounded px-2 py-1 text-sm bg-white"));
        if panel.prior.is_some() {
            export = export.child(tool("取消", false, Msg::Web(Cancel)))
                .child(View::button_styled("确认覆盖",Msg::Web(Confirm),PRIMARY));
        } else {
            export = export.child(View::button_styled("导出网页",Msg::Web(Export),
                if panel.busy() {PRIMARY_OFF} else {PRIMARY}));
        }
        let mut rows = View::col().spacing(6).style("w-full shrink-0 px-4 py-2 bg-white border-b border-neutral-300")
            .child(first).child(params).child(export.build());
        if !panel.status.is_empty() { rows = rows.child(text(&panel.status, "text-xs text-neutral-700")); }
        rows.build()
    }

    fn top_bar(&self) -> View<Msg> {
        let layout = self.workspace_layout;
        View::col()
            .style(&format!("shrink-0 gap-0 border-b {BORDER}"))
            .child(
                View::row()
                    .spacing(8)
                    .style("items-center px-3 py-2")
                    .child(text("▦ AutoPub", "text-sm font-bold text-neutral-800"))
                    .child(text(format!("— {}", self.title_line()), "text-sm text-neutral-600"))
                    .build(),
            )
            .child(
                View::row()
                    .style("w-full items-center justify-between px-3 py-2")
                    .child(View::row().spacing(4).child(tab("写作", !layout, Msg::Workspace(false))).child(tab("版式", layout, Msg::Workspace(true))).build())
                    .child(View::row().spacing(8).style("items-center")
                        .child(text(self.selected_preset().name, "text-xs text-neutral-700"))
                        .child(tab("网页", self.web.open, Msg::Web(web::Action::Toggle)))
                        .child(View::button_styled("导出 PDF".to_string(), Msg::ExportStart, if self.export_blocker().is_none() || ui_off("gate") { PRIMARY } else { PRIMARY_OFF }))
                        .build())
                    .build(),
            )
            .build()
    }

    /// 写作工作台：导航栏、编辑栏与页面视口。窄窗口一次只显示正文或预览。
    fn writing_view(&self, geometry: Geometry) -> View<Msg> {
        let mut row = View::row().style("flex-1 min-h-0 w-full");
        if geometry.nav_w > 0.0 {
            row = row.child(self.nav_column(geometry));
        }
        if geometry.editor_w > 0.0 {
            let editor_w = if geometry.narrow { geometry.editor_w } else { geometry.editor_w - DIVIDER_W };
            row = row.child(self.editor_column(Geometry { editor_w, ..geometry }));
        }
        if !geometry.narrow {
            row = row.child(View::MouseArea {
                content: Box::new(View::col().style("w-2 h-full bg-[#dedbd3] shrink-0").build()),
                on_enter: None, on_exit: None, on_double_click: None,
                on_click: Some(Msg::DividerStart), on_context_menu: None, on_release: None,
                on_move: None, logical_extent: None, style: None,
            });
        }
        if geometry.preview_w > 0.0 {
            row = row.child(self.preview_column(geometry));
        }
        let panes = row.build();
        if geometry.narrow {
            panes
        } else {
            View::MouseArea {
                content: Box::new(panes),
                on_enter: None, on_exit: Some(Msg::DividerStop), on_double_click: None,
                on_click: None, on_context_menu: None, on_release: Some(Msg::DividerStop),
                on_move: Some(auto_ui_runtime::ui::view::PointerMoveHandler::new(|x, _| Msg::DividerMove(x))),
                logical_extent: None, style: None,
            }
        }
    }

    fn nav_column(&self, geometry: Geometry) -> View<Msg> {
        let files = self.nav_tab_files;
        View::col()
            .style(&format!("w-[{:.0}px] shrink-0 h-full min-h-0 gap-0 bg-[#faf9f4] border-r {BORDER}", geometry.nav_w))
            .child(
                View::row()
                    .spacing(4)
                    .style("items-center px-2 py-2")
                    .child(tool("☰", false, Msg::NavToggle))
                    .child(tool("大纲", !files && !self.notes.open, Msg::NavTab(false)))
                    .child(tool("文件", files && !self.notes.open, Msg::NavTab(true)))
                    .child(tool("笔记", self.notes.open, Msg::Note(notes_panel::Action::Open)))
                    .build(),
            )
            .child(if self.notes.open { self.notes_view() } else if files { self.file_views() } else { self.outline_view() })
            .build()
    }

    fn notes_view(&self) -> View<Msg> {
        use auto_pub::annotations::{Filter,Kind};
        use notes_panel::Action::*;
        let p=&self.notes;
        let active=p.filter.unwrap_or(Filter::Open);
        let mut col=View::col().spacing(8).style("w-full p-2")
            .child(text("私人笔记 · 仅本机", "text-sm font-bold text-neutral-800"));
        if p.store.is_none() {
            col=col.child(text(if self.doc.path.is_none() {"请先保存稿件"} else {&p.status},"text-xs text-amber-800"));
            if self.doc.path.is_some() { col=col.child(tool("重试读取",false,Msg::Note(Retry))); }
            return col.build();
        }
        if p.editing() {
            col=col.child(View::input("写下你的想法").value(p.body.clone()).on_text(|s|Msg::Note(Text(s)))
                .style("w-full px-2 py-2 text-sm bg-white rounded border border-neutral-300").build())
                .child(View::row().spacing(6)
                    .child(View::button_styled("保存笔记",Msg::Note(Commit),PRIMARY))
                    .child(tool("取消",false,Msg::Note(Cancel))).build());
        } else {
            col=col.child(tool("＋ 整稿笔记",false,Msg::Note(Begin(Kind::Document))))
                .child(text("选中文字可批注或标记。仅放置光标时标记整行。","w-full text-xs text-neutral-500"));
        }
        if !p.status.is_empty() {
            col=col.child(text(&p.status,if p.dirty() {"text-xs text-red-700"} else {"text-xs text-neutral-600"}));
        }
        if p.dirty() { col=col.child(tool("重试保存",false,Msg::Note(Retry))); }
        let mut filters=View::row().spacing(2).style("items-center");
        for (name,f) in [("未解决",Filter::Open),("已解决",Filter::Resolved),("待定位",Filter::Lost)] {
            filters=filters.child(tool(name,f==active,Msg::Note(Show(f))));
        }
        col=col.child(filters.build());
        let mut cards=Vec::new();
        for note in p.store.iter().flat_map(|s|s.all()).filter(|n|n.matches(active)) {
            let id=note.id;
            let kind=match note.kind {Kind::Highlight=>"私人标记", Kind::Document=>"整稿", Kind::Comment=>"批注"};
            let mut card=View::col().spacing(5).style("w-full p-2 bg-white rounded border border-neutral-200")
                .child(text(format!("{kind}  #{id}"),"text-xs font-bold text-emerald-800"));
            if let Some(anchor)=&note.anchor {
                let quote:String=anchor.quote.chars().take(80).collect();
                card=card.child(text(quote,"w-full text-xs bg-[#ffe7ed] text-neutral-700 px-1 py-1"));
            }
            if !note.body.is_empty() { card=card.child(text(&note.body,"w-full text-sm text-neutral-900")); }
            let mut row=View::row().spacing(3);
            if p.deleting==Some(id) {
                row=row.child(tool("确认删除",false,Msg::Note(ConfirmDelete(id))))
                    .child(tool("取消",false,Msg::Note(Cancel)));
            } else {
                if active==Filter::Lost {
                    row=row.child(tool("重连",false,Msg::Note(Reconnect(id))));
                } else {
                    if note.anchor.is_some() {row=row.child(tool("定位",false,Msg::Note(Visit(id))));}
                    row=row.child(tool(if note.resolved {"重开"} else {"解决"},false,Msg::Note(Resolve(id,!note.resolved))));
                }
                row=row.child(tool("编辑",false,Msg::Note(Edit(id)))).child(tool("删除",false,Msg::Note(Remove(id))));
            }
            cards.push(card.child(row.build()).build());
        }
        if cards.is_empty() {cards.push(text("此分类还没有笔记","text-xs text-neutral-500 px-2 py-2"));}
        View::col().style("flex-1 min-h-0 w-full").child(col.build())
            .child(View::scrollable(View::col().spacing(8).style("w-full p-2").children(cards).build())
                .style("flex-1 min-h-0 w-full").build()).build()
    }

    fn file_views(&self) -> View<Msg> {
        let mut items = vec![
            text("文件", "text-sm font-bold px-3 pt-1"),
            text(format!("路径：{}", self.doc.path.as_deref().map(|p| p.display().to_string()).unwrap_or_else(|| "未命名".into())), "text-xs text-neutral-700 px-3"),
            text(format!("资源根：{}", self.doc.resource_root().as_deref().map(|p| p.display().to_string()).unwrap_or_else(|| "（未保存）".into())), "text-xs text-neutral-700 px-3"),
            text(format!("{} 个字符 · {} 行", self.doc.text.chars().count(), self.doc.text.split_inclusive('\n').count()), "text-xs text-neutral-700 px-3"),
            View::row()
                .spacing(6)
                .style("flex-wrap px-3 py-2")
                .child(btn("打开…", Msg::OpenDialog))
                .child(btn("新建", Msg::New))
                .child(btn("保存", Msg::Save))
                .child(btn("另存…", Msg::SaveAsDialog))
                .build(),
            View::row().spacing(6).style("px-3 pb-2").child(btn("版式方案", Msg::LayoutToggle)).child(btn("诊断", Msg::DiagToggle)).build(),
        ];
        items.extend(self.notice_views());
        items.extend(self.layout_panel());
        items.extend(self.diagnostics_panel());
        View::scrollable(View::col().spacing(6).children(items).build()).style("flex-1 min-h-0").build()
    }

    fn inline_tools(&self) -> View<Msg> {
        use visual::palette::{Style, TOOLS};
        let active = self.writing.palette;
        let colors = [
            "text-[#b42335]", "text-[#086b4c]", "text-[#174ca2]", "text-neutral-700",
            "bg-[#ffee99]", "bg-[#ffd5e1]", "bg-[#cfe8ff]", "bg-neutral-100",
        ];
        let mut menu = View::col().spacing(6).style("bg-white rounded-lg border border-neutral-200 p-3");
        for (row, title) in ["字色", "底色"].iter().enumerate() {
            let mut line = View::row().spacing(4).style("items-center")
                .child(text(*title, "text-xs text-neutral-600"));
            for i in row * 4..row * 4 + 4 {
                let (label, style) = TOOLS[i];
                let border = if active == Some(i) { "border-[#0b6b4f]" } else { "border-neutral-200" };
                let css = format!("{} {border} border rounded-md text-sm px-2 py-1 hover:bg-black/5", colors[i]);
                line = line.child(View::button_styled(label.to_owned(), Msg::InlineStyle(style), &css));
            }
            menu = menu.child(line.build());
        }
        let palette = View::Popover {
            anchor: PopoverAnchor::Widget(Box::new(tool("配色", active.is_some(), Msg::Palette))),
            content: Box::new(menu.child(text("方向键选择    Enter 应用    Esc 取消", "text-xs text-neutral-500")).build()),
            placement: PopoverPlacement::Bottom,
            open: active.is_some(),
            on_dismiss: Some(Msg::Palette),
        };
        View::row().style("items-center px-2 py-1 border-b border-neutral-200")
            .child(tool("加粗", false, Msg::Bold))
            .child(tool("斜体", false, Msg::InlineStyle(Style::Italic)))
            .child(tool("下划线", false, Msg::InlineStyle(Style::Underline)))
            .child(palette)
            .child(tool("私人标记",false,Msg::Note(notes_panel::Action::Begin(auto_pub::annotations::Kind::Highlight))))
            .child(tool("批注",false,Msg::Note(notes_panel::Action::Begin(auto_pub::annotations::Kind::Comment))))
            .build()
    }

    fn editor_column(&self, geometry: Geometry) -> View<Msg> {
        View::col()
            .style(&format!("w-[{:.0}px] shrink-0 h-full min-h-0 gap-0 border-r {BORDER}", geometry.editor_w))
            .child(
                View::row()
                    .spacing(2)
                    .style("items-center bg-[#e9e7de] px-2 py-1")
                    .child(View::row().spacing(2).style("items-center bg-white rounded-md px-3 py-1.5").child(text(self.doc.display_name(), "text-sm text-neutral-800")).child(text("×", "text-sm text-neutral-500")).build())
                    .child(fill())
                    .child(tool(if self.writing.visual() { "源码" } else { "可视化" }, false, Msg::SwitchEditor))
                    .child(tool(&format!("诊断{}", self.diag_badge()), self.diag_open, Msg::DiagToggle))
                    .build(),
            )
            .children(self.find_panel())
            .child(if self.writing.visual() {
                View::col().style("flex-1 min-h-0 w-full bg-white")
                    .child(self.inline_tools())
                    .child(View::scrollable(View::AutodownEditor {
                        key: self.writing.key(),
                        value: self.writing.seed().to_owned(),
                        is_final: true,
                        on_change: Some(Msg::EditorChanged(self.writing.epoch())),
                        on_focus: None,
                        on_link: None,
                        placeholder: Some("开始写作…".into()),
                        style: None,
                    }).offset((0., self.writing.scroll)).style("flex-1 min-h-0 w-full").build())
                    .build()
            } else {
                View::code_editor(EDITOR_KEY)
                    .value(self.editor_text.clone())
                    // AutoDown 没有专门的语法，先用 Markdown 的着色近似。
                    .lang("markdown")
                    .search(self.query.clone())
                    .line_numbers(true)
                    .font_size(13.0)
                    .on_change(Msg::EditorChanged(self.writing.epoch()))
                    .build()
            })
            .child(self.diagnostics_drawer())
            .build()
    }

    fn diag_badge(&self) -> String {
        let errors = self.preview.diagnostics.iter().filter(|d| d.is_error()).count();
        let warnings = self.preview.diagnostics.len() - errors;
        match (errors, warnings) {
            (0, 0) => String::new(),
            (0, warnings) => format!(" {warnings}"),
            (errors, 0) => format!(" {errors}"),
            (errors, warnings) => format!(" {errors}+{warnings}"),
        }
    }

    /// 编辑区下方的诊断抽屉：级别、问题、能否定位及定位动作。没有可靠位置时说明原因。
    fn diagnostics_drawer(&self) -> View<Msg> {
        if !self.diag_open {
            return View::col().style("h-0").build();
        }
        let diagnostics = &self.preview.diagnostics;
        let mut items: Vec<View<Msg>> = vec![View::row()
            .spacing(8)
            .style("items-center px-3 py-1 border-b border-neutral-300 bg-[#faf9f4]")
            .child(text(format!("PDF 诊断（{}）· 第 {} 版", diagnostics.len(), self.preview.revision), "text-xs font-bold text-neutral-900"))
            .child(fill())
            .child(tool("收起", false, Msg::DiagToggle))
            .build()];
        if diagnostics.is_empty() {
            items.push(text("当前修订没有诊断", "text-xs text-emerald-800 px-3 py-2"));
        }
        for (index, diag) in diagnostics.iter().enumerate().take(50) {
            let target = self.diagnostic_target(diag);
            let (chip, chip_style) = if diag.is_error() { ("错误", "text-red-700 bg-red-50 border-red-300") } else { ("警告", "text-amber-800 bg-amber-50 border-amber-500") };
            let chip_style = format!("shrink-0 text-[11px] border rounded-md px-1 {chip_style}");
            let mut row = View::col().spacing(4).style("w-full px-3 py-1 border-b border-neutral-200")
                .child(View::row().spacing(8).style("items-center")
                    .child(text(format!(" {chip} "), &chip_style))
                    .child(text(&diag.code,"text-xs font-bold text-neutral-900")).build())
                .child(text(App::diag_text(diag), "w-full text-xs text-neutral-900"));
            row = match &target {
                Ok((how, line)) => row
                    .child(text(format!("第 {} 行 · {}", line.0 + 1, match *how { "token" => "按消息里的名字", "key" => "按诊断指出的键", _ => "按块出现号" }), "shrink-0 text-[11px] text-neutral-600"))
                    .child(View::button_styled("定位".to_string(), Msg::DiagPick(index), TOOL)),
                Err(reason) => row.child(text(format!("无法定位：{reason}"), "shrink-0 text-[11px] text-neutral-500")),
            };
            items.push(row.build());
        }
        items.push(text("出版层的诊断不带源位置；定位依据是消息里的名字或块出现号。", "text-[11px] text-neutral-500 px-3 py-1"));
        View::col()
            .style("shrink-0 h-[170px] border-t border-neutral-300 bg-white")
            .child(View::scrollable(View::col().children(items).build()).style("flex-1 min-h-0").build())
            .build()
    }

    fn preview_column(&self, geometry: Geometry) -> View<Msg> {
        let total = self.preview.display.as_ref().map_or(0, |d| d.pages.len());
        let bar_style = format!("items-center px-3 py-2 border-b {BORDER}");
        let mut bar = View::row().spacing(4).style(&bar_style);
        if geometry.narrow {
            bar = bar
                .child(tool("正文", !self.narrow_preview, Msg::NarrowPane(false)))
                .child(tool("预览", self.narrow_preview, Msg::NarrowPane(true)))
                .child(tool("☰", self.nav_open, Msg::NavToggle));
        } else {
            bar = bar.child(tool("‹", false, Msg::PageStep(-1))).child(text(format!("{} / {total}", self.page_index), "bg-white border rounded-md px-3 py-1 text-sm text-neutral-800")).child(tool("›", false, Msg::PageStep(1)));
        }
        bar = bar.child(fill());
        if !geometry.narrow {
            bar = bar.child(tool("−", false, Msg::Zoom(0.8))).child(tool("+", false, Msg::Zoom(1.25))).child(tool("适合宽度", self.fit_width, Msg::FitWidth)).child(tool("100%", !self.fit_width && (self.zoom - 1.0).abs() < 0.01, Msg::Actual));
        }
        bar = bar.child(text(format!("{:.0}%", self.zoom * 100.0), "text-xs text-neutral-600 w-12 text-right"));

        let mut column = View::col().style(&format!("flex-1 min-w-0 h-full min-h-0 gap-0")).child(bar.build());
        // 当前修订的排版未成功时，预览顶部持续标明正在显示的旧版本。
        // 预览顶部的版本提示条固定占一行：布局样式不变，只切换背景色和文字。
        // 若按状态增删节点或改它的高度，下面的滚动容器会被重建，已滚到的位置被重置
        // （004 主流程的旧页点击因此点空）。
        let stale = self.preview.display.as_ref().filter(|_| !self.preview.display_is_current());
        let (strip_bg, strip_text, strip_text_style) = match stale {
            Some(display) => {
                let status = match self.preview.status {
                    Status::Error => "排版失败",
                    _ => "排版中",
                };
                ("bg-amber-50 border-amber-500", format!("显示的是第 {} 版的旧页面 · 当前第 {} 版{status}", display.revision, self.preview.revision), "text-xs text-amber-800")
            }
            None => match &self.preview.display {
                Some(display) => ("bg-[#f4f3ec]", format!("预览：第 {} 版（当前修订）", display.revision), "text-xs text-neutral-600"),
                None => ("bg-[#f4f3ec]", "预览：还没有排版结果".to_string(), "text-xs text-neutral-600"),
            },
        };
        let strip_style = format!("items-center px-3 py-1 border-b {strip_bg} {BORDER}");
        column = column.child(View::row().style(&strip_style).child(text(strip_text, strip_text_style)).build());
        // 双轴滚动：页面保持自然宽度，不被视口横向压扁。
        column = column.child(
            View::scrollable(View::col().spacing(PAGE_GAP as u16).style("p-6 items-start").children(self.page_views()).build())
                .auto_scroll()
                .axes(auto_ui_runtime::ui::scroll::ScrollAxes::BOTH)
                .on_scroll(Msg::Scrolled)
                .style("flex-1 h-full min-h-0")
                .build(),
        );
        column.build()
    }

    /// 版式工作区：左侧方案与字段，右侧是同一页面视口。字段合法时才写入方案并重排。
    fn layout_view(&self, geometry: Geometry) -> View<Msg> {
        let preset = self.selected_preset();
        let effective = |key: &str| self.preview.display.as_ref().and_then(|d| d.manifest["config"][key].as_str()).map(str::to_string);
        let mut items: Vec<View<Msg>> = vec![text("版式方案", "text-base font-bold"), text(format!("模板：{}（{} · {}）", preset.name, preset.template, preset.template_version), "text-xs text-neutral-700")];
        for p in &self.presets.presets {
            let on = self.presets.selected == p.id;
            items.push(View::button_styled(format!("{}{}", if on { "● " } else { "○ " }, p.name), Msg::Preset(p.id.clone()), if on { ROW_ON } else { ROW }));
        }

        // 文本字段：留空沿用模板默认值；非法值就地提示，不发起排版。
        for (key, label, placeholder) in [("paper", "纸张", "a4 / a5 / iso-b5 / us-letter / 16:9"), ("fontSize", "字号", "如 11pt")] {
            let shown = self.layout_drafts.get(key).or_else(|| preset.params.get(key)).cloned().unwrap_or_default();
            let overridden = preset.params.contains_key(key);
            items.push(text(format!("{label}{}", if overridden { "（已覆盖默认值）" } else { "" }), "text-xs text-neutral-700"));
            let error_style = if self.layout_errors.contains_key(key) { "border-red-600" } else { BORDER };
            let input_style = format!("w-full border rounded-md text-neutral-900 px-2 py-1 {error_style}");
            items.push(
                View::input(placeholder).value(shown).on_text(move |value| Msg::LayoutField(key.to_string(), value)).style(&input_style).build(),
            );
            if let Some(error) = self.layout_errors.get(key) {
                items.push(text(format!("不能应用：{error}"), "text-xs text-red-700"));
            } else {
                items.push(text(format!("当前排版：{}", effective(if key == "fontSize" { "font_size" } else { "paper" }).unwrap_or_else(|| "—".into())), "text-[11px] text-neutral-500"));
            }
        }

        // 栏数：按钮选择。
        let columns = self.layout_drafts.get("columns").or_else(|| preset.params.get("columns")).cloned().unwrap_or_else(|| effective("columns").unwrap_or_default());
        let mut row = View::row().spacing(6);
        for n in ["1", "2", "3"] {
            row = row.child(tool(&format!("{n} 栏"), columns == n, Msg::LayoutField("columns".to_string(), n.to_string())));
        }
        items.push(text(format!("栏数{}", if preset.params.contains_key("columns") { "（已覆盖默认值）" } else { "" }), "text-xs text-neutral-700"));
        items.push(row.build());
        if let Some(error) = self.layout_errors.get("columns") {
            items.push(text(format!("不能应用：{error}"), "text-xs text-red-700"));
        }
        let mono = preset.params.get("colorMode").is_some_and(|value| value == "mono");
        items.push(View::row().spacing(6)
            .child(tool("彩色", !mono, Msg::LayoutField("colorMode".into(), "color".into())))
            .child(tool("黑白", mono, Msg::LayoutField("colorMode".into(), "mono".into())))
            .build());
        if mono {
            items.push(text("字色转下划线，底色转浅灰。", "text-xs text-neutral-600"));
        }
        items.push(btn("保存为默认方案", Msg::SavePresets));
        let left = View::col().spacing(8).style("w-[320px] shrink-0 h-full p-4 border-r bg-[#faf9f4]").children(items).build();
        View::row().style("flex-1 min-h-0 w-full").child(left).child(self.preview_column(Geometry { nav_w: 0.0, editor_w: 320.0, ..geometry })).build()
    }

    /// 光标所在块的页边标记；与键盘选中的块相同时只画一个。
    pub(crate) fn caret_marker_shown(&self) -> bool {
        self.caret_block.is_some() && (self.editor_selection.is_some() || self.caret_block != self.selected)
    }

    fn status_bar(&self) -> View<Msg> {
        let (saved, color) = if self.doc.is_dirty() { ("● 未保存的修改", "text-amber-700") } else { ("✓ 已保存", "text-emerald-800") };
        let mut bar = View::row()
            .spacing(16)
            .style(&format!("shrink-0 items-center px-3 py-1.5 border-t text-xs text-neutral-700 {BORDER}"))
            .child(text(saved, color))
            .child(text(format!("排版：{}", self.layout_status()), "text-xs text-neutral-700"));
        if let Some((origin, page)) = self.caret_block.and_then(|i| self.preview.origins().get(i)).map(|o| (o.occurrence.as_str(), o.page)) {
            bar = bar.child(text(format!("当前块：{origin} · 第 {page} 页"), "text-xs text-neutral-700"));
        }
        if self.range_revision.is_some() {
            bar = bar.child(text("已高亮页面块对应的源稿范围", "text-xs text-emerald-800"));
        }
        if let Some(reason) = self.export_blocker().filter(|_| !ui_off("gate")) {
            bar = bar.child(text(format!("PDF 导出不可用：{reason}"), "text-xs text-amber-800"));
        }
        bar.child(fill()).child(text(format!("第 {} 版", self.preview.revision), "text-xs text-neutral-700")).build()
    }

    fn title_line(&self) -> String {
        format!("{}{}", if self.doc.is_dirty() { "● " } else { "" }, self.doc.display_name())
    }

    fn find_panel(&self) -> Vec<View<Msg>> {
        if !self.find_open {
            return vec![];
        }
        let selection = self.writing_cursor()
            .filter(|(_, _, bytes)| *bytes > 0)
            .map(|(line, col, bytes)| format!("选区：{} 行 {} 列起，{bytes} 字节", line + 1, col + 1));
        let mut items = vec![View::row()
            .spacing(6)
            .style("items-center p-2 border-b bg-white")
            .child(View::input("查找（正则）").value(self.query.clone()).on_text(Msg::Query).style("w-[220px] border rounded-md text-neutral-900").build())
            .child(btn("下一个", Msg::FindNext))
            .child(btn("关闭", Msg::FindToggle))
            .build()];
        items.push(text(selection.unwrap_or_else(|| "没有选区".into()), "text-xs text-neutral-700 px-2 pb-1 bg-white"));
        vec![View::col().style(&format!("gap-1 border-b {BORDER}")).children(items).build()]
    }

    fn notice_views(&self) -> Vec<View<Msg>> {
        let Some(notice) = &self.notice else { return vec![] };
        let mut row = View::row().style("flex-wrap gap-2");
        for (index, (label, _)) in notice.choices.iter().enumerate() {
            row = row.child(btn(label, Msg::Notice(index)));
        }
        vec![View::col()
            .style("gap-2 p-2 border-b border-amber-500 bg-amber-50")
            .child(text(format!("[{}] {}", notice.kind, notice.text), "text-xs text-neutral-900"))
            .child(row.build())
            .build()]
    }

    fn layout_panel(&self) -> Vec<View<Msg>> {
        if !self.layout_open {
            return vec![];
        }
        let mut items = vec![text("版式方案", "text-sm font-bold")];
        for preset in &self.presets.presets {
            let mark = if self.presets.selected == preset.id { "● " } else { "○ " };
            items.push(btn(&format!("{mark}{}", preset.name), Msg::Preset(preset.id.clone())));
        }
        let params = self.selected_preset().params;
        let shown = if params.is_empty() { "模板默认".to_string() } else { params.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("，") };
        items.push(text(format!("参数：{shown}"), "text-xs text-neutral-700"));
        items.push(btn("保存为默认方案", Msg::SavePresets));
        vec![View::col().style("gap-1 p-2 border rounded-md border-neutral-300").children(items).build()]
    }

    fn diagnostics_panel(&self) -> Vec<View<Msg>> {
        if !self.diagnostics_open {
            return vec![];
        }
        let diagnostics = &self.preview.diagnostics;
        let mut items = vec![text(format!("诊断（{}）· 第 {} 版", diagnostics.len(), self.preview.revision), "text-sm font-bold")];
        if diagnostics.is_empty() {
            items.push(text("无诊断", "text-xs text-emerald-700"));
        }
        for (index, diag) in diagnostics.iter().enumerate().take(8) {
            items.push(btn(&format!("{} {}", diag.code, diag.message), Msg::DiagPick(index)));
        }
        items.push(text("点一条诊断跳到源稿里的对应位置；点页面回到正文。", "text-[11px] text-neutral-500"));
        vec![View::col().style("gap-1 p-2 border rounded-md border-neutral-300").children(items).build()]
    }

    fn outline_view(&self) -> View<Msg> {
        let items: Vec<View<Msg>> = match &self.outline {
            None => vec![text("大纲解析中…", "text-xs text-neutral-500 p-3")],
            Some(outline) if outline.headings.is_empty() => vec![text("没有标题", "text-xs text-neutral-500 p-3")],
            Some(outline) => outline
                .headings
                .iter()
                .enumerate()
                .map(|(index, heading)| {
                    // 一级标题带展开符，下级缩进。
                    let (bullet, pad) = if heading.level <= 1 { ("▸ ", 0) } else { ("", (heading.level as usize - 1) * 2) };
                    let label = format!("{}{bullet}{}", "　".repeat(pad / 2), heading.text);
                    View::button_styled(label, Msg::OutlinePick(index), if self.caret_heading == Some(index) { ROW_ON } else { ROW })
                })
                .collect(),
        };
        View::col().style("flex-1 min-h-0 p-2").child(View::scrollable(View::col().spacing(1).children(items).build()).style("flex-1 min-h-0").build()).build()
    }

    fn page_views(&self) -> Vec<View<Msg>> {
        let Some(display) = &self.preview.display else {
            return vec![text(if self.preview.status == Status::Idle { "打开一份 .ad 开始排版" } else { "等待首次排版…" }, "text-neutral-500 p-6")];
        };
        display
            .pages
            .iter()
            .map(|page| {
                let number = page.number;
                let (w, h) = (page.width * self.zoom, page.height * self.zoom);
                // 页边标记：键盘或点击选中的块（深色）与光标所在块（浅色）。
                let marker_y = |index: Option<usize>| index.and_then(|i| self.preview.origins().get(i)).filter(|o| o.page == number).map(|o| o.y * self.zoom);
                let navigation = self.selected.filter(|_| self.editor_selection.is_none() && self.preview.display_is_current());
                let (selected_y, caret_y) = (marker_y(navigation), marker_y(self.caret_block.filter(|_| self.caret_marker_shown() && !ui_off("marker"))));
                let marks: Vec<(f32, &str)> = selected_y.map(|y| (y, "bg-emerald-700")).into_iter().chain(caret_y.map(|y| (y, "bg-emerald-400"))).collect();
                let mut marker = View::col().style("w-2 shrink-0 gap-0");
                let mut at = 0.0;
                for (y, color) in marks.iter().filter(|(y, _)| *y >= 0.0) {
                    marker = marker.child(View::SpacePx { width: 8.0, height: y - at });
                    marker = marker.child(View::col().style(&format!("w-2 h-[3px] {color}")).build());
                    at = y + 3.0;
                }
                let content = match self.preview.page(number) {
                    Some(image) => View::image_styled(image.data_url.to_string(), &format!("w-[{w:.2}px] h-[{h:.2}px] bg-white shadow")),
                    None => View::col()
                        .style(&format!("w-[{w:.2}px] h-[{h:.2}px] bg-neutral-200 items-center justify-center"))
                        .child(text(if self.preview.wanted_pages.contains(&number) {
                            format!("第 {number} 页渲染中…")
                        } else { format!("第 {number} 页") }, "text-xs text-neutral-500"))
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
                View::row().style("items-start gap-2").child(marker.build()).child(hit).build()
            })
            .collect()
    }
}

#[cfg(test)]
mod style_tests {
    use super::*;
    use auto_ui_runtime::ui::style::Style;

    /// 视图里用到的样式类都要能被样式引擎识别；未识别的类不会生效。
    #[test]
    fn view_style_classes_are_known() {
        let classes = [
            PRIMARY, TAB_ON, TAB_OFF, TOOL, TOOL_ON, ROW_ON, ROW, BORDER, "h-full gap-0 bg-[#f4f3ec] text-neutral-900", "shrink-0 gap-0 border-b", "items-center px-3 py-2",
            "text-sm font-bold text-neutral-800", "text-sm text-neutral-600", "px-3 py-2", "flex-1 min-h-0 w-full", "border-r", "bg-[#faf9f4]", "items-center px-2 py-2",
            "text-sm font-bold px-3 pt-1", "text-xs text-neutral-700 px-3", "flex-wrap px-3 py-2", "px-3 pb-2", "flex-1 min-h-0", "items-center gap-2 bg-[#e9e7de] px-2 py-1",
            "items-center bg-white rounded-md px-3 py-1.5", "text-sm text-neutral-500", "items-center px-3 py-2 border-b", "bg-white border rounded-md px-3 py-1 text-sm",
            "text-xs text-neutral-600 w-12 text-right", "flex-1 min-w-0 h-full min-h-0 gap-0", "items-center gap-2 px-3 py-1 bg-amber-50 border-b border-amber-500", "text-xs text-amber-800",
            "p-6 items-start", "flex-1 h-full min-h-0", "text-base font-bold", "w-[320px] shrink-0 h-full p-4 border-r bg-[#faf9f4]", "shrink-0 items-center px-3 py-1.5 border-t text-xs text-neutral-700",
            "text-amber-700", "text-emerald-800", "items-center p-2 border-b bg-white", "w-[220px] border rounded-md text-neutral-900", "gap-1 border-b", "flex-wrap gap-2",
            "gap-2 p-2 border-b border-amber-500 bg-amber-50", "gap-1 p-2 border rounded-md border-neutral-300", "text-[11px] text-neutral-500", "flex-1 min-h-0 p-2",
            "w-2 shrink-0 gap-0", "w-2 h-[3px] bg-emerald-700", "w-2 h-[3px] bg-emerald-400", "bg-white shadow", "bg-neutral-200 items-center justify-center", "items-start gap-2",
            "text-neutral-500 p-6", "text-xs text-neutral-500 p-3",
        ];
        let mut unknown = Vec::new();
        for input in classes {
            let (_, unmapped) = Style::parse_reported(input);
            unknown.extend(unmapped);
        }
        assert!(unknown.is_empty(), "未识别的样式类：{unknown:?}");
    }
}
