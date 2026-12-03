# AutoPub 实施计划

第一批计划覆盖 [交付路线](../roadmap.md) 阶段 0–1，以 [产品与界面设计](../design.md) 的 AP-01～05 验收。界面依据见 [参考图索引](../ui-references.md)。

| 计划 | 交付 | 开工与集成依赖 | 当前状态 |
| --- | --- | --- | --- |
| [001 原生预览与定位探针](001-native-preview-probe.md) | 验证真实页图、缩放/滚动、DPI、锚点、IME、原生文件对话框和关闭。 | 可立即启动，使用 AutoDown 085 会话。 | drafting |
| [002 源稿编辑与文件工作区](002-authoring-document-workspace.md) | `.ad` 文档生命周期、编辑和大纲、草稿恢复、方案持久化。 | 可并行启动文件与状态工作，原生联调接入 001 的结果。 | drafting |
| [003 排版会话接入与论文版式](003-publishing-session-and-presets.md) | 真实出版客户端、双栏/单栏方案、revision、来源、诊断与 PDF。 | 可立即启动，复用 AutoDown 085/086。 | drafting |
| [004 原生论文预览、诊断与 PDF 导出](004-native-paper-preview-and-export.md) | 把文件工作区、原生预览和真实排版接到一起，完成 AP-01～05。 | 001、002、003 后完成联验。 | drafting |

首批围绕 Windows 原生论文工作流推进。先执行 001，同时启动 002 的文件和状态层、003 的会话回放。阶段 2 的双版式并排对照、书籍、演示和报纸沿用路线中的后续阶段。

001～004 是 AutoPub 仓库内编号。下一可用编号为 005。上游缺口以复现证据交给对应仓库取号。
