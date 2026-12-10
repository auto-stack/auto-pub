# AutoPub PLAN-005 r2 复审

2026-12-10，同会话复审。工作树为 `D:/autostack/.wt/ui-168/auto-pub`，分支为 `plan/005-native-ui-design-alignment`。主分支与远端基线均为 `e4296174b6436ce151a737bb68acb018ffe15b8d`。

- `review_scope: final`，`outcome: blocked`。待桌面解锁后，在 005 原生工作区实测 125% 和 150%。
- 当前实现提交 `6ef77f5d3ef488bc16e379d31531ef6943764f13`。AutoUI 选区实现为 `b193c0afa9b3b446f527d66625b457b55808be7b`，已合入 AutoUI 本地 `master`。AutoLang 为 `db9d8718e4`。
- 规范增量位于 [原生论文工作区](../specs/native-paper-workspace.md)，候选 Git blob 为 `4cc2a0cf973707a7a33b51900bf5fc2ac5e6be26`。

## 发现与修复验证

| 项 | 实现修复与证据 |
| --- | --- |
| AC-01 / V-01 分隔线 | 005 旧实现只有窗宽断点，没有可拖分隔线。新增真实拖动。第一次 100% 回放复现了拖动后折叠导航没有分配给编辑栏的回归。按可用宽度比例保存分隔线位置后，100% 回放 14 项通过。 |
| AC-01 / V-05 选区 | 原实现用光标和首行查找模式代替范围。接入 AutoUI PLAN-168 的真实区间后，源选区按 UTF-8 端点绑定页面出现，完整源区标记与查找独立。第一次原生消息投递只有正向选区形成，测试接入同一编辑器按键处理器重放两种方向，七项通过。 |
| AC-04 / V-04 导出 | 新增初始焦点、Tab 循环与资源校验。原生 12 项包括 Enter 进入原生保存、关闭和取消、目标散列及资源失效拒写。 |
| 会话兼容性 | AutoMan 退役旧执行端后的二进制复现 `ace.engine/legacy-retired`；当前样稿走 ACE 路径时返回模板语法诊断。用历史受支持的 `dc6edc48` 构建并重跑，Windows 和 WSL 均为 6/6。 |
| Rust 工作区 | 29 项通过，1 项忽略。忽略的是已有的输入法提交撤销用例 `ime_commit_should_be_undoable`，由 AutoUI PLAN-166 跟踪。 |

实际测试时间与执行环境见 [005 结果](../plans/evidence/005-results.md)；旧的 IME、长稿性能和 Linux 桌面启动缺口由原计划和上游跟踪。
