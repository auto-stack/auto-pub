---
plan_id: PLAN-009
status: archived
feature_name: color-and-block-tools
author: [codex]
created_at: 2026-12-13
updated_at: 2026-12-23
plan_revision: 1
current_step: 3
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

依据 2026-12-13 [设计 §7](../../design.md#7-可视化写作与多端出版)、[路线 009](../../roadmap.md#首批五项计划)和[原生工作区 SD-01／02](../../specs/native-paper-workspace.md)。代码基线 AutoPub `0dc413e`、AutoDown `84f67df`、AutoUI `bb662dc3`。本轮授权为制定计划。后续 work 在 AutoPub 实施，涉及上游的共享契约改动由责任仓另行安排，不能以本地绕过代替上游交付。

008 提供真实选区与切换。对照 [demo 行内样式](../../../../auto-down/autodown/demo/e2e/inline-marks.spec.ts)及 [main.ts](../../../../auto-down/autodown/demo/src/main.ts)。`enableHighlight()` 处理代码。现有 [Mark 枚举](../../../../auto-down/autodown/packages/engine/auto/parser/block_model.at) 未列出前景或底色。先核实属性、解析与序列化，不在 AutoPub 私设格式。010 可先交付普通样稿，联验时加入颜色。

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

- [x] T-01 （owner_stage=work，依赖 008）沿共享编辑器到序列化验证颜色样稿和持久表示，准备 V-01 对照及上游证据，关联 AC-01。
- [x] T-02 （owner_stage=work，依赖 T-01）在 `crates/auto-pub/src/app_view.rs`、`app.rs` 接入选区菜单和块命令，完成 V-01、V-02，关联 AC-01、AC-02。
- [x] T-03 （owner_stage=work，依赖 T-02）沿 `tools/session-host.mjs` 核对 V-03，记录样式差异、联验状态和 SD-01，关联 AC-03。

## 9. 复审记录

2026-12-13 · stage: new · PLAN-009 r1 · outcome: pass · next: work（PLAN-008 满足后进入 T-01）。仅完成计划编制，尚无实现或验收结果。

2026-12-13 · stage: work · PLAN-009 r1。用户授权依次实施。008 已冻结并复审通过，交付前 Rust 联验待机。009 从其文档提交 1a2cb98 创建独立工作树 `C:/Users/zhaop/.codex/worktrees/pub-009/auto-pub`、分支 `codex/pub-009-color-and-block-tools`，交付顺序仍由 008 先行。T-01 核对 AutoDown 84f67df 的 auto/parser/block_model.at、markdown_parser.at、serializer.at 与 publishing/host/doc-parse.mjs。InlineSpan 有 attrs 槽，现有解析器和序列化没有前景、背景的共享表示，段落出版也会平铺样式。按 §10 先在责任仓立项并核验，保留写入关闭。

#### 009 第一轮 · 2026-12-13

- T-01 完成。AutoDown 另立 089，配套工作树 `C:/Users/zhaop/.codex/worktrees/pub-009/auto-down`，codex/pub-009-inline-palette，84f67df → 3b45796 → 7e831c2。两种引擎同源生成。公开解析器读回 2/2（0.1887557 秒），Rust 2/2（0.1010319、0.2059699 秒）。共享表示 `==文字=={fg=red bg=yellow}` 支持单独设色和清除。拒绝未知值和代码字面量。源稿及 PDF 证据见[009 实测记录](../evidence/009-results.md)。
- AutoUI 同组的 `auto-ui`，codex/pub-009-native-palette，6f36112b → f70c5c05。UI 准备 156.7798878 秒，绘制与斜杠输入 6/6。AutoPub 首轮选 5 例，3 过 2 败。无标题链接字段按空值等价比较后通过。提示块核对真实 $callout 标记和节点种类。二轮 5/5 通过，单例不超过 1.084 秒。完整回放仍在验证。
- 已核对 V-03 的实际 ACE 出版。首轮空格失败，修复再跑彩色双栏与黑白单栏，8.3159241、6.4179693 秒。两版均 2 页，6 个色样实测和模式说明见证据。HTML 待 010。

2026-12-13 · stage: work · PLAN-009 r1 · execution_done。T-01～03 全部完成，AC-01 通过，AC-02、03 转复审。实现 0e949fdf，含证据与文档 db4999a34680fbefbb2a0095798bd99b109adf3c，依赖 AutoUI f70c5c05、AutoDown 7e831c2。SD-01 与设计、路线更新在工作树。

- 009 采用日常 test/dev。最终定向编辑与导航 13/13，准备 7.5717153 秒，其他 12 项未选。出版会话 node --test tests/session.test.mjs 8/8，146.3371292 秒。新 AGE 回放先发现未同步的脚本副本，再发现焦点与导航键扫描码问题。窗口 04 准备 5.9812396 秒，真实选择、配色、撤销、保存重开 3.992049 秒通过。见[逐案时长和反例](../evidence/009-results.md)。
- 008 完成合入后按顺序交付。05:13 复查机器仍在执行 1337 的 a2x-worker 构建 PID 24464 和 AutoUI 的 age-ace-session 测试 PID 30364。统一回归尚未开始。HTML 色样交 010。

2026-12-13 · stage: review · PLAN-009 r1 · final pass。AC-01～03、SD-01，AutoPub db4999a，文档提交 faba6a7。复验 4/4，含输入核对 2.6727701 秒。[正式复审](../../reviews/009-color-and-block-tools.md)。next: merge，待 008、上游接口与统一回归。

2026-12-13 · 依赖复核。008 的 AutoUI 补丁已落地。AutoUI 着色提交 f70c5c05 在 7d46f469 上变基为 88835fda，range-diff 相等，运行时子树、清单、锁一致。变基前后 wt-guard clean。复跑控件颜色和本地编辑后旧样式失效两项 0.5598796 / 0.5563561 秒。等待 008 消费端及 089 交付。

2026-12-23 · stage: merge · PLAN-009 r1 · checkpoint: landed → archived。`main` 经 `git merge --ff-only` 到 `faba6a7e44c92b0350438c32cdc2ba34b8f0b275`（分支顶端为复审 `reviewed_commit` 的纯复审文档后代，产品代码未变）。

统一 Rust 回归（合并前待办闭合）：在含 008–012 合并代码的 `f855753`（+ 离线 Cargo.lock 新增 3 个本地路径包）dev/test 预编译 430.912s，随后预编译二进制 `--test-threads=1` 运行：库 22/22、主程序 25/25、annotations 4/4、editor_ime 4/4、workspace 5/5（共 60/60 pass，0 跳过失败），两个探针测试目标 0 用例 exit 0。本次无新增日常测试用例。本次 merge 会话回归（绑定重建 AutoMan `fadea01a…78cb` 与整合后 AutoDown master）：8/8 pass，0 fail、0 skip，墙钟 136.435s（逐案 ms 见各交付报告）。 上游身份：AutoUI master `b16a0d81875afb8af166c92b46c865911fc5ec7a`（含 008 选区与 009 调色板），AutoDown master 代码 `02f2a02aa832521cec6e077eadc2ab21a47f4758`（含 090、089 与 010 static-html），AutoMan dev `auto.exe` SHA-256 `fadea01a717b2863773e6749d6b1c3258116e8708668f3223f2d97e5eb2478cb`。

AutoUI `master` 已含调色板绘制 `b16a0d818`，AutoDown `master` 已交付 089 并归档。原 HTML 联验尾项本次补齐：`web-export.test.mjs` 3/3（V-01 94.65ms、V-02 25.31ms、V-03 70.70ms，墙钟 0.710s）与离线 Chromium 8/8（蓝 #174CA2、黄 #FFEE99，脚本墙钟 12.105s）均通过。

规范、链接与归档核对：009 交付报告：`../../reports/009-color-and-block-tools.md`，SD-01 配色章节已入规范。 计划移入 `docs/plans/archived/`、`status: archived`，跨文档相对链接已全量重定位并检查无新增断链。剩余限制见交付报告；后续未验平台与发行包未声明通过。

## 10. 待澄清事项

由 AutoDown 在 T-01 确认稳定的颜色表示及两端往返证据。若需新增公共语法或命令，先交上游立项，回读与保留通过后再开放颜色写入。
