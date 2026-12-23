# AutoPub 界面参考图索引

五张图覆盖写作、版式、诊断和导出四个场景，UI-04 有两个版本。稿件正文、语法、页数和版本号以 AutoDown 样稿和实际出版会话为准。界面采用 AutoUI 原生控件和主题，参考米白工作区、暖灰画布、白纸页和墨绿色主操作。相关约定见 [产品与界面设计](design.md) 和 [交付路线](roadmap.md)。

| 图稿 | 设计要点 | 实施计划 |
| --- | --- | --- |
| [UI-01 写作工作台](plans/assets/多传感器融合论文工作台.png) | 顶栏切换写作和版式。左栏大纲与文件，中栏带行号的源稿，右栏可滚动分页。页码、倍率靠近预览，正文选中状态与绿色页边标记联动，保存状态与排版修订可分别辨认。 | [001](plans/001-native-preview-probe.md)、[002](plans/archived/002-authoring-document-workspace.md)、[004](plans/004-native-paper-preview-and-export.md) |
| [UI-02 版式方案对照](plans/assets/多传感器融合论文版式对照.png) | 左侧是当前方案和参数，右侧通过实际分页体现栏结构区别。首版提供单预览切换。相同倍率下并排对照两套方案及同源块同步定位归阶段 2。 | [002](plans/archived/002-authoring-document-workspace.md)、[003](plans/archived/003-publishing-session-and-presets.md)、[004](plans/004-native-paper-preview-and-export.md) |
| [UI-03 排版诊断](plans/assets/AutoPub%20双语论文排版诊断.png) | 当前版的失败状态在顶层可见，预览顶部提示旧版编号。编辑区下方的抽屉按级别、问题、位置和动作呈现诊断，排版失败时导出禁用。 | [001](plans/001-native-preview-probe.md)、[004](plans/004-native-paper-preview-and-export.md) |
| [UI-04a 多传感器融合论文导出](plans/assets/多传感器融合论文导出.png) | 导出主参考。工作台上方的居中弹窗左侧核对方案、版本、页数、文件位置及出版检查，右侧预览真实页面，底部确认保存。 | [004](plans/004-native-paper-preview-and-export.md) |
| [UI-04b 学术论文 PDF 导出窗口](plans/assets/AutoPub%20学术论文%20PDF%20导出窗口.png) | 与 UI-04a 是同一个导出流程。参考更清楚的字段分组、缩略图分栏和底部操作区，工作台外壳以 UI-01 为准。 | [004](plans/004-native-paper-preview-and-export.md) |

[005 原生界面按图改造](plans/archived/005-native-ui-design-alignment.md) 将图稿与当前实现逐项对照，规定阶段 1 的改造范围和原生截图验收。
