---
plan_id: PLAN-006
status: archived
feature_name: ace-publishing-runtime
author: [codex]
created_at: 2026-12-10
updated_at: 2026-12-12
plan_revision: 3
current_step: 4
total_steps: 4
execution_done: true
depends_on: []
affects: [auto-pub, auto-down, auto-man, auto-lang]
supersedes_spec_components: [docs/design.md]
new_spec_components: []
touched_goals: []
---

# PLAN-006 · ACE 出版模板执行迁移

## 0. 变更摘要

把 Windows 论文工作区的默认模板执行从旧版 AutoVM 迁移到当前 ACE。保留 AutoDown 出版会话和 Typst 输出链路。006 可与 007 的渲染探针并行，006 通过后提供联合验收所需的 ACE 产物。 [设计](../../design.md#5-文件版本与应用边界) · [迁移路线](../../roadmap.md#ace-与-age-适配)

## 1. 目标

在 Windows 用同一份 `.ad` 经 ACE 生成双栏论文和单栏报告。原生工作区能显示真实页图、定位来源、处理失败和旧修订，并保存当前预览对应的 PDF。默认路径的验收使用当前 AutoMan 及其 ACE 执行入口。

## 2. 架构方案

当前路径是 `preview.rs` → `tools/session-host.mjs` → AutoDown `PreviewSession.open` / `compile` → `evaluate-publication.mjs` → Typst。旁车目前未传 `autoEngine`，会话默认 `legacy`。工作先在 AutoDown 直接复验 `autoEngine: 'ace'` 的候选执行路径，再通过旁车接入正常 AutoPub 工作流。AutoDown 负责模板、出版 IR 与来源，AutoLang／AutoMan 负责语法、运行入口及标准库，AutoPub 负责会话配置、诊断、预览与导出消费。

## 3. 技术栈

Windows x64、Rust 原生组件、Node JSON Lines 旁车、AutoDown 出版会话、AutoMan／ACE AV、Python Typst 与 PDF 取证工具。

## 4. 需求分析与背景调查

规划基线为 AutoPub `75105df`，AutoLang `f81dae3668`，AutoMan `43dacde`，AutoDown `6cdc263`。AutoPub 主程序和探针已切到 `auto-host-runtime`，最近的四页原生排版仍用 AutoMan `dc6edc48` 的旧执行端。既有取证中，新版运行程序拒绝 `legacy` 路径，直接尝试 ACE 时真实样稿的 `main.at` 返回语法诊断。T-01 在当前依赖上重新区分入口、模板、模块导入、标准库及输入传递问题。现有 003 出版会话和 004 原生流程作为对照。 [既有 ACE 失败证据](../evidence/005-results.md#13-2026-12-10-复审中的出版会话回归) · [最近宿主复验](../evidence/ime-undo-166.md)

## 5. 详细设计

- 对同一 `paper.ad` 冻结 `doc.wire`、请求、模板版本、版式参数和资源输入。先核对 ACE 能执行带真实导入的出版入口，再比较规范化出版 IR、正文语义、栏结构、来源映射与诊断。保留源文件、外部图片与字体版本的证据。
- 每个会话显式持有执行端和工具身份。切换执行端时重建会话，验证缓存、页图、来源和 PDF 均与新身份关联。复用 AutoDown 会话中已有的引擎、工具版本及模板缓存维度。若现有版本信息不足以区分实际二进制，T-02 补齐可追溯标识。
- 迁移期间通过显式旧执行端配置保留对照。ACE 失败呈现当前修订的诊断并进入恢复流程，最后成功页继续标记其原有身份。回归通过后切换默认执行端。导出散列要求同一会话、同一产物一致，跨执行端的 PDF 用内容、版面与来源对照。
- 以默认论文模板及两种已交付版式为切换范围。可选布局检查器若进入本轮验收输入，沿用现有受检入口及身份。A2R、扩展模板和 G-03 的性能修复分别跟踪。本计划保留长稿冷启动和热改测量供 G-03 比较。

### 规范增量

| delta_id | 位置 | 交付后记录的规则 | 验收 |
| --- | --- | --- | --- |
| SD-01 | [设计 §5](../../design.md#5-文件版本与应用边界) | 当前旧 AutoVM 出版路径迁移为 ACE 默认。记录实际运行身份、切换与失败行为。 | AC-02、AC-04 |

交付时更新路线中的 ACE 状态和 README 依赖与启动说明。原生产物的既有身份规则见 [工作区规范](../../specs/native-paper-workspace.md#sd-02-版本与输出约束)。

## 6. 测试设计

以下为待执行用例。先准备固定版本的 AutoMan、AutoDown 解析产物、字体与 Python 工具，再运行用例。既有长样稿与出版回放沿用原样本和判定。

| 用例 | 真实入口及可观察断言 |
| --- | --- |
| V-01 候选路径 | 从 AutoDown `PreviewSession.open({autoEngine: 'ace'})` 提交真实 `paper.ad`。记录最小导入样例、真实模板和历史失败输入的区别，以及实际执行端、退出诊断和产物清单。 |
| V-02 语义及版式 | 复用 `node --test tests/session.test.mjs` 的 P-01、P-05 和 PDF 几何检查。对照双栏与单栏，比较规范化 IR、标题和正文、页数或已解释的分页变化、块来源与相对资源。同会话导出 PDF 的散列与预览使用的 PDF 一致。 |
| V-03 错误与身份 | 复用 P-02～P-04 覆盖快速编辑、换方案、换资源根、悬空引用、资源缺失和关闭重开。另用缺失 ACE 工具作负控，检查诊断能识别当前失败，旧页保留原版本且不可导出。检查重开或切换执行端后旧产物不能进入新会话。 |
| V-04 默认入口 | 用正常 `auto-pub` 启动路径，在没有旧执行端的环境中打开样稿、切换方案、修复一次诊断并导出 PDF。保存真实页图、事件、执行端身份、样稿及 PDF 散列。复用既有 `tests/perf.mjs` 记录两档稿件。 |

## 7. 验收标准

| ID | 可观察的通过条件 | owner_stage |
| --- | --- | --- |
| AC-01 | 当前 ACE 执行真实模板成功，历史失败已重现或有证据说明其已被上游修复。 | work |
| AC-02 | 旁车能核对实际执行端与会话身份。引擎、模板、方案、源稿或资源变化时，当前结果与旧产物保持可区分。 | work |
| AC-03 | 两种版式、正文语义、块来源、诊断恢复和同版本导出通过 V-02、V-03。 | review |
| AC-04 | Windows 默认启动在只有当前 ACE 工具的环境下完成 V-04，交付文档与实测一致。 | review |

## 8. 执行步骤

独立计划工作树使用分支 `codex/pub-006-ace-publishing`。

- [x] T-01 冻结输入并复现 ACE 出版入口。Work 从 AutoDown 候选会话开始，按 V-01 记录当前工具、历史对照和准确归属。关联 AC-01。
- [x] T-02 交付 ACE 模板与旁车接入。AutoDown 分支 `codex/pub-006-ace-publishing-templates`（`5133132`）与 AutoMan `e7f219c` 已通过 V-01，旁车与原生入口默认 `ace` 并暴露 `autoIdentity`，见 [006 结果 §5～§7](../evidence/006-results.md#5-t-02-模板执行复验2026-12-11v-01)。关联 AC-01、AC-02。
- [x] T-03 重放出版、错误和版本竞争。V-02（双栏／单栏 IR 与 Typst 字节一致、页图／来源一致）与 V-03（纯 ACE 环境下 `session.test.mjs` 8/8 通过）已验证，见 [006 结果 §6](../evidence/006-results.md#6-t-03-v-02-对照与-v-03-契约回归2026-12-11)。关联 AC-02、AC-03。
- [x] T-04 切换默认执行端。在用户确认的当前 4 页 `paper.ad` 范围内完成默认 `ace` 切换、`cargo test --release` 31/31、V-04 原生全流程通过、SD-01／路线／README 更新及终审收口（`auto-down` `5133132` 已合入 `master`）。多页／30 页长稿暴露的两项上游 ACE 上限记为 [G-05／G-06](../evidence/upstream-gaps.md) 单独跟踪。见 [006 结果 §7～§8](../evidence/006-results.md#7-t-04-默认切换原生工作区-v-04-与短稿性能2026-12-11) · [终审记录](../../reviews/006-ace-publishing-runtime.md)。关联 AC-04、SD-01。

## 9. 复审记录

2026-12-10 册立 r1。用户授权规划 ACE／AGE 适配。`stage: new`，`outcome: pass`（草案就绪），`next: work` 从 T-01 开始。交付验收均待执行。

2026-12-10 `stage: work` r2。T-01 通过，结果见 [006 结果](../evidence/006-results.md)。历史失败已重现，当前 ACE 的两条脚本车道都是单文件，模板所需的多模块导入、记录声明和 `env` 不在入口语法面与闭包内。缺口归 AutoMan（带模块发现的脚本入口）与 AutoLang（入口语法面与标准库闭包）。T-02 的旁车部分已交付并通过回归，模板执行起 `blocked`，等待上游可验证的 AutoMan 提交。AC-01 待上游。

2026-12-11 `stage: work` r3。消费 AutoLang `0ff708c53f`、AutoMan `e7f219c` 及 AutoDown `5133132`，完成 T-02（V-01 通过）、T-03（V-02 双栏／单栏与旧引擎逐字节一致、`session.test.mjs` 8/8 通过）及默认 `ace` 切换后的 `paper.ad` V-04 原生验收（`cargo test --release` 31/31、`auto-pub.exe --auto --stage main` 全项 `pass: true`），并记录 4 页性能与 SD-01／路线／README 更新。多页与 30 页长稿实测暴露两项上游 ACE 限制（`project_script.rs:330` 的 50M `InstrSteps` 上限与 `sysplat_win.at:769-774` 的 32,768 UTF-16 `env.get` 缓冲区上限），连同 `auto-down` 分支合并等待用户裁定后进入终审复验。结果见 [006 结果 §§5–8](../evidence/006-results.md#5-t-02-模板执行复验2026-12-11v-01)。

2026-12-12 `review_scope: final`，`outcome: pass`（按用户裁定的当前 4 页 `paper.ad` 范围终审通过并归档）。`auto-down` 分支 `codex/pub-006-ace-publishing-templates` 已快进合入 `master`（`5133132`）；冻结提交 `057611d` 对合入后的 `auto-down/master` 重跑 `tests/session.test.mjs` 8/8（`39.72 s`）及 `cargo test --release --offline -j 2` 31/31 通过；多页限制登记为 [G-05／G-06](../evidence/upstream-gaps.md)。见 [终审记录](../../reviews/006-ace-publishing-runtime.md) · [交付报告](../../reports/006-ace-publishing-runtime.md)。

## 10. 待澄清事项

T-01 已确定当前阻塞归属和所需上游提交。实际复现指向模板、语言运行时或工具入口时，分别交 AutoDown、AutoLang 或 AutoMan，保留同一输入的可重放证据。
