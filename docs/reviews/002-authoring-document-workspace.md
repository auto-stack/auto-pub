# PLAN-002 r2 正式复审 · 源稿编辑与文件工作区（AutoDown 源码语法高亮收口）

2026-12-23 · `review_scope: final` · `verdict: pass`。由实施会话 Kimi 在提交冻结后复查，未另行指定独立评审人（与前序 008–012 复审同等的仓库既有做法）；本记录独立重跑了预编译测试二进制与上游语法单测，不把执行者摘要当证据。复审期间未改产品代码。

## 审查基线与身份

- 工作树 `D:\autostack\autopub-002-wt`，分支 `codex/pub-002-source-syntax`；基线链 `f855753` → 011 提交 `a8ee543` → 002 实现提交 `6c743b6e7770dc28161b4135a3e3d88bd6a13aa4` → 证据文档冻结提交 **`reviewed_commit` = `0aca0498591d014d939686fb7f3133fb98374a84`**。复核时 `git status --porcelain` 为空。
- 语义基线：原计划 git 对象 `main:docs/plans/002-authoring-document-workspace.md`（blob `7732c0b8a0f3c503bd067753ee630dd1f824042c`），`plan_revision` 仍为 `2`。验收表 `E-01`～`E-05` 五行与 `main` 原文逐字相同（脚本断言）。变更仅为勾选 T-02、`current_step` 4→5、`status` 与 §9/§复审记录进展追加，无验收或兼容性合同扩张。`T-01`～`T-05` 共 5 项均 `[x]`，`current_step=5`、`total_steps=5`。
- 实现与依赖身份：`reviewed_commit` 相对 `6c743b6e7770dc28161b4135a3e3d88bd6a13aa4` 在 `crates/`、`tests/`、`tools/`、`Cargo.toml`、`Cargo.lock` 上 diff 为空，故预编译测试二进制精确对应冻结源码。AutoUI `master` 交付提交 `e22e054fd5b5f3d03c009263013f635e0e094db5`（含 `source.autodown` 语法 YAML、映射与测试；AutoUI 分支 `--ff-only` 落地）；AutoDown `master` 代码 `02f2a02`（`63299e3` 归档记账）；AutoMan dev `auto.exe` SHA-256 `fadea01a717b2863773e6749d6b1c3258116e8708668f3223f2d97e5eb2478cb`。

## 代码与合同审查结论

1. `app_view.rs` 仅在非可视化（源码编辑器）分支把 `.lang("markdown")` 改为 `.lang(SOURCE_EDITOR_LANG)`，`SOURCE_EDITOR_LANG = "autodown"` 定义在 `app.rs` 并与单测、原生脚本共用同一常量。可视化分支与 PDF 出版路径未改。
2. AutoUI `highlight.rs` 追加独立 `AUTODOWN_SYNTAX_YAML`（`source.autodown`）与 `"autodown"|"ad"` 映射，语法系统 builder 在默认集之外追加一个定义，不覆盖其他既有语言定义；既有 `syntax_system_build_wall_clock`、`lang_mapping` 等 5 项测试复跑全过。scope 落在 AutoUI 主题已映射的 token 家族，测试验证了非基础色输出。
3. `app_script.rs` 新增 `source-syntax` 阶段仅在显式 `--auto --stage source-syntax` 下运行，复制 `paper.ad` 到新输出目录、切源码、截图、记事件并正常退出，不影响默认入口。截图（[002/source-syntax-autodown.png](../plans/evidence/002/source-syntax-autodown.png)，原始 2586×1671，668,411 字节）经目视复核：块锚点、公式与 frontmatter/标题前缀有区别于正文的着色。反例断言（Markdown 下锚点与调色板不着色、源码未修改原文）在新增单测中成立。
4. E-01～E-05 原验收仍由 `tests/workspace.rs`（5/5）与 `tests/editor_ime.rs`（4/4）及 008 选区高亮证据支撑；未承诺微软拼音、候选窗或 Linux 平台。

## 本次复审实跑会话计时

所有测试直接运行预编译二进制（无测试体内 Cargo/rustc 调用），单线程 `--test-threads=1`；发现用 `--list`，测试墙钟含进程启动与进程内临时文件清理（子进程级 cleanup 未单独分计）。

| Test module / actual scope | Result and executed/excluded counts | Preparation/build | Discovery | Tests | Cleanup | Total wall time |
| --- | --- | --- | --- | --- | --- | --- |
| 本次复审显式测试预编译 `cargo test --no-run --bin auto-pub --test workspace --test editor_ime` | 冻结 `reviewed_commit` dev/test，exit 0，预编译后未再 clean | 22.9762s | — | — | 无（测试产物保留供复跑） | 22.9762s |
| 上游 AutoUI 预编译（复审前已完成） | `cargo test --no-run -p auto-ui-runtime --lib --features autodown,age-renderqueue` exit 0 | 49.51s（cargo 报告） | — | — | — | 计入上游阶段，不并入本表测试秒数 |
| 上游 `autodown_syntax_distinguishes_palette_math_and_anchor` `--exact`（复审重跑） | 1/1 pass，0 excluded | 复用上述二进制 | 0s（直接执行） | 1.1405s | 含于进程墙钟 | 1.1405s |
| AutoPub `app::tests::source_lang_uses_autodown_grammar` `--exact`（复审重跑） | 1/1 pass，0 excluded | 见上表本次复审预编译 22.9762s | 0.0483s（整二进制 `--list`） | 1.0863s | 含于进程墙钟 | 1.0863s |
| bin 单测（复审重跑） | 26/26 pass，0 跳过 0 excluded | 同上预编译 22.9762s | 0.1090s | 3.1196s | 含于进程墙钟 | 3.1196s |
| tests/workspace.rs（复审重跑） | 5/5 pass，0 跳过 0 excluded | 同上预编译 22.9762s | 0.1135s | 1.1797s | 含于进程墙钟 | 1.1797s |
| tests/editor_ime.rs（复审重跑） | 4/4 pass，0 跳过 0 excluded | 同上预编译 22.9762s | 0.1030s | 1.3135s | 含于进程墙钟 | 1.3135s |

| New case ID | What behavior and oracle it tests | Profile | Actual elapsed seconds | Result / <=10s gate |
| --- | --- | --- | --- | --- |
| `app::tests::source_lang_uses_autodown_grammar` | 源码编辑器所用 `SOURCE_EDITOR_LANG` 常量能产出与原文逐字拼接一致的语法分段，锚点与调色板着色且 Markdown 对照不着色 | dev/test（进程 `--exact` 含启动退出） | 1.0863s（工作首次原测 0.7215s） | Pass（≤10s） |

上游 `code_editor::core::highlight::tests` 整模块 6/6 pass 的原实测为：准备 49.51s、发现 0.1743s、逐案进程运行合计 5.5511s、最大单案 1.154s <10s。原 002 工作证据（E-01～E-05、IME、004/005 原生流程）作为未变输入的复用证据保留。

## 冻结文档增量与合入条件

- 本计划 legacy frontmatter 未声明 `supersedes_spec_components` 或 `new_spec_components`；`new_spec_components` 视为空，`touched_goals` 为空。实际行为变化为源码编辑器使用 AutoDown 专用语法，已写入规范级设计文件 `docs/design.md` §4 中区源码编辑器条目（本次 diff 已核）；原生工作区规范的双模式章节与 008 已审内容无冲突（008 规定「源码语法着色沿用 002」，本次正是该交接口径的落地）。未写 `specs.json`。
- 工作树证据与截图已随提交 `0aca049` 落盘，`docs/design.md` 与计划、结果文档的相对链接全部解析到存在文件。
- 待 merge 执行：把 `codex/pub-002-source-syntax` 线性落到 `main`（须在其前置 011 分支按序落地后 rebase 或直接 `--ff-only`），更新 `docs/plans/README.md` 002 行与 `status: archived` 并移至 `docs/plans/archived/`，发布交付报告；上游 AutoUI `master` 已包含 `e22e054fd` 无需再合。
- 剩余限制：仅 Windows dev/AGE 实测本尾项；未制作安装包，微软拼音与候选输入法窗不在支持声明内；003/004 的长稿遗留与 011 分别记账。
