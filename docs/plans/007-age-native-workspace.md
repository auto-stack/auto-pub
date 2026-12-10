---
plan_id: PLAN-007
status: drafting
feature_name: age-native-workspace
author: [codex]
created_at: 2026-12-10
updated_at: 2026-12-10
plan_revision: 1
current_step: 0
total_steps: 4
depends_on: []
affects: [auto-pub, auto-ui]
supersedes_spec_components: [docs/design.md, docs/specs/native-paper-workspace.md]
new_spec_components: []
touched_goals: []
---

# PLAN-007 · AGE 原生论文工作区适配

## 0. 变更摘要

从 Windows 原生预览探针验证 AGE 渲染与输入，接入论文工作区，通过与 006 的 ACE 出版联合验收后切换 Windows 默认路径。复用既有文件、版式和出版会话。 [设计](../design.md#5-文件版本与应用边界) · [迁移路线](../roadmap.md#ace-与-age-适配)

## 1. 目标

Windows x64 上，真实 Typst 页图进入可核验的 AGE 帧。作者能写作、滚动、缩放、定位、切换版式，并从该工作区导出当前 PDF。100%、125%、150% 系统缩放下验证图像显示、页内命中与输入。最终同一次工作流同时使用 ACE 出版和 AGE 渲染。

## 2. 架构方案

AutoPub 当前以 `crates/auto-pub/src/bin/probe.rs` 的 `HostBackend::Iced` 和 `app.rs` 的 `iced::run_app_with_title` 启动。候选路径复用 AutoUI PLAN-169 的 AGE RenderClient／RenderHost、图像和帧身份契约，借已有 direct 与 RQ 样例确定可用接入面。保留 AutoPub 的工作区状态、`PreviewSession` 协议、锚点和导出身份。由 AutoUI 路径提供布局和输入需要的能力，AGE 宿主接收并呈现实际页图帧。

## 3. 技术栈

Windows x64、Rust、AutoUI Runtime、AGE SurfaceRuntime、RenderQueue 原生窗口及现有 AutoDown／Typst 页面产物。

## 4. 需求分析与背景调查

规划基线为 AutoPub `75105df`、AutoUI `d50a3ac3`。PLAN-169 的 `age_renderqueue` example 已验证单应用会话、静态网格合成、指针回传与关闭回收。生产工作区仍需验证页图纹理、实际焦点与编辑控件能力。001、004、005 的 Rust／Iced 实测提供几何、输入、诊断和导出的对照。G-01 仍跟踪现有 Rust 入口的程序化滚动，T-01 核实 AGE 可用的视口操作接口。 [上游 AGE 规范](../../../auto-ui/docs/specs/runtime/age-renderqueue.md) · [PLAN-169 交付](../../../auto-ui/docs/reports/169-age-renderqueue-standalone-renderhost.md) · [AutoPub 005 证据](evidence/005-results.md)

## 5. 详细设计

- 先用真实 `paper.ad` 页图做最小探针。记录实际窗口后端、客户端和宿主协商、帧或槽的接受记录、前台图像及命中返回。拒绝帧须保留最后完整可见帧。仅有启动成功或传输 ACK 时继续检查前台呈现。
- 明确绑定的文档、方案、显示修订、页码、OccurrenceId 和前台帧。绘制、滚动、缩放和点选统一使用可见视口的坐标变换。缩放或 DPI 变化后刷新几何，旧帧产生的事件不能改变当前稿件定位。G-01 所需的滚动能力按 T-01 取证，缺失时交 AutoUI 修复。
- 接入现有 `app.rs`、`app_view.rs` 与工作区规范，维持切换工作区、文件资源根、焦点、选择与导出确认。输入覆盖编辑器合成、提交、撤销重做事件契约。微软拼音沿用现有支持范围决定。正常关窗与异常断连分别核对宿主、旁车和 GPU 资源回收。
- Iced 保留为显式对照与迁移期间的回退入口。AGE 的能力不匹配或启动失败须有可辨识的诊断。最终默认路径同时核对 ACE 执行身份和 AGE 前台帧。Linux 桌面支持沿用 004 的待验证范围。

### 规范增量

| delta_id | 位置 | 交付后记录的规则 | 验收 |
| --- | --- | --- | --- |
| SD-01 | [设计 §5](../design.md#5-文件版本与应用边界) | Windows 默认窗口走已验 AGE 路径，记录宿主身份、先决能力与失败行为。 | AC-01、AC-04 |
| SD-02 | [原生论文工作区规范](../specs/native-paper-workspace.md) | 说明 AGE 下的帧身份、视口坐标、焦点与回收约束，并保持来源和导出契约。 | AC-02、AC-03 |

交付时更新路线中的 AGE 状态及 README 的依赖和启动说明。T-01 发现的上游缺口须以可复现证据归属，批准和交付记录由责任仓库维护。

## 6. 测试设计

以下为待执行用例。先准备同一版本的 AGE 客户端与宿主、AutoPub 产物和真实样稿。001、004、005 的 Windows 原生回放提供已有的样稿、几何记录与对照。

| 用例 | 真实入口及可观察断言 |
| --- | --- |
| V-01 后端辨识 | 复用 AutoUI PLAN-169 `age_renderqueue` 的 direct／RQ 对照作控制，以 AutoPub 探针显示真实 Typst 页图。记录实际 AGE 前台帧与图像，模拟能力缺失和坏帧，核对诊断和上一可见帧。 |
| V-02 DPI 与定位 | 同一真实页图在系统 100%、125%、150% 下滚动、翻页、缩放、适合宽度及宽窄窗口切换。用已知重复块和失效帧验证鼠标、键盘、页内 pt、出现号和源范围。缩放与调宽复用现有排版。 |
| V-03 原生工作区 | 在 AGE 路径复放 AP-01～05 的受影响操作及 005 的 V-01～V-05：编辑事件与保存重开、版式切换、缩放定位、诊断恢复、导出弹窗键盘焦点和同版本 PDF。正常关窗和异常断连各核对一次，重开后使用新会话和资源。 |
| V-04 联合默认入口 | 在 006 已验的 ACE 环境中以默认 `auto-pub` 启动，打开样稿、切换栏数、定位、制造并修复一次错误、导出当前 PDF。实测同一会话的 ACE 身份、AGE 前台帧、来源及 PDF 散列。 |

## 7. 验收标准

| ID | 可观察的通过条件 | owner_stage |
| --- | --- | --- |
| AC-01 | AutoPub 探针能提交真实页图并在 AGE 窗口呈现，具名能力失败可复现。 | work |
| AC-02 | 三档 DPI 及宽窄窗口下，显示帧、滚动、命中和源范围绑定正确，旧帧事件受控。 | review |
| AC-03 | AGE 工作区完成相关写作、版式、诊断和导出交互。正常关闭、断连和重开均有应用及宿主证据。 | review |
| AC-04 | 已验 ACE 出版和 AGE 渲染在 Windows 默认入口联合通过，实际路径身份和规范一致。 | review |

## 8. 执行步骤

独立计划工作树使用分支 `codex/pub-007-age-workspace`。T-01 可在 006 开始时并行执行，独立探针可复用已验出版产物或出版路径。T-04 需要 006 的最终通过证据。

- [ ] T-01 验证 AGE 页图探针和能力边界。Work 按 V-01 确认可用的窗口、页图纹理、输入、编辑、对话框和滚动接口。若关键能力缺失，记录双路径对照和上游修复条件，T-02 依实际交付版本继续。关联 AC-01。
- [ ] T-02 在保有对照入口时完成工作区接入。Work，依赖 T-01 的可用接口。将 AGE 入口接到现有 `app.rs`、`app_view.rs`、`anchors.rs` 与会话状态，完成帧、视口、输入、诊断和资源回收。关联 AC-02、AC-03。
- [ ] T-03 验证原生交互。Work，依赖 T-02。按 V-02、V-03 核对三档 DPI、焦点、对话框、旧帧拒绝及新会话重开，保留终审核对的证据。关联 AC-02、AC-03。
- [ ] T-04 联合复验与默认切换。Work，依赖 T-03 通过和 006 的 ACE 交付。先在双引擎候选入口完成 V-04，再切换 Windows 默认路径。终审复验冻结提交的 V-02～V-04 和 SD-01、SD-02。关联 AC-04。

## 9. 复审记录

2026-12-10 册立 r1。用户授权规划 ACE／AGE 适配。`stage: new`，`outcome: pass`（草案就绪），`next: work` 从 T-01 开始。交付验收均待执行。

## 10. 待澄清事项

T-01 确定 PLAN-169 的现有 RenderQueue 接入点如何承担论文工作区界面、页图与输入。若探针发现能力缺口，用同一实际页图明确所需上游接口和通过条件。
