# PLAN-009 交付报告 · 正文彩色高亮与块编辑工具

2026-12-23 · 状态：已交付（合入并归档）。Plan r1（归档：`../plans/archived/009-color-and-block-tools.md`），正式复审：[../reviews/009-color-and-block-tools.md](../reviews/009-color-and-block-tools.md)，规范：`docs/specs/native-paper-workspace.md` 的「正文彩色高亮与块编辑工具」。实测明细：[009 结果](../plans/evidence/009-results.md)。

## 交付范围与提交

- 可视化选区工具栏与 `Ctrl+Shift+H` 配色浮窗支持前景红/绿/蓝、背景黄/粉/蓝独立设置与清除，单次命令一步撤销；跨块、围栏代码与不可无损往返选区拒绝写入并提示。斜杠菜单支持 h1、bullet、callout、code 及 Esc 取消。
- 共享持久语法 `==文字=={fg=red bg=yellow}` 由 AutoDown 089 三端解析/序列化承载；PDF 模板支持 `colorMode=color|mono`，黑白映射保正文含义并报告 `I_INLINE_PALETTE_MONO`。
- AutoPub 落地提交：`db4999a34680fbefbb2a0095798bd99b109adf3c`（`reviewed_commit`），`faba6a7e44c92b0350438c32cdc2ba34b8f0b275`（复审文档提交，`main` 经 `--ff-only` 到达；差量仅复审文档）。
- AutoUI `master` 已落地原生选区与调色板绘制：`7d46f469`（008 选区，此前已入）与本次合入的 `b16a0d81875afb8af166c92b46c865911fc5ec7a`（009 调色板 `88835fda` 重基到 `bf82ca836` 后，`range-diff` 为 `=`）。
- AutoDown `master` 已落地 090、089 与 010 上游静态网页：代码集成顶端 `02f2a02aa832521cec6e077eadc2ab21a47f4758`（含 090 的 stdin `ace_entry.at`、平衡拼接与局部预算；089 的 fg/bg 行内配色；010 的 `static-html.mjs` 与 `publishing.md` §30），089 归档记账提交 `63299e3`（仅文档）。
- AutoMan 工具：AutoMan `fab61ef855f339363f39808d5bd959fe76b11762` + AutoLang `master` `e8fbe95a9e78b7f9b661f975b921f305cfa050dc` 重建 dev `auto.exe`，SHA-256 `fadea01a717b2863773e6749d6b1c3258116e8708668f3223f2d97e5eb2478cb`（版本 `auto 0.1.0+v0.6-pre-1277-legacy-retire-80-gfab61ef-dirty`）。既有 `auto-man/target/debug/auto.exe` 因被其他任务占用未覆盖，测试全部经 `PLAN082_AUTO` 显式绑定本二进制。
- AutoDown 089 已归档交付（`docs/plans/archived/089-inline-palette.md`、`docs/reports/089-inline-palette.md`，AutoDown `master` 代码 `02f2a02`）。
- 原 HTML 联验尾项本次在最终整合依赖上补齐（见下表）。

## 验证与耗时

| 范围 | 结果与逐案耗时 | 总耗时与说明 |
| --- | --- | --- |
| 颜色跨计划 HTML 联验（补 009 AC-03 / V-03 尾项） | AutoPub `node --test tests/web-export.test.mjs` 3/3 pass（V-01 94.65ms、V-02 25.31ms、V-03 70.70ms）；离线 Chromium 8/8 组合中 `color.ad` 与三模板 375/1280 蓝字 `rgb(23, 76, 162)`（#174CA2）、黄底 `rgb(255, 238, 153)`（#FFEE99），正文宽度等于视口、无外部请求 | Node 墙钟 0.710s（套件 0.346s）；Chromium 脚本总墙钟 12.105s（含启动、8 组合与截图） |
| 上游配色链路复跑 | AutoDown engine `inline-palette.test.mjs` 2/2（套件 0.107s）、publishing `inline-palette.test.mjs` 2/2（套件 0.117s）、Rust `inline_palette` 2/2（测试内 0.01s） | 进程墙钟分别 0.217s、0.254s、约 0.65s |
| AutoUI 编辑器核心 | 预编译 `auto_ui_runtime` 测试二进制逐案 `--exact` 跑 `ui::autodown_editor::core::tests`：128/128 pass，最大单案墙钟 0.783s（<10s 门） | 发现 0.079s，逐案进程总墙钟 77.509s；预编译准备 473.6s（多工作区 lib） |
`node --test --test-reporter=tap tests/session.test.mjs`（dev，PLAN082_AUTO 固定为上述二进制） | 8/8 pass，0 fail、0 skip；逐案 duration_ms 依次 16942ms、35041ms、14468ms、17390ms、17220ms、277ms、8764ms、26181ms | 墙钟 136.435s（含 Node 启动与子进程清理） |
| 009 既有 PDF 证据（复用） | 彩色双栏与黑白单栏 PDF 各 2 页，PDFium 3 倍渲染 6 色样核对通过 | 原实测 8.316s / 6.418s（009 实施时记录，复审复用） |

- 统一 Rust 回归（合并交付前缺口补齐）：在 012 分支顶端 `f855753`（含 008、009、010、012 全部产品代码）+ 离线刷新 `Cargo.lock`（仅新增 `ace-frontend-autoparser`、`ace-source-ast`、`auto-parser-core` 三个本地路径包，无版本替换）执行 dev/test `cargo test --no-run --offline --locked -j 2` 预编译，准备 430.912s。随后直接运行预编译测试二进制（测试体无 Cargo 调用），环境显式绑定上述 AutoMan/AutoDown，单线程 `--test-threads=1` 运行：

| 测试二进制范围 | 结果 | 发现耗时 | 运行耗时 |
| --- | --- | --- | --- |
| 库单测 `src/lib.rs` | 22/22 pass | 0.0645s | 0.0279s |
| 主程序单测 `src/main.rs` | 25/25 pass | 0.2194s | 1.0655s |
| `auto-pub-probe` / `auto-pub-winit-ping` | 各 0 用例，exit 0 | 0.1447s / 0.0645s | 0.0147s / 0.0120s |
| `tests/annotations.rs` | 4/4 pass | 0.0656s | 0.0619s |
| `tests/editor_ime.rs` | 4/4 pass | 0.0124s | 0.5068s |
| `tests/workspace.rs` | 5/5 pass | 0.0081s | 0.2154s |

合计 60 项测试全部通过（另有 2 个零用例探针目标 exit 0），无跳过失败；本次合并未新增日常单测用例（无新增 ≤10s 新用例义务）。机器在预编译前后存在其他仓编译/测试，等待未计入测试运行秒数。

## 剩余限制

- 配色覆盖普通段落；标题、列表、表格等容器及结构化引用给出 `W_INLINE_PALETTE_UNSUPPORTED` 诊断而不静默染色。
- 首期单段内选区着色，普通强调与外链沿用既有平铺诊断；代码语法色与私人标记不写回正文。
