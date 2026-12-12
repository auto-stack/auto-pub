# AutoPub PLAN-006 交付报告

2026-12-12 已完成终审并快进合入 `main`，受审实现为 `057611d`。四项任务（T-01～T-04）在用户确认的当前 4 页 `paper.ad` 范围内全部完成。 [归档计划](../plans/archived/006-ace-publishing-runtime.md) · [终审记录](../reviews/006-ace-publishing-runtime.md)

Windows 论文工作区的默认出版模板执行端已由旧版 AutoVM 迁移到当前 ACE。`tools/session-host.mjs`、`tests/harness.mjs` 与 `crates/auto-pub/src/resources.rs` 默认选择 ACE 并优先使用 `auto-man/target/release/auto.exe`；会话、旁车及原生取证均持有实际执行端标识与二进制 SHA-256，保留 `engine: 'legacy'` / `AUTOPUB_AUTO_ENGINE=legacy` 供对照。 [产品与界面设计 §5](../design.md#5-文件版本与应用边界)

## 验收

| 范围 | 结果 | 实测耗时／摘要 |
| --- | --- | --- |
| V-01 ACE 候选路径 | 通过 | `auto-down` `5133132` + `auto` `e7f219c`：4 页、47 来源，`auto` 阶段 `2159.58 ms` |
| V-02 双栏／单栏对照 | 100% 一致 | ACE 与旧引擎（`6cdc263` + `dc6edc48`）原始 JSON 信封与 Typst 字节一致，栏行、文本、图片、字体与 47 来源全一致 |
| V-03 旁车契约（合入后 `auto-down` `master`） | 8 / 8 | `39.72 s`（P-01～P-05、T-01、E-01、E-02），纯 ACE 环境 |
| Rust 工作区（release） | 31 / 31 | `lib` 21、`main` 1、`editor_ime` 4、`workspace` 5（`057611d` 复测通过） |
| V-04 Windows 原生工作区 | 全项 `pass: true` | `auto-pub.exe --auto --stage main` 纯 ACE 350 条事件、`ap01.*`～`ap05.*` 全过、PDF 导出散列一致 |
| `perf.mjs` 短稿（`paper.ad`，4 页） | 通过 | 首个可见页 `2215 ms`、首张页图 `2248 ms`、热改 `1968–1978 ms`、重复提交 `189 ms` |

详细数据、PDF 散列与取证路径见 [006 结果](../plans/evidence/006-results.md)。

## 固定依赖与已知限制

- 固定依赖基线：`auto-down` `master` `5133132`（`codex/pub-006-ace-publishing-templates` 已合入 `master`）、`auto-man` `master` `e7f219c`（release 构建产物需位于 `../auto-man/target/release/auto.exe` 或通过 `PLAN082_AUTO` 指定）、`auto-lang` `master` `0ff708c53f` / `0aa10bbe96`、`auto-ui` `d50a3ac3`。
- 多页与长文档已知限制：超出 `paper.ad` 规模的多页文档目前受上游两项 ACE 上限阻塞——`50M` 指令步数上限（G-05，`longSample(2)` 报 `ace.sys/resource-InstrSteps`）与 `env.get` 32,768 UTF-16 缓冲区上限（G-06，`long-30page` 报 `E_DOC_WIRE_LINE`），已登记在 [上游缺口](../plans/evidence/upstream-gaps.md) 供后续跟踪。

## 归档与清理

- 计划文档已归档至 [006-ace-publishing-runtime.md](../plans/archived/006-ace-publishing-runtime.md)，并核对仓库内相对 Markdown 链接无断链。
- 合入后已在 `main` 对默认同级 `../auto-down`（`master` `5133132`）复跑 `tests/session.test.mjs`，随后清理 `D:/autostack/.wt/pub-006/auto-pub` 与 `D:/autostack/.wt/pub-006/auto-down` 工作树及本地特性分支。
