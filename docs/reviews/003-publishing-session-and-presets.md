# PLAN-003 r1 正式复审 · 排版会话接入与论文版式（T-04 收口）

2026-12-23 · `review_scope: final`（针对合并前遗留的 T-04 按需取页尾项及全量 P-01～P-05 既有条件复核）· `verdict: pass`。由实施会话 Kimi 在已落地的 main 代码上复查，未另行指定独立评审人；原 P-01～P-05 证据作为未变合同与代码的复用证据核对，本次新跑了最终 main 的回归与 011 原生按需取页/长稿验收结果核对。本复审提交只写文档与计划状态，不改产品代码。

## 基线与身份

- 复审对象为主分支上承载 003 已交付客户端及 011 按需取页实现的产品代码：`reviewed_commit` = `1d5a00d450ee3c70dcbf872f0469b69fbcfbae9c`（本复审与归档文档提交前的 main HEAD，提交后核验 `crates/`、`tests/`、`tools/` diff 为空）。原计划 `plan_revision: 1`，`P-01`～`P-05` 五行验收条件与 `main` 原始对象逐字一致，仅 T-04 勾选、`current_step` 4→5 与进展记录变化。
- 依赖：AutoUI `master` 含选区/调色板/语法（本次落地构建时核对具体提交见 011 交付报告），AutoDown `master` 含 090、089 与静态 HTML 上游代码（`02f2a02`），AutoMan dev `auto.exe` SHA-256 `fadea01a717b2863773e6749d6b1c3258116e8708668f3223f2d97e5eb2478cb`（AutoMan `fab61ef` + AutoLang `e8fbe95a`），Python 为仓库 `.tools/venv`。

## 条件核对

- T-04 的会话输出项（页号、页内 pt 锚点、NodeId/OccurrenceId、来源范围、诊断、最后成功版本、PDF 与清单哈希）原已通过 `003-results.md` 的 P-04 与契约回放；`session.test.mjs` 在最终 main 复跑 **8/8 pass**（逐案 14894ms、42248ms、19618ms、23886ms、20417ms、301ms、14028ms、37879ms，墙钟 173.4372s）。
- T-04 原剩余项「原生应用端仍请求全部页图，按可见页和少量邻页获取页面待接入」已由 011 实现并在 `main` 生效：`app.rs` 按 `PageWindow::at` 计算可见页，请求顺序先可见后前后各一邻页，就绪判定 `PageWindow::ready` 只等可见页（导出弹窗另允首页缩略图），`preview.rs` 按 `(displayRevision, number)` 清理离开集合的页图/请求/待发 ID。几何夹具 `page-window` 实测稳定缓存 `[14,15,16]`、末页 `[29,30]`，41 页真实稿三轮稳定缓存 `cacheBounded=true`，且每轮预览与导出 PDF 散列一致、退出无旁车残留。
- P-01～P-05 的原会话合同未被 011 破坏：最终 main `session.test.mjs` P-01～P-05 全部 pass；HTML/PDF 目标状态独立。

## 本次会话计时表

Rust 预编译 `cargo test --no-run --offline --locked`（dev/test）准备 **19.9648s**，随后直接运行预编译测试二进制（无测试体编译），单线程 `--test-threads=1`：

| Test module / actual scope | Result and executed/excluded counts | Preparation/build | Discovery | Tests | Cleanup | Total wall time |
| --- | --- | --- | --- | --- | --- | --- |
| Rust 预编译（main） | exit 0，dev/test | 19.9648s | — | — | — | 19.9648s |
| src\lib.rs | 24/24 pass，0 失败 | 见上 | 0.0127s | 0.0316s | 含于进程墙钟 | 0.0316s |
| src\main.rs | 26/26 pass，0 失败 | 见上 | 0.0381s | 1.3294s | 含于进程墙钟 | 1.3294s |
| src\bin\probe.rs | 0/0 pass，0 失败 | 见上 | 0.1213s | 0.0131s | 含于进程墙钟 | 0.0131s |
| src\bin\winit_ping.rs | 0/0 pass，0 失败 | 见上 | 0.0596s | 0.0084s | 含于进程墙钟 | 0.0084s |
| annotations.rs | 4/4 pass，0 失败 | 见上 | 0.0599s | 0.0863s | 含于进程墙钟 | 0.0863s |
| editor_ime.rs | 4/4 pass，0 失败 | 见上 | 0.1311s | 0.5295s | 含于进程墙钟 | 0.5295s |
| workspace.rs | 5/5 pass，0 失败 | 见上 | 0.0601s | 0.4546s | 含于进程墙钟 | 0.4546s |
| `tests/session.test.mjs` | 8/8 pass，0 fail 0 skip | 复用预构建旁车与已重打 parser dist | 含于进程墙钟 | 逐案 14894ms、42248ms、19618ms、23886ms、20417ms、301ms、14028ms、37879msms | 含 `close` 释放 | 173.4372s |

本次收口无新增日常单测用例（无新增 ≤10s 单测义务）。规范增量：003 本身无新增 SD 章节；按需取页的可执行合同由 011 的 SD-01（`docs/specs/native-paper-workspace.md`「长稿排版复验与原生按需取页」）承载并已在 011 正式复审通过。未写 `specs.json`。

## 剩余限制与后续

- 长稿模板求值本身在 dev AutoMan 下仍需约百秒量级（34 页热改约 94–96s，41 页约百秒级），由 AutoDown 088 继续归因优化；G-05/G-06 已由 090 解除。
- `legacy` 旧执行端在当前 AutoMan 已退役，003 早期 AutoVM 基线证据保留作历史对照，Windows 默认与验收均以 ACE 为准。Linux 桌面归 004。
