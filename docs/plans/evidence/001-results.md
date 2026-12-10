# PLAN-001 原生预览与定位探针：结果矩阵

执行日期：2026-12-04 · 平台：Windows 10.0.26200 x64 · 探针：`auto-pub-probe`（`crates/auto-pub/src/bin/probe.rs`）

## 1. 运行步骤

```powershell
# 1) 准备 Python 排版环境（一次性）
python -m venv .tools/venv
.tools/venv/Scripts/python.exe -m pip install --only-binary=:all: -r ../auto-down/autodown/prototypes/publishing/host/preview-requirements.txt
# 2) 构建（debug 帧耗时过高，取证一律用 release）
cargo build --release
# 3) 脚本化取证：当前显示器 DPI
target/release/auto-pub-probe.exe --auto --out D:/autostack/auto-pub/probe/out/run-001-dpi200
# 4) 脚本化取证：按 96 DPI 虚拟化运行（100%）
target/release/auto-pub-probe.exe --auto --dpi-unaware --out D:/autostack/auto-pub/probe/out/run-001-dpi100
# 125% / 150%：先把 Windows 显示缩放改成对应档位（2026-12-05 补测，分辨率 2560×1440）
target/release/auto-pub-probe.exe --auto --out D:/autostack/auto-pub/probe/out/run-001-dpi125
target/release/auto-pub-probe.exe --auto --out D:/autostack/auto-pub/probe/out/run-001-dpi150
# 5) 手动探针（同一界面，无脚本）
target/release/auto-pub-probe.exe
# 6) 编辑器输入法契约与锚点几何单元测试
cargo test --release --test editor_ime
cargo test --release --lib
```

`--out` 用绝对路径：原生对话框里要键入完整路径，相对路径会相对对话框的当前目录解析。脚本线程只向自身窗口投递消息（`PostMessage`），不移动用户光标、不抢前台；截图用 `PrintWindow`（`tools/shot.ps1`）。各档 DPI 留存 `events.jsonl`、页内命中截图和键盘回跳截图。 [001 证据目录](001/)

## 2. 实际版本

| 组件 | 版本 |
| --- | --- |
| Windows | 10.0.26200，显示器缩放 200%（窗口 DPI 192） |
| Rust / cargo | stable-msvc，cargo 1.98.0 |
| auto-ui | `6540e53c`（工作区仅文档未提交改动；本仓未改动上游任何文件） |
| auto-lang | `042fb226` |
| auto-down | `680255b3`（085 出版原型，工作区干净） |
| auto（AutoVM 模板执行端） | `0.1.0+plan-890-verified-r7-t19-116-gc879b3e`（auto-man `dc6edc48`） |
| Node / typst-py / pypdfium2 / Pillow | v25.2.1 / 0.15.2 / 5.15.2 / 12.3.0 |
| 启动方式 | Rust 二进制 `Component` + `auto_ui_runtime::ui::HostBackend::Iced`（iced 0.14 / winit 0.30.13），无 VM、无场景文件；出版会话经 `tools/session-host.mjs` 旁车复用 AutoDown `PreviewSession` |

## 3. 结果矩阵

| 验收 | 操作 | 200%（原生） | 100%（虚拟化） | 证据 |
| --- | --- | --- | --- | --- |
| N-01 | 打开 `paper.ad`，翻页、滚动、缩放 | 通过 | 通过 | 4 页真实 Typst 页图；0.8/1.3/1.0 倍率切换期间 `displayRevision` 与页图 ETag 不变 |
| N-02 标定 | 物理 px ↔ 逻辑 px ↔ 页内 pt | 比例 2.0，第三点残差 ≤0.0002 pt | 比例 1.0，残差 ≤0.0002 pt | `calibrate.result`：窗口逻辑原点 (0,0)，第 1 页原点 (441.0, 24.0) |
| N-02 鼠标 | 第 2 页点击方法段与第二位置 | 3/3 通过 | 3/3 通过 | `click.anchor`：`sec-method`@423.35pt、`sec-time`@450.42pt、`sec-related`@229.73pt；返回页号、页内 pt、occurrence、源范围（utf16/utf8）；实测滚动与请求差 ≤0.5 px |
| N-02 键盘 | Ctrl+J 步进到 `sec-time`，Ctrl+G 回跳 | 通过 | 通过 | `keyboard.anchor`：光标落到第 27 行（0 起 26）行首，即 `## 时间基准` 标题行（2026-12-04 更正，见下） |
| N-03 编辑 | 键入、撤销、重做 | 通过 | 通过 | `editor.keys`：3002→3006，4 次撤销回 3002，4 次重做回 3006；键入触发真实重排，撤销后 PDF 散列恢复为初版 |
| N-03 对话框 | 打开/保存各确认与取消一次 | 4/4 通过 | 4/4 通过 | `dialog.result`：确认返回键入路径，取消返回空串 |
| N-04 | 排版期间关闭并重开 | 通过 | 通过 | `close.reopen`：`released: true`，Python 排版进程退出，重开后新进程并重新出页 |
| N-02 DPI 125% / 150% | 125%：通过；150%：通过 | — | 2026-12-05 改系统缩放后实测，证据 [`001/dpi125/`](001/dpi125/)、[`001/dpi150/`](001/dpi150/)。`calibrate.result`：`physicalPerLogical` 1.25 / 1.5，第三点残差 ≤0.0002 pt；`click.anchor` 3/3 通过（`sec-method`、`sec-time`、`sec-related`）；`keyboard.anchor` 光标落到 0 起第 26 行；`editor.keys`、`dialog.result` 4/4、`close.reopen` 同样通过 |
| N-03 真实输入法 | 人工用中文输入法合成并提交 | **不通过**（2026-12-05 用户人工验证） | — | 提交本身进入编辑器；提交后 Ctrl+Z 不撤销该次输入（单行时无作用，多行时删掉上一行的回车），即 G-02。核心层契约见 `tests/editor_ime.rs` |

## 4. 给 AutoUI 的缺口与观察（均附复现）

| 编号 | 级别 | 现象 | 复现 | 建议修复位置 |
| --- | --- | --- | --- | --- |
| G-01 | 阻断 004 的程序化定位 | Rust 组件入口（`HostBackend::Iced.run`）没有程序化滚动通道。`View::scrollable().offset()` 的待处理队列只在桌面宿主会话路径排空；`ScrollControllerBinding` 的意图队列同样不在该路径消费。 | 探针 `Script::SetScroll`（旧版）→ 视口不动；见本文件历史提交说明。 | `ui/iced/renderer/devtools.rs` 的 `TickWrap::update` 末尾排空 `drain_pending_scroll_offsets()` 并以 `iced::Task` 发出 `scroll_to`（与 `renderer/host.rs:4733` 同形）。 |
| G-02 | 阻断 AP-01「中文输入 + 撤销」 | 输入法提交（`ImeCommit`）的文本不在撤销历史里：提交后按 Ctrl+Z 无效。 | `cargo test --release --test editor_ime`：`ime_commit_is_not_undoable_current_behaviour` 通过、`ime_commit_should_be_undoable`（忽略用例）失败。 | `ui/code_editor/core/mod.rs` 的 `ImeCommit` 臂：`insert_string` 直接写缓冲，未形成可撤销事务。 |
| O-03 | 观察（已更正） | 早期版本把 AutoDown `range.line` 当作 0 起行号，实际是 1 起：首次取证的 Ctrl+G 落在标题的下一行，却被当成通过。现已改为按 `range.start` 偏移定位，200% 重新取证 `cursorAfterJump` 为 `[26,0,0]`；旁车 `outline` 的 `line` 也统一成按 `start` 计算的 0 起行号。100% 档的 `events.jsonl` 仍是修正前的记录（其中 `keyboard.anchor` 的 `expectedLine0` 为 27）。 | 修正前：`cursorAfterJump` 与标题实际行号差 1。 | 本仓库 `probe.rs` 的 `anchor_to_source`、`tools/session-host.mjs` 的 `outline`（均已修）。 |
| O-01 | 观察 | 带 `text` 载荷的 `KeyPressed` 在合成期间不被抑制（守卫只覆盖无载荷回退臂）。Windows 输入法消费按键时不产生该事件，暂不影响。 | 同文件 `preedit_keeps_text_and_commit_inserts_once` 注释。 | `KeyPressed` 臂加 `preedit.is_none()` 判断。 |
| O-02 | 观察 | 合成消息下点击编辑器不改变核心的聚焦标志（`is_focused()` 为假），显式 `set_focused(true)` 后键入正常。真实鼠标需人工复验。 | `editor.keys`：`focusedByClick: false`。 | 待真实输入复验后决定是否立项。 |

## 5. 对 002 与 004 的结论

- **可用路径**：Rust 组件 + iced 后端的原生窗口可以承载真实页图、缩放、鼠标/键盘块级定位、原生对话框与关闭回收。004 的页面视口沿用 `View::image`（data URL）+ `View::MouseArea`（`logical_extent` = 页面 pt 尺寸）方案。
- **临时绕行**：004 的「大纲 → 页面」定位在 G-01 修复前使用滚轮消息闭环（`wininput::post_wheel` + `on_scroll` 读回），已在探针中验证可逼近目标（误差 ≤0.5 px）。G-01 修复后替换为 `scroll_to`。
- **输入事件验收**：2026-12-05 在微软拼音下复现 G-02。2026-12-10 的 PLAN-166 编辑器和消费者回归已验证修复，微软拼音移出支持范围。N-03 的文件对话框仍沿用本矩阵的原生证据。 [消费验收](ime-undo-166.md)
