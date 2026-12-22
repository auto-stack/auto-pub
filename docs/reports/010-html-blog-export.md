# PLAN-010 交付报告 · HTML 博客模板、预览与离线导出

2026-12-23 · 状态：已交付（合入并归档）。Plan r1（归档：`../plans/archived/010-html-blog-export.md`），正式复审：[../reviews/010-html-blog-export.md](../reviews/010-html-blog-export.md)，规范：`docs/specs/native-paper-workspace.md` 的「HTML 博客模板、预览与离线导出」及 AutoDown `docs/specs/publishing.md` §30。实测明细：[010 结果](../plans/evidence/010-results.md)。

## 交付范围与提交

- 独立 Web 出版目标提供经典随笔、现代博客、技术文章三套模板与字号、栏宽、强调色参数，375/1280 CSS 像素本地预览，离线交付 `index.html`、`style.css` 与相对 `assets/` 包。
- AutoDown 上游 `autodown/prototypes/publishing/host/static-html.mjs` 的 `staticArticle` 已随整合合入 AutoDown `master`（提交 `34116a6` 重基后为 `01bff45`，规范提交 `e26c895` 重基后为 `02f2a02`）；语义片段含标题去重、目录锚点、双向脚注回链、转义代码、行内与块级 MathML、`fg`/`bg` 配色类及带来源行的未支持节点诊断。
- 打包与交付核对构建 key（文档路径、修订、正文、参数、CSS、资源字节）与目标内容；取消覆盖、缺图、手改目录、构建中改稿/换图和写入中断均保留原包；Web 与 PDF 状态独立。
- AutoPub 落地提交：`a2dec5b4cdea4e9d57a69f93c07c22e819526dc4`（`reviewed_commit`），`d975c7ca88861f2a9fdd45d99d4f63e4afb501f1`（复审文档提交，`main` 经 `--ff-only` 到达；差量仅复审文档）。
- AutoUI `master` 已落地原生选区与调色板绘制：`7d46f469`（008 选区，此前已入）与本次合入的 `b16a0d81875afb8af166c92b46c865911fc5ec7a`（009 调色板 `88835fda` 重基到 `bf82ca836` 后，`range-diff` 为 `=`）。
- AutoDown `master` 已落地 090、089 与 010 上游静态网页：代码集成顶端 `02f2a02aa832521cec6e077eadc2ab21a47f4758`（含 090 的 stdin `ace_entry.at`、平衡拼接与局部预算；089 的 fg/bg 行内配色；010 的 `static-html.mjs` 与 `publishing.md` §30），089 归档记账提交 `63299e3`（仅文档）。
- AutoMan 工具：AutoMan `fab61ef855f339363f39808d5bd959fe76b11762` + AutoLang `master` `e8fbe95a9e78b7f9b661f975b921f305cfa050dc` 重建 dev `auto.exe`，SHA-256 `fadea01a717b2863773e6749d6b1c3258116e8708668f3223f2d97e5eb2478cb`（版本 `auto 0.1.0+v0.6-pre-1277-legacy-retire-80-gfab61ef-dirty`）。既有 `auto-man/target/debug/auto.exe` 因被其他任务占用未覆盖，测试全部经 `PLAN082_AUTO` 显式绑定本二进制。

## 验证与耗时

| 范围 | 结果与逐案耗时 | 总耗时与说明 |
| --- | --- | --- |
| 网页导出回归（整合后复跑） | `node --test tests/web-export.test.mjs` 3/3 pass，零跳过：V-01 94.6465ms、V-02 25.3142ms、V-03 70.6991ms（单例均 <10s 门） | 套件 0.3459s，进程墙钟 0.710s；测试体无编译，仅使用已重打的 parser dist |
| 离线 Chromium 布局（整合后复跑） | `AUTOPUB_PLAYWRIGHT` 指向与已装浏览器匹配的本机 Playwright（`auto-down/autodown/node_modules/playwright`，chromium 1228）运行 `node tools/check-web-layout.mjs`：classic/modern/technical/color × 375/1280 共 8/8 pass，含色值、MathML 2 处、图宽 120、脚注/目录无断链 | 脚本总墙钟 12.105s（含浏览器启动、截图与清理；脚本标注为日常 Node 单测之外的显式浏览器检查） |
`node --test --test-reporter=tap tests/session.test.mjs`（dev，PLAN082_AUTO 固定为上述二进制） | 8/8 pass，0 fail、0 skip；逐案 duration_ms 依次 16942ms、35041ms、14468ms、17390ms、17220ms、277ms、8764ms、26181ms | 墙钟 136.435s（含 Node 启动与子进程清理） |
| 010 既有原生与 CLI 证据（复用） | 原生 AGE `--stage web` 1/1 共 3.193s；真实 Node CLI 投票/否决 1/1 共 0.223s；PDF→HTML→PDF 原字节相同（6.739s 分段复测） | 见 [010 结果](../plans/evidence/010-results.md) |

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

- 表格、Mermaid、知识库私有节点等未支持内容带源行报错，不静默丢弃；嵌套结构定位到外层块首行。
- 只承诺离线包与本地预览，不承诺系统默认浏览器关联、网络发布或断电恢复；跨进程 PDF 字节不作稳定承诺（沿用预览 PDF 身份核对）。
