---
plan_id: PLAN-010
status: archived
feature_name: html-blog-export
author: [codex]
created_at: 2026-12-13
updated_at: 2026-12-23
plan_revision: 1
current_step: 3
total_steps: 3
depends_on: []
affects: [auto-pub, auto-down]
supersedes_spec_components: [docs/specs/native-paper-workspace.md]
new_spec_components: []
touched_goals: []
---

# PLAN-010 · HTML 博客模板、预览与离线导出

## 0. 变更摘要

将 Web 作为独立于 PDF 的输出目标。提供经典随笔、现代博客和技术文章三套模板，按桌面和手机宽度预览，导出离线包。

## 1. 目标

用同一篇技术文章切换三种布局，重新打开导出的 `index.html` 即可阅读。无需启动博客服务器、安装 AutoBlog 或联网。单文件内联、上传及站点管理以后处理。

## 2. 架构方案

以 AutoDown 文档与资源快照作为输入，复用引擎结构和可用渲染能力，生成静态语义 HTML、CSS 与本地资源。AutoPub 管理模板参数、预览和交付。PDF 与 Web 共享正文修订，各自判断产物是否最新。

## 3. 技术栈

Windows x64、Rust、AutoUI、AGE、Node.js、AutoDown parser／render、HTML5、CSS，浏览器用于验证网页产物。未带目录的 Rust 模块位于 `crates/auto-pub/src/`，其他路径以 AutoPub 根目录为准。

## 4. 需求分析与背景调查

依据 2026-12-13 [设计 §7](../../design.md#7-可视化写作与多端出版)、[路线 010](../../roadmap.md#首批五项计划)和[原生工作区 SD-01／02](../../specs/native-paper-workspace.md)。代码基线 AutoPub `0dc413e`、AutoDown `84f67df`、AutoUI `bb662dc3`。本轮授权为制定计划。后续 work 在 AutoPub 实施，涉及上游的共享契约改动由责任仓另行安排，不能以本地绕过代替上游交付。

[引擎 render 出口](../../../../auto-down/autodown/packages/engine/src/render.ts)提供渲染能力，demo 展示组件渲染。可脱离应用运行的 HTML 仍需验证。[AutoBlog 发布包](../../../../auto-blog/docs/specs/blog/snapshots-export.md)已有快照和 HTML 接收约定。现有 `tools/session-host.mjs` 为 PDF 工作流服务。独立于 008、011 启动，不把 Typst 成功作为网页导出条件。

## 5. 详细设计

- 先验证静态渲染路径。共享节点到 HTML 的语义映射由 AutoDown 维护，AutoPub 负责消费与打包。不能靠编辑器 DOM 截图或逐页 PDF。标题、段落、列表、链接、代码、公式、图片和脚注要可辨认并能追溯，未知节点定位提示，禁止静默删除。
- 经典版用单栏与署名，现代版加封面和摘要，技术版加目录、标题锚点和代码语言。可调字号、栏宽和强调色。预览复用实际构建目录，提供宽窄入口，必要时用本地浏览器预览。技术版窄屏将目录移至正文上方。
- 按文档、修订、模板参数、样式及资源散列区分构建。正文、CSS 或图片变化使旧包过期。只收录公开引用的资源，转义普通文本，禁止加载作者机器上的绝对路径，不收录私人笔记、草稿或内部方案。
- 先构建临时目录并检查引用，再交付新目录。已有目标需确认，取消、缺资源、构建失败及写入中断都要保留原包。切换目标不改写正文，PDF 路径继续可用。

### 规范增量

| 编号 | 位置 | 现状 → 通过验收后写入 | 验收 |
| --- | --- | --- | --- |
| SD-01 | `docs/specs/native-paper-workspace.md` 新增「HTML 博客模板、预览与离线导出」 | 仅 PDF 导出 → 独立网页目标、预览身份与离线包交付 | AC-01、AC-02、AC-03 |

交付时分开更新 `docs/design.md` §7 的已验范围和 `docs/roadmap.md` 对应项，保留未通过的平台及功能限制。

## 6. 测试设计

以下均未执行。仓库根目录运行 `cargo test --release`、`cargo build --release`，再用默认 `target/release/auto-pub.exe` 打开下列样稿做原生验证。将窗口截图、输入和产物按用例记入拟新增的 `docs/plans/evidence/010-results.md`，标明版本和复现步骤。拟新增 `node --test tests/web-export.test.mjs`（T-02 建立）。浏览器在本机离线打开产物，检查真实布局与资源请求。

| 用例 | 输入、操作及可观察结果 |
| --- | --- |
| V-01 | 拟新增 `tests/fixtures/blog.ad` 和本地图片，包含中文、重复标题、公式、脚注、代码里的尖括号及超长行。对比三个模板的结构、目录目标、脚注回链、可复制代码和数学内容。故意加入未支持节点，检查来源诊断。 |
| V-02 | 在 375 和 1280 CSS 像素宽度下检查三模板。允许代码框独立滚动，正文不横溢。移动目录后离线打开，核对图片、CSS、公式与预览的文件散列。加入私人信息哨兵，遍历整包验证未混入。 |
| V-03 | 在构建中改稿或替换图片，拒绝旧包。分别模拟缺图、取消覆盖和写入失败，对比原目录清单及散列。恢复后导出成功，独立切回 PDF。009、012 可用后补正文颜色和真实批注隔离。 |

## 7. 验收标准

| 编号 | 通过条件 | owner_stage |
| --- | --- | --- |
| AC-01 | V-01 三个模板结构有区别，共同样稿无静默丢失。 | work |
| AC-02 | V-02 宽窄预览和离线包一致，资源可移植。 | review |
| AC-03 | V-03 过期或失败不能覆盖旧包，两个目标的状态独立。 | review |

## 8. 执行步骤

拟用独立工作树，分支 `codex/pub-010-html-blog-export`。有原生任务跟踪器时按以下 T 编号登记。work 保存实测证据，review 独立复验通过条件及反例。

- [x] T-01 （owner_stage=work，无前置）核实 `../auto-down/autodown/packages/engine/src/render.ts`、`tools/session-host.mjs`，以拟增博客样稿验证静态路径与支持表，记录 V-01 范围，关联 AC-01。
- [x] T-02 （owner_stage=work，依赖 T-01）在拟增 `tools/web-export.mjs` 和 `tests/web-export.test.mjs` 实现消费、三套模板、资源检查和交付回滚，执行 V-01、V-03，关联 AC-01、AC-03。
- [x] T-03 （owner_stage=work，依赖 T-02）在 `crates/auto-pub/src/app_view.rs`、`app.rs` 接入目标、参数和预览，执行 V-02、V-03 并登记 SD-01，关联 AC-02、AC-03。

## 9. 复审记录

2026-12-13 · stage: new · PLAN-010 r1 · outcome: pass · next: work（T-01）。仅完成计划编制，尚无实现或验收结果。

2026-12-13 · stage: work · PLAN-010 r1。用户授权依次实施。008、009 分别已复审，关闭前联验等候机器空闲。010 在 `C:/Users/zhaop/.codex/worktrees/pub-010` 中以 AutoPub faba6a7、AutoDown 8779427 建独立工作树，分支 codex/pub-010-html-blog-export 与 codex/pub-010-static-html。沿用 009 的解析器，render/index.ts 提供 Vue 组件与可选能力，未找到完整的离线语义导出。AutoBlog 的发布快照与接收约定不包含该生成器。共享节点映射交 AutoDown 的 publishing/host，AutoPub 保留打包与交付。

2026-12-13 · work T-01 完成。010 隔离树中准备 parser.js 耗时 0.1372368 s。共享 staticArticle 读取 blog.ad（0.0986768 s），验证中文标题、重复锚点、列表、引文、链接、图片回调、代码转义、双向脚注及行内和块级 MathML。KaTeX 仅生成时使用。浏览器可直接读离线包，宽窄预览另用本地外框。进入 T-02。

2026-12-13 · work T-02 完成。AutoDown 34116a6 / AutoPub c01fe24。V-01/02/03 Node 3/3，0.1977286 s。Playwright 离线 Chromium 8 种组合 2.4257786 s，实际检查三模板和 009 的 color.ad 两种宽度。复制包内引用且拒绝陌生目录、手改文件、缺图及失效快照，原包对比通过。进入原生接入。

2026-12-13 · work T-03 完成 · status: reviewed。AutoPub a2dec5b4cdea4e9d57a69f93c07c22e819526dc4，AutoDown e26c895687ef12af62fa17840ba57c9bb0224e58，AutoUI f70c5c05。V-01～03 与 SD-01 详见 [010 记录](../evidence/010-results.md)。最终原生 AGE 1/1 共 3.193255 s，预览、确认取消、回到版式和截图已核。网页 3/3 共 0.1819335 s，离线布局 8/8 共 2.4257786 s。PDF → HTML → PDF 原字节相同，首次 10.5388934 s、分段复测 6.7394459 s。日常 dev，不声明 release 与默认浏览器关联。AC-02/03 待冻结复查。前序合并统一回归等待空闲。

2026-12-13 · stage: review · PLAN-010 r1 · review_scope: final · verdict: pass。冻结版本同 T-03，复查 3/3 网页 0.1775788 s、离线布局 8/8 共 1.3783974 s，真实 Node CLI 投票及否决 1/1 共 0.2232885 s，复用已核对的原生与双端记录。SD-01 通过。评审提交 d975c7ca88861f2a9fdd45d99d4f63e4afb501f1，[复审](../../reviews/010-html-blog-export.md)。前序统一回归等候机器空闲，尚未合并。

2026-12-23 · stage: merge · PLAN-010 r1 · checkpoint: landed → archived。`main` 经 `git merge --ff-only` 到 `d975c7ca88861f2a9fdd45d99d4f63e4afb501f1`（分支顶端为复审 `reviewed_commit` 的纯复审文档后代，产品代码未变）。

统一 Rust 回归（合并前待办闭合）：在含 008–012 合并代码的 `f855753`（+ 离线 Cargo.lock 新增 3 个本地路径包）dev/test 预编译 430.912s，随后预编译二进制 `--test-threads=1` 运行：库 22/22、主程序 25/25、annotations 4/4、editor_ime 4/4、workspace 5/5（共 60/60 pass，0 跳过失败），两个探针测试目标 0 用例 exit 0。本次无新增日常测试用例。本次 merge 会话回归（绑定重建 AutoMan `fadea01a…78cb` 与整合后 AutoDown master）：8/8 pass，0 fail、0 skip，墙钟 136.435s（逐案 ms 见各交付报告）。 上游身份：AutoUI master `b16a0d81875afb8af166c92b46c865911fc5ec7a`（含 008 选区与 009 调色板），AutoDown master 代码 `02f2a02aa832521cec6e077eadc2ab21a47f4758`（含 090、089 与 010 static-html），AutoMan dev `auto.exe` SHA-256 `fadea01a717b2863773e6749d6b1c3258116e8708668f3223f2d97e5eb2478cb`。

AutoDown `master` 已含 `static-html.mjs` 与规范 §30（`01bff45`/`02f2a02`）。整合后复跑 `web-export.test.mjs` 3/3（94.65/25.31/70.70ms，进程墙钟 0.710s）、离线 Chromium 8/8（脚本墙钟 12.105s，含 009 色样计算色）。

规范、链接与归档核对：010 交付报告：`../../reports/010-html-blog-export.md`，SD-01 网页章节与上游 §30 均已入规范。 计划移入 `docs/plans/archived/`、`status: archived`，跨文档相对链接已全量重定位并检查无新增断链。剩余限制见交付报告；后续未验平台与发行包未声明通过。

## 10. 待澄清事项

T-01 由 AutoPub 核实可用静态渲染路径、公式离线依赖和浏览器预览方式。若公共引擎缺少节点导出能力，交 AutoDown 补齐并以同一份样稿复验，不能把残缺产物标为成功。
