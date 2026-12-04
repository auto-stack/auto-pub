# PLAN-004 原生论文预览、诊断与 PDF 导出：结果

执行日期：2026-12-04 · 平台：Windows 10.0.26200 x64 · 应用：`target/release/auto-pub.exe`（`crates/auto-pub/src/app.rs`、`app_view.rs`、`app_script.rs`）· 上游版本同 [001 结果矩阵](001-results.md) 第 2 节。

## 1. 运行步骤

```powershell
cargo build --release
# 应用（可选：直接打开一份稿件）
target/release/auto-pub.exe [D:\路径\稿件.ad]
# 取证：--out 必须是绝对路径（原生对话框里要键入完整路径）
target/release/auto-pub.exe --auto --out D:/autostack/auto-pub/probe/out/run --stage main
target/release/auto-pub.exe --auto --dpi-unaware --out D:/autostack/auto-pub/probe/out/run-dpi100 --stage main
# 恢复草稿：先留下未保存草稿并退出，再重开选择恢复或丢弃
target/release/auto-pub.exe --auto --out <abs>/run --stage crash
target/release/auto-pub.exe --auto --out <abs>/run --stage recover --file <abs>/run/paper/paper.ad
target/release/auto-pub.exe --auto --out <abs>/run --stage discard --file <abs>/run/paper/paper.ad
```

脚本线程只向自己的窗口投递消息（`PostMessage`），不移动用户光标、不抢前台；原生对话框由脚本线程应答；截图用 `PrintWindow`。大纲条目通过命令触发（与点击同一条处理路径），其余页面点击、按键、保存与导出都是投递的真实窗口消息。

证据：[`004/dpi200/`](004/dpi200/)（`events.jsonl`、11 张截图、`export/*.pdf`、`paper.autopub.json`）、[`004/dpi100/`](004/dpi100/)、[`004/recovery/`](004/recovery/)。

## 2. 结果矩阵

主流程在两档 DPI 各跑一遍，下列每项在两档里都有通过记录（诊断定位 `ap04.locate` 在两档都有）；数值相同处只写一次。

| 验收 | 操作 | 结果 | 证据（`events.jsonl` 的记录） |
| --- | --- | --- | --- |
| AP-01 | 大纲 → 源稿 | 通过 | `ap01.outline`：点「方法 Method」，光标到 0 起第 24 行（标题所在行） |
| AP-01 | 键入、撤销、重做 | 通过（真实按键） | `ap01.typing`：点进编辑器键入 2 个字符（3002→3004），Ctrl+Z ×2 回 3002，Ctrl+Y ×2 回 3004 |
| AP-01 | 中文输入法 | **未验证** | 脚本无法合成真实输入法；编辑器核心层的提交/撤销契约见 001（提交后撤销受 G-02 阻断） |
| AP-01 | 保存、重开 | 通过 | `ap01.save`：Ctrl+S 被组件收到，磁盘内容与编辑器一致，SHA-256 `efbbcb3a8a319fb5…`；`ap01.reopen`：重开后内容等于已保存内容 |
| AP-01 | 另存换资源根 | 通过 | `ap01.save_as`：在系统另存对话框里存到含**不同同名图片**的目录后，文档路径与排版会话的 `sourcePath` 都切到新目录，页面用的是新目录的红色方块图（`03-saved-elsewhere.png`、`04-conflict.png`），原文件散列不变 |
| AP-01 | 外部改写 / 移走 | 通过 | `ap01.conflict`：保存时出现冲突提示（另存… / 覆盖磁盘版本 / 重新载入磁盘版本 / 取消），选「取消」后磁盘仍是外部内容、编辑内容保留，随后「另存…」可用；`ap01.removed`：文件被移走后保存同样给出冲突提示，取消后界面继续响应 |
| AP-01 | 提示取消后可继续 | 通过 | 冲突提示的两处「取消」；导出保存对话框取消时返回空、不写文件（AP-05）。另存对话框的取消只在 001 的 N-03 里验过，本计划没有单独跑 |
| 查找 | Ctrl+F 打开查找栏，正则实时高亮，「下一个」跳到匹配处并选中它 | 通过 | `editor.find`：查找 `sec-calib` 后光标在第 13 行、选区 9 字节（`12-find.png`） |
| AP-01 | 异常退出后恢复 / 丢弃 | 通过 | `recovery/events-crash-recover.jsonl`：重开时提示恢复，磁盘散列未变、编辑器仍是磁盘稿；选「恢复」后编辑器是草稿内容且为未保存状态，再保存才写盘。`recovery/events-discard.jsonl`：选「丢弃」后草稿文件删除、磁盘未变 |
| AP-02 | 双栏 ↔ 单栏 | 通过 | `ap02.columns`：两份真实 PDF（`export/paper-2col.pdf` SHA-256 `d8059faebe4dcd07…`、`paper-1col.pdf` `60f07f51407b6b5d…`）；第 2 页起右半栏起始的正文行：双栏 15 行，单栏 0 行；`.ad` 散列不变 |
| AP-02 | 方案可恢复 | 通过 | `ap02.presets`：「保存为默认方案」写出 `paper.autopub.json`（选中单栏）；切到双栏后重开，选中项恢复为单栏 |
| AP-03 | 缩放 | 通过 | `ap03.zoom`：0.8 / 1.3 / 1.0 倍切换，显示修订号与 4 张页图的 ETag 都不变 |
| AP-03 | 键盘：源稿 → 页面 → 源稿 | 通过 | `ap03.keyboard`：光标在 `## 时间基准` 行按 Ctrl+B，选中 `sec-time`（第 2 页）；滚轮闭环滚到 1013.44 px，实测 1013.5 px；Ctrl+J 到下一块 `sec-calib`，Ctrl+G 把光标放到 0 起第 30 行 |
| AP-03 | 鼠标：页面 → 源稿 | 通过（真实点击） | `ap03.mouse`：按读回的页内 pt 校正后点击第 2 页 (102.4, 178.4) pt（实测落点 200% 为 (102.5, 178.6)、100% 为 (102.0, 178.1)），命中 `sec-related`，光标到 0 起第 14 行 |
| AP-03 | 跨页 | 通过 | `ap03.crosspage`：第 3 页的 `sec-exp` 定位到 0 起第 72 行 |
| AP-03 | 重复出现的锚点 | 通过 | `ap03.occurrences`：Ctrl+J 逐块步进 47 个块回到起点；`block-33`、`block-34`、`block-36` 各出现 4 次，各自的键不同，分别成站 |
| AP-03 | 旧页 | 通过 | `ap03.oldpage`：改掉 `sec-related` 标题后 1.3 s（新版还没排完，页面仍是第 2 版）点击旧页：提示「这一页属于第 2 版的旧页面……当前稿在这一块已经变化，未能定位」，不移动光标；新版（第 3 版）出来后再点同一处，定位到第 14 行 |
| AP-04 | 引用错误 | 通过 | `ap04`：`(#sec-nope)` → 第 4 版 `Error`，诊断含 `E_REF_DANGLING`，页面仍是第 3 版并标「显示的是第 3 版的旧页面」；导出面板写「不能导出——当前稿没有成功排版」，只有「关闭」按钮（`09-dangling-ref.png`）。`ap04.locate`：点这条诊断，光标落到含 `sec-nope` 的源稿行（0 起第 12 行）——出版层诊断不带源位置，按消息里点名的节点名/图片路径在当前稿里查找，找不到再按块出现号查旧页面的来源映射 |
| AP-04 | 快速再次编辑并修复 | 通过 | 连续两次提交后，最终显示的是最后一次编辑的第 5 版，导出面板不再阻塞 |
| AP-05 | 导出 | 通过 | `ap05.export`：导出文件 194458 字节，文件 SHA-256 = 导出记录的 `sha256` = 预览的 `pdfHash` |
| AP-05 | 取消覆盖 | 通过 | `ap05.cancel_overwrite`：目标已存在时出现系统覆盖提示，选「否」再取消：对话框返回空，文件散列不变（此时预览是另一套版式，写盘的话内容会变） |
| AP-05 | 确认覆盖 | 通过 | `ap05.confirm_overwrite`：选「是」，文件换成新内容（200%：`49dfccd658dddee8…` → `a888e1fe9d4319e3…`），与导出记录一致 |
| AP-05 | 导出确认前被编辑 | 通过 | `ap05.raced`：打开导出面板后修改稿件并等新版排完，再点「选择位置并导出」：核对失败（「稿件在确认前被修改」），保存对话框没有弹出，目标文件不存在 |

```
dpi200 与 dpi100：ap01.* ×6、ap02.* ×2、ap03.* ×6、ap04、ap04.locate、ap05.* ×4 全部 pass；`editor.find`（查找、着色、选区）两档都有。无 pass 字段的记录是事实记录
cargo test --release：lib 21、editor_ime 2（1 项忽略，即 G-02）、workspace 5
node --test tests/session.test.mjs：6 / 6
```

## 3. 未完成与限制

| 项 | 状态 |
| --- | --- |
| AP-01 中文输入法 + 撤销 | **未验证**：真实输入法需人工操作；编辑器核心层已证「提交后 Ctrl+Z 无效」（AutoUI 缺口 G-02）。AP-01 因此**不能算完成** |
| 125% / 150% DPI | 未测（与 001 相同） |
| Linux | 004 的主流程（`--stage main`）在 Linux 上没有重放：`wininput` 是空实现，取证脚本不可用。Linux 上的构建、测试与启动情况见 [005 结果 §12](005-results.md) |
| T-05 性能 | 4 页稿：首个可见页约 3 s、每次修改约 2.5 s；34 页稿每次约 65～80 s（见 [003 结果](003-results.md) 第 4 节） |
| T-05 峰值占用（Windows） | 首轮排版期间采样工作集（`--stage memory`，记录在 `004/memory/`）：4 页稿应用进程峰值约 195 MiB、应用加旁车进程树约 247 MiB，12 s 内 7 次采样；34 页稿应用约 311 MiB、进程树约 392 MiB，83 s 内 7 次采样。采样很粗（每次采样要逐个查询进程，约 1 s），只能当量级参考；没有量 Linux |
| 长文档取页 | 应用端仍为全部页图请求，未按可见范围取页 |
| 窗口标题 | 固定为「AutoPub」；未保存标记（`●`）显示在应用内标题行，标题栏不随文档变化 |
| 程序化滚动 | 仍是 G-01 的绕行（向自身窗口投递滚轮消息并读回位置）；逐次等待生效后每次定位误差 ≤0.25 px，一次定位约 0.3～0.8 s |
| 页面宽度 | 窗口 1280 逻辑 px 时页面视口约 470 px，100% 倍率下页面右侧需横向滚动或点「适合宽度」 |
| 诊断定位的依据 | 出版层诊断没有源位置，定位靠消息里的名字在当前稿里查找；消息里没有可查找的名字且块号对不上时无法定位。诊断面板是左栏里的一个面板，不是浮层 |
| 语法高亮 | AutoDown 没有专门的语法定义，现用编辑器的 Markdown 着色近似（`lang: markdown`）；标题、前言、列表等有着色，但不是 AutoDown 的语义 |
| 选区显示 | 只显示选区起点与字节数；选区本身由编辑器绘制，没有「选区 ↔ 页面块」的高亮 |
| 冲突提示的截图 | `04-conflict.png` 是选「取消」之后截的，提示条本身只在 `events.jsonl` 的 `notice` 记录里 |

## 4. 本计划中发现并修复的问题

- 页面在窄视口里被横向压扁（`View::image` 的宽度被 flex 收缩，宽度缩放 0.75 而高度不变），点击映射因此失真。改为双轴滚动容器后页面保持自然宽度，页内 pt 与像素 1:1。
- 滚轮消息可能延迟若干帧才生效：按「等位移出现 → 等位移停稳 → 再发下一步」驱动，避免重复投递造成的来回过冲。
