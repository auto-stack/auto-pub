---
plan_id: PLAN-011
status: drafting
feature_name: long-document-preview
author: [codex]
created_at: 2026-12-13
updated_at: 2026-12-13
plan_revision: 1
current_step: 0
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

以 [003 T-04](003-publishing-session-and-presets.md) 和 [004 T-05](004-native-paper-preview-and-export.md) 的未验范围为起点，原计划引用本次证据，不重复关闭。出版会话生成文档及几何，工作区根据视口更新所需页集合。当前 PDF 身份独立于页图缓存。

## 3. 技术栈

Windows x64、Rust、AutoUI、AGE、ACE、Typst、Node.js、现有预览和性能脚本。未带目录的 Rust 模块位于 `crates/auto-pub/src/`，其他路径以 AutoPub 根目录为准。

## 4. 需求分析与背景调查

依据 2026-12-13 [设计 §7](../design.md#7-可视化写作与多端出版)、[路线 011](../roadmap.md#首批五项计划)和[原生工作区 SD-01／02](../specs/native-paper-workspace.md)。代码基线 AutoPub `0dc413e`、AutoDown `84f67df`、AutoUI `bb662dc3`。本轮授权为制定计划。后续 work 在 AutoPub 实施，涉及上游的共享契约改动由责任仓另行安排，不能以本地绕过代替上游交付。

[G-05／G-06](evidence/upstream-gaps.md) 记录中间稿触发步数限制，长稿输入被读为空。[AutoDown 088](../../../auto-down/docs/plans/088-publishing-long-document-template-profiling.md) 跟踪 G-03 归因。`crates/auto-pub/src/preview.rs` 的 `request_visible_pages` 已按集合请求，`app.rs` 仍将 `1..=total` 全部设为 `wanted_pages` 并检查每页就绪。复现和工作区测试可独立开始。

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

- [ ] T-01 （owner_stage=work，无前置）扩展 `tests/perf.mjs` 的中间稿和失败输出，复验 G-05／06，记录 V-01 与性能预算依据，关联 AC-01。
- [ ] T-02 （owner_stage=work，依赖 T-01 的样稿及测量方法）在 `crates/auto-pub/src/app.rs`、`app_view.rs`、`preview.rs` 调整取页和显示条件。先做几何与迟到响应测试，再核对 V-02 原生结果，关联 AC-02。
- [ ] T-03 （owner_stage=work，依赖 T-02、可执行的上游长稿路径及已记录预算）复跑 V-01～03，回填 003／004 证据链接与 SD-01，关联 AC-01、AC-02、AC-03。

## 9. 复审记录

2026-12-13 · stage: new · PLAN-011 r1 · outcome: pass · next: work（T-01）。仅完成计划编制，尚无实现或验收结果。

## 10. 待澄清事项

T-01 由 AutoPub 查明当前 G-05／06 是否仍在，记录复现版本及上游修复归属。长稿无法运行时先保留失败样本，修复后在优化前用同一机器和未改取页基线确定预算，再进入完整对比。
