# PLAN-005 原生界面按图改造：结果

平台：Windows 10.0.26200 x64 · 入口：`auto_ui_runtime::ui::iced::run_app_with_title::<App>`（Rust 组件入口，不是桌面宿主会话路径）· 旁车：`tools/session-host.mjs` + AutoDown 085 `PreviewSession`。

## 1. T-01 实现基线（2026-12-04）

| 项 | 结果 |
| --- | --- |
| `main` | `abeec3c`（001～004 源码、测试、文档与文本证据）+ `e429617`（界面参考图、证据截图与 PDF）。未推送 |
| 工作树 / 分支 | `D:/autostack/auto-pub-plan-005` · `plan/005-native-ui-design-alignment`，自 `e429617` 检出 |
| 源码快照 | `app_view.rs` `ebae668847ee`、`app.rs` `949991c4bc80`、`preview.rs` `2ece2b3f54e5`，与计划 §4 记录一致 |
| 会话测试 | 工作树里 `node --test tests/session.test.mjs` 6 / 6 通过（Python 用 `PLAN085_PYTHON` 指向主检出的 `.tools/venv`；工作树没有建虚拟环境） |
| 构建 | `cargo build --release` 在工作树通过（`Finished release`，9 分 03 秒；目标目录复用主检出） |
| 上游版本 | auto-ui `ec2dcf32`（比 [上游缺口](upstream-gaps.md) 记录的 `6540e53c` 多 13 个提交，均在图表组件，未改 `code_editor`、`popover`、滚动相关文件）· auto-lang `cc2df856`（`042fb226` + 19）· auto-down `680255b`、auto-man `dc6edc4` 未变。上游工作区有未提交改动，本仓库未触碰 |

T-01 只核对能力，不改源码。下列结论来自 auto-ui `ec2dcf32` 的源码阅读；标「待实测」的项在对应步骤里用原生截图和事件记录核对。

## 2. AutoUI 能力（组件入口）

| 能力 | 结论 | 依据 | 005 的做法 |
| --- | --- | --- | --- |
| 弹窗 | 可用。`View::Popover { anchor, content, placement, open, on_dismiss }`，`placement` 取 `Modal`；投影层按 `is_modal_chrome()` 加全窗口遮罩并吞掉遮罩外点击 | `ui/view.rs:1397`、`iced/renderer/projection.rs:2399`、`iced/popover.rs` | T-05 的导出弹窗用 `Modal`。Esc 触发 `on_dismiss`；面板未处理的按键（含 Tab）被弹窗截获，**Tab 不会在弹窗内循环**，焦点顺序待 T-05 实测 |
| 浅色主题 | 可用，但组件入口不会自动桥接：需自己调用 `ui::style::theme::set_dark_mode(false)` 和 `ui::code_editor::set_theme_source(false, accent)`。`View::code_editor(..).style(..)` 在组件入口被忽略 | `code_editor/theme.rs:387`、`projection.rs:1696` | T-02 在构建视图前设置浅色主题与浅色编辑器，截图核对行号、选区与查找着色 |
| 读取选区两端 | **不可用**。`code_editor_cursor` 只给光标行、列和选中字节数；`CodeEditorCore` 没有公开的选区读取方法 | `code_editor/core/mod.rs:1140`、`:2592` | 见 §4 降级与新缺口 G-04 |
| 设置选区 | **不可用**。`code_editor_set_cursor` 只放光标并清除选区 | `core/mod.rs:1177`、`:2717` | 同上 |
| 源稿范围高亮 | **不可用**。没有任意范围的高亮、标记或装饰接口；只有 `.search(正则)` 的匹配着色和当前行高亮 | `view.rs:3926-4050`（builder 全部方法） | 页面 → 源稿：把范围首行按字面转义后放进 `.search()` 着色，并把光标放到范围起点。待 T-02 实测；跨行范围只着色首行 |
| 编辑器滚到某行 | 没有公开的滚到行函数。`code_editor_set_cursor` 会让目标行进入分页窗口，但不发滚动；`code_editor_with(key, \|c\| c.sync_external_scroll(.., y))` 是组件入口唯一生效的编辑器滚动 | `core/mod.rs:1177`、`:2333`、`devtools.rs:2750` | 定位后用 `caret_offset_y()` 读光标位置，按需 `sync_external_scroll`；T-02 实测 |
| AutoDown 块编辑器 | auto-ui 另有 `View::AutodownEditor`（feature `autodown`），有选区读写 `set_doc_selection`/`doc_selection`。**未评估**：它是另一套编辑引擎，换用会重做 004 的编辑器取证 | `ui/autodown_editor/core.rs:910` | 005 不换编辑器，记入 G-04 的备选方案 |
| 可拖动分隔线 | **不可用**。没有分隔面板视图；表格列宽拖动只在 VM 装配路径可达 | `view.rs:4052-4106`、`iced/table_resize.rs` | 宽/窄窗口用断点样式类（`md:` 等，响应 `window_width()`）切换布局，不做拖动调宽 |
| 窗口与视口尺寸 | 可用。`ui::style::theme::window_width()/window_height()` 在组件入口随窗口 resized 更新；分区视口用 `ScrollMetrics.viewport_w/h` 和 `MouseArea.logical_extent` 读 | `devtools.rs:5463`、`view.rs:408` | T-02 用同一视口几何做适合宽度、缩放、锚点和点击映射 |
| 程序化滚动（页视口） | 仍不可用，与 G-01 一致：`offset()` 和控制器意图队列只在宿主会话更新尾部排空，`TickWrap::update` 不排空 | `renderer/host.rs:4733`、`:4795`、`devtools.rs:5400` | 继续 `drive_scroll` 的滚轮兼容路径 |
| 键盘焦点 | `Component::take_focus_request` 可把焦点交给指定控件；编辑器用 `code_editor_with(.., set_focused(true))` | `component.rs:57`、`devtools.rs:5478` | T-02/T-05 核对定位后焦点在编辑器、弹窗打开后焦点在弹窗内 |

## 3. 出版会话能提供的信号

对 `paper.ad` 依次提交四版，记录见 [`005/t01-signals.json`](005/t01-signals.json)（字体清单只留条数与首项）：

| 状态 | `status` | `diagnostics` 实例 | 显示版本 |
| --- | --- | --- | --- |
| 正常 | `success` | `[]` | 当前修订 |
| 悬空引用（`](#sec-time)` 改成 `](#sec-nope-zz)`） | `error` | `{ code: "E_REF_DANGLING", message: "ref from block-2#3 targets unknown node: sec-nope-zz", details: { from: "auto templates/main.at" } }` | 上次成功版 |
| 前言未知键 | `warning` | `{ code: "W_FRONTMATTER_UNKNOWN_KEY", key: "zz_unknown_key", detail: "preserved in document metadata" }` | 当前修订（有 PDF） |
| 缺图 | `error` | `{ code: "E_RESOURCE_MISSING", message: "Image not found: assets/zz-not-there.svg" }` | 上次成功版 |

- **诊断没有级别字段。** 级别由 `status` 和代码前缀确定：`E_` 为错误（阻塞导出），`W_` 为警告（可导出，`preview-session.mjs:653` 允许 success/warning 导出）。错误的文字在 `message`，警告的文字在 `detail`（个别带 `key`），**不在 `message`**。诊断都没有源位置（O-04）。
- **出版检查可用的依据**：

| 检查项 | 可核实的依据 | 不能证明的部分 |
| --- | --- | --- |
| 引用 | 当前修订排版成功即无悬空引用；失败时 `E_REF_DANGLING` 点名缺失的节点 | 没有「引用了几处、是否都解析」的清单；文献条目格式错误只有 `E_BIB_ENTRY` |
| 图片 | `display.manifest.images[]`：名称、SHA-256、字节数；缺失时 `E_RESOURCE_MISSING` 或 `W_RESOURCE_MISSING` | 没有图片在页面上是否显示的依据 |
| 字体 | `manifest.requestedFonts`、`manifest.fontsUsed`（PDF 实际用到的字族）；请求字族不在 Typst 清单时 `W_FONT_MISSING` | 样稿请求 `Noto Serif SC`、`Noto Sans SC`，实际只用到前者——「请求的字族都在清单中」可以证明，「每个字族都被用到」不能 |

- **导出缩略图**：`page(revision, 1)` 返回当前显示版本第 1 页的 PNG，与 `pdf(revision)` 来自同一产物（同一 `display.revision`、`pdfHash`），可作为弹窗里的真实首页缩略图。
- **页面块几何**：`display.origins[]` 每块只有起点 `x`、`y`（页内 pt）、页码和源稿 `start/end`，**没有宽高**。页面上只能做块起点标记，块内着色需要上游给出块终点或矩形（见 O-06）。

## 4. 降级表示

| 场景 | 计划里的要求 | 本批做法 |
| --- | --- | --- |
| 正文选区 → 页面块 | 读选区两端，选区完整落在一个块内时标记 | 读不到两端。改为按**光标所在行**所属的块标记页面（`code_editor_cursor` 的行号可读）；选区两端接入后换成按真实选区判断。V-05 的「正反向选区」「跨块选区」因此**保持待完成** |
| 页面块 → 源稿 | 在已验证的源范围显示高亮 | 光标放到范围起点，并用 `.search()` 着色范围首行；跨行只着色首行 |
| 页面块高亮 | 页边标记，块内着色需可靠几何 | 页边 3 px 标记（键盘或点击选中的块深色，光标所在块浅色），块名显示在状态栏；无块内着色 |
| 分隔线 | 宽窗口可拖动调整 | 固定分栏（导航 248 px，编辑栏占剩余的 38%），窄窗口折叠导航、正文与预览一次显示一个 |
| 编辑器滚到定位行 | 定位后源范围可见 | 组件入口没有编辑器滚动通道，也读不到滚动偏移：用光标矩形（仅可见时有值）反推偏移，向编辑器投递滚轮，光标进入可见区域后校正 |

## 5. 新增的上游条目（待取号）

| 编号 | 仓库 | 现象 | 最小需求 | 复现 |
| --- | --- | --- | --- | --- |
| G-04 | auto-ui | `code_editor` 在组件入口读不到选区两端，也不能设置选区或高亮任意范围 | `code_editor_selection(key) -> Option<(start, end)>`（字节或行/列偏移）、`code_editor_set_selection(key, start, end)`、按范围着色的接口；`AutodownEditor` 的 `doc_selection` 可作参考 | `code_editor_cursor` 对任意选区只返回字节数；`code_editor/core/mod.rs` 无公开选区方法 |
| O-06 | auto-down | `origins[]` 只有块起点的页内坐标，没有范围尺寸，无法在页面上给块着色 | 锚点带块终点或页内矩形 | `state.display.origins[0]` 只有 `x`、`y`、`page` |

两者在取号前先在目标仓核查现有条目；G-04 不影响 005 其余步骤，双向联动验收保持待完成。

## 6. 待实测

| 项 | 步骤 |
| --- | --- |
| `Modal` 弹窗的初始焦点、Tab、Esc、确认按钮的鼠标与键盘路径 | T-05 |
| 浅色编辑器下的行号、选区、查找着色与输入法预编辑 | T-02 |
| `.search()` 字面着色范围首行的效果与唯一性；`sync_external_scroll` 定位 | T-02 |
| 断点样式在组件入口随窗口宽度切换 | T-02 |
| 光标行 → 页面块标记在重复块上按出现号稳定选取 | T-02（已测，见 §7） |
| 浅色主题下查找着色与当前行底色的区分度 | 截图里被着色的行同时是光标所在行，两者颜色相近，肉眼分不清；需要人工确认或加大色差 |

## 7. T-02 写作工作台与页面视口（2026-12-04）

证据：[`005/v01/`](005/v01/)（`events.jsonl`、7 张截图）、[`005/v05/`](005/v05/)（`events.jsonl`、5 张截图）。入口 `auto-pub.exe --auto --out <abs> --stage v01` / `--stage v05`，200% DPI，窗口由脚本在 1600×1000 与 860×900 逻辑像素之间调整。两个阶段各跑一遍，检查全部通过；此前的几轮因脚本等待、断言写错和下文列出的缺陷重跑过，不计入。

| 检查 | 结果 | 记录 |
| --- | --- | --- |
| 宽窗口三栏 | 通过 | 窗口 1600：导航 248、编辑 514、预览 838（`ui.resize`） |
| 大纲选中对应源块 | 通过 | 点「方法」：光标到 0 起第 24 行，导航高亮 `sec-method`（`caretHeading`） |
| 页码翻页 | 通过 | 2 → 3 → 2，每次定位有 `scroll.reached` |
| 缩放与适合宽度不重排 | 通过 | 1.3 倍、适合宽度（预览 838 px 时 1.28 倍），排版修订与页图标签不变 |
| Ctrl+B / Ctrl+G / Ctrl+J | 通过 | 光标在「时间基准」正文：`jump.page` 到 `sec-time`（第 2 页），滚到目标误差 ≤0.25 px；回跳一致并高亮源稿首行 |
| 导航折叠、文件页签、写作/版式切换 | 通过 | 折叠后编辑栏从 514 变宽 |
| 窄窗口 | 通过 | 860 宽：导航折叠、只显示正文；切到预览后编辑栏为 0；可再展开导航；放回 1600 恢复三栏 |
| 光标所在块标记页面 | 通过 | 光标在第 27 行：`link.block` 为 `sec-time`、第 2 页；Ctrl+B 滚到误差 0.19 px |
| 同一块两次出现 | 通过 | `block-33` 在第 3 页出现两次（键 30、31，y 298.8 / 320.0 pt）；各点一次都回到 0 起第 92～96 行，光标在第 92 行，编辑器滚到光标处（偏移 0 → 1129，两步） |
| 版本失效清除联动 | 通过 | 改稿后排版进入 `Pending`：范围高亮与光标块标记均清除（`link.cleared`）；新版完成后点同一块恢复 |

单元测试：`cargo test --release --bin auto-pub style_tests` 1 / 1 通过（视图里用到的样式类都能被样式引擎识别）。

本步骤发现并修复的问题：

- 脚本读到的 `scroll` 状态一直为空（赋值被后一次整体赋值覆盖），此前「等滚动结束」实际只靠固定等待。已改为先写入再赋值。
- 页面点回源稿走「先取快照」的延迟路径时，定位记录丢了块键和源范围。已改为带完整记录（`snapshotLate: true`）。
- 编辑器定位后不滚动，用户看不到目标行。已加滚轮跟随（见 §4）。滚轮生效有一到几帧延迟，一次定位约 0.4～1 s。
- 顶栏占位曾把两行顶栏撑到半屏高，页面视口只剩 166 px。已改为零高度占位。
- 窗口处于最大化时忽略脚本调整尺寸。已在调整前还原。

仍未完成：正文选区驱动的页面标记、跨块选区（G-04）；块内着色（O-06）；125% / 150% DPI 下的 V-01。

## 8. T-03 单窗版式工作区（2026-12-04）

证据：[`005/v02/`](005/v02/)（`events.jsonl`、5 张截图、保存出的 `paper.autopub.json`）。入口 `auto-pub.exe --auto --out <abs> --stage v02`，200% DPI，窗口 1600×1000。7 项检查全部通过（此前两轮因字段变更未重排和脚本断言写错重跑，不计入）。

界面：左侧「版式方案」列出两套方案，下面是模板、纸张、字号（文本框）和栏数（按钮），覆盖了默认值的字段标「已覆盖默认值」，每个字段下方显示当前排版的生效值；右侧是同一个页面视口。字段规则与出版会话一致（`presets.rs` 的 `validate_params`）。

| 检查 | 结果 | 记录 |
| --- | --- | --- |
| 切换方案改变栏结构 | 通过 | 双栏：11 个块落在页面右半边；单栏：0 个 |
| 合法纸张 `a5` | 通过 | 页宽 595.3 → 419.5 pt，排版修订 3 → 4 |
| 合法字号 `11pt` | 通过 | 生效字号 `11pt`，修订 5 |
| 非法字段不发排版请求 | 通过 | `paper=us-legal`、`columns=9`：输入框红框并提示原因，排版修订停在 5，页面仍是上一版 |
| 留空沿用模板默认 | 通过 | 纸张清空后回到 `a4`，参数里不再有 `paper` |
| 源稿不被改写 | 通过 | 整个过程 `paper.ad` 散列不变、未变为脏；来回切换写作/版式也不写 |
| 保存方案并重开可用 | 通过 | 保存后文件选中 `academic-1col`，参数 `columns=1`、`fontSize=11pt`；切到双栏再重开，恢复为单栏及这两个参数 |

本步骤发现并修复的问题：改合法字段后排版修订号不变，没有真正重排（提交字段时没带上源稿）。

限制：方案的新建、复制、重命名没有做（计划范围外）；只有 `academic` 一个模板，模板字段是只读文字；没有下拉框控件，纸张和字号用文本框输入。

## 9. T-04 诊断抽屉与排版状态（2026-12-04）

证据：[`005/v03/`](005/v03/)（`events.jsonl`、5 张截图）。入口 `auto-pub.exe --auto --out <abs> --stage v03`，200% DPI，窗口 1600×1000。9 项检查全部通过（此前一轮因警告丢了键名重跑，不计入）。

界面：编辑栏页签右侧是「诊断 N」开关；抽屉在编辑区下方，每条显示级别（错误 / 警告）、代码与文字、可靠位置及依据（按消息里的名字 / 按诊断指出的键 / 按块出现号）和「定位」按钮；没有可靠位置时写明原因，不给行号。新一版排版带来错误时自动展开，Ctrl+D 收起/展开。当前修订不能导出时顶部按钮变灰，状态栏写原因；预览顶部保留旧版提示条。

| 检查 | 结果 | 记录 |
| --- | --- | --- |
| 错误诊断进入抽屉并可定位 | 通过 | 悬空引用：第 3 版 `Error`，`E_REF_DANGLING` 级别为错误，抽屉自动展开 |
| 预览标注旧页版本 | 通过 | 显示版本停在 2，当前修订 3 |
| 错误时按钮与快捷键都不能导出 | 通过 | 按钮与 Ctrl+E 得到同一条原因「当前稿没有成功排版（Error），显示的是第 2 版的旧页面」，没有写出任何文件 |
| 诊断定位到源稿 | 通过 | 光标到 0 起第 12 行（含 `sec-nope`），依据是消息里的名字 |
| Ctrl+D 收起与展开 | 通过 | 两次按键各翻转一次 |
| 修复后新修订恢复导出 | 通过 | 第 5 版 `Success`，抽屉显示无诊断，导出资格恢复 |
| 迟到的结果不覆盖最后一版 | 通过 | 连续提交警告版和原稿：最终为第 7 版 `Success`，无诊断 |
| 警告的级别、文字与按键定位 | 通过 | `W_FRONTMATTER_UNKNOWN_KEY`：级别警告，文字附键名 `zz_unknown_key`，按键名定位到 0 起第 6 行；仍可导出 |
| 无可靠位置时不编造行号 | 通过 | 损坏的图片：`E_TYPST_COMPILE`「failed to parse SVG」，抽屉写「无法定位：诊断不带源位置……」，点定位后光标不动 |

本步骤发现并修复的问题：警告诊断带的键名（如未知的前言键）读入时被丢弃，抽屉里只有一句说明。已保留键名并支持按键名定位。

说明：按钮在不能导出时仍可点击，点击后与快捷键一样给出原因（原因同时显示在导出弹窗里，见 T-05）。
