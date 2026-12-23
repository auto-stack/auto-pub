# PLAN-011 r1 正式复审 · 长稿排版复验与原生按需取页

2026-12-23 · `review_scope: final` · `verdict: pass`（AC-01、AC-02、AC-03、SD-01）。由实施会话 Kimi 在提交冻结后复查，未另行指定独立评审人（沿用本仓 008–012 既有复审身份约定）；本复审独立从原始逐轮 JSON 重算了中位数与预算比，复跑了预编译 Rust 单测并逐案计时 `preview` 测试，没有只采信执行摘要。本复审提交只新增复审文档。

## 审查基线与身份

- 工作树 `D:\autostack\pub-011-wt`，分支 `codex/pub-011-long-document-preview`。产品实现冻结于 `code_commit = a8ee54336a98a8d42922e5fb6d7e3c6a1a3cabef`（候选 release 二进制即从此干净提交构建）；其后证据文档提交 `reviewed_commit = 235f8c3941cf7d4cdab887162724be7b3dd1ad5c` 与 `code_commit` 在 `crates/`、`tests/`、`tools/`、`Cargo.toml`、`Cargo.lock` 上 diff 为空。复审提交只新增 `docs/reviews/011-long-document-preview.md`。共享计划账本在主检出维护，状态置 `reviewed`、`current_step: 3/3`、T-03 勾选。
- 前置代码关系：本分支线性包含已复审的 008（`3550265`/`1a2cb98`）、009（`db4999a`/`faba6a7`）、010（`a2dec5b`/`d975c7c`）、012（`3eb9407`/`f855753`），其代码均已先落地 AutoPub `main` 并归档；011 原 8 个提交重基到 `0c3cae4` 后 `range-diff` 全部 `=`。
- 上游与工具身份：AutoDown `master` `63299e3`（代码与 `02f2a02` 相同：PLAN-090 stdin `ace_entry.at` 与 800M/64MiB 局部预算、089 配色、010 `static-html.mjs`），AutoLang 代码 `e8fbe95a9`（其后仅 docs 提交），AutoUI `master` `e22e054fd5b5f3d03c009263013f635e0e094db5`（两侧 `auto-ui-runtime` 与 `auto-host-runtime` 指纹哈希在基线与候选各自隔离 target 目录中均相同，分别为 `4da24a8d49b3b6d5` 与 `5fb70c8a6cba0d11`，证两侧编译的上游源码一致），AutoMan dev `auto.exe` SHA-256 `fadea01a717b2863773e6749d6b1c3258116e8708668f3223f2d97e5eb2478cb`（AutoMan `fab61ef` + AutoLang `e8fbe95a9` 构建，全部轮次 `autoIdentity.sha256` 均等于它）。
- 基线/候选身份独立可证：基线生产文件 `app.rs`、`preview.rs`、`app_view.rs` 与 `f855753` 逐字节相同（仅加同一测量模块、挂载行与 `age_host` 光学事件开关）；候选在干净 `a8ee543` 上编译。两者 release 二进制分别构建于物理隔离的 target 目录（SHA-256 分别 `c983fe1b8d932426774b866fa307c066dc72ef046435b84a8a39b0e39a4b8f7b` 与 `1f20232216604f17493b1295c185b0475b4b78d24cec0806b4dfe88b0bf320d8`，字节数不同；此前共享 target 下候选 Fresh 复用基线产物的无效构建已废弃）。运行时断言基线每轮 `pageWindow`/`cacheBounded` 为 null（全量取页路径），候选 `cacheBounded=true`（按需窗口路径），双向证明二进制身份无误。二进制、输入稿与 AutoMan 的 SHA-256 在复审时重算，均与验收记录一致。

## 验收映射与原始数据复算

| AC / SD | 证据与可复核断言 | 复审结论 |
| --- | --- | --- |
| AC-01（V-01 三档与失败定位） | `tests/perf.mjs` 默认 ACE 三档 4/5/34 页全 success（同一 AutoMan 散列、PDF 页数一致、`released=true`），正常墙钟 409.433s；`--fail=long-30page` 注入退出码 1，`long` 为 `injected` 0 次尝试而 `paper`/`middle` 独立成功并释放（79.426s）。AutoDown `long-manuscripts.test.mjs` 9/9（最大单例 5.699s <10s），`check-wire-boundary.mjs` 4/4（0.402s 级历史值，本次重跑 1.007s）。失败归因函数区分 `input-empty`、`step-budget`、`wall-budget`、`template`、`layout`。 | 通过 |
| AC-02（V-02 有界缓存、首屏不等全稿、迟到不污染） | `preview.rs` 缓存键 `(displayRevision, number)` 并在 `request_visible_pages` 清理离开 wanted 集合的页图、`requested` 与对应 `Pending::Page`。原生 `page-window` 在最终候选构建实测第 15 页先就绪且缓存 `[15]`（稳定 `[14,15,16]`）、末页仅 `[29,30]`、缩放与重开代次正确、`releasedTargets=0`。本次预编译 Rust 单测 `preview` 全部通过且逐案 <10s（见下表）。 | 通过 |
| AC-03（V-03 默认路径与真实长稿、三轮预算） | 独立真实选编稿（11 个固定历史 blob，非重复稿）三轮页数 `41/41/41`（30–50 内），默认 ACE + AGE release 二进制、默认可视化模式。三轮全部通过内容、PDF 散列、恢复与释放断言。下述预算均按原始数据重算。 | 通过 |
| SD-01 | `docs/specs/native-paper-workspace.md`「长稿排版复验与原生按需取页」已按规范增量写入，覆盖 stdin 入口与预算边界、可见+邻页取页与就绪语义、缓存/迟到清理、导出 PDF 散列身份与三轮验收口径；`supersedes_spec_components` 恰为该路径，`new_spec_components`/`touched_goals` 为空，未写 `specs.json`。 | 通过 |

### 三轮预算独立重算（Python `statistics.median`）

- 首屏原生可见页帧 `firstNativeFrameMs`：基线三轮值 `153275.0, 127991.4, 138546.0` → 中位数 **138546.0ms**；候选三轮值 `148118.3, 139139.8, 141347.5` → 中位数 **141347.5ms**，比值 **1.0202 ≤ 1.10**。
- 三处热改：`hotMedianOfSiteMedians`（先取各位三次中位数再取三位中位数）基线 `150780.9, 143002.5, 144273.8` → **144273.8ms**，候选 `142308.7, 137406.5, 144956.9` → **142308.7ms**，比值 **0.9864 ≤ 1.10**（另核 9 值合并中位数亦满足 ≤1.10 检查）。
- 跳页（`jumpMid` 与 `jumpLast` 共 6 值中位数）：基线 **44635.0ms** vs 候选 **849.0ms**，差值 **-43786.0ms ≤ +1000ms**（基线需全稿页图就绪，跳页中位数达数十秒；候选跳页亚秒级）。
- 前台峰值工作集 `appPeakKiB` 三轮中位数：基线 **1326608 KiB** vs 候选 **997492 KiB**，比值 **0.7519 ≤ 1.10**（候选峰值反而更低）。
- 候选缓存与导出：`cacheBounded` 三轮全 true（wanted/cached ⊆ 可见±1，导出弹窗关闭态）；每轮 `edited.pdf` 与 `restored.pdf` 均满足 `written.sha256 == previewPdfHash == fileSha256` 且 PDF 页数与标记文本正确；`inputHashOk` 与 `restoreOk` 全 true。所有 6 轮退出码 0、`age.shutdown.releasedTargets=0`、`releaseError=null`，退出后按 PID 与父子关系检查旁车进程及残余子进程均为 0。

## 本次复审会话计时表

Rust 预编译在复审脚本内先 `cargo clean -p auto-pub`（防跨工作树旧 mtime 误判）再执行 `cargo test --no-run --offline --locked -j 4 --lib --bin auto-pub`（dev/test），准备 **21.9852s**；随后直接运行预编译测试二进制，无测试体内 Cargo 调用。单元测试整组运行含进程内临时目录清理（单进程墙钟）。

| Test module / actual scope | Result and executed/excluded counts | Preparation/build | Discovery | Tests | Cleanup | Total wall time |
| --- | --- | --- | --- | --- | --- | --- |
| 库单测整组 `src/lib.rs`（`--test-threads=1`） | 24/24 pass，0 fail 0 跳过 | 见本次预编译 21.9852s（与 bin 共用） | 0.0687s | 0.0274s | 含于进程墙钟 | 0.0274s |
| 主程序单测整组 `src/main.rs`（`--test-threads=1`） | 25/25 pass，0 fail | 同上（共用预编译） | 0.1908s | 1.0558s | 含于进程墙钟 | 1.0558s |

`preview::tests` 逐案独立 `--exact` 复跑（含进程启停，发现已计入各次 `--exact` 调用）：
`failed_revision_keeps_last_good_pages_and_blocks_export` 0.0124s、`local_edit_blocks_old_pdf_before_debounce_and_until_acknowledged` 0.0125s、`page_cache_is_bounded_to_wanted_pages_of_the_display_revision` 0.0116s、`page_window_handles_padding_zoom_gap_and_mixed_sizes` 0.0446s、`page_window_visible_ready_before_neighbours_and_late_responses_are_discarded` 0.0132s、`pending_revision_is_not_exportable` 0.0134s、`replies_from_the_previous_document_are_ignored` 0.0120s、`stale_page_and_pdf_replies_are_dropped_after_the_display_moves` 0.0116s。全部 <10s 门。

| New case ID | What behavior and oracle it tests | Profile | Actual elapsed seconds | Result / <=10s gate |
| --- | --- | --- | --- | --- |
| `preview::tests::failed_revision_keeps_last_good_pages_and_blocks_export` | 011 页窗口/可见优先/迟到页缓存断言（详见 `preview.rs` 测试断言） | dev/test 独立进程 `--exact` | 0.0124s | Pass（≤10s） |
| `preview::tests::local_edit_blocks_old_pdf_before_debounce_and_until_acknowledged` | 011 页窗口/可见优先/迟到页缓存断言（详见 `preview.rs` 测试断言） | dev/test 独立进程 `--exact` | 0.0125s | Pass（≤10s） |
| `preview::tests::page_cache_is_bounded_to_wanted_pages_of_the_display_revision` | 011 页窗口/可见优先/迟到页缓存断言（详见 `preview.rs` 测试断言） | dev/test 独立进程 `--exact` | 0.0116s | Pass（≤10s） |
| `preview::tests::page_window_handles_padding_zoom_gap_and_mixed_sizes` | 011 页窗口/可见优先/迟到页缓存断言（详见 `preview.rs` 测试断言） | dev/test 独立进程 `--exact` | 0.0446s | Pass（≤10s） |
| `preview::tests::page_window_visible_ready_before_neighbours_and_late_responses_are_discarded` | 011 页窗口/可见优先/迟到页缓存断言（详见 `preview.rs` 测试断言） | dev/test 独立进程 `--exact` | 0.0132s | Pass（≤10s） |
| `preview::tests::pending_revision_is_not_exportable` | 011 页窗口/可见优先/迟到页缓存断言（详见 `preview.rs` 测试断言） | dev/test 独立进程 `--exact` | 0.0134s | Pass（≤10s） |
| `preview::tests::replies_from_the_previous_document_are_ignored` | 011 页窗口/可见优先/迟到页缓存断言（详见 `preview.rs` 测试断言） | dev/test 独立进程 `--exact` | 0.0120s | Pass（≤10s） |
| `preview::tests::stale_page_and_pdf_replies_are_dropped_after_the_display_moves` | 011 页窗口/可见优先/迟到页缓存断言（详见 `preview.rs` 测试断言） | dev/test 独立进程 `--exact` | 0.0116s | Pass（≤10s） |

注：上表列出全部 `preview::tests` 的本次逐案计时（其中 011 T-02 新增的页窗口用例原工作实测约 0.0068–0.0126s；V-03 原生三轮为计划 §6 明确的显式 release 性能验收道，不属于日常新增单测，逐轮墙钟与统计见 `011-results.md` 验收节）。测试准备与测试运行分开计时，外部机器等待不计入测试运行秒数。

## 剩余限制与交接 merge

- 011 解决的是输入传递/执行预算阻塞与原生全稿取页瓶颈，并不消除模板求值本身成本：34 页压力稿单次热改仍约 94–96s，41 页实稿热改在 debug AutoMan 下约百秒量级（配对中候选与基线相当），后续优化归 AutoDown 088；088 优化后复用本阶段做配对复测即可。
- Linux 真实桌面仍由 004 单列验证；Typst PDF 不作跨进程字节稳定承诺，会话内预览与导出散列一致性已验证。
- 待 merge：将本分支线性落到当前 `main`（复审文档提交为纯文档后代），在主检出共享账本上完成 `status: archived` 与归档移动、发布交付报告，并在最终 `main` 上跑一次统一 Rust 与 `session.test.mjs` 回归作为 `canonical_verified`。
