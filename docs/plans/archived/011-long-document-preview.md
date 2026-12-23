---
plan_id: PLAN-011
status: archived
feature_name: long-document-preview
author: [codex]
created_at: 2026-12-13
updated_at: 2026-12-23
plan_revision: 1
current_step: 3
total_steps: 3
depends_on: []
affects: [auto-pub, auto-down, auto-lang]
supersedes_spec_components: [docs/specs/native-paper-workspace.md]
new_spec_components: []
touched_goals: []
---

# PLAN-011 · 长稿排版复验与原生按需取页

## 0. 变更摘要

分离输入传递、模板求值与原生取页三类问题。复测上游修复，按视口请求和显示页面，交付可复查的长稿性能与内容证据。

## 1. 目标

Windows 默认 ACE + AGE 能修改和交付长篇技术报告。首屏无需等待整份页图，连续跳页与热改不会显示错误版本。Linux 实机验收仍由 004 跟进。

## 2. 架构方案

以 [003 T-04](003-publishing-session-and-presets.md) 和 [004 T-05](../004-native-paper-preview-and-export.md) 的未验范围为起点，原计划引用本次证据，不重复关闭。出版会话生成文档及几何，工作区根据视口更新所需页集合。当前 PDF 身份独立于页图缓存。

## 3. 技术栈

Windows x64、Rust、AutoUI、AGE、ACE、Typst、Node.js、现有预览和性能脚本。未带目录的 Rust 模块位于 `crates/auto-pub/src/`，其他路径以 AutoPub 根目录为准。

## 4. 需求分析与背景调查

依据 2026-12-13 [设计 §7](../../design.md#7-可视化写作与多端出版)、[路线 011](../../roadmap.md#首批五项计划)和[原生工作区 SD-01／02](../../specs/native-paper-workspace.md)。代码基线 AutoPub `0dc413e`、AutoDown `84f67df`、AutoUI `bb662dc3`。本轮授权为制定计划。后续 work 在 AutoPub 实施，涉及上游的共享契约改动由责任仓另行安排，不能以本地绕过代替上游交付。

[G-05／G-06](../evidence/upstream-gaps.md) 记录中间稿触发步数限制，长稿输入被读为空。[AutoDown 088](../../../../auto-down/docs/plans/088-publishing-long-document-template-profiling.md) 跟踪 G-03 归因。`crates/auto-pub/src/preview.rs` 的 `request_visible_pages` 已按集合请求，`app.rs` 仍将 `1..=total` 全部设为 `wanted_pages` 并检查每页就绪。复现和工作区测试可独立开始。

## 5. 详细设计

- 保存工具路径、版本、执行身份、输入字符和传输长度、主诊断与失败阶段。三档单独记录，某档失败也要产出报告。区分输入失败、预算耗尽、排版失败和页面显示迟缓。
- 可见页加前后各一邻页作为首轮取页策略。未载入页面保留排版尺寸。丢弃已离开集合或修订失效的迟到页，重新进入时可再请求。就绪条件只等待可见页，切稿清理旧请求和图像。
- 同机记录首张原生可见帧、首图返回、热改、跳页、缓存、峰值内存和退出释放。先固定可运行基线及预算，再做对比。真实长稿至少重复三轮，记录每轮值和中位数。短稿不应因按需显示而漏页或失去定位。
- AutoPub 负责报告最小复现和复验，输入通道与执行预算由上游负责。禁止把旧执行端或模拟页图结果写成默认联验成功。

### 规范增量

| 编号 | 位置 | 现状 → 通过验收后写入 | 验收 |
| --- | --- | --- | --- |
| SD-01 | `docs/specs/native-paper-workspace.md` 新增「长稿排版复验与原生按需取页」 | 原生请求全稿页图 → 可见页先显示、邻页预取和失效清理 | AC-01、AC-02、AC-03 |

交付时分开更新 `docs/design.md` §7 的已验范围和 `docs/roadmap.md` 对应项，保留未通过的平台及功能限制。

## 6. 测试设计

以下均未执行。仓库根目录运行 `cargo test --release`、`cargo build --release`，再用默认 `target/release/auto-pub.exe` 打开下列样稿做原生验证。将窗口截图、输入和产物按用例记入拟新增的 `docs/plans/evidence/011-results.md`，标明版本和复现步骤。执行 `node --test tests/session.test.mjs` 与 `node tests/perf.mjs out.json`，保留失败报告和原生前台帧。脚本的会话就绪时间不能替代首帧时间。

| 用例 | 输入、操作及可观察结果 |
| --- | --- |
| V-01 | 用 `tests/harness.mjs` 提供的 `paper.ad`、`longSample(2)`、`longSample()` 逐档回放。区分预算与空输入错误，检查修复前后首尾内容、页数和热改。故意失败一档，报告仍包含其他两档。 |
| V-02 | 在已知 30 页几何中只露第 15 页，稳定后保留 14–16 页，延迟邻页仍可显示第 15 页。跳到末页、缩放、切稿，注入旧页响应，核对缓存、页码、选区与实际前台帧。 |
| V-03 | 用独立的 30–50 页真实稿在首中末各修改一次，滚动、定位、恢复及导出。记录三轮性能、资源释放、内容清单和预览与文件的 PDF 散列。008 合入后复验可视化热改。 |

## 7. 验收标准

| 编号 | 通过条件 | owner_stage |
| --- | --- | --- |
| AC-01 | V-01 三档成功或失败都有独立记录，能定位责任层。 | work |
| AC-02 | V-02 稳定缓存有界，首屏不等全稿，过期页不污染前台。 | review |
| AC-03 | V-03 默认路径三档与真实长稿均通过，性能达到事先记录的预算。上游仍阻塞时保持未通过。 | review |

## 8. 执行步骤

拟用独立工作树，分支 `codex/pub-011-long-document-preview`。有原生任务跟踪器时按以下 T 编号登记。work 保存实测证据，review 独立复验通过条件及反例。

- [x] T-01 （owner_stage=work，无前置）扩展 `tests/perf.mjs` 的中间稿和失败输出，复验 G-05／06，记录 V-01 与性能预算依据，关联 AC-01。
- [x] T-02 （owner_stage=work，依赖 T-01 的样稿及测量方法）在 `crates/auto-pub/src/app.rs`、`app_view.rs`、`preview.rs` 调整取页和显示条件。先做几何与迟到响应测试，再核对 V-02 原生结果，关联 AC-02。
- [x] T-03 （owner_stage=work，依赖 T-02、可执行的上游长稿路径及已记录预算）复跑 V-01～03，回填 003／004 证据链接与 SD-01，关联 AC-01、AC-02、AC-03。

## 9. 复审记录

2026-12-13 · stage: new · PLAN-011 r1 · outcome: pass · next: work（T-01）。仅完成计划编制，尚无实现或验收结果。

2026-12-13 · stage: work · PLAN-011 r1。用户授权逐项实施。010 已复审，前序联验处于占用等待。以 d975c7ca88861f2a9fdd45d99d4f63e4afb501f1 在 `C:/Users/zhaop/.codex/worktrees/pub-011/auto-pub` 建立 codex/pub-011-long-document-preview。先按 §6 固定三档输入、记录当前工具真实版本、传输长度及失败归因。G-05、G-06 以前序观测为线索，复测后再判定。

2026-12-13 · T-01 完成 · 28d51e9。记录 V-01 [实测与预算](../evidence/011-results.md)。默认工具三档均模板语法错误，共 3.3096251 s。006 留存 ACE 三档 1/3 共 68.8789728 s，短稿 4 页，中稿超 5000 万步，长稿传输 90,091 单位后读空。注入失败保留另两档，默认与对照分别 5.0310192 / 44.9878726 s。对照不充当默认联验。G-05／06 仍在，已向用户确认新增上游计划范围。进入不依赖上游的 T-02。

2026-12-13 · work T-02 完成，78b3bf5，V-02 预览模型 8/8，准备 40.9942794 s，新增 0.0126073 / 0.0067529 s。AGE 30 页夹具三轮 5.1636538（旧跳转超时）、4.2951498（成功，夹具缺大纲字段）、4.2767458 s（成功）。实际页图 15 先就绪，稳定缓存 14–16，跳末页仅 29–30。截图与请求身份已核对。[证据](../evidence/011-results.md)。T-03 blocked，保持 executing 2/3。未把模拟当真实稿，未发布 SD-01，等待上游输入和预算可用。继续依赖 008 的独立 012。

2026-12-13 · T-02 补充回归 · c31b603。`node --test tests/session.test.mjs` 8/8 通过，143.0073419 秒，未跳过。该组验证会话行为，不覆盖 T-03 的默认长稿预算与输入通道。

2026-12-13 · T-03 输入准备 · 6da722f。八份固定文档选编，95,444 字节，三个编辑点已在 academic 输入中核验，两次准备 0.5115866、0.3794594 秒，稿件与清单一致。实测页数、正式三轮性能及 AC-03 未完成，仍为 2/3。

2026-12-13 · 011 变基到 012 的 f855753，保留两个原生回放入口。d0d9405 同程序验证按需取页 4.9589048、批注重开 4.4452998 秒。提交 ec68c7d 记录提交映射和实测。后续配对原版用 f855753，V-03 上游条件仍待满足。

2026-12-13 · 4033526 · G-06 最小复现。Windows 子进程接收摘要 4/4 一致，0.4020821 秒。006 留存 ACE 独立 get 入口在 32,767 读全，32,768 与 90,091 均静默读空。实测 1.9842761 / 0.8313171 / 0.6463801 秒，初次入口文件名错误已记录。中稿传输长度 8,387 不触发该阈值，G-05 仍需单独修复。[实测证据](../evidence/011-results.md#g-06-最小复现与-g-05-区分)。T-03 尚未通过。

2026-12-13 · a749dde · 多模块标准输入对照。006 留存 ACE 的单参数 `str` 入口完整接收了 154,783 字节实际长稿，复跑 0.2503572 秒。散列与长稿原始 wire 相同。上游可优先评估标准输入替代正文分片，兼容性及执行预算仍需独立验证。未改上游执行策略。

2026-12-23 · stage: review · PLAN-011 r1 · final pass · AC-01、AC-02、AC-03、SD-01。冻结 `reviewed_commit=235f8c3941cf7d4cdab887162724be7b3dd1ad5c`（产品代码 `a8ee54336a98a8d42922e5fb6d7e3c6a1a3cabef`，后续仅证据与复审文档提交），复审文档提交 `91499ab5b786c87b52971fcfb1e50273e69720b3`，分支 `codex/pub-011-long-document-preview` 干净。V-01 三档 4/5/34 页与注入隔离通过，AutoDown V-01 9/9（最大 5.699s）；V-02 模型与原生夹具通过；V-03 release `auto-pub.exe` 41 页非重复真实选编稿三轮交错配对全过：首屏帧中位数 141347.5ms vs 基线 138546.0ms，三处热改中位数 142308.7ms vs 144273.8ms，跳页中位数 849.0ms vs 基线 44635.0ms，app 峰值内存比 0.752，PDF 散列一致与缓存/释放核对通过。复审独立重算全部预算并重跑预编译单测。详见 [正式复审](../../reviews/011-long-document-preview.md) 与 [011 结果](../evidence/011-results.md)。next: merge。

2026-12-23 · stage: merge · PLAN-011 r1 · checkpoint: landed → archived。T-03 在 AutoDown PLAN-090 解除 G-05/G-06 后完成：V-01 三档 4/5/34 页全成功且注入隔离通过（正常 409.433s / 注入 79.426s）；AutoDown V-01 9/9（最大单例 5.699s）；V-02 原生按需夹具通过；V-03 release `auto-pub.exe` 41 页真实选编稿三轮交错配对全部通过（预算与逐轮值见 [011 结果](../evidence/011-results.md) 与 [011 交付报告](../../reports/011-long-document-preview.md)、[正式复审](../../reviews/011-long-document-preview.md)）。分支经 `--ff-only` 线性落到 `main`，随后移动本计划并置 `status: archived`。剩余限制：长稿模板求值耗时归 AutoDown 088，真实 Linux 桌面归 004。

## 10. 待澄清事项

T-01 由 AutoPub 查明当前 G-05／06 是否仍在，记录复现版本及上游修复归属。长稿无法运行时先保留失败样本，修复后在优化前用同一机器和未改取页基线确定预算，再进入完整对比。
