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

## 10. T-05 PDF 导出弹窗（2026-12-04）

证据：[`005/v04/`](005/v04/)（`events.jsonl`、3 张截图）。入口 `auto-pub.exe --auto --out <abs> --stage v04`，200% DPI，窗口 1600×1000。10 项检查全部通过（此前一轮因切方案时静默关闭重跑，不计入）。

界面：`View::Popover`（`Modal`，带全窗口遮罩）居中弹出。左侧是确认导出的内容（版式、源稿版本与是否含未保存修改、页数、文件名）和出版检查，每项给出结论和依据；右侧是将要保存的 PDF 的真实首页，并注明与将保存的是同一产物。底部「取消」「保存 PDF…」；当前修订不能导出时只有「关闭」并写明原因。Esc 和点遮罩等同取消。保存位置沿用系统对话框与系统覆盖确认。

出版检查只显示能核实的依据（见 §3）：

| 项 | 通过 | 警告 | 阻塞 |
| --- | --- | --- | --- |
| 引用 | 当前修订排版成功（没有悬空引用） | — | `E_REF_DANGLING` / `E_CITE_AMBIGUOUS` / `E_BIB_ENTRY` |
| 字体 | 请求的字族都在 Typst 字体清单里，并给出 PDF 实际用到的数量 | `W_FONT_MISSING` | — |
| 图片 | 清单记录的图片数，均带内容散列；稿件没有图片时显示「未检查」 | `W_RESOURCE_MISSING` / `W_RESOURCE_PATH_ILLEGAL` | `E_RESOURCE_MISSING` |
| 其他警告 | — | 逐条列出代码与文字 | — |

| 检查 | 结果 | 记录 |
| --- | --- | --- |
| 成功时弹窗显示字段、检查与缩略图 | 通过 | 版式 `academic-2col`、修订 0、4 页；三项通过；PDF 与首页缩略图就绪 |
| 写出的 PDF 与确认的预览一致 | 通过 | 文件散列 `ff8c6309918e…` = 弹窗确认的 `pdfHash` |
| Esc 关闭弹窗且不写文件 | 通过 | 弹窗关闭，无写入事件 |
| 取消路径选择不写文件 | 通过 | 系统对话框取消，目标不存在，弹窗关闭 |
| 拒绝覆盖保持目标文件 | 通过 | 覆盖提示选「否」再取消：目标散列 `6f56ef6b16f9…` 前后一致 |
| 同意覆盖写出当前 PDF | 通过 | 选「是」：文件散列 = 当时写入记录的散列 |
| 警告有真实来源且可确认 | 通过 | 「其他警告：`W_FRONTMATTER_UNKNOWN_KEY`…（`zz_unknown_key`）」；确认后写出的文件散列等于确认的 `pdfHash` |
| 阻塞时不写入 | 通过 | 缺图：「不能保存：当前稿没有成功排版（Error）…」，「图片」为阻塞；系统对话框没有弹出，目标不存在 |
| 确认期间改正文则关闭本次写入 | 通过 | 「导出已停止：稿件在确认前被修改」，对话框没有弹出，目标不存在 |
| 确认期间切方案则关闭本次写入 | 通过 | 「版式方案已切换」，对话框没有弹出，目标不存在 |

本步骤发现并修复的问题：弹窗开着时切换方案会静默关闭弹窗。已改为关闭并提示重开，记入 `export.stopped`。

限制：
- 弹窗的初始焦点和 Tab 顺序没有验证；只验证了 Esc 关闭。「保存 PDF…」的键盘触发依赖焦点落在按钮上，未测。
- 没有可编辑的「文件名」字段，文件名在系统对话框里给出默认值。
- 保存位置不是在弹窗里先选再保存，而是点「保存 PDF…」时由系统对话框选择（与 004 一致）。
- 字体检查不能证明每个请求的字族都被用到（样稿请求 2 个，PDF 在干净稿里用到 2 个）。

## 11. T-06 最终版本的原生重放（2026-12-04）

最终版本：计划分支 `plan/005-native-ui-design-alignment` 的 T-06 提交（基于 `29f330c` 加本节的修复）。全部原生阶段在同一个 release 构建上顺序重放，证据在 [`005/final/`](005/final/)（各阶段的 `events` 记录、`main-01-open.png`、`main-08-stale-page.png`、`main-09-dangling-ref.png`、`v04-01-modal.png`、`recovery/`）。200% DPI 除特别说明外；100% 档用 `--dpi-unaware`。

| 阶段 | 结果 |
| --- | --- |
| V-01（`--stage v01`） | 13 项通过 |
| V-02（`--stage v02`） | 7 项通过 |
| V-03（`--stage v03`） | 9 项通过 |
| V-04（`--stage v04`） | 10 项通过 |
| V-05（`--stage v05`） | 5 项通过；正文选区与跨块选区保持待完成（G-04） |
| 滚动位置诊断（`--stage scrollkeep`） | 改稿重排前后页面视口都停在 1732 px |
| 004 主流程（`--stage main`，200% 与 100%） | 两档各 18 项带通过标记的记录全部通过，含 `editor.find` 与 `ap04.locate` |
| 恢复草稿（`crash` → `recover` → `crash` → `discard`） | 恢复：编辑器是草稿内容且未保存、磁盘散列不变；丢弃：草稿文件删除、磁盘不变 |

```
cargo test --release：lib 21、auto-pub 二进制 1（样式类）、editor_ime 2（1 项忽略，即 G-02）、workspace 5
node --test tests/session.test.mjs：6 / 6
```

构建与重放环境：目标目录复用主检出（`CARGO_TARGET_DIR=D:/autostack/auto-pub/target`），Python 用主检出的 `.tools/venv`；上游 auto-ui `ec2dcf32`、auto-lang 工作区有他人未提交的改动，单次构建因此要十分钟以上。

本步骤发现并修复的回归：

- **改稿后预览跳回顶部。** 新界面把旧版提示条按状态增删，排版一进入「排版中」提示条出现，页面滚动容器在视图树里被重建，滚动位置重置为 0；004 主流程的旧页点击因此点空。用开关逐段排查（关掉提示条后位置保住，另两处无关）后改为提示条固定占一行、只切换背景色和文字：当前时显示「预览：第 N 版（当前修订）」，失效时变成琥珀色的旧版提示。
- **脚本等待的竞态。** 应用在同一轮轮询里先记事件、后写状态，脚本等到滚动请求事件后立刻读状态会读到上一轮的值。两处等待前加了一拍的延时。

重放过程中两次不算数的运行：004 主流程 200% 档有一次卡在「另存为」的系统对话框直到超时（同一版本前后共跑五次，其余四次通过，原因未定位）；恢复流程第一次因输出目录里没有样稿、第二次因 `--file` 用了正斜杠路径而找不到草稿（见下）。

留下的限制与待办：

| 项 | 说明 |
| --- | --- |
| 恢复草稿按路径的原始写法做键 | 同一文件用正斜杠或反斜杠打开，草稿对不上，重开时不提示恢复。属于 002/004 的文件逻辑，005 没有改；建议查找时用文档状态里规范化后的路径 |
| 弹窗的初始焦点、Tab 顺序、「保存 PDF…」的键盘触发 | 未验证，只验证了 Esc 关闭 |
| 浅色主题下查找着色与当前行底色接近 | 截图里分不清，需要人工确认或加大色差 |
| `AUTOPUB_UI_OFF=strip,gate,marker` | 保留的排查开关（默认关闭）：分别关掉预览顶部提示条、导出变灰与状态栏提示、光标块标记。用于定位视图树改动引起的滚动位置重置 |
| 125% / 150% DPI、真实输入法 | 001 探针与 004 主流程已于 2026-12-05 在两档实测通过；本计划的 V-01 仍只在 200% 跑过。真实输入法经用户人工验证不通过（G-02） |
| 诊断抽屉里的文字换行较窄 | 行宽随编辑栏，长消息会折成三四行；可接受，未调整 |

## 12. Linux 构建、测试与启动（2026-12-04）

环境：WSL2 Ubuntu 22.04（WSLg，Wayland）、rustc 与 cargo 同 Windows 侧版本、Node v25.2.1、Python 3.10 用户目录里的 typst 0.15.2 / pypdfium2 5.15.2 / Pillow 12.3.0、`auto` 由 auto-man `dc6edc48` 源码构建（`0.1.0+unknown`）。auto-pub 取本分支 `f9373f5` 加第 12.1 节的测试修正，上游取各自已提交的源码，解压到 WSL 家目录，目标目录独立。这不是干净的机器：Python 与 Node 装在用户目录，`auto` 的版本字符串与 Windows 侧不同。

| 项 | 结果 |
| --- | --- |
| `cargo build --release --bin auto-pub` | 通过（主分支 `e429617` 与本分支各一次，约 9 分钟） |
| `cargo test --release` | lib 21、二进制 1、editor_ime 2（1 项忽略）、workspace 5，全部通过 |
| `node --test tests/session.test.mjs` | 6 / 6，连跑两次；双栏 3 页 / 单栏 4 页，右栏行 17 / 0 |
| 带旁车启动 5 次（各限 12 秒） | 2 次存活到超时且无错误；3 次在 2～3 秒以退出码 0 结束，各打印 3 行 `Io error: Broken pipe (os error 32)`，`events.jsonl` 只有 `app.start` |
| 原生取证阶段（V-01～V-05、`main`） | 未跑：`wininput` 在 Linux 是空实现，脚本依赖向自身窗口投递鼠标滚轮与后台读取状态 |

启动失败的三行 `Io error` 来自窗口后端，auto-pub 自己没有输出；早先不带旁车的 5 次启动里同样有 3 次这样退出，所以与旁车无关。两组使用的二进制不一定是同一次构建（期间为 Linux 空实现提交重新构建过），结论只针对「存在这种退出」，不是精确的失败率。存活的两次窗口标题为 AutoPub、1280×800，但没有核实内容是否渲染（未截图）。记为上游观察 O-07（[给上游的缺口与观察](upstream-gaps.md)）；WSLg 本身可能是原因，需要在真实 Linux 桌面上复现后再决定是否取号。

### 12.1 P-01 在 Linux 上失败：测试脚本的判定缺陷

修正前 P-01 在 Linux 上稳定失败（5 次全败）：`单栏正文不应有右栏行`。逐字核对单栏 PDF，唯一的「右栏行」在第 2 页，只有两个字符 `1`、`2`（x 306→528），是居中公式那一行的上下标。`tests/pdfgeom.py` 按行高中点聚类，上下标比主体高出一截，被聚成单独一行，起点在中线以右、跨度超过页宽 1/4，正好满足「右栏行」的条件。Linux 上只装了 Droid Sans Fallback 一种中文字体，公式落点与 Windows 不同，才暴露出来；版式本身是单栏。

修正：`pdfgeom.py` 的栏内文本行要求至少 6 个字符（`lines[]` 同时输出 `chars`）。Windows 上回归 6 / 6，双栏 4 页 / 单栏 4 页、右栏行 14 / 0，与修正前一致。

### 12.2 按 README 准备 Linux 环境时遇到的问题

| 问题 | 处理 |
| --- | --- |
| AutoDown 新检出的源码没有 `packages/engine/dist/parser.js`，`host/doc-parse.mjs` 引用它，会话测试只过 1 / 6 | 在 `auto-down/autodown` 执行 `pnpm install --frozen-lockfile` 与 `pnpm --filter @autodown/engine build`。Windows 侧的检出早已有构建产物，所以之前没暴露。记为上游观察 O-08（同上文件） |
| `prototypes/publishing/scripts/fetch-typst.mjs` 的发行版下载失败，回落到 `cargo install typst-cli`，随后打印「failed. Prepare manually」但退出码为 0 | 未用到：排版走 Python 的 typst 包，`toolinfo` 报告 typst 0.15.2。给 0.15.1 的 Linux 版手动解压到 `tools/typst-0.15.1/` 只为排除干扰，可以省略 |
| 排版状态为 `warning` | 诊断是 `unknown font family: noto serif sc` / `noto sans sc`：模板指定的字体在 Linux 上没装。不影响测试断言，但版式与 Windows 不同；安装 Noto Serif SC / Noto Sans SC 后才能对照 |
| `cargo test` 的工作区用例（E-01）在依赖没装齐时失败 | 装好 Python 包与 `auto` 后通过，不是代码问题 |
| WSL 里 cargo 继承了 git 配置的 `http.proxy=http://localhost:10809/`（只在 Windows 侧可用），拉取 crate 失败 | 构建前设 `CARGO_HTTP_PROXY=""` |

## 13. 2026-12-10 复审中的出版会话回归

| 环境与实际命令 | 结果 | 用时 |
| --- | --- | --- |
| Windows，`node --test tests/session.test.mjs`，AutoMan `5ad481d` 的现有二进制 | 1/6。P-01～P-05 的失败来自 `ace.engine/legacy-retired`，依赖自检通过。用相同样稿单独跑 ACE 路径时，`main.at` 返回 `ace.sys/text/source.syntax`（`expected fn, found ':'`）。 | 原会话测试 2.504 s |
| Windows，AutoMan `dc6edc48`，AutoLang `042fb226eb`，AutoUI `6540e53c`，AutoDown `680255b3` 和 AutoWeb `5d97406`，显式 `cargo build --offline -j 2 -p auto --bin auto --no-default-features --features core` | 构建通过，报告版本 `auto 0.1.0+plan-890-verified-r7-t19-135-gdc6edc4`。先前用 `c879b3e` 搭配这组后续依赖时，AutoMan HTTP 服务的 `ProgramSnapshot` 线程约束编译失败。 | 成功构建 198.758 s |
| Windows，`PLAN082_AUTO` 指向上述构建，`node --test tests/session.test.mjs` | 6/6 通过。P-01～P-05 各 10.092 / 14.361 / 7.454 / 11.043 / 11.166 s。依赖自检 0.274 s。 | 全程 55.002 s |
| WSL2 Ubuntu 22.04，`node --test tests/session.test.mjs`，复用 §12 准备的 Linux 版旧执行端和样稿 | 6/6 通过。P-01～P-05 各 6.482 / 13.229 / 5.410 / 6.875 / 7.535 s。依赖自检 0.203 s。 | 全程 39.94 s |

Windows 和 WSL 回归复用现有 P-01～P-05 样例和判定。DPI 与交互验收使用原生应用另行留证。

## 14. 2026-12-10 工作台与导出复审

候选实现 `6ef77f5`，AutoUI `b193c0af` 已落本地 `master`，原生程序通过 dev 配置预先构建。当前候选 EXE 的 SHA-256 为 `1f36f937744a795fe1a7c2196db14cfce9fc141f523cf8407f92787fe10abaa1`。截图和事件见 [本轮证据目录](005/review-2026-12-10/)。

| 原生回放 | 结果 | 准备与实测范围 |
| --- | --- | --- |
| V-01 | 96、120、144 DPI 各 14/14。第一次重放复现折叠导航后的栏宽回归，改为按可用宽度比例保存分隔线位置后通过。 | 96 DPI 用 `--dpi-unaware`，44.057 s。125% 和 150% 使用真实系统缩放，分别耗时 45.032 s、43.381 s。 |
| V-02 | 168 DPI，7 项通过。 | 48.171 s，包含实际排版、方案保存和重开。 |
| V-03 | 168 DPI，9 项通过。 | 36.884 s，包含悬空引用、迟到应答和错误恢复。 |
| V-04 | 168 DPI，12 项通过。 | 74.895 s。新增初始焦点、Tab／Shift+Tab、Enter、图片变更保护。导出样本的 SHA-256 为 `61706a7a87e01d71088c65d8aa5502e0f2b8b8e6eb1ef03c7b2d20049efff53e`，与预览事件一致。 |
| V-05 | 168 DPI，7 项通过，包括正反方向同一区间、跨块清除和源稿多行范围。 | 49.125 s。第一次用 Windows 投递按键测得正向选区，反向及跨块没有形成选区。复跑调用真实编辑器按键处理器产生选区，页面命中走应用的同一命中处理路径。 |
| Rust 界面样式用例 | `app::app_view::style_tests::view_style_classes_are_known` 1/1 通过。 | dev 准备 12.956 s，实际二进制执行 0.430 s。 |
| Rust 全工作区 | 29 项通过，1 项忽略。工作区测试使用重建的 AutoMan `dc6edc48`。 | 两轮机器占用检查分别等待 57.116 s 和 57.138 s 后退出。成功重跑前等待 34.301 s，`cargo test --offline -j 2 --no-run` 准备 9.618 s。 |

| Rust 测试目标 | 通过 / 忽略 | 二进制执行实际墙钟时间 |
| --- | ---: | ---: |
| `auto_pub` 库 | 21 / 0 | 0.079 s |
| `editor_ime` | 2 / 1 | 0.690 s |
| `workspace` | 5 / 0 | 0.209 s |
| `auto-pub` | 1 / 0 | 0.155 s |
| `auto-pub-winit-ping` | 0 / 0 | 0.060 s |
| `auto-pub-probe` | 0 / 0 | 0.114 s |

由构建元数据发现上述六个目标，发现与清理未单独计时。`editor_ime` 忽略的是已有的 `ime_commit_should_be_undoable`，由 [G-02](upstream-gaps.md#跟踪决定) 跟踪。

### V-01 的两档 Windows 实机补测

桌面解锁后，通过 Windows「设置 → 系统 → 屏幕」依次设置缩放 125% 和 150%。每次以相同的 `6ef77f5` 原生二进制启动 `auto-pub.exe --auto --out <目录> --stage v01`。程序读取窗口的实际 DPI。操作包括拖分隔线、大纲定位、翻页、缩放、适合宽度、键盘回跳、折叠导航、切换窄窗预览及恢复三栏。两档都从 100% 页图倍率放大到 130%，再切到适合宽度，排版始终是第 2 版。结束后在显示设置中回读确认已恢复 175%。

| 系统缩放 | 窗口 DPI | 宽窗口／窄窗口截图尺寸（px） | 结果与证据 |
| --- | ---: | --- | --- |
| 125% | 120 | 2018 × 1297／1093 × 1172 | 14/14，45.032 s。[事件](005/review-2026-12-10/v01-dpi125.jsonl) · [三栏](005/review-2026-12-10/v01-dpi125-01-wide.png) · [键盘回跳](005/review-2026-12-10/v01-dpi125-06-keyboard-source.png) · [窄窗预览](005/review-2026-12-10/v01-dpi125-11-narrow-preview.png) |
| 150% | 144 | 2422 × 1556／1312 × 1406 | 14/14，43.381 s。[事件](005/review-2026-12-10/v01-dpi150.jsonl) · [三栏](005/review-2026-12-10/v01-dpi150-01-wide.png) · [键盘回跳](005/review-2026-12-10/v01-dpi150-06-keyboard-source.png) · [窄窗预览](005/review-2026-12-10/v01-dpi150-11-narrow-preview.png) |

上述墙钟时间从启动进程到退出。二进制沿用同一预构建产物，无本轮构建；发现及清理未单独计时。

### 交付前的 Rust release 回归

同一实现及依赖，机器占用等待 21.794 s。以 `cargo test --release --offline -j 2 --no-run --message-format=json` 的构建结果发现并执行六个测试目标。独立构建准备耗时 561.237 s，所有目标退出码为 0。发现、清理和端到端总用时未单独计时。

| 测试目标 | 通过 / 忽略 | 二进制执行实际墙钟时间 |
| --- | ---: | ---: |
| `auto_pub` 库 | 21 / 0 | 0.070 s |
| `workspace` | 5 / 0 | 0.913 s |
| `auto-pub-winit-ping` | 0 / 0 | 0.051 s |
| `editor_ime` | 2 / 1 | 0.285 s |
| `auto-pub` | 1 / 0 | 0.085 s |
| `auto-pub-probe` | 0 / 0 | 0.086 s |

合计 29 项通过、1 项忽略。`editor_ime` 中忽略的是既有的 `ime_commit_should_be_undoable`，由 AutoUI PLAN-166 跟踪。
