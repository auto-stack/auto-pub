---
plan_id: PLAN-002
status: archived
feature_name: authoring-document-workspace
author: [codex]
created_at: 2026-12-04
updated_at: 2026-12-23
plan_revision: 2
current_step: 5
total_steps: 5
depends_on: []
affects: [auto-pub]
---

# [PLAN-002] 源稿编辑与文件工作区

依据 [设计](../../design.md) §4–6，交付 AP-01，为 AP-02、AP-03 提供版式持久化、编辑快照与源稿选区操作。

## 界面设计图

- [UI-01 写作工作台](../assets/多传感器融合论文工作台.png) 的左栏是大纲和文件入口，中栏是带文件页签、行号和当前行的源稿编辑器，底栏显示保存状态。T-01、T-02、T-04 为这些视图提供文件名、脏状态、章节位置、编辑焦点和恢复状态。
- [UI-02 版式方案](../assets/多传感器融合论文版式对照.png) 的左栏为 T-03 提供方案列表和参数字段的参考。方案显式保存后应可重开，稿件仍由同一个文件工作区持有。控件布局由 [004](../004-native-paper-preview-and-export.md) 整合，并在 [005](005-native-ui-design-alignment.md) 按图复验。

## 目标与交付

为单份 `.ad` 建立 AutoPub 原生写作工作区。用可独立验证的文档状态处理源稿文本、磁盘版本、文件名、相对资源根、脏状态和恢复草稿。复用已有且能通过本计划验收的 AutoUI 编辑控件。布局显示由 004 接线，文件与状态逻辑可以和 001、003 并行开发，原生控件及对话框联调采用 001 的验证结果。

## 工作项

- [x] T-01 建立新建、打开、保存、另存、关闭的文件状态。保存使用原子替换，检查打开/上次保存时的文件版本，处理外部修改与写入失败。
- [x] T-02 接入 AutoUI 文本编辑、IME 提交、撤销/重做、查找、行号、AutoDown 专用语法高亮（`source.autodown`）和选区显示。建立章节大纲，复用 AutoDown 解析的真实标题及范围；首版至少能从大纲定位到源稿。
- [x] T-03 按设计建议采用可选的 `<稿名>.autopub.json` 保存方案，记录 schema 版本、当前选中方案、方案名称、模板 ID/版本和显式参数。默认提供学术论文和单栏报告。分开显示正文与方案的保存错误，损坏或不兼容的配置保持原文件并给可定位的提示。
- [x] T-04 将恢复草稿存入应用数据目录，区分草稿版本和已保存版本。外部冲突/恢复提供明确选择，取消保持当前编辑内容。
- [x] T-05 交付结构化编辑快照、已提交编辑事件和选区跳转。另存后按新路径解析相对资源，向 003/004 发出文件身份及根目录的变更。

## 验收

| ID | 操作 | 通过条件 |
| --- | --- | --- |
| E-01 | 打开中文样稿并验证大纲定位、保存和重开；回放编辑器 IME 合成、提交、撤销和重做。 | 源文件可由 AutoDown 读取，正文与最后一次成功保存一致，换行保持原样。每次 IME 提交可独立撤销和重做。 |
| E-02 | 把带相对图片的源稿另存到含不同同名图片的目录，再另存到无图片目录。 | 快照返回新根目录。原文件保持不变；缺失资源能由出版层归因到新根。 |
| E-03 | 外部改写或移走原文件，同时保留本地未保存修改，再尝试保存。 | 冲突可见，未确认时磁盘内容与编辑内容均保留；验证另存、取消和模拟写入失败。 |
| E-04 | 保存两套方案、切换并重开，再输入损坏的方案文件。 | 方案可恢复，切换前后 `.ad` 字节一致；损坏文件可见且可回到默认方案，保存需由用户明确发起。 |
| E-05 | 模拟异常退出后重开并分别试恢复与丢弃。 | 恢复稿与磁盘稿有明确区分，选择之前不会覆盖已保存正文。 |

如果现有 AutoUI 编辑控件有可复现缺口，明确交给 AutoUI 的接口、版本和测试，保留文档状态与测试的独立交付。

E-01～E-05 的文件与状态部分已通过。T-02 的界面接线和大纲定位有 004 原生证据。E-01 的 IME 事件回归通过，微软拼音移出支持范围。T-02 的 AutoDown 专用语法高亮已交付并复验（见下文复审记录）。 [002 结果](../evidence/002-results.md) · [PLAN-166 消费验收](../evidence/ime-undo-166.md)

## 复审记录

2026-12-23 · stage: work · PLAN-002 r2 · T-02 尾项完成，`current_step: 5/5`，execution_done，进入正式复审。AutoDown 语法在 AutoUI `e22e054fd5b5f3d03c009263013f635e0e094db5` 交付（`code_editor::core::highlight::tests` 6/6 pass），AutoPub 代码接入提交 `6c743b6e7770dc28161b4135a3e3d88bd6a13aa4`（本段所在的计划/证据提交只改文档与勾选，不改源码），新增单测 `app::tests::source_lang_uses_autodown_grammar` 墙钟 0.7215s（<10s），bin 单测 26/26、workspace 5/5、editor_ime 4/4 通过，原生 `source-syntax` 回放与截图通过（截图见 [002 结果](../evidence/002-results.md)）。E-01～E-05 验收条件原文未改，原验收证据继续有效。微软拼音仍按既有裁定移出支持范围。

2026-12-23 · stage: review · PLAN-002 r2 · review_scope: final · verdict: pass · E-01～E-05 与 T-01～T-05。冻结 `reviewed_commit=0aca0498591d014d939686fb7f3133fb98374a84`（源码同 `6c743b6e7770dc28161b4135a3e3d88bd6a13aa4`，后续复审提交只含本状态回执与正式复审文档，源码 diff 为空）。复审独立重跑预编译测试：新单测 1.0863s（<10s）、bin 26/26、workspace 5/5、editor_ime 4/4、上游语法反例单测 1.1405s 全部通过；链接与验收表原文核对通过。正式复审：[../reviews/002-authoring-document-workspace.md](../../reviews/002-authoring-document-workspace.md)。next: merge（在 011 之后按序线性合入并归档）。

2026-12-23 · stage: merge · PLAN-002 r2 · checkpoint: landed → archived。T-02 尾项 AutoDown 专用源码语法（AutoUI `source.autodown`）已随 011 之后按序 rebase 并以 `--ff-only` 合入 `main`：原提交映射 `6c743b6→6472b37`、`0aca049（复审 reviewed_commit）→adb225c`、`e675d6d（复审提交）→1d5a00d`，`range-diff` 三提交全 `=` 且 `crates/` tree 哈希 `58e2c42ab5f416fe0a583aea3d5a3dc76add9abd` 与复审冻结时逐字节一致。E-01～E-05 验收条件原文未变。计划移入归档并置 `status: archived`，见 [002 交付报告](../../reports/002-authoring-document-workspace.md) 与 [002 结果](../evidence/002-results.md)（含原生截图链接）。
