---
plan_id: PLAN-012
status: drafting
feature_name: anchored-notes
author: [codex]
created_at: 2026-12-13
updated_at: 2026-12-13
plan_revision: 1
current_step: 0
total_steps: 3
depends_on: [PLAN-008]
affects: [auto-pub, auto-down, auto-notes]
supersedes_spec_components: [docs/specs/native-paper-workspace.md]
new_spec_components: []
touched_goals: []
---

# PLAN-012 · 本地笔记、私人高亮与稿件批注

## 0. 变更摘要

把批注建模为带来源和状态的笔记。先让作者离线记录想法、标出待核查的文字、处理意见，并在改稿后找回原文。

## 1. 目标

支持整稿笔记、块或单块内选区批注、私人高亮、查看、编辑、删除、解决、重新打开和重新绑定。首期为个人使用，不要求账号、联网或共享服务。多人回复、审稿交换与自动同步另行设计。

## 2. 架构方案

正文由 008 的文档会话管理。笔记独立保存，引用文档身份、来源修订、块或选区、原文和邻近上下文。用编辑事件更新位置，重开时再次核验。按当前源块映射到页面，私人标记仅由工作区绘制。

## 3. 技术栈

Windows x64、Rust、AutoUI、AGE、AutoDown 选区与块信息、Rust 本地持久化、现有文件恢复及版本机制。未带目录的 Rust 模块位于 `crates/auto-pub/src/`，其他路径以 AutoPub 根目录为准。

## 4. 需求分析与背景调查

依据 2026-12-13 [设计 §7](../design.md#7-可视化写作与多端出版)、[路线 012](../roadmap.md#首批五项计划)和[原生工作区 SD-01／02](../specs/native-paper-workspace.md)。代码基线 AutoPub `0dc413e`、AutoDown `84f67df`、AutoUI `bb662dc3`。本轮授权为制定计划。后续 work 在 AutoPub 实施，涉及上游的共享契约改动由责任仓另行安排，不能以本地绕过代替上游交付。

008 提供块选区和源范围。`crates/auto-pub/src/anchors.rs` 的 `origin_for_offset` 面向一次出版结果。[AutoReader](../../../auto-reader/docs/specs/reader/notes-featurepack-host.md) 已消费 [AutoNotes](../../../auto-notes/docs/specs/notes/featurepack-service-and-editor.md)，现行来源使用书目和固定内容快照，不能假定对可修改稿件有效。009 的正文底色与本计划的私人高亮分开，二者共用工具栏时顺序集成。

## 5. 详细设计

- T-01 比较现有笔记接口与本地保存方案。优先复用可用能力。离线时使用用户数据目录内独立、可恢复的记录，明确文档身份与重开匹配条件。不得伪造书目键或把笔记塞进正文、版式方案或分发包。
- 笔记有稳定编号、正文、类型、状态和可选锚点。选区工具栏提供“私人标记”和“批注”，侧栏筛选未解决、已解决和失去位置的记录。点选回到原文，解决后可重开。笔记修改独立提示保存结果，不触发正文重排。
- 先用当前编辑操作映射原位置，重开后用身份与上下文核对。删除、歧义或证据不足时保留原摘录并标为待定位，允许手动重连，禁止自动附到第一处同文。撤销后重新核验。
- 另存为新稿默认不复制私人笔记，原稿记录保留。外部替换、同名异稿和写入失败不得清除原记录。个人笔记编辑失败可重试，不能把未落盘改动显示为已保存。

### 规范增量

| 编号 | 位置 | 现状 → 通过验收后写入 | 验收 |
| --- | --- | --- | --- |
| SD-01 | `docs/specs/native-paper-workspace.md` 新增「本地笔记、私人高亮与稿件批注」 | 仅当次出版定位 → 独立的私人笔记及持久来源、失效与导出隔离 | AC-01、AC-02、AC-03 |

交付时分开更新 `docs/design.md` §7 的已验范围和 `docs/roadmap.md` 对应项，保留未通过的平台及功能限制。

## 6. 测试设计

以下均未执行。仓库根目录运行 `cargo test --release`、`cargo build --release`，再用默认 `target/release/auto-pub.exe` 打开下列样稿做原生验证。将窗口截图、输入和产物按用例记入拟新增的 `docs/plans/evidence/012-results.md`，标明版本和复现步骤。拟新增 `cargo test --release --test annotations`（T-02）。记录笔记编号、定位状态和导出内容检查，不在正式出版样稿中保存个人信息。

| 用例 | 输入、操作及可观察结果 |
| --- | --- |
| V-01 | 拟新增 `tests/fixtures/annotations.ad` 含两处相同句子与不同邻文。分别添加整稿笔记、第二句批注和块标记。保存、关闭、离线重开，筛选、解决、重开、编辑及删除，核对跳转和正文散列。 |
| V-02 | 在目标前插段、移动块、改写、删除和撤销，再制造完全相同的上下文。核对原文或待定位状态，手动重连后重开。用同名替换和另存验证不串稿，模拟存储失败后重试。 |
| V-03 | 写入仅出现在批注中的唯一哨兵。对照添加前后原稿、排版请求、导出 PDF 文本与资源，验证无哨兵及私人颜色。010 就绪后核对解包后的 HTML、CSS、元数据与资源，普通脚注和正文高亮仍在。 |

## 7. 验收标准

| 编号 | 通过条件 | owner_stage |
| --- | --- | --- |
| AC-01 | V-01 离线笔记状态可持久化，正文与排版版本不受影响。 | work |
| AC-02 | V-02 修改后定位正确或明确待定位，可恢复且不误绑。 | review |
| AC-03 | V-03 私人记录未进入交付物，已支持的各输出均有证据。未接入的网页目标单列联验。 | review |

## 8. 执行步骤

拟用独立工作树，分支 `codex/pub-012-anchored-notes`。有原生任务跟踪器时按以下 T 编号登记。work 保存实测证据，review 独立复验通过条件及反例。

- [ ] T-01 （owner_stage=work，依赖 008）核实 `crates/auto-pub/src/doc.rs`、`anchors.rs` 与 Notes 来源范围，用重复句样稿验证身份、选区和失效策略，记录 V-01、02 的设计依据，关联 AC-01、02。
- [ ] T-02 （owner_stage=work，依赖 T-01）拟增 `crates/auto-pub/src/annotations.rs`、`crates/auto-pub/tests/annotations.rs`，验证持久化、映射、冲突和失败恢复，执行 V-02，关联 AC-02。
- [ ] T-03 （owner_stage=work，依赖 T-02）接入 `app.rs`、`app_view.rs` 侧栏和工具栏，执行 V-01～03，记录 SD-01 和后续共享接口差距，关联 AC-01、AC-02、AC-03。

## 9. 复审记录

2026-12-13 · stage: new · PLAN-012 r1 · outcome: pass · next: work（PLAN-008 满足后进入 T-01）。仅完成计划编制，尚无实现或验收结果。

## 10. 待澄清事项

T-01 由 AutoPub 核对可复用的本地身份和笔记存储。若现有 Notes 仅支持书籍，先验证离线记录与安全重连，给 Notes 提供扩展样例。跨应用交换和共享服务未在本计划承诺。
