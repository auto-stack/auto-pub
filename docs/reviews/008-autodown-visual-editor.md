# PLAN-008 r1 · AutoDown 可视化编辑与源码切换复审

2026-12-13，review_scope: final，verdict: pass。Codex 在实施会话内冻结提交后复查，没有另行指定评审人。此结论不表示另一位评审人员签字，也不代替合入前统一回归。

## 审查基线

- [计划](../plans/archived/008-autodown-visual-editor.md)原始对象 `7718b26f8be5bc1c9bc7367a85ea0a77c72f441e`。执行只变更状态、任务勾选和 §9 回执。AutoPub `codex/pub-008-autodown-visual-editor` 由 `5db804e90e1055eb9a51e614c2d1d66271a819fc` 开始，reviewed_commit 为 `355026599a279cbfcb5fe129e56633b98446c31d`。
- `C:/Users/zhaop/.codex/worktrees/pub-008/` 下 auto-pub 与 auto-ui 两棵工作树均干净。AutoUI `codex/pub-008-native-selection` 从 7eaa00c2 到 `6f36112bab3adf7a1cac39f892dfc4eec84ff4d4`。diff 限于 autodown_editor/core.rs。水平 Shift 移动建立缓冲区选区，接口按 UTF-8 边界校验位置，叶序独立于缓冲区编号。定位清理拖拽和多击状态，不触发合成点击。未修改 AutoDown 或 AutoLang。上游版本和 ACE 工具见[实测证据](../plans/evidence/008-results.md)。

## 结论与反例

| 条件 | 操作和断言 |
| --- | --- |
| AC-01 | 复核 app_view.rs 控件入口、age_host.rs 事件及 visual_tests.rs。实际 AGE 预编辑不能切换，组合提交修订只增加一次，跨模式撤销重做恢复。标题、列表、加粗、中文、emoji、粘贴和跨块选区分层覆盖。复用同代码 window-11、12 的真实窗口输入和重开，4.0267354、3.207298 秒。未实测系统输入法候选窗。 |
| AC-02 | 复跑 CRLF 磁盘文件切换三次，逐字节核对，局部改动、跨模式撤销重做、保存重读和旧代次通知。重复段落的第二处能独立加粗，隐藏链接和跨标记同字不猜写，连续同样式可改。 |
| AC-03 | 复跑 paper.ad 的源稿散列校验与两种 AGE 编辑模式的大纲、搜索、诊断、Ctrl+B、Ctrl+G，均返回目标方法段。锚点来自真实排版，定位诊断为注入。核查 preview.rs 的 pending_text、awaiting_edit 和迟到 PDF 判定，复用现有预览 12/12 和会话 8/8（170.9205961 秒）验证旧页、失败、恢复、PDF 身份和释放。测试没有触发 Cargo 构建。 |

复查沿用开发配置预生成的二进制，无新用例。逐个 `--exact` 运行 6/6 通过，15 项未选。含输入核对墙钟 5.8394811 秒，其中 27 个源码、测试与样稿文件和上游 core.rs 散列核对 1.9325695 秒。按实测顺序 paper_navigation 1.3612192、never_use_a_hidden_destination 0.0182534、repeated_characters 0.0164328、hidden_target 0.7523362、mode_switch 0.7082158、native_shift_selection 0.8577481 秒，含进程启停与清理，发现和清理未分计。完整名称及开发期准备、失败与修复见实测证据。两仓 diff --check、Node 语法和增量链接检查 1.0898018 秒。独立工作树无 AutoDown 兄弟目录，按主检出相对链接复核 demo/e2e 通过，0.3537597 秒。

## 冻结文档与合入条件

SD-01 批准 `docs/specs/native-paper-workspace.md` 的双模式章节，supersedes_spec_components 仅该路径，new_spec_components 和 touched_goals 为空。设计 §7.1、路线 008、两份 README 与实测记录按 reviewed_commit 发布。平台限 Windows AGE，未扩展到彩色、博客、批注或 Linux 验收。

交付前同基线完成 Rust 统一回归并确认上游原生接口先落地。日常验证用 test/dev，未制作 release 包。03:51～04:39 有其他仓编译，等待与测试独立。合入时需重新核对上游变更、实际链接和归档状态。
