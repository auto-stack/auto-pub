# PLAN-008 交付报告 · AutoDown 可视化编辑与源码切换

2026-12-23 · 状态：已交付（合入并归档）。Plan r1（归档：`../plans/archived/008-autodown-visual-editor.md`），正式复审：[../reviews/008-autodown-visual-editor.md](../reviews/008-autodown-visual-editor.md)，规范：`docs/specs/native-paper-workspace.md` 的「AutoDown 可视化编辑与源码切换」。实测明细：[008 结果](../plans/evidence/008-results.md)。

## 交付范围与提交

- 工作区在 Windows AGE 默认使用 AutoDown 原生可视化编辑器，支持源码切换（`--source` 或界面切换）、标题/列表/加粗、中文与 emoji 选区定位、跨模式撤销重做、隐藏标记与歧义位置防误写。切换与重挂载按文档代次隔离，旧实例迟到更新不覆盖当前稿。
- 大纲、查找、诊断、Ctrl+B／Ctrl+G 在两种模式下共用经核对的源映射；本地编辑提交即刻使旧 PDF 不可导出，直到新修订排版确认。
- AutoPub 落地提交：`355026599a279cbfcb5fe129e56633b98446c31d`（实现与规范），`1a2cb98120a8a5af45c38d8eec15ab0cdbca851d`（复审文档提交，`main` 经 `--ff-only` 到达）；`reviewed_commit` `3550265` 到 `1a2cb98` 的差量仅为 `docs/reviews/008-autodown-visual-editor.md`。
- AutoUI `master` 已落地原生选区与调色板绘制：`7d46f469`（008 选区，此前已入）与本次合入的 `b16a0d81875afb8af166c92b46c865911fc5ec7a`（009 调色板 `88835fda` 重基到 `bf82ca836` 后，`range-diff` 为 `=`）。
- AutoDown `master` 已落地 090、089 与 010 上游静态网页：代码集成顶端 `02f2a02aa832521cec6e077eadc2ab21a47f4758`（含 090 的 stdin `ace_entry.at`、平衡拼接与局部预算；089 的 fg/bg 行内配色；010 的 `static-html.mjs` 与 `publishing.md` §30），089 归档记账提交 `63299e3`（仅文档）。
- AutoMan 工具：AutoMan `fab61ef855f339363f39808d5bd959fe76b11762` + AutoLang `master` `e8fbe95a9e78b7f9b661f975b921f305cfa050dc` 重建 dev `auto.exe`，SHA-256 `fadea01a717b2863773e6749d6b1c3258116e8708668f3223f2d97e5eb2478cb`（版本 `auto 0.1.0+v0.6-pre-1277-legacy-retire-80-gfab61ef-dirty`）。既有 `auto-man/target/debug/auto.exe` 因被其他任务占用未覆盖，测试全部经 `PLAN082_AUTO` 显式绑定本二进制。
- 008 上游 AutoUI 原生选区修复已在 `7d46f469` 落地并包含在当前 AutoUI `master` `b16a0d818` 中。

## 验证与耗时

| 范围 | 结果与逐案耗时 | 总耗时与说明 |
| --- | --- | --- |
`node --test --test-reporter=tap tests/session.test.mjs`（dev，PLAN082_AUTO 固定为上述二进制） | 8/8 pass，0 fail、0 skip；逐案 duration_ms 依次 16942ms、35041ms、14468ms、17390ms、17220ms、277ms、8764ms、26181ms | 墙钟 136.435s（含 Node 启动与子进程清理） |
| 008 既有定向原生/核心复验（review 阶段复用） | AC-01～03 复查 6/6 pass：`paper_navigation` 1.361s、`never_use_a_hidden_destination` 0.018s、`repeated_characters` 0.016s、`hidden_target` 0.752s、`mode_switch` 0.708s、`native_shift_selection` 0.858s | 复查墙钟 5.839s（复用证据，未改输入） |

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

- 已在 Windows AGE 开发配置完成原生验证；未制作安装包，未扩展候选输入法窗、Linux 桌面与发行包实机验收。
- 无法安全局部回写的节点保留原稿并提示转源码；不支持直接在分页 PDF 上编辑。
