# AutoPub PLAN-006 终审

2026-12-12，同会话终审。工作树为 `D:/autostack/.wt/pub-006/auto-pub`，分支为 `codex/pub-006-ace-publishing`，主分支与远端基线为 `5a9c21e`。

- `review_scope: final`，`outcome: pass`（按用户裁定的当前 4 页 `paper.ad` 范围收口）。AC-01～AC-04 与 V-01～V-04 在默认 ACE 路径下全部通过。
- 受审实现提交：`057611d`（`tools/session-host.mjs`、`tests/harness.mjs`、`tests/perf.mjs`、`tests/session.test.mjs`、`crates/auto-pub/src/resources.rs`、`preview.rs`、`app.rs`、`wininput.rs` 与文档基线）。
- 固定依赖基线：AutoDown `master` `5133132`（`codex/pub-006-ace-publishing-templates` 已快进合入）、AutoMan `master` `e7f219c`（release `auto.exe`，SHA-256 `e91add421e0a0f23efe43bbe218f370ab1530af5837b3dfdb56e9f44b6b9992a`）、AutoLang `master` `0ff708c53f` / `0aa10bbe96`、AutoUI `d50a3ac3`。
- 规范增量：SD-01 已写入 [产品与界面设计 §5](../design.md#5-文件版本与应用边界)。

## 验收与复验矩阵

| 项 | 证据与复验结果 |
| --- | --- |
| AC-01 / V-01 候选路径 | `v01-ace.mjs` 在 `auto-down` `5133132` + release `auto.exe` `e7f219c` 下通过：`status: success`、4 页、47 个来源，`timings.auto.ms = 2159.58 ms`（实证宿主 `AUTODOWN_ACE_WALL_MS` 默认 30 s 覆盖 2 s 默认预算的必要性）。 |
| AC-02 身份与隔离 | `tools/session-host.mjs` 默认 `ace`，`autoIdentity()`（支持 `PATH` 解析）与 `open`/`state`/`toolinfo` 暴露同一执行端及二进制 SHA-256，与 `display.manifest.autoEngine` / `autoVersion` 对齐；`preview.rs` 与 `app.rs` 记录到 `session.opened`、`layout.settled` 及状态快照。 |
| AC-03 / V-02 语义及版式 | `v02-compare.mjs` 对照双栏（`columns: '2'`）与单栏（`columns: '1'`）：ACE 与旧 AutoVM（`6cdc263` + `dc6edc48`）原始 JSON 信封与 Typst 源码均字节一致；页数（4 页）、栏行、提取文本、6 个标题、图片散列、字体及全部 47 个来源映射（`originDiffsCount: 0`）一致；同会话导出 PDF 散列一致。 |
| AC-03 / V-03 错误与身份 | 针对已合入 `master` 的 `D:/autostack/auto-down`（`5133132`）重跑 `node --test --test-concurrency=1 tests/session.test.mjs`：**8 / 8 通过**（`39.72 s`），纯 ACE 环境无旧执行端，覆盖 `E-01` 默认身份与会内拒切、`E-02` 工具缺失负控、已有成功页后工具缺失保旧页禁导出以及重开切换隔离。 |
| AC-04 / V-04 默认入口与 Rust | 冻结提交 `057611d` 上 `cargo test --release --offline -j 2` **31 / 31 通过**（`lib` 21、`main` 1、`editor_ime` 4、`workspace` 5，无新增警告）；`auto-pub.exe --auto --stage main` 在纯 ACE 环境下全项 `pass: true`（6 次 `session.opened` 均为 `ace`，`ap01.*`～`ap05.*` 与 `editor.find` 全通过，导出 PDF 散列一致）。 |
| 范围边界（G-05 / G-06） | 多页扩展样稿与 30 页长稿实测暴露两项上游 ACE 上限：`50M` 指令步数上限（`longSample(2)` 在 `2,055 ms` 报 `ace.sys/resource-InstrSteps`）与 `env.get` 32,768 UTF-16 缓冲区上限（`long-30page` 在 `1,725 ms` 报 `E_DOC_WIRE_LINE`）。两项问题已记入 [上游缺口](../plans/evidence/upstream-gaps.md)（G-05、G-06），不阻塞当前 `paper.ad` 范围的默认切换与合入。 |

代码差异审查（`5a9c21e..057611d`）无临时绕行或调试残留。详细实测数据见 [006 结果](../plans/evidence/006-results.md)，归档与交付范围见 [归档计划](../plans/archived/006-ace-publishing-runtime.md) 与 [交付报告](../reports/006-ace-publishing-runtime.md)。
