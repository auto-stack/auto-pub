# PLAN-006 结果

工作树 `D:/autostack/.wt/pub-006/auto-pub`，分支 `codex/pub-006-ace-publishing`，基线 `5a9c21e`。同级固定检出：AutoUI `d50a3ac3`、AutoLang `f81dae3668`、AutoDown `6cdc263`、AutoMan `43dacde`、AutoWeb `60ff12f`。暂存目录 `D:/autostack/plan-artifacts/plan-006/autopub/`。 [计划](../archived/006-ace-publishing-runtime.md)

## 1. T-01 ACE 出版入口复现（2026-12-10，V-01）

### 输入与工具身份

| 项 | 实际身份 |
| --- | --- |
| 样稿 | AutoDown `samples/paper.ad`（`6cdc263`），模板 `templates/*.at` 共 12 个文件、4728 行 |
| AutoDown 会话 | 主检出 `6cdc263`（已构建 `packages/engine/dist/parser.js`），`PreviewSession.open({ autoEngine: 'ace' })` |
| ACE 工具 | AutoMan 主检出 `target/debug/auto.exe`，`auto 0.1.0+plan-890-verified-r7-t19-176-g5ad481d-dirty`。**早于 AutoMan HEAD `43dacde`**；HEAD 的结论来自固定检出的源码核对，未另建二进制 |
| 旧执行端对照 | AutoMan `dc6edc48`，`D:/autostack/.wt/pub-005-legacy/auto-man/target/debug/auto.exe` |
| Python | AutoPub 主检出 `.tools/venv`（typst 0.15.2） |

### 实际命令与结果

`node v01-ace.mjs <publishing> <paper.ad> <python> ace <out>`：修订 1 `error`，261 ms。

| 最小样例（`AUTO_ACE_CANDIDATE=1`） | 车道 | 退出诊断 |
| --- | --- | --- |
| 真实 `main.at` | `AUTO_ACE_SCRIPT_SYS=1` | `ace.sys/text/source.syntax: app::main: expected fn, found ':'`，字节 914 即 `use env: get` 的冒号 |
| `use env: get` + `fn main()` | sys | 同上，字节 7 |
| 仅 `fn main() { … }` | sys | `ace.sys/text/source.unsupported: app::main: function return type annotation … is required` |
| `type R { a: int }` + `fn main() -> int` | sys | `ace.sys/text/source.syntax: app::main: expected return type, found '->'` |
| `use env: get` + `fn main()` | 未设 SYS（console 候选腿） | `ace.diagnostic/text/source.syntax: expected statement, found use` |

历史失败已重现，与 [005 结果 §13](005-results.md#13-2026-12-10-复审中的出版会话回归) 一致。

### 归属

当前 ACE 没有能直接执行这份多模块模板的入口，缺口在 AutoMan 和 AutoLang，不在 AutoPub 或 AutoDown 的调用方式：

- AutoMan `crates/auto/src/ace_candidate.rs` 的两条脚本车道都只把入口文件的单份源码交给运行时（`run_sys_script_lane` 与 `run_script_on_ace` 的 `AceRequest::simple(&source)`），不做同级模块发现。
- AutoLang `crates/auto-lang-ace-host/src/lib.rs:600` 把 `app_files` 固定为 `[("main.at", source)]`，闭包只追加 `process`、`syscommon`、`bytes`；`env` 在 sys 标准库中存在但不在这条车道的闭包内。
- `grammars/auto-source.at` 中 `use <mod>: a, b` 只属于 `age-package`／`auto-packages` 包面；入口单元和脚本面没有任何 `use` 形式。
- 多单元请求 `AceProjectRequest`／`run_ace_project`（`crates/auto-host-runtime/src/ace_entry.rs:453`、`:673`）已存在，但 auto-man 只在项目测试门里使用，脚本面没有接线。
- 能跑同级模块的只有 `auto rust` 的转译路径（`discover_project_modules`，包面语法），产物是 Rust 源码，不是直接执行。

AutoDown 原型 README 在 2026-11-22 已记录同一缺口（脚本车道无 record 声明、无多模块导入、sys 车道缺 `str.split`／`.to(str)`）。

### 上游修复条件

同一 `paper.ad` 与 `templates/` 下，`auto main.at` 的某条车道能读入同级模块并返回 `ok: true` 的 publication 信封，或者 AutoDown 的 `evaluatePublication` 改走一个已有的多单元入口。需要 AutoMan 提供带模块发现的脚本入口，AutoLang 让该入口的语法面接受模板使用的导入形式并把 `env` 纳入闭包。取得可验证的 AutoMan 提交后，用本文的 `v01-ace.mjs` 复跑。

## 2. T-02 旁车部分：执行端与会话身份（2026-12-10）

上游交付前，先交付不依赖模板执行的旁车部分。`tools/session-host.mjs`：

- `open` 接受 `engine`（`legacy`｜`ace`），其次取 `AUTOPUB_AUTO_ENGINE`，默认仍是 `legacy`。无效值在检查会话状态之前以 `E_HOST_ENGINE` 拒绝。
- 执行端绑定会话：`edit` 带不同的 `engine` 返回 `E_HOST_ENGINE`，须关闭后重开。
- `state`、`edit`、`open`、`toolinfo` 报告 `engine`；`state.engine` 与 `display.manifest.autoEngine` 同源。
- `toolinfo.autoIdentity` 增加 `auto` 二进制的 SHA-256。版本串可带 `-dirty`，不能区分实际二进制。

`tests/harness.mjs` 的 Python 位置增加 `AUTOPUB_PYTHON` 覆盖，供工作树组使用主检出的 `.tools/venv`。

| 新用例 | 断言 | 实际用时 | 结果 |
| --- | --- | --- | --- |
| `E-01` | 默认 `legacy`；`state`、`edit`、`toolinfo` 与清单报告同一执行端；`toolinfo` 散列等于二进制文件散列；会话内切换和无效执行端均被拒 | 4.384 s | 通过 |
| `E-02` | `ace` 打开真实样稿：修订为 `error`，诊断含 `E_AUTO_RUN` 与 `ace.` 码，`display` 为空，PDF 不可导出，关闭回收；旧执行端另开会话成功，使用新资源根，无诊断 | 3.762 s | 通过 |

首次尝试：`E-01` 在会话已打开时断言无效执行端返回 `E_HOST_ENGINE`，实际返回 `E_HOST_STATE`（7.857 s，失败）。改为先校验执行端后通过。未设置两个二进制环境变量的一次完整运行中两项均失败，随后改为缺省取测试夹具解析的 `auto`。

| 模块 | 结果 | 用时 |
| --- | --- | --- |
| `node --test --test-concurrency=1 tests/session.test.mjs`，旧执行端 `dc6edc48` 跑 P-01～P-05，ACE `5ad481d-dirty` 跑 E-02 前半 | 8/8：P-01 5.838 s、P-02 11.072 s、P-03 4.313 s、P-04 6.239 s、P-05 7.081 s、T-01 0.450 s、E-01、E-02 | 43.297 s 墙钟，无构建，发现与清理未单独计时 |

P-01～P-05 沿用既有样例和判定。本轮机器上有其他代理的 AutoLang 构建，未启动 Cargo。

## 3. 上游探针：多模块脚本的项目门入口（2026-12-10）

用户授权在 AutoMan／AutoLang 补多模块入口。探针提交在各自工作树的本地分支 `codex/pub-006-project-script-lane`，未推送、未合并、未走两仓的计划与复审流程：

| 仓库 | 提交 | 改动 |
| --- | --- | --- |
| AutoMan（`.wt/pub-006/auto-man`，基线 `43dacde`） | `e5e5f4d` | `crates/auto/src/ace_candidate.rs`：入口含顶格 `use <ident>: …` 时改走项目门（`run_ace_project`，包面语法）；`auto-man-runtime/src/rust_engine.rs`：`discover_script_modules` 跳过文件名不是标识符的 `.at` |
| AutoLang（`.wt/pub-006/auto-lang`，基线 `f81dae3668`） | `e76d368792` | `auto-lang-ace-host/src/lib.rs` 导出普通源码面的能力键 |

构建 `cargo build --offline -j 2 -p auto --bin auto --no-default-features --features core,ace-candidate`。Core 形态（仅 `core`）不含 ACE 执行腿，入口文件直接报 `ace.run/vm-retired`；首次完整构建 3 m 46.952 s（机器上有其他代理的构建）。

| 同一 `paper.ad` 与 `templates/`，经 `v01-ace.mjs` | 结果 |
| --- | --- |
| 项目门，不带源码面能力键 | `ace.project/text/source.syntax: app::academic: expected fn, found ':'`——冻结包面不接受冒号导入 |
| 项目门，带源码面能力键 `AUTO_ACE_SOURCE_ADMISSION=1` | 导入可解析，推进到 `app::ir`：`expected '{', found 'if'`（`ir.at` 字节 13047，`} else if`） |

### 结论：缺口大于「多模块入口」

入口接线本身可行，但模板是按旧 AutoVM 方言写的，ACE 的 Auto 源码面并不接受这种方言：语法里 `if-stmt` 只有 `else {` 块，没有 `else if` 链。这只是第一处；后面的 `var x []str = []`、`lines.len()`、`.to(str)`、记录声明等是否被接受尚未逐项验证。即使语法全部通过，项目门的入口执行仍不带控制台与平台宿主，`print` 和 `env.get` 还需在 AutoLang 的项目请求里补。

继续有两条路，都超出已授权的「补多模块入口」：在 AutoLang 逐项恢复旧方言并补宿主面，或在 AutoDown 把 4728 行模板改写为 ACE 方言并保持出版 IR 不变。待用户裁定。

## 4. 方言缺口盘点（2026-12-10，只读加探针）

用户裁定先盘点再选路。工具：上述 AutoMan 探针二进制（`e5e5f4d` 内容，`43dacde-dirty`），项目门加 `AUTO_ACE_SOURCE_ADMISSION=1`。样例与脚本在暂存目录 `dialect/`（`probe.mjs`、`bisect.py`、`iterate.py`、`mkwire.mjs`）。没有改动任何仓库文件；机械补丁只打在模板的临时副本上。

### 模板规模

9 个模板模块、205 个顶层函数、26 条导入、350 处 `var`、223 处 `push`、57 处下标 `a[i]`、83 处 `for in`、7 处成员判断 `in`、5 处 `print`。

### 项目门下已被接受的写法

冒号导入（带源码面能力键）、`else if` 链、无返回类型的 `fn main() {`、`type` 记录与记录字面量、`var xs []str = []`、`.push`／`.len`／`.to(str)`／`.split`／`.char_at`／`.sub`、`for x in xs`、下标赋值、`while`、按字段迭代。

### 已确认的缺口

| # | 缺口 | 实测诊断 | 模板中的规模 | 归属 |
| --- | --- | --- | --- | --- |
| G1 | 项目门的入口执行没有控制台宿主，`print` 无法输出 | `ace.executor/infra: host.unauthorized: no provider`。不含 `print` 的同一程序退出 0 | `print` 是 JSON 信封的唯一出口，5 处 | AutoLang 项目门 |
| G2 | 项目门的模块闭包没有 `env` | `ace.project/bind/source.module-missing: unknown module env` | `use env: get`，4 处 `get` | AutoLang 项目门 |
| G3 | 跨模块导入的函数必须 `pub` | `ace.project/bind/source.module-private: private function` | 205 个顶层函数全部无 `pub`，26 条导入 | AutoLang 导入语义，或模板 |
| G4 | 软关键字 `tag` 不能作局部变量名 | `source.syntax: expected '{', found 'if'`，且错误位置报在别处的一个 `else if` 上（`ir.at` 字节 13047）。实际起因是 `let tag = …`；改名后 `ir.at` 通过语法 | `let tag` 2 处、`tag =` 赋值约 12 处 | AutoLang 语法 |
| G5 | 记录有误，已撤回 | 探针里的 `s[1]` 是我自造的样例。模板的 57 处下标全部作用于列表（`f`、`rules`、`lines`、`digits []int` 等），没有一处作用于字符串 | 0 处 | 非模板缺口 |
| G6 | 记录有误，已撤回 | 模板里 `in` 只出现在 `for … in` 和字符串字面量中，没有成员判断。旧引擎 `dc6edc48` 对 `2 in xs` 同样报 `Expected infix operator`，成员判断本来就不在 Auto 语言里 | 0 处 | 非缺口 |
| G7 | 所有权规则：把形参的字段 `push` 进列表（我自造的样例，模板中尚未走到） | `ace.project/bind/source.move-required: an owned element value must be a whole-local .move or a fresh construction` | 未知 | 待逐例评判 |
| G8 | 所有权规则：把列表元素整体传给函数（我自造的样例，模板中尚未走到） | `ace.project/verify/verify.view-escape: a whole owned element is not a value; project a field or use remove` | 未知 | 待逐例评判 |
| G9 | 记录类型的列表用 `[]` 初始化被拒 | `source.unsupported: locals must be initialized at declaration`，位置是 `lecture.at` 的 `var content []PubBlock = []`。`var xs []str = []` 通过，旧引擎对 `var content []R = []` 通过 | 至少 1 处 | AutoLang 绑定 |
### 盘点的边界与更正（2026-12-10 第二次核对）

- G3、G4、G9 以外的条目多数来自我自造的最小样例，不是模板里走到的错误。解析在第一处错误处停下，G7、G8 在模板中的真实受影响点还没有走到。
- G4 的语法事实：`tag` 在 ACE 文法里仍是保留字，`tag-item`（tag／union 声明）与 `enum` 并存于 `auto`、`auto-packages` 等面（`grammars/auto-source.at` 的 `tag-item` 规则）。旧引擎接受 `let tag = "t"`。模板有 2 处 `let tag`（`ir.at:502`、`style.at:1165`）和约 12 处后续引用。
- 旧引擎的字符串下标：`s[1]` 打印为 98，`c == "b"` 为 false，`s[0] + s[4]` 打印 `97101`。语义接近「码点的字符串拼接」，与模板使用的 `.char_at()`／`.sub()` 不同。ACE 的 `resolve.rs` 下标只接受列表与对象。
- 跨模块导入：旧引擎按 `module_path` 解析，我的样例得到 `Module not found: m`，未取得旧引擎对无 `pub` 函数跨模块导入的对照。模板在旧执行端下运行正常，说明旧引擎不要求 `pub`。

### 对两条路的影响

- **AutoLang 恢复旧方言**：G1、G2 是项目门的宿主面，范围明确。G3～G6 是语法与导入语义的逐项放开。G7、G8 要改变所有权检查的严格程度或给出模板可用的写法，属于语言设计决定。
- **AutoDown 改写模板**：G3（加 `pub`）、G4（改名）是机械修改。G5、G6 要换成等价写法。G7、G8 需要逐处重排数据流，且改写后必须与旧执行端的出版 IR 逐字段一致。

## 4. 待上游后继续

- T-02 的模板执行、T-03 的 V-02／V-03 ACE 对照、T-04 的默认切换与 V-04 均待 §3 的裁定与交付。

## 5. T-02 模板执行复验（2026-12-11，V-01）

AutoLang / AutoMan 交付多模块项目入口（AutoLang `0ff708c53f` 合入 `0aa10bbe96`；AutoMan `e7f219c`），AutoDown 在分支 `codex/pub-006-ace-publishing-templates` 交付 ACE 模板改写（`f3bbc3d`）和宿主显式墙钟预算（`5133132`，默认 `AUTODOWN_ACE_WALL_MS=30000`）。

- 工具与检出：AutoDown 工作树 `.wt/pub-006/auto-down`（`5133132`，复制同级已构建的 `packages/engine/dist` 供 `doc-parse.mjs` 消费，`git status --short` 干净）；release 版 `auto.exe`（`D:/autostack/plan-artifacts/plan-006/autopub/man-target-release/release/auto.exe`，版本 `auto 0.1.0+v0.6-pre-1277-legacy-retire-15-ge7f219c`，SHA-256 `e91add421e0a0f23efe43bbe218f370ab1530af5837b3dfdb56e9f44b6b9992a`）。
- V-01 复跑（`v01-ace.mjs`，输出在 `D:/autostack/plan-artifacts/plan-006/autopub/v01-pass/`）：修订 1 `status: success`，`diagnostics: []`，生成 4 页（A4 `595.28 × 841.89 pt`）、47 个来源映射，`display.manifest.autoEngine = "ace"`、`autoVersion = "auto 0.1.0+v0.6-pre-1277-legacy-retire-15-ge7f219c"`、`timings.auto.ms = 2159.58 ms`（超过引擎默认 2 s 预算，实证 `5133132` 显式传预算的必要性）、总计 `4088.18 ms`（脚本外测 `4146 ms`）。

## 6. T-03 V-02 对照与 V-03 契约回归（2026-12-11）

### V-02 ACE 与旧引擎双栏／单栏对照（`v02-compare.mjs`）

在相同输入 `samples/paper.ad`（`paper: a4`、`sourceOrigins: true`）下，对照 ACE（`auto-down` `5133132` + release `auto.exe` `e7f219c`）与旧引擎（`auto-down` `6cdc263` + `dc6edc48`）：

| 版式 | 原始 JSON 信封 | `publication` 结构 | Typst 源码 | 页数与栏行 `[左, 右]` | 提取文本／6 个标题／图片／字体 | 来源映射（47 项） | 同会话导出散列一致 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `columns: '2'` | 字节一致（`c000f63c...`） | 完全一致 | 字节一致（`0844f5e7...`） | 4 / 4；`[[20,0],[37,14],[19,0],[4,0]]` 完全一致 | 页面文本字节一致；6 个标题全在；`fusion.svg` `e774e24d...` 一致；`NewCMMath-Book` / `Noto Serif SC` 一致 | 47 项，`originDiffsCount: 0` | 均一致（ACE `a06c93ee...`，Legacy `29837b05...`，Typst 时间戳导致跨会话不同） |
| `columns: '1'` | 字节一致（`9a29c487...`） | 完全一致 | 字节一致（`53a68862...`） | 4 / 4；`[[19,0],[26,0],[16,0],[10,0]]` 完全一致 | 页面文本字节一致；6 个标题全在；`fusion.svg` `e774e24d...` 一致；`NewCMMath-Book` / `Noto Serif SC` 一致 | 47 项，`originDiffsCount: 0` | 均一致（ACE `347c0af3...`，Legacy `546ab590...`） |

`auto` 阶段耗时（直接调用 / 会话内）：双栏 ACE `2068.87 ms` / `2116.86 ms` 对 Legacy `2391.86 ms` / `2056.83 ms`；单栏 ACE `1955.02 ms` / `2643.50 ms` 对 Legacy `2241.95 ms` / `2494.37 ms`。报告保存于 `D:/autostack/plan-artifacts/plan-006/autopub/v02-compare.json`。

### 旁车接入与 V-03 回归（`tests/session.test.mjs`）

- `tools/session-host.mjs`：默认执行端由 `legacy` 切到 `ace`（保留 `open.engine` 或 `AUTOPUB_AUTO_ENGINE=legacy` 供对照）；`autoIdentity()` 拆分 `--version` 与二进制读取，支持通过 `where`/`which` 解析 `PATH` 上的 `auto` 并返回解析后路径与 SHA-256；`open` 与 `state` 均暴露 `autoIdentity`，`close` 清理之。
- `tests/harness.mjs`：`PLAN082_AUTO` 未显式设置时优先解析 `../auto-man/target/release/auto(.exe)`，其次回退 `target/debug`。
- `tests/session.test.mjs`：`E-01` 验证默认 `ace` 及 `toolinfo` / `open` / `state` 的 `autoIdentity.sha256` 一致性与会内切引擎拒收；`E-02` 在无旧引擎的纯 ACE 环境下覆盖新会话缺失 ACE 工具负控、成功版后删除 `auto.exe` 保留旧页并阻断导出、以及重开切换执行端（`ace` → `legacy` 报 `E_AUTO_RUN` 不带入旧页 → `ace`）隔离。
- 纯 ACE 环境实跑（未设 `AUTOPUB_AUTO_ENGINE`、`AUTOPUB_LEGACY_AUTO`、`AUTOPUB_ACE_AUTO`）：`node --test --test-concurrency=1 tests/session.test.mjs` **8 / 8 通过**（`48.79 s`：P-01 `6.55 s`、P-02 `12.20 s`、P-03 `4.69 s`、P-04 `5.94 s`、P-05 `6.26 s`、T-01 `0.54 s`、E-01 `3.16 s`、E-02 `9.24 s`）。

## 7. T-04 默认切换、原生工作区 V-04 与短稿性能（2026-12-11）

### 原生侧改动

- `crates/auto-pub/src/resources.rs`：`PLAN082_AUTO` 未显式设置时优先查找 `../auto-man/target/release/auto(.exe)`，再回退 `target/debug`。
- `crates/auto-pub/src/preview.rs` 与 `app.rs`：`PreviewModel` 记录 `engine` 与 `auto_identity`，并在 `session.opened`、`layout.settled`、`Shared.state` 中记录实际执行端与 `autoSha256`。
- `crates/auto-pub/src/wininput.rs`：修复 `post_ctrl_key` 固定睡 700 ms 的竞态——改由 `subclass_proc` 处理完左 `Ctrl`（`0xA2`）的 `WM_KEYUP` 后再清除 `CTRL_ARMED`（`post_ctrl_key` 轮询等待，最长 5 s）。此前在 ACE 验收首跑中，`ap03.keyboard` 的 `Ctrl+B` 在高负载下晚于 700 ms 被分发，导致向 `## 时间基准 Time Base ^sec-time` 键入字符 `'b'` 而破坏 `#sec-time` 并连带后续用例失败。

### 测试与 V-04 原生验收

- `cargo test --release --offline -j 2`：**31 / 31 通过**（`lib` 21、`main` 1、`editor_ime` 4、`workspace` 5，无新增警告）。
- `cargo build --release --offline -j 2 --bin auto-pub` 编译通过。
- 纯 ACE 环境原生取证（工作目录为 `.wt/pub-006/auto-pub`，输出至 `D:/autostack/plan-artifacts/plan-006/autopub/v04-ace/`）：
  - `events.jsonl`（350 条事件）：6 次 `session.opened` 全部为 `engine: "ace"`、SHA-256 `e91add421e0a0f23efe43bbe218f370ab1530af5837b3dfdb56e9f44b6b9992a`；16 次 `layout.settled` 全部报告 `engine: "ace"`、`autoSha256` 同源，其中有效排版为 `autoEngine: "ace"`、`autoVersion: "auto 0.1.0+v0.6-pre-1277-legacy-retire-15-ge7f219c"`。
  - `ap01.outline`、`ap01.typing`、`ap01.save_as`、`ap01.conflict`、`ap01.removed`、`ap02.columns`（双栏 `57988e7f...`、单栏 `8866adca...`）、`ap02.presets`、`ap03.keyboard`、`ap03.mouse`、`ap03.crosspage`、`ap03.oldpage`、`editor.find`、`ap04.locate`、`ap04`、`ap05.export`（`194458 B`，SHA-256 `dfa684fc72075a46d2e44be92c66d90baf16d0074e0fb8dbc17b8b84848ac7fd`）、`ap05.cancel_overwrite`、`ap05.confirm_overwrite`（后散列 `39b5218e0ba6e70a31ba7600f87924e999b4bd649a5e8c15bd3eb34565a29169`）、`ap05.raced` 全部 `pass: true`，`script.done` 正常退出。
  - 截图说明：`03-saved-elsewhere.png`（`747,548 B`）与 `04-conflict.png`（`761,152 B`）截取自完整 `2264×1464` 窗口；其余 10 张生成但因取证脚本期间窗口客户区为 `70×70` 仅 `249 B`。
- `tests/perf.mjs`（`paper-4page`，结果见 `D:/autostack/plan-artifacts/plan-006/autopub/perf-ace.json`）：

| 样稿 | 页数 | 首个可见页 / 首张页图 | 热改三次 | 原样重复提交 | `timingsFirst.auto` / `layout` |
| --- | --- | --- | --- | --- | --- |
| `paper.ad` | 4 | `2215 ms` / `2248 ms` | `1968`、`1978`、`1978 ms` | `189 ms`（`layout.hit: true`） | `1717.33 ms` / `243.04 ms` |

### 交给 PLAN-007 的固定依赖基线

| 仓库 | 分支 / 提交 | 说明 |
| --- | --- | --- |
| AutoPub | `codex/pub-006-ace-publishing` | 默认 ACE 旁车、Rust 身份追踪与 `paper.ad` V-04 证据 |
| AutoDown | `master` `5133132`（原 `codex/pub-006-ace-publishing-templates`） | ACE 模板改写与 `AUTODOWN_ACE_WALL_MS` 默认 30 s |
| AutoMan | `e7f219c`（合入 `master`） | release `auto.exe`（`e91add42...`），含多模块脚本入口与诊断输出 |
| AutoLang | `0ff708c53f` / `0aa10bbe96`（合入 `master`） | ACE 项目脚本门与 C1/C2 诊断／记录修复 |
| AutoUI | `d50a3ac3` | Iced 阶段 1 基线 |

## 8. 实测暴露的两项多页／长文档上游 ACE 上限（2026-12-11）

`tests/perf.mjs` 补齐 `s.display` 空值保护后，`paper-4page` 正常通过，但多份正文扩展样稿与 30 页长稿（`longSample`）暴露出两项独立的上游 ACE 限制（尚未在 `auto-lang` / `auto-down` 修复，也未对 30 页测得正常墙钟性能）：

1. **50M 指令步数上限（`ace.sys/resource-InstrSteps`）**：`auto-lang/crates/auto-lang-ace-host/src/project_script.rs:330` 硬编码 `limits.max_steps = limits.max_steps.max(50_000_000)` 且无环境变量覆盖。实测 `longSample(2)`（`5,175` 字符、`PLAN083_WIRE` 长度 `8,387`）在 `2,055 ms` 报 `ace.sys/resource-InstrSteps: execution exceeded 50000000 instruction steps`；`copies = 3 / 6 / 8`（`7,301`～`17,931` 字符）均在约 `2.64–2.68 s` 触发同一错误。
2. **环境变量读取 32,768 UTF-16 缓冲区上限（`E_DOC_WIRE_LINE`）**：`auto-lang/stdlib/ace/sys/sysplat_win.at:769-774` 的 `pf_env_get_opt` 固定分配 `buf_alloc(65540)` 并调用 `env_get_w16(..., 32768)`；超限时 `av-core/src/platform_io.rs:6096` 返回 `Err(234)`（`ERROR_MORE_DATA`），`pf_env_get_opt` 转成 `None`，`env.get` 返回空串。`long-30page`（`longSample(25)`，`54,073` 字符、`PLAN083_WIRE` `90,091` 字符 / `154,783` 字节）因此未触及步数与墙钟上限，在 `1,725 ms` 即报 `E_DOC_WIRE_LINE: document wire is empty`。

上述两项上限已记入 [上游缺口](upstream-gaps.md)（G-05、G-06）。2026-12-12 `auto-down` 分支 `codex/pub-006-ace-publishing-templates` 已快进合入 `master`（`5133132`），终审在冻结提交 `057611d` 上对合入后的 `D:/autostack/auto-down`（`master`）复跑 `tests/session.test.mjs` 8/8（`39.72 s`）与 `cargo test --release --offline -j 2` 31/31 通过，[终审记录](../../reviews/006-ace-publishing-runtime.md) · [交付报告](../../reports/006-ace-publishing-runtime.md)。
