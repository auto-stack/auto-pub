# AutoPub PLAN-005 r2 交付报告

2026-12-10 已快进合入 `main`，交付提交为 `becb51d7d691ab67483db2f426e491152b4d378c`，受审实现为 `6ef77f5d3ef488bc16e379d31531ef6943764f13`。六项任务全部完成。 [归档计划](../plans/archived/005-native-ui-design-alignment.md) · [终审记录](../reviews/005-native-ui-design-alignment.md)

写作工作台、版式区、诊断抽屉和 PDF 导出弹窗按参考图完成改造。写作区支持拖动栏宽、窄窗切换和源稿选区与预览块双向高亮。导出按当前修订核对 PDF 与资源，支持键盘导航，拒绝过期产物和失效资源。 [原生论文工作区规范](../specs/native-paper-workspace.md)

## 验收

| 范围 | 结果 | 实测墙钟 |
| --- | --- | --- |
| Windows 原生 V-01，100%（96 DPI） | 14/14 | 44.057 s |
| Windows 原生 V-01，125%（120 DPI） | 14/14 | 45.032 s |
| Windows 原生 V-01，150%（144 DPI） | 14/14 | 43.381 s |
| Windows 原生 V-02／V-03／V-04／V-05 | 7／9／12／7 项通过 | 分别 48.171／36.884／74.895／49.125 s |
| Rust 工作区 dev／release | 各 29 项通过，1 项已知用例忽略 | 分别准备 9.618／561.237 s，分目标用时见验收证据 |
| Windows／WSL 出版会话 | 各 6/6 | 分别 55.002／39.94 s |

125% 和 150% 由 Windows 显示设置切换，应用实测 120 和 144 DPI。测试后已确认系统缩放恢复至 175%。测试准备、执行口径、截图、事件与 PDF 散列均已留档。 [验收证据](../plans/evidence/005-results.md)

## 构建依赖与已知限制

- 构建使用包含 AutoUI PLAN-168 的同级源码。该依赖已合入 AutoUI 本地 `master`，受审实现为 `b193c0af`。当前 AutoUI 远端 `master` 尚未包含这一提交。
- 当前样稿的验证依赖支持旧模板路径的 AutoMan `dc6edc48`。G-01 的程序化滚动、G-02 的中文输入法撤销、G-03 的长稿性能均已有上游计划。真实 Linux 桌面启动仍待验证。 [上游跟踪](../plans/evidence/upstream-gaps.md)

## 归档清理

归档提交 `9c9277d` 核对了 96 条仓库相对链接。临时 005 工作树、同组 AutoUI 验证工作树和本轮取证暂存目录已通过路径检查并清理。AutoPub 出版维护暂留已准备的旧执行端 `D:/autostack/.wt/pub-005-legacy`，供模板兼容性回归，在 ACE 路径用相同样稿通过会话和 PDF 回放后释放。
