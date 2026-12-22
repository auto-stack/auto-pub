# AutoPub 实施计划

第一批计划覆盖 [交付路线](../roadmap.md) 阶段 0–1，以 [产品与界面设计](../design.md) 的 AP-01～05 验收。界面依据见 [参考图索引](../ui-references.md)。

| 计划 | 交付 | 开工与集成依赖 | 当前状态 |
| --- | --- | --- | --- |
| [001 原生预览与定位探针](001-native-preview-probe.md) | 验证真实页图、缩放/滚动、DPI、锚点、IME、原生文件对话框和关闭。 | 使用 AutoDown 085 会话。 | reviewed（5/5，原生探针与 IME 事件验收通过；程序化滚动沿用已验路径，G-01 继续跟踪） |
| [002 源稿编辑与文件工作区](002-authoring-document-workspace.md) | `.ad` 文档生命周期、编辑和大纲、草稿恢复、方案持久化。 | 可并行启动文件与状态工作，原生联调接入 001 的结果。 | in_progress（E-01 的 IME 事件已通过；T-02 的 AutoDown 专用语法高亮仍待实现） |
| [003 排版会话接入与论文版式](003-publishing-session-and-presets.md) | 真实出版客户端、双栏/单栏方案、revision、来源、诊断与 PDF。 | 可立即启动，复用 AutoDown 085/086。 | in_progress（P-01～P-05 通过，见 [003 结果](evidence/003-results.md)；长文档排版耗时记为 G-03） |
| [004 原生论文预览、诊断与 PDF 导出](004-native-paper-preview-and-export.md) | 把文件工作区、原生预览和真实排版接到一起，完成 AP-01～05。 | 001、002、003 后完成联验。 | in_progress（AP-01 的输入事件已通过；T-05 的长稿性能与真实 Linux 桌面验证待收口） |
| [005 原生界面按图改造](archived/005-native-ui-design-alignment.md) | 对照五张图改造写作工作台、单窗版式区、诊断抽屉和 PDF 导出弹窗，补原生截图与操作验收。 | 使用 001～004 已交付的原生路径、文件状态和排版会话。 | archived（V-01～V-05 通过，V-01 已补齐 125%／150% 实机验收，见 [005 交付报告](../reports/005-native-ui-design-alignment.md)） |
| [006 ACE 出版模板执行迁移](archived/006-ace-publishing-runtime.md) | 双栏与单栏论文闭环迁移到当前 ACE 执行端。 | 使用 003、004 的已验出版路径作对照，可与 007 探针并行。 | archived（`paper.ad` V-01～V-04 终审通过并合入 `main`，见 [006 交付报告](../reports/006-ace-publishing-runtime.md) · [006 终审](../reviews/006-ace-publishing-runtime.md)；多页上限见 G-05／G-06） |
| [007 AGE 原生论文工作区适配](archived/007-age-native-workspace.md) | 验证 AGE 页图与输入，接入工作区并完成 ACE／AGE 联验。 | 探针可先启动，Windows 默认入口的联合验收依赖 006 交付。 | archived（V-01～V-04 终审通过并合入 `main`，Windows 默认切为 AGE，`--dpi-unaware` / `--age-scale 1.25,1.5` / 216 DPI 验证，见 [007 交付报告](../reports/007-age-native-workspace.md) · [007 终审](../reviews/007-age-native-workspace.md)） |

## 第二批 · 可视化写作与多端出版

对应[设计 §7](../design.md#7-可视化写作与多端出版)与[下一阶段路线](../roadmap.md#下一阶段)。各项进度见计划及验证记录。

| 计划 | 首个可执行任务 | 前置 |
| --- | --- | --- |
| [008 AutoDown 可视化编辑与源码切换](archived/008-autodown-visual-editor.md) | 默认 AutoDown 可视化写作、双模式切换与双向定位（[交付报告](../reports/008-autodown-visual-editor.md)）。 | 已交付归档（Windows AGE） |
| [009 正文彩色高亮与块编辑工具](archived/009-color-and-block-tools.md) | 选区配色、独立清除、撤销与 PDF/网页配色映射（[交付报告](../reports/009-color-and-block-tools.md)）。 | 已交付归档（依赖 AutoDown 089、AutoUI 配色） |
| [010 HTML 博客模板、预览与离线导出](archived/010-html-blog-export.md) | 三套模板、宽窄预览与离线包交付回滚（[交付报告](../reports/010-html-blog-export.md)）。 | 已交付归档（含 009 色样浏览器联验） |
| [011 长稿排版复验与原生按需取页](011-long-document-preview.md) | 分离中间稿执行预算和长稿输入问题。 | 可独立启动，衔接 003、004 |
| [012 本地笔记、私人高亮与稿件批注](archived/012-anchored-notes.md) | 离线批注、锚点重连与导出隔离（[交付报告](../reports/012-anchored-notes.md)）。 | 已交付归档 |

## 跨仓依赖与平台记录

001～012 是 AutoPub 仓库内编号。上游缺口以复现证据交给对应仓库取号。

上游缺口已取号，G-01 为 AutoUI PLAN-167，G-02 为 AutoUI PLAN-166，G-03 为 AutoDown PLAN-088，G-04 为 AutoUI PLAN-168；G-05（步数预算）与 G-06（环境变量输入上限）已由 AutoDown PLAN-090 修复（标准输入 `ace_entry.at` 与宿主局部 800M 步/64 MiB 槽预算）[缺口与观察证据](evidence/upstream-gaps.md)

001、004 主流程的 125%/150% DPI 已补测。G-02 已通过编辑器事件回归。微软拼音移出支持范围。WSL 上的 Linux 验证见 005 结果第 12 节，真实 Linux 桌面启动仍待验证。 [PLAN-166 消费验收](evidence/ime-undo-166.md) · [005 结果](evidence/005-results.md)
