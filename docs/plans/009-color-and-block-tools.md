---
plan_id: PLAN-009
status: drafting
feature_name: color-and-block-tools
author: [codex]
created_at: 2026-12-13
updated_at: 2026-12-13
plan_revision: 1
current_step: 0
total_steps: 3
depends_on: [PLAN-008]
affects: [auto-pub, auto-down, auto-ui]
supersedes_spec_components: [docs/specs/native-paper-workspace.md]
new_spec_components: []
touched_goals: []
---

# PLAN-009 · 正文彩色高亮与块编辑工具

## 0. 变更摘要

在可视化编辑器中选字改字色和底色，支持清除、撤销、重开与出版。把 demo 已有的浮动菜单和常用块命令带入原生工作区。

## 1. 目标

写技术文章时无需输入标记即可突出文字，插入标题、列表、提示和代码块。首期限定有名称的调色板与单段内选区。私人标注交 012，源码语法高亮仍属 002。

## 2. 架构方案

选区操作调用共享编辑命令，AutoDown 保存可往返的行内样式，模板负责呈现。菜单开关、代码语法颜色、查找命中与正文颜色分开管理。

## 3. 技术栈

Windows x64、Rust、AutoUI、AGE、AutoDown InlineSpan、AutoUI 原生选区、Auto 模板、Typst。未带目录的 Rust 模块位于 `crates/auto-pub/src/`，其他路径以 AutoPub 根目录为准。

## 4. 需求分析与背景调查

依据 2026-12-13 [设计 §7](../design.md#7-可视化写作与多端出版)、[路线 009](../roadmap.md#首批五项计划)和[原生工作区 SD-01／02](../specs/native-paper-workspace.md)。代码基线 AutoPub `0dc413e`、AutoDown `84f67df`、AutoUI `bb662dc3`。本轮授权为制定计划。后续 work 在 AutoPub 实施，涉及上游的共享契约改动由责任仓另行安排，不能以本地绕过代替上游交付。

008 提供真实选区与切换。对照 [demo 行内样式](../../../auto-down/autodown/demo/e2e/inline-marks.spec.ts)及 [main.ts](../../../auto-down/autodown/demo/src/main.ts)。`enableHighlight()` 处理代码。现有 [Mark 枚举](../../../auto-down/autodown/packages/engine/auto/parser/block_model.at) 未列出前景或底色。先核实属性、解析与序列化，不在 AutoPub 私设格式。010 可先交付普通样稿，联验时加入颜色。

## 5. 详细设计

- 先验证至少三种可区分的字色、底色与恢复默认。选区工具栏保留焦点和原范围，支持加粗、斜体、下划线以及分别清除字色或底色。键盘可操作，颜色有文字名称。
- 仅修改所选字符，保留嵌套强调与链接，结束选区后继续输入的样式遵循共享编辑器。单次命令对应一步撤销。跨块或只读选区暂禁着色并提示，不能部分写入。
- 复用斜杠命令插入标题、列表、提示块和代码块，Esc 取消不改稿。代码着色由语言决定。颜色与模板黑白映射保留正文含义，无法呈现时给出明确诊断。

### 规范增量

| 编号 | 位置 | 现状 → 通过验收后写入 | 验收 |
| --- | --- | --- | --- |
| SD-01 | `docs/specs/native-paper-workspace.md` 新增「正文彩色高亮与块编辑工具」 | 只有编辑态高亮 → 正文颜色持久化、菜单命令和出版规则 | AC-01、AC-02、AC-03 |

交付时分开更新 `docs/design.md` §7 的已验范围和 `docs/roadmap.md` 对应项，保留未通过的平台及功能限制。

## 6. 测试设计

以下均未执行。仓库根目录运行 `cargo test --release`、`cargo build --release`，再用默认 `target/release/auto-pub.exe` 打开下列样稿做原生验证。将窗口截图、输入和产物按用例记入拟新增的 `docs/plans/evidence/009-results.md`，标明版本和复现步骤。另执行 `node --test tests/session.test.mjs`。共享格式的解析与序列化回执须标明上游版本。

| 用例 | 输入、操作及可观察结果 |
| --- | --- |
| V-01 | 拟新增 `tests/fixtures/color.ad` 含中文、emoji、强调和链接。工具栏分别设字色、底色再单独清除，撤销、重做、切源码、重开。比对选区边界、文字、链接目标及颜色。 |
| V-02 | 对跨块和只读选区尝试着色，核对原文。键盘打开菜单，分别插入四类块并撤销，Esc 取消。更换代码语言后普通段落颜色不变，语法颜色不写回正文。 |
| V-03 | 同稿切换模板并导出 PDF，核对色样区域、黑白映射说明、可提取文字和源文件。010 可用后在 HTML 中检查计算样式与文本，未就绪时记录为跨计划待验。 |

## 7. 验收标准

| 编号 | 通过条件 | owner_stage |
| --- | --- | --- |
| AC-01 | V-01 至少三色可独立保存和清除，重新打开结果一致。 | work |
| AC-02 | V-02 工具栏与块命令可操作，失败、取消和撤销可逆。 | review |
| AC-03 | V-03 PDF 与声明的样式一致，HTML 联验按路线单列。 | review |

## 8. 执行步骤

拟用独立工作树，分支 `codex/pub-009-color-and-block-tools`。有原生任务跟踪器时按以下 T 编号登记。work 保存实测证据，review 独立复验通过条件及反例。

- [ ] T-01 （owner_stage=work，依赖 008）沿共享编辑器到序列化验证颜色样稿和持久表示，准备 V-01 对照及上游证据，关联 AC-01。
- [ ] T-02 （owner_stage=work，依赖 T-01）在 `crates/auto-pub/src/app_view.rs`、`app.rs` 接入选区菜单和块命令，完成 V-01、V-02，关联 AC-01、AC-02。
- [ ] T-03 （owner_stage=work，依赖 T-02）沿 `tools/session-host.mjs` 核对 V-03，记录样式差异、联验状态和 SD-01，关联 AC-03。

## 9. 复审记录

2026-12-13 · stage: new · PLAN-009 r1 · outcome: pass · next: work（PLAN-008 满足后进入 T-01）。仅完成计划编制，尚无实现或验收结果。

## 10. 待澄清事项

由 AutoDown 在 T-01 确认稳定的颜色表示及两端往返证据。若需新增公共语法或命令，先交上游立项，回读与保留通过后再开放颜色写入。
