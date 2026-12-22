# PLAN-002 源稿编辑与文件工作区：结果

执行日期：2026-12-04 · 平台：Windows 10.0.26200 x64 · 测试：`cargo test --release --test workspace`、`cargo test --release --lib`、`cargo test --release --test editor_ime`

## 1. 交付

| 模块 | 内容 |
| --- | --- |
| `crates/auto-pub/src/doc.rs` | `DocumentState`：新建/打开/保存/另存；换行探测与保留；同目录临时文件 + 改名的原子替换；写入前核对打开或上次保存时的文件版本，写入后回读核对；`EditSnapshot`（修订号、路径、资源根、文本）与 `DocumentEvent`；行号 ↔ UTF-16 偏移 |
| `crates/auto-pub/src/outline.rs` | 源稿大纲：消费旁车 `outline` 返回的 AutoDown 真实标题与范围；范围过期时退回标题行 |
| `crates/auto-pub/src/presets.rs` | 可选的 `<稿名>.autopub.json`（schema 1、选中方案、名称、模板与版本、显式参数）；内置「学术论文」（2 栏）与「单栏报告」（1 栏）；参数校验规则与 `tools/session-host.mjs` 一致 |
| `crates/auto-pub/src/recover.rs` | 恢复草稿存 `%LOCALAPPDATA%/AutoPub/recovery/<路径散列>.draft.json`，记录草稿文本、已保存文本与磁盘身份；恢复/丢弃都是显式选择 |
| `crates/auto-pub/tests/workspace.rs` | E-01～E-05，全部在临时目录执行 |

## 2. 2026-12-04 基线结果

| 验收 | 测试 | 结果 | 说明 |
| --- | --- | --- | --- |
| E-01 | `e01_open_edit_save_reopen_round_trip` | 通过 | CRLF 中文样稿打开→编辑→保存→重开内容一致，磁盘仍是 CRLF；保存结果经旁车 `outline` 由 AutoDown 解析，`fallback:false`，标题 `intro/method/conclusion` 带真实范围。IME 写入/撤销/重做在编辑器核心层由 `editor_ime` 覆盖（撤销受 G-02 阻断）；「选择大纲标题」、键入/撤销/重做、保存与重开的原生操作已在 004 取证（[004 结果](004-results.md) 的 `ap01.outline`、`ap01.typing`、`ap01.save`、`ap01.reopen`）；真实输入法仍未验证 |
| E-02 | `e02_save_as_switches_resource_root` | 通过 | 另存到含不同同名图片的目录后 `resource_root()` 指向新目录；再另存到无图片目录后图片缺失；原文件散列不变。**「出版层归因到新根」在 003 的会话层验证**，本测试只验证资源根切换 |
| E-03 | `e03_external_change_conflicts_without_losing_either_side` | 通过 | 外部改写 → `Conflict(Modified)`，外部移走 → `Conflict(Removed)`；磁盘与编辑内容都保留；另存可用；模拟写入失败 → `Failed`，目标散列不变、无残留临时文件、编辑内容保留 |
| E-04 | `e04_presets_round_trip_and_corrupt_file` | 通过 | 两套方案保存、切换、重开；`.ad` 散列不变；缺省读取不写盘；损坏文件返回行列号与原文且文件保持原样；不兼容 schema 返回 `Incompatible{schema:99}` |
| E-05 | `e05_recovery_offers_restore_or_discard` | 通过 | 草稿与磁盘稿不同；选择前磁盘散列不变；恢复只把文本交给编辑器（未保存状态）；丢弃删除草稿；未命名稿与有路径稿的草稿互不串扰 |

```
test result: ok. 16 passed; 0 failed   (--lib)
test result: ok.  2 passed; 0 failed; 1 ignored   (--test editor_ime，忽略项即 G-02)
test result: ok.  5 passed; 0 failed   (--test workspace)
```

## 3. 未完成与上游缺口

| 项 | 状态 |
| --- | --- |
| T-02 编辑控件界面接线 | **部分**：行号、撤销/重做、大纲定位到源稿、查找（Ctrl+F，正则高亮）、选区起点显示已在 004 接线并取证；语法高亮用的是 Markdown 着色近似，AutoDown 自己的语法定义与「选区 ↔ 页面块」高亮未做 |
| E-01「以 IME 写入」 | 2026-12-10 以 IME 事件回归通过。撤销和重做各对应一次提交；原生的大纲定位、保存和重开保留 004 的证据。  [消费验收](ime-undo-166.md) |
| T-04 冲突/恢复的对话框 | 状态机与数据已验证；对话框界面在 004 |
| 125%/150% DPI 与输入法范围 | 两档 DPI 已于 2026-12-05 在 001 探针与 004 主流程实测通过。微软拼音移出支持范围，其他具体输入法实测结果仍待提供。 |

## AutoDown 专用语法高亮收口（2026-12-23，T-02 尾项）

- 上游实现：AutoUI `crates/auto-ui-runtime/src/ui/code_editor/core/highlight.rs` 新增 `AUTODOWN_SYNTAX_YAML`（`name: AutoDown`、`file_extensions: [ad]`、`scope: source.autodown`），注册进 `build_syntax_system()` 并把 `"autodown" | "ad"` 映射到 `"ad"`。覆盖行首标题前缀、frontmatter 键、`$callout(...)` 等指令、`{fg=… bg=…}` 调色板限定符与 `==…==` 高亮、`$…$` 公式、`(@key)` 引文、`[^label]` 脚注、`[[双链]]`、`^anchor` 块锚点及列表/引用/行内代码/粗体标记。scope 选用 AutoUI `CodeEditorTheme::syntax_theme` 已映射的 token 家族（`constant`、`string`、`variable`、`keyword`、`support.function`、`punctuation`）。
- AutoUI 落地：`master` 提交 `e22e054fd5b5f3d03c009263013f635e0e094db5`（自 `b16a0d818` 起线性分支 `codex/autopub-002-syntax` 经 `--ff-only` 合入）。上游新增单测 `autodown_syntax_distinguishes_palette_math_and_anchor` 验证 AutoDown 下锚点、调色板、公式、指令、脚注着色与原文拼接还原，并以 Markdown 对照验证锚点与调色板在 Markdown 下不着色。`code_editor::core::highlight::tests` 模块 **6/6 pass**：预编译 49.51s（cargo 报告），发现 0.1743s，逐案独立进程 `--exact` 总墙钟 5.5511s，最大单案 1.154s（<10s 门）。
- 保留的上游失败迭代：首次仅加语法时 scope 用了主题未映射的 `entity.name.label`/`markup.highlight`/`entity.other.attribute-name`，测试失败并打印分段确认调色板与 `^sec-end` 返回基础色 `None`；随后锚点正则经多层转义误写成行首 `^` 锚点，测试持续失败直至改为 YAML 字面量 `\x5e`（正则十六进制转义）才通过。早期提交 `4a191a275`、`dfc391b0c` 等的失败复跑 JSON 保留在计划暂存区。
- AutoPub 接入与实测（分支 `codex/pub-002-source-syntax`，验证时代码提交 `6c743b6e7770dc28161b4135a3e3d88bd6a13aa4`，profile `dev/test`，测试体无 Cargo 编译）：
  - `app_view.rs` 源码编辑器由 `.lang("markdown")` 改为 `.lang(SOURCE_EDITOR_LANG)`（`SOURCE_EDITOR_LANG = "autodown"`，定义于 `app.rs`）。选区与页面块双向高亮沿用 008 已验的 `code_editor_set_range_highlight` 与双模式范围约束。
  - 预编译 `cargo test --no-run --offline --locked -j 4 --bin auto-pub --test workspace --test editor_ime` 准备 44.8191s（非 test dev `cargo build --bin auto-pub` 准备 18.8577s）。预编译后直接运行测试二进制 `--test-threads=1`：bin 单测 26/26 通过（发现见 `002-verification.json`，运行 1.378s），`workspace` 5/5（发现 0.0715s、运行 0.4327s，覆盖 E-01～E-05 文件/冲突/恢复），`editor_ime` 4/4（发现 0.1524s、运行 0.6705s，覆盖 IME 合成/提交/撤销/重做）。
  - 新增单测 `app::tests::source_lang_uses_autodown_grammar`：独立进程 `--exact` 含启动清理墙钟 **0.7215s <10s 门**（断言 `SOURCE_EDITOR_LANG` 的分段拼接还原原文且锚点、调色板着色，Markdown 对照不着色）。本次仅新增这 1 个日常单测。
  - 原生 AGE 窗口回放 `--auto --stage source-syntax --out <新目录>`：墙钟 9.5587s，退出码 0，`source.syntax` 事件 `lang=autodown`、`coloredRuns=4`、`pass=true`，`age.shutdown.releasedTargets=0`。原生截图目视核对块锚点为橙黄色、`$Delta t…$` 为绿色、frontmatter/标题标点与正文区分清晰；截图时首轮排版仍在后台 Running（阶段不等 PDF 排版即退出），右侧预览显示等待排版属预期。

![源码模式 AutoDown 专用语法高亮原生截图](002/source-syntax-autodown.png)
