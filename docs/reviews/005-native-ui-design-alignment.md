# AutoPub PLAN-005 r2 复审

2026-12-10，同会话复审。工作树为 `D:/autostack/.wt/ui-168/auto-pub`，分支为 `plan/005-native-ui-design-alignment`。主分支与远端基线均为 `e4296174b6436ce151a737bb68acb018ffe15b8d`。

- `review_scope: final`，`outcome: pass`。AC-01～AC-05 通过，V-01～V-05 共 77 项检查通过，其中 V-01 在三档 DPI 下各 14 项。release 工作区回归通过。
- 当前实现提交 `6ef77f5d3ef488bc16e379d31531ef6943764f13`。AutoUI 选区实现 `b193c0afa9b3b446f527d66625b457b55808be7b` 与受验的 `8bfd300b` 在构建源码上相同，均已合入 AutoUI 本地 `master`。AutoLang 为 `db9d8718e4`，AutoDown 为 `8742af2`，AutoWeb 为 `589326f`。运行模板的 AutoMan 为 `dc6edc48`。
- 规范增量位于 [原生论文工作区](../specs/native-paper-workspace.md)，候选 Git blob 为 `4cc2a0cf973707a7a33b51900bf5fc2ac5e6be26`。

## 发现与修复验证

| 项 | 实现修复与证据 |
| --- | --- |
| AC-01 / V-01 分隔线 | 原界面只有窗宽断点，现已接入可拖动分隔线。100% 回放发现拖动后折叠导航时编辑栏宽度异常。按比例分配可用宽度后，100%、125%、150% 各通过 14 项。125% 和 150% 分别测得窗口 DPI 为 120 和 144，已逐档核对宽窗、窄窗和定位截图。测试后已确认系统缩放为 175%。 |
| AC-01 / V-05 选区 | 原实现用光标和首行查找模式代替范围。接入 AutoUI PLAN-168 的真实区间后，源选区按 UTF-8 端点绑定页面出现，完整源区标记与查找独立。第一次原生消息投递只有正向选区形成，测试接入同一编辑器按键处理器重放两种方向，七项通过。 |
| AC-02 / V-02 版式 | 7 项通过。同稿切换双栏和单栏，保存方案并重开后保持。 |
| AC-03 / V-03 诊断 | 9 项通过。检查当前诊断、旧页标识、迟到应答和修复后的恢复。 |
| AC-04 / V-04 导出 | 新增初始焦点、Tab 循环与资源校验。原生 12 项包括 Enter 进入原生保存、关闭和取消、目标散列及资源失效拒写。 |
| 会话兼容性 | AutoMan 退役旧执行端后的二进制复现 `ace.engine/legacy-retired`；当前样稿走 ACE 路径时返回模板语法诊断。用历史受支持的 `dc6edc48` 构建并重跑，Windows 和 WSL 均为 6/6。 |
| Rust 工作区 | dev 和 release 各 29 项通过、1 项忽略。忽略的是已有的输入法提交撤销用例 `ime_commit_should_be_undoable`，由 AutoUI PLAN-166 跟踪。 |

实际测试时间与执行环境见 [005 结果](../plans/evidence/005-results.md)；旧的 IME、长稿性能和 Linux 桌面启动缺口由原计划和上游跟踪。

归档与交付范围见 [计划归档](../plans/archived/005-native-ui-design-alignment.md) 和 [交付报告](../reports/005-native-ui-design-alignment.md)。
