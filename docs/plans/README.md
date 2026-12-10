# AutoPub 实施计划

第一批计划覆盖 [交付路线](../roadmap.md) 阶段 0–1，以 [产品与界面设计](../design.md) 的 AP-01～05 验收。界面依据见 [参考图索引](../ui-references.md)。

| 计划 | 交付 | 开工与集成依赖 | 当前状态 |
| --- | --- | --- | --- |
| [001 原生预览与定位探针](001-native-preview-probe.md) | 验证真实页图、缩放/滚动、DPI、锚点、IME、原生文件对话框和关闭。 | 可立即启动，使用 AutoDown 085 会话。 | in_progress（结果见 [001 结果矩阵](evidence/001-results.md)；125%/150% DPI 已补测通过；真实输入法经人工验证撤销无效（G-02），G-01/G-02 交 AutoUI） |
| [002 源稿编辑与文件工作区](002-authoring-document-workspace.md) | `.ad` 文档生命周期、编辑和大纲、草稿恢复、方案持久化。 | 可并行启动文件与状态工作，原生联调接入 001 的结果。 | in_progress（文件与状态层 E-01～E-05 通过，见 [002 结果](evidence/002-results.md)；编辑控件界面接线交 004） |
| [003 排版会话接入与论文版式](003-publishing-session-and-presets.md) | 真实出版客户端、双栏/单栏方案、revision、来源、诊断与 PDF。 | 可立即启动，复用 AutoDown 085/086。 | in_progress（P-01～P-05 通过，见 [003 结果](evidence/003-results.md)；长文档排版耗时记为 G-03） |
| [004 原生论文预览、诊断与 PDF 导出](004-native-paper-preview-and-export.md) | 把文件工作区、原生预览和真实排版接到一起，完成 AP-01～05。 | 001、002、003 后完成联验。 | in_progress（AP-02～05 通过（诊断定位只在 200% 档），见 [004 结果](evidence/004-results.md)；AP-01 的中文输入法未验证且受 G-02 阻断） |
| [005 原生界面按图改造](archived/005-native-ui-design-alignment.md) | 对照五张图改造写作工作台、单窗版式区、诊断抽屉和 PDF 导出弹窗，补原生截图与操作验收。 | 使用 001～004 已交付的原生路径、文件状态和排版会话。 | archived（V-01～V-05 通过，V-01 已补齐 125%／150% 实机验收，见 [005 交付报告](../reports/005-native-ui-design-alignment.md)） |

首批围绕 Windows 原生论文工作流推进。先执行 001，同时启动 002 的文件和状态层、003 的会话回放。阶段 2 的双版式并排对照、书籍、演示和报纸沿用路线中的后续阶段。

001～005 是 AutoPub 仓库内编号。上游缺口以复现证据交给对应仓库取号。

上游缺口已取号，G-01 为 AutoUI PLAN-167，G-02 为 AutoUI PLAN-166，G-03 为 AutoDown PLAN-088，G-04 为 AutoUI PLAN-168。[缺口与观察证据](evidence/upstream-gaps.md)

001、004 主流程的 125%/150% DPI 已补测。真实输入法已人工验证并确认 G-02。WSL 上的 Linux 验证见 [005 结果](evidence/005-results.md) 第 12 节，真实 Linux 桌面启动仍待验证。
