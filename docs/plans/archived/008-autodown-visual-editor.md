---
plan_id: PLAN-008
status: archived
feature_name: autodown-visual-editor
author: [codex]
created_at: 2026-12-13
updated_at: 2026-12-23
plan_revision: 1
current_step: 3
total_steps: 3
depends_on: []
affects: [auto-pub, auto-down, auto-ui]
supersedes_spec_components: [docs/specs/native-paper-workspace.md]
new_spec_components: []
touched_goals: []
---

# PLAN-008 · AutoDown 可视化编辑与源码切换

## 0. 变更摘要

复用 AutoDown demo 展示的编辑器。优先证明 AGE 中的真实编辑与回写，再将可视化写作设为默认，源码仍可直接使用。

## 1. 目标

新建稿件直接写标题、段落、列表和行内强调。已有稿件在两种模式间往返，并能从 PDF 回到对应内容。不包含直接在 PDF 上编辑、颜色扩展和批注。

## 2. 架构方案

AutoDown 提供文档及编辑行为，原生入口消费 AutoUI 的 `autodown_editor`。AutoPub 以当前稿件快照为唯一保存和出版输入，两种编辑界面互斥写入。只将已提交的编辑作为新修订交给出版会话。

## 3. 技术栈

Windows x64、Rust、AutoUI、AGE、AutoDown 引擎 0.5、原生 AutodownEditor、现有 ACE／Typst 出版会话。未带目录的 Rust 模块位于 `crates/auto-pub/src/`，其他路径以 AutoPub 根目录为准。

## 4. 需求分析与背景调查

依据 2026-12-13 [设计 §7](../../design.md#7-可视化写作与多端出版)、[路线 008](../../roadmap.md#首批五项计划)和[原生工作区 SD-01／02](../../specs/native-paper-workspace.md)。代码基线 AutoPub `0dc413e`、AutoDown `84f67df`、AutoUI `bb662dc3`。本轮授权为制定计划。后续 work 在 AutoPub 实施，涉及上游的共享契约改动由责任仓另行安排，不能以本地绕过代替上游交付。

[demo App.vue](../../../../auto-down/autodown/demo/src/App.vue) 使用 [EngineEditor.vue](../../../../auto-down/autodown/packages/engine/src/editor/components/EngineEditor.vue)。[原生控件](../../../../auto-ui/crates/auto-ui-runtime/src/ui/autodown_editor/core.rs) 有 `doc_selection`、`set_doc_selection` 和 `emit_document`。AutoPub 的 `crates/auto-pub/src/app.rs`、`app_view.rs` 依赖 `code_editor` 的光标、选区和高亮。demo 的 DOM 行为与 007 的源码编辑回归均不足以证明当前 AGE 下可用。002 继续负责原有源码功能，009 与 012 使用本计划交付的选区。

## 5. 详细设计

- 对照 demo 的 `inline-marks.spec.ts`、`undo.spec.ts`、`host-protocol.spec.ts`，记录编辑、输入、选择、保存各自的原生支持范围。禁止复制 Vue 编辑器或另造解析器。原生入口不可用时保留源码入口并记录阻塞，不能宣称已切换。
- 切换前结束组合输入或等待用户完成，先提交活动块。维护文档和模式实例身份，拒绝旧控件的迟到回写。切换自身不改字节、不增加脏状态或撤销项。保留跨模式撤销与重做的逻辑顺序。
- 将块内选区映射至本修订的源范围，核对中文、多字节字符、UTF-16 和换行。大纲、查找、诊断、PDF 共用映射。保留 Ctrl+B／Ctrl+G 原定位行为，加粗先走工具栏，显式解决快捷键冲突。
- 未编辑的元数据、扩展节点、链接、相对资源与原始标记须保留。无法安全回写的块只读并可转源码。无法局部保护时整稿保留源码模式并明确原因。换稿、恢复或关窗后释放旧实例。

### 规范增量

| 编号 | 位置 | 现状 → 通过验收后写入 | 验收 |
| --- | --- | --- | --- |
| SD-01 | `docs/specs/native-paper-workspace.md` 新增「AutoDown 可视化编辑与源码切换」 | 仅源码编辑 → 同稿双模式、保存保护与按修订定位 | AC-01、AC-02、AC-03 |

交付时分开更新 `docs/design.md` §7 的已验范围和 `docs/roadmap.md` 对应项，保留未通过的平台及功能限制。

## 6. 测试设计

以下均未执行。仓库根目录运行 `cargo test --release`、`cargo build --release`，再用默认 `target/release/auto-pub.exe` 打开下列样稿做原生验证。将窗口截图、输入和产物按用例记入拟新增的 `docs/plans/evidence/008-results.md`，标明版本和复现步骤。另跑 `node --test tests/session.test.mjs`。以 demo 的现有交互用例为对照，原生窗口为验收入口。

| 用例 | 输入、操作及可观察结果 |
| --- | --- |
| V-01 | 新建并输入“研究🙂方法”，创建标题、列表和加粗，跨块选中、粘贴、中文组合提交、撤销重做。记录 AGE 帧、选区和保存重开内容，核对每个操作仅提交一次。 |
| V-02 | 拟新增 `tests/fixtures/editor-roundtrip.ad` 含元数据、双链、图片、公式及未知节点。连续切换三次核对文件散列。局部修改后切换、撤销、保存，比较未改片段。换稿后注入旧更新，第二份稿保持不变。 |
| V-03 | 以 `paper.ad` 在两模式用大纲、查找、Ctrl+B／G 和诊断跳转到同一块，改稿后验证旧页不可导出，恢复并核对 PDF 散列。关闭重开，确认默认模式和源码入口。 |

## 7. 验收标准

| 编号 | 通过条件 | owner_stage |
| --- | --- | --- |
| AC-01 | V-01 AGE 可操作，具备连续可视化写作与中文输入。 | work |
| AC-02 | V-02 切换、撤销、保存和迟到事件不会破坏内容。 | review |
| AC-03 | V-03 默认入口、双向定位及现有导出规则在两种模式都成立。 | review |

## 8. 执行步骤

拟用独立工作树，分支 `codex/pub-008-autodown-visual-editor`。有原生任务跟踪器时按以下 T 编号登记。work 保存实测证据，review 独立复验通过条件及反例。

- [x] T-01 （owner_stage=work，无前置）核对 `crates/auto-pub/Cargo.toml`、`crates/auto-pub/src/age_host.rs` 和控件真实路径，在 `crates/auto-pub/src/app_view.rs` 验证最小原生编辑，交付 V-01 对照，关联 AC-01。
- [x] T-02 （owner_stage=work，依赖 T-01）在 `app.rs`、`doc.rs` 接入模式切换、回写保护和撤销，新增往返样稿并执行 V-02，关联 AC-02。
- [x] T-03 （owner_stage=work，依赖 T-02）连接 `anchors.rs`、`app_script.rs`，通过 V-03 及 V-01～02 回归后切换默认入口，记录 SD-01，关联 AC-01～03。

## 9. 复审记录

2026-12-13 · 用户授权依次实施 008–012。本计划进入 work，基线 `5db804e`，工作树 `C:/Users/zhaop/.codex/worktrees/pub-008/auto-pub`，分支 `codex/pub-008-autodown-visual-editor`。AutoUI `7b307539`、AutoDown `84f67df`、AutoLang `f49b8cdf44`、AutoMan `61a5239`。T-01 先核对实际原生事件与保存路径，未验证前保留默认源码编辑。

#### 008 实施中 · 2026-12-13

- 工作树提交 `0d1dfad` 接入可选的原生 AutoDown 写作模式、选区加粗、模式与文档代次、源稿局部回写、编辑历史、查找定位及 `--auto --stage visual` 窗口回放。未切默认。当前 T-01 仍待真实 AGE V-01，相关代码存在不等于 V-02、03 已通过。
- 观察到原生控件的 `emit_document` 会省略行内标记并重排段落，不能直接用作源文件。Rust 解析结果中多个块的 source 为 0..0。当前通过已有语义块的行内文本双向匹配来保护原文，歧义需拒绝或回退。仍需验证真实编辑、输入法、焦点、撤销、滚动与原稿往返。
- 临时输出目录为 `D:/autostack/plan-artifacts/plan-008/autopub`。独立工作树没有同级依赖，构建副本仅重定向 Cargo 路径至 D:/autostack 对应主检出，不创建链接。当前提交副本为 `current`。已通过 `cargo metadata --locked --offline --no-deps` 及 `cargo tree --locked --offline -e features -i autodown-core`，确认 AutoPub 与 AutoUI 使用同一 AutoDown 核。先前 `build` 副本的 cargo check 针对较早的开发快照，只能作为排查参考。
- 定向验证使用 rustc 默认开发配置。单独编译 `../auto-down/autodown/packages/engine/rust/src/lib.rs` 为 autodown_core rlib 用时 1.4183474 秒。另用 `rustc --edition 2021 --test crates/auto-pub/src/source_edit.rs --extern autodown_core=<临时目录>/libautodown_core.rlib` 准备测试 0.6807746 秒，再独立运行各 `--exact tests::<名称>`。下表时间包含进程启动及退出。最早未接入 Rust 块映射的三例准备 1.0820097 秒，分别通过 0.1951325、0.0356275、0.0578723 秒。

| 用例 | 断言 | 实测秒 | 结果 |
| --- | --- | --- | --- |
| grouped_commit_undo_redo_across_modes | 同值不入历史，中文与标记编辑可撤销重做，分叉后清理重做 | 0.0394923 | 通过 |
| hidden_or_ambiguous_text_is_not_replaced | 重复文本、标记边界和非法字节拒绝误改 | 0.2042746 | 通过 |
| preserve_markup_around_chinese_insertion | 保留前置元数据、双链、强调和 emoji | 0.2766137 | 通过 |
| real_autodown_positions_keep_utf8_and_hidden_prefixes_distinct | 真实引擎标题、中文及重复列表项的字节位置 | 0.60947 | 通过 |

临时 `map.rs` 以同一 rlib 和工作树的 `source_edit.rs` 检查原始 `samples/paper.ad`，准备 0.2241923 秒，运行 0.3032007 秒，9 个标题均在对应行往返，解析出 61 个叶块。此探测未覆盖 AGE 视口与 PDF。下一步对当前提交复查编译、原生核心测试、窗口与出版集成。Windows 本机存在并发编译和测试，统一准备与联验待可用时执行。当前开发机 AutoMan 可执行文件为 `D:/autostack/auto-man/target/debug/auto.exe`，实际执行身份须在联验时重新核对。

#### 008 实施中 · 2026-12-13 第二轮

- 工作树 `d20e0d5`、`f6e7f25` 将回写、选区端点和可见查找绑定到同一行内映射。实际内容与投影不同时，只写入能双向定位的连续文字。隐藏网址与正文同名或选区跨过标记时保护原稿。原生控件在中间分块后，叶块编号可能不按阅读顺序排列，跳转按布局次序换算，按字素簇移动输入光标。每份稿件复用同一个控件，重挂载仍丢弃旧代次的更新。新增空稿输入、中文与 emoji 跳转后键入、中间拆段、CRLF 保存重开测试，待完整原生程序编译后执行。
- `3d1a745` 在本地编辑排队时立即使旧 PDF 不可导出，排版快照使用应答给出的实际修订号。拒绝乱序旧状态、尚在等待应答时的旧 PDF。会话测试保留原断言，先报告排版诊断再检查显示修订号。
- 工作区 AutoUI 主检出复查为 `02722d41`。03:51 检查机器占用，AutoLang 1336 的归档测试 PID 11644、AutoUI age-3d-window 构建 PID 58356 等占用，统一联验仍未启动。定向开发检查的 `build`、`current`、`next` 三份快照分别为早期开发版本、`0d1dfad`、`d20e0d5`，均不能作为最终版本通过证据。

定向实测（秒，计入进程启动退出，测试与构建分开）：

| 命令或测试 | 范围与结果 |
| --- | --- |
| 同上 rustc + 真实 autodown_core，`f6e7f25` | 准备 0.8979614，6/6 通过。按名称排序依次为 grouped_commit 0.1877206、hidden_or_ambiguous 0.0599089、never_use_a_hidden_destination 0.0527904、preserve_markup 0.0768622、real_autodown_positions 0.0398341、selection_and_insertion 0.0231923。 |
| `rustc --edition 2021 --test <临时目录>/preview8.rs` | 直接引用当前 anchors、resources、session、preview 四个源码模块及主仓 dev 的 base64 0.22.1、serde、serde_json 依赖。准备 1.3241273，12/12 通过，整组复跑 0.0128332。新增 local_edit_blocks_old_pdf_before_debounce_and_until_acknowledged 单例 0.0119005。未覆盖真实窗口。 |
| `node --test --test-name-pattern 'T-01' tests/session.test.mjs` | 通过，4.0817578。PATH 中 AutoMan debug `5ad481d-dirty` 能查版本，但 E-01 失败，2.2171758。单独读取 state 得 E_AUTO_RUN，main.at 不识别多模块脚本语法。另一个 `e5e5f4d-dirty` 也不能运行 academic 模块。 |
| 显式设置 `PLAN082_AUTO=D:/autostack/plan-artifacts/plan-006/autopub/man-target/debug/auto.exe` | 006 留存 debug `e7f219c-dirty`，SHA-256 `555f51059e917f32d19d00f2dba7d3b8faa4b0e286a1cc5650c93fdef63073bf`，paper.ad 实测 4 页。Node 25.2.1、Typst 0.15.2、PDFium 5.15.2。以主检出 publishing 及 .tools/venv 的 Python 运行同一命令，过滤 `E-01|P-03`，全程 63.8803996，P-03 通过 27.8260558，E-01 未生成 display 35.0220464，原断言未显示底层原因。调整错误报告顺序后单跑 E-01 通过 12.5830072。以上均为已有用例，仅定向运行，尚未整套回归。 |

#### 008 实施中 · 2026-12-13 原生回放与上游修复

工作树 `bb5e2c9` 增加同段原生选区验证，`9eae5ef` 将 AGE 截图绑定已编辑帧。AutoUI 控件的 Shift+右箭头原来只有缓存的起点，未创建缓冲区选区，导致重复段落加粗原生测试失败。按 §10 在责任仓独立工作树 `C:/Users/zhaop/.codex/worktrees/pub-008/auto-ui`、分支 `codex/pub-008-native-selection` 处理，基线 `02722d41`，提交 `0e9d7b55`。仅修正原有水平 Shift 移动，未增加公开接口。两个主检出的产品源码均未改动。

- 早期两个 cargo check 已正常完成，初版 39 分 27 秒，`0d1dfad` 等锁及检查合计 1497.3471344 秒。该结果仅作排查。独立 `editor-target` 开发依赖以主检出 dev 缓存复制为起点，使用 `cargo test --no-run --bin auto-pub --locked --offline -j 2`，`d20e0d5` 准备 677.4629208 秒，`bb5e2c9` 准备 53.4444674 秒。原生五例首次四过一败。AutoUI 工作树组件在临时目录 `native-ui` 按原文件复制，仅 Cargo 路径重定向。cargo tree 确认实际依赖。新控件与 `9eae5ef` 消费端准备 49.0882299 秒，原生 5/5 通过。逐例时长及反例在[原生回放记录](../evidence/008-results.md)。
- `cargo build --bin auto-pub --locked --offline -j 2` 两次定向 dev 准备 17.7298181 秒与 21.6034086 秒。`--auto --stage visual --out <新目录>` 在 `window-01` 首次因先于首帧检查布局，10.5029485 秒失败且超时。使用呈现信号和原生截图后，`window-02` 4.3011466 秒通过，12 帧，截图与 GPU 记录一致，保存重开通过。此轮窗口使用 AutoUI `02722d41`，原生五例复验已使用修复版本。后者的 AGE 窗口及控件所属仓的定向验证仍需补足。
- 04:12 机器复查，AutoLang 1336 的 v12-delta 构建 PID 33560、AutoUI PLAN-207 的三后端测试 PID 10740 等仍在运行。统一联验继续等待；耗时不计入单例。已独立准备真实 paper.ad 的四页、47 个来源、9 个标题和 PDF 散列，待校验两种编辑模式的实际定位和导出保护。

2026-12-13 · stage: new · PLAN-008 r1 · outcome: pass · next: work（T-01）。仅完成计划编制，尚无实现或验收结果。

#### 008 工作交接 · 2026-12-13

stage: work · PLAN-008 r1 · execution_done · T-01～03 完成，AC-01 通过，AC-02、03 转 review。用户授权依次实施。分支和路径同上，AutoPub 5db804e → 355026599a279cbfcb5fe129e56633b98446c31d，AutoUI 7eaa00c2 → 6f36112bab3adf7a1cac39f892dfc4eec84ff4d4，AutoDown 84f67df、AutoLang 7b52d1239b。SD-01 和设计、路线、README 在工作树审阅。详见[逐案耗时及失败回放](../evidence/008-results.md)。

- 41b3716 补 AGE 输入与 paper.ad 导航。首次源码跳转落在首行，修复注册次序后两种模式均定位至第 25 行。840eda1 切换默认入口，回放发现点击误选首字及 Windows 模板清理 EBUSY。AutoUI 03d36422 补三个原生范围接口，文档变基等价至 6f36112b。会话有界重试并验证已释放。21e55cd 修复同字跨标记的改错位置反例。开发期遗留临时模板 autodown-preview-Qn62wh 的清除被自动审批策略拒绝。
- 使用工作树源文件副本，隔离目录 papercheck 只重定向本地依赖路径，native-ui 为配套控件。按日常测试规则以 dev／test 增量替代 §6 的 release 配置。AutoUI 8/8，准备 46.4200277 秒。AutoPub 最新编辑路径 16/16，另 5 项未选，准备 37.7440669 秒。单例计进程起止，详见证据表。AGE 启动准备 14.3788009 秒，默认与 --source 分别 4.0267354 和 3.207298 秒通过。node --test tests/session.test.mjs 8/8 无跳过，170.9205961 秒。现有会话测试使用上文的 006 debug 工具。候选窗未实机验证。
- 统一 Rust 回归待机器空闲，单列至交付前验证。03:51～04:38 间持续有其他仓构建，含 1337 的 ace-a2x-worker PID 60016 和 1336 的后端构建 PID 32816，等待不计入测试。已完成的模块验证可按同版本复用。

2026-12-13 · stage: review · PLAN-008 r1 · final pass · AC-01～03、SD-01。冻结 AutoPub 3550265 和 AutoUI 6f36112b，文档提交 1a2cb98。复查 6/6，含散列核对 5.8394811 秒。详见[正式复审](../../reviews/008-autodown-visual-editor.md)。next: merge，统一 Rust 回归及上游落地待办。

2026-12-13 · merge 依赖检查。AutoUI 变基至 df217855 后，range-diff 两项相等，e192065d → 25643852、6f36112b → 7d46f469。运行时子树、清单、锁一致，复跑两个新增原生选区例，发现 0.4497248 秒，执行 0.6629575 / 0.6018174 秒。wt-guard clean。AutoUI master 已快进至 7d46f469b8a7a3117716b785245d998770155a20，core.rs 对象 583421cd40fa5c13f124176eef6ebb269765ac33。无关修改保留。AutoPub 本身未合入，统一验证等候中。

2026-12-13 · merge 等待中。03:51～06:51 机器级构建和测试占用跨 180 分钟，非测试执行时间。核对 PID、启动时刻、父进程、命令与可用的 test-groups 租约。AutoLang 1337 的 ACE 组有 PID 43888，后续两轮 ace-av 为 33892 与 58468（06:48:51 启动，父 35612）。其间 AutoForge 004 和 007 工作区也有 Cargo 回归。未进入统一准备，未停止其他进程。008 AutoUI 补丁已落地。AutoPub 008、009、010、012 均等待统一验证，尚未快进或归档。下一步按序对冻结输入执行 dev/test 下的 cargo test --no-run --offline --locked -j 2 及预编译文件的 --list、--test-threads=1。覆盖默认库、三个程序、editor_ime、workspace，012 加 annotations。分开记录准备、发现和运行。临时清理曾被自动策略拒绝，未强制删除。保留 008～012 工作树与已登记的暂存区供复验。

2026-12-23 · stage: merge · PLAN-008 r1 · checkpoint: landed → archived。`main` 经 `git merge --ff-only` 到 `1a2cb98120a8a5af45c38d8eec15ab0cdbca851d`（分支顶端为复审 `reviewed_commit` 的纯复审文档后代，产品代码未变）。

统一 Rust 回归（合并前待办闭合）：在含 008–012 合并代码的 `f855753`（+ 离线 Cargo.lock 新增 3 个本地路径包）dev/test 预编译 430.912s，随后预编译二进制 `--test-threads=1` 运行：库 22/22、主程序 25/25、annotations 4/4、editor_ime 4/4、workspace 5/5（共 60/60 pass，0 跳过失败），两个探针测试目标 0 用例 exit 0。本次无新增日常测试用例。本次 merge 会话回归（绑定重建 AutoMan `fadea01a…78cb` 与整合后 AutoDown master）：8/8 pass，0 fail、0 skip，墙钟 136.435s（逐案 ms 见各交付报告）。 上游身份：AutoUI master `b16a0d81875afb8af166c92b46c865911fc5ec7a`（含 008 选区与 009 调色板），AutoDown master 代码 `02f2a02aa832521cec6e077eadc2ab21a47f4758`（含 090、089 与 010 static-html），AutoMan dev `auto.exe` SHA-256 `fadea01a717b2863773e6749d6b1c3258116e8708668f3223f2d97e5eb2478cb`。

AutoUI `master` 已包含 008 选区补丁（`7d46f469`）。跨计划/统一验证与证据链接：

规范、链接与归档核对：008 交付报告已发布（`../../reports/008-autodown-visual-editor.md`），SD-01 双模式章节已在 `docs/specs/native-paper-workspace.md`。 计划移入 `docs/plans/archived/`、`status: archived`，跨文档相对链接已全量重定位并检查无新增断链。剩余限制见交付报告；后续未验平台与发行包未声明通过。

## 10. 待澄清事项

T-01 由 AutoPub 核实 AGE 实际编辑事件、选区单位和撤销覆盖。缺失项由 AutoUI／AutoDown 提供最小复现的修复后重验。未通过 V-01 前不切默认。
