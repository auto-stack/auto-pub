# AutoPub 实施计划

第一批计划覆盖 [交付路线](../roadmap.md) 阶段 0–1，以 [产品与界面设计](../design.md) 的 AP-01～05 验收。界面依据见 [参考图索引](../ui-references.md)。

| 计划 | 交付 | 开工与集成依赖 | 当前状态 |
| --- | --- | --- | --- |
| [001 原生预览与定位探针](001-native-preview-probe.md) | 验证真实页图、缩放/滚动、DPI、锚点、IME、原生文件对话框和关闭。 | 使用 AutoDown 085 会话。 | reviewed（5/5，原生探针与 IME 事件验收通过；程序化滚动沿用已验路径，G-01 继续跟踪） |
| [002 源稿编辑与文件工作区](archived/002-authoring-document-workspace.md) | `.ad` 文档生命周期、AutoDown 专用源码语法高亮、编辑大纲、草稿恢复与方案持久化。 | 001 探针；文件/状态逻辑先行 | archived（[交付报告](../reports/002-authoring-document-workspace.md) · [正式复审](../reviews/002-authoring-document-workspace.md)） |
| [003 排版会话接入与论文版式](archived/003-publishing-session-and-presets.md) | 出版客户端、双栏/单栏方案、按需取页、revision、来源、诊断与 PDF。 | 复用 AutoDown 085/086；T-04 由 011 收口 | archived（[交付报告](../reports/003-publishing-session-and-presets.md) · [正式复审](../reviews/003-publishing-session-and-presets.md)） |
| [004 原生论文预览、诊断与 PDF 导出](004-native-paper-preview-and-export.md) | 把文件工作区、原生预览和真实排版接到一起，完成 AP-01～05。 | 001、002、003 后完成联验 | in_progress（AP-01～05 与 Windows 长稿性能已过；T-05 仅剩真实 Linux 桌面安装与启动待验，见 [004 结果](evidence/004-results.md)） |
| [005 原生界面按图改造](archived/005-native-ui-design-alignment.md) | 对照五张图改造写作工作台、单窗版式区、诊断抽屉和 PDF 导出弹窗，补原生截图与操作验收。 | 使用 001～004 已交付的原生路径、文件状态和排版会话。 | archived（V-01～V-05 通过，V-01 已补齐 125%／150% 实机验收，见 [005 交付报告](../reports/005-native-ui-design-alignment.md)） |
| [006 ACE 出版模板执行迁移](archived/006-ace-publishing-runtime.md) | 双栏与单栏论文闭环迁移到当前 ACE 执行端。 | 使用 003、004 的已验出版路径作对照，可与 007 探针并行。 | archived（`paper.ad` V-01～V-04 终审通过并合入 `main`，见 [006 交付报告](../reports/006-ace-publishing-runtime.md) · [006 终审](../reviews/006-ace-publishing-runtime.md)；多页 G-05／G-06 已由 AutoDown 090 解除） |
| [007 AGE 原生论文工作区适配](archived/007-age-native-workspace.md) | 验证 AGE 页图与输入，接入工作区并完成 ACE／AGE 联验。 | 探针可先启动，Windows 默认入口的联合验收依赖 006 交付。 | archived（V-01～V-04 终审通过并合入 `main`，Windows 默认切为 AGE，`--dpi-unaware` / `--age-scale 1.25,1.5` / 216 DPI 验证，见 [007 交付报告](../reports/007-age-native-workspace.md) · [007 终审](../reviews/007-age-native-workspace.md)） |

## 第二批 · 可视化写作与多端出版

对应[设计 §7](../design.md#7-可视化写作与多端出版)与[下一阶段路线](../roadmap.md#下一阶段)。各项进度见计划及验证记录。

| 计划 | 交付 | 前置与衔接 | 当前状态 |
| --- | --- | --- | --- |
| [008 AutoDown 可视化编辑与源码切换](archived/008-autodown-visual-editor.md) | 默认 AutoDown 可视化写作、源码切换与双向定位（[验证记录](evidence/008-results.md)）。 | AutoUI 原生选区接口（已入 master） | archived（[交付报告](../reports/008-autodown-visual-editor.md)） |
| [009 正文彩色高亮与块编辑工具](archived/009-color-and-block-tools.md) | 选区字色/底色独立设置清除、斜杠块命令与 PDF/HTML 配色（[验证记录](evidence/009-results.md)）。 | 008、AutoDown 089、AutoUI 调色板 | archived（[交付报告](../reports/009-color-and-block-tools.md)） |
| [010 HTML 博客模板、预览与离线导出](archived/010-html-blog-export.md) | 三套模板、375/1280 预览、离线包交付回滚与色样联验（[验证记录](evidence/010-results.md)）。 | AutoDown `static-html.mjs` 与 §30 | archived（[交付报告](../reports/010-html-blog-export.md)） |
| [011 长稿排版复验与原生按需取页](archived/011-long-document-preview.md) | 按可见页及邻页按需取页、41 页真实稿三轮配对性能与导出身份（[验证记录](evidence/011-results.md)）。 | AutoDown 090 解除 G-05/G-06；衔接 003/004 | archived（[交付报告](../reports/011-long-document-preview.md) · [正式复审](../reviews/011-long-document-preview.md)） |
| [012 本地笔记、私人高亮与稿件批注](archived/012-anchored-notes.md) | 离线批注/私人标记、锚点重连与 PDF/网页出版隔离（[验证记录](evidence/012-results.md)）。 | 008 选区与源码范围定位 | archived（[交付报告](../reports/012-anchored-notes.md)） |

## 跨仓依赖与平台记录

001～012 是 AutoPub 仓库内编号。上游缺口以复现证据交给对应仓库取号。

上游缺口已取号，G-01 为 AutoUI PLAN-167，G-02 为 AutoUI PLAN-166，G-03 为 AutoDown PLAN-088，G-04 为 AutoUI PLAN-168；G-05（步数预算）与 G-06（环境变量输入上限）已由 AutoDown PLAN-090 修复（标准输入 `ace_entry.at` 与宿主局部 800M 步/64 MiB 槽预算）。[缺口与观察证据](evidence/upstream-gaps.md)

001、004 主流程的 125%/150% DPI 已补测。G-02 已通过编辑器事件回归。微软拼音移出支持范围。WSL 上的 Linux 验证见 005 结果第 12 节，真实 Linux 桌面启动仍待验证。 [PLAN-166 消费验收](evidence/ime-undo-166.md) · [005 结果](evidence/005-results.md)
