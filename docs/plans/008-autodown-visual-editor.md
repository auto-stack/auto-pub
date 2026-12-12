---
plan_id: PLAN-008
status: drafting
feature_name: autodown-visual-editor
author: [codex]
created_at: 2026-12-13
updated_at: 2026-12-13
plan_revision: 1
current_step: 0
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

依据 2026-12-13 [设计 §7](../design.md#7-可视化写作与多端出版)、[路线 008](../roadmap.md#首批五项计划)和[原生工作区 SD-01／02](../specs/native-paper-workspace.md)。代码基线 AutoPub `0dc413e`、AutoDown `84f67df`、AutoUI `bb662dc3`。本轮授权为制定计划。后续 work 在 AutoPub 实施，涉及上游的共享契约改动由责任仓另行安排，不能以本地绕过代替上游交付。

[demo App.vue](../../../auto-down/autodown/demo/src/App.vue) 使用 [EngineEditor.vue](../../../auto-down/autodown/packages/engine/src/editor/components/EngineEditor.vue)。[原生控件](../../../auto-ui/crates/auto-ui-runtime/src/ui/autodown_editor/core.rs) 有 `doc_selection`、`set_doc_selection` 和 `emit_document`。AutoPub 的 `crates/auto-pub/src/app.rs`、`app_view.rs` 依赖 `code_editor` 的光标、选区和高亮。demo 的 DOM 行为与 007 的源码编辑回归均不足以证明当前 AGE 下可用。002 继续负责原有源码功能，009 与 012 使用本计划交付的选区。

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

- [ ] T-01 （owner_stage=work，无前置）核对 `crates/auto-pub/Cargo.toml`、`crates/auto-pub/src/age_host.rs` 和控件真实路径，在 `crates/auto-pub/src/app_view.rs` 验证最小原生编辑，交付 V-01 对照，关联 AC-01。
- [ ] T-02 （owner_stage=work，依赖 T-01）在 `app.rs`、`doc.rs` 接入模式切换、回写保护和撤销，新增往返样稿并执行 V-02，关联 AC-02。
- [ ] T-03 （owner_stage=work，依赖 T-02）连接 `anchors.rs`、`app_script.rs`，通过 V-03 及 V-01～02 回归后切换默认入口，记录 SD-01，关联 AC-01～03。

## 9. 复审记录

2026-12-13 · stage: new · PLAN-008 r1 · outcome: pass · next: work（T-01）。仅完成计划编制，尚无实现或验收结果。

## 10. 待澄清事项

T-01 由 AutoPub 核实 AGE 实际编辑事件、选区单位和撤销覆盖。缺失项由 AutoUI／AutoDown 提供最小复现的修复后重验。未通过 V-01 前不切默认。
