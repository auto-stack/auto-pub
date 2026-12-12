---
plan_id: PLAN-001
status: reviewed
feature_name: native-preview-probe
author: [codex]
created_at: 2026-12-04
updated_at: 2026-12-10
plan_revision: 2
current_step: 5
total_steps: 5
depends_on: []
affects: [auto-pub]
---

# [PLAN-001] AutoUI 原生预览与定位探针

依据 [交付路线](../roadmap.md) 阶段 0 和 [设计](../design.md) §4–6，验证 AP-01、AP-03 中依赖原生宿主的能力。

执行结果与缺口见 [结果矩阵](evidence/001-results.md)。

## 界面设计图

- [UI-01 写作工作台](assets/多传感器融合论文工作台.png) 的右栏对应 T-02、T-03。以页码、适合宽度、连续滚动、白纸页及绿色页边标记为参考，验证使用真实页图时的缩放和锚点命中。
- [UI-03 排版诊断](assets/AutoPub%20双语论文排版诊断.png) 的旧版页提示说明回跳还需要识别正在显示的帧和修订。探针为整合提供帧身份与坐标证据，成品工作台由 [004](004-native-paper-preview-and-export.md) 整合，并在 [005](archived/005-native-ui-design-alignment.md) 按图复验。

## 目标与交付

在 Windows 上优先以 ACE AV、AGE 和 AutoUI 直连启动原生窗口，加载 AutoDown 的 `autodown/prototypes/publishing/samples/paper.ad`。从已交付的 AutoDown 085 预览会话获取真实页面与块锚点。交付可重复启动的探针、实际依赖版本、操作证据及原生接入结论，供 002 与 004 复用。探针可以直接复用原型会话，003 的应用适配层可并行开发。

## 工作项

- [x] T-01 核对 AutoUI/AGE 公开控件及会话依赖。记录 Windows、ACE、AutoUI、AutoDown、模板执行端、Typst 与字体的实际版本和启动方式。
- [x] T-02 在 AutoUI 原生窗口展示真实页图与分页状态，支持翻页、滚动及适合宽度/实际倍率切换。用同一页数据验证视口变化。
- [x] T-03 实测点击与键盘锚点回跳。优先验证图像事件，当前接口缺少局部坐标时验证覆盖在页图上的 AutoUI 锚点控件。两个路径均须携带绑定的页号、OccurrenceId 和帧/排版版本。
- [x] T-04 验证编辑器 IME 合成、提交及撤销重做，实测原生打开与保存对话框、取消与关闭。用临时副本验证打开路径及保存路径可由宿主交给应用。
- [x] T-05 写可复现的运行步骤、结果矩阵及失败证据，为 004 选定能实际使用的原生路径。新旧原生宿主有差异时记录已验版本和复验条件。

## 验收

| ID | 操作 | 通过条件 |
| --- | --- | --- |
| N-01 | 从原生窗口打开样稿，翻页、滚动和缩放。 | 页面来自当次 Typst 排版结果。缩放保持同一排版版本。 |
| N-02 | 在 Windows 100%、125%、150% DPI 下，各在原倍率和缩放滚动后命中一个已知锚点，再用键盘命中同一锚点。 | 记录页号、页内 pt 坐标或所用锚点的 pt 位置、目标 occurrence 及源范围。方法段与第二个位置不同的锚点均正确，迟到的旧帧事件被拒绝或只能进入该旧帧的只读源快照。 |
| N-03 | 回放编辑器 IME 合成和提交事件，验证撤销与重做。打开和保存对话框分别确认一次及取消一次。 | 合成中间状态保持正文，单次提交完整入稿，Ctrl+Z／Ctrl+Y 各移动一步；对话框确认返回正确路径，取消保持原状态。 |
| N-04 | 成功打开后关闭，排版期间再开关一次。 | 工作进程、会话和本次临时产物释放，重新打开可生成新页面。 |

如果实际原生路径无法达到定位、输入或文件选择要求，给 AutoUI/AGE 提交可复现缺口及复验条件，004 的对应原生联验保持待解。ACE 模板迁移、RQ 和新版 A2R 打包可按路线另行推进；探针可用 AutoDown 已验的旧版 AutoVM 模板执行端。

已交付探针使用 AutoUI Rust/Iced 窗口和旧版出版执行端。当前探针的 DPI、页图和定位证据供后续适配对照。AGE 探针与工作区独立验收。 [PLAN-006 ACE 出版](archived/006-ace-publishing-runtime.md) · [PLAN-007 AGE 工作区](archived/007-age-native-workspace.md)

2026-12-10，r2 将 N-03 的输入验收更新为编辑器事件契约。微软拼音移出支持范围。N-01、N-02、N-04 以及 N-03 的原生对话框沿用已通过的探针取证，N-03 的输入用例见 [PLAN-166 消费验收](evidence/ime-undo-166.md)。G-01 的程序化滚动继续由 AutoUI PLAN-167 跟踪，探针及应用沿用已验的 Windows 滚动路径。
