# PLAN-009 r1 · 正文彩色高亮与块编辑工具复审

2026-12-13 · review_scope: final · verdict: pass。实施会话 Codex 在提交冻结后复查，无另行指定评审人。原计划 git 对象 1f360b52a81533a328ac493cfe133d8b58a443f0，执行仅改任务状态和 §9。以下均在 `C:/Users/zhaop/.codex/worktrees/pub-009` 下。三仓复查时干净。

| 仓库与分支 | 基线 | reviewed_commit |
| --- | --- | --- |
| auto-pub · codex/pub-009-color-and-block-tools | 1a2cb98120a8a5af45c38d8eec15ab0cdbca851d | db4999a34680fbefbb2a0095798bd99b109adf3c |
| auto-ui · codex/pub-009-native-palette | 6f36112b | f70c5c05ce55d8a5190d4fd1079e7b134a0ff7d1 |
| auto-down · codex/pub-009-inline-palette | 84f67df | 7e831c265ae3a7e688079d8278e2154501a33488，另见 089 文档提交 8779427 |

## 复验

本轮使用同一份预生成测试程序，检查输入、差异、宿主语法与文件散列 0.5617116 秒，含复跑合计 2.6727701 秒。无新增测试，4 项通过，21 项未选。按进程计，含清理，发现与清理未另计。下面简称对应[完整用例记录](../plans/evidence/009-results.md)。

- AC-01 复跑 palette_fixture 0.5495618 秒、palette_keyboard 0.4905976 秒。核对真实色样第二处重复文本、独立清除、撤销重做、链接、保存再读。检查 AGE 输入分派、Ctrl+Shift+H 和选区保留。实际 AGE 125% 回放复用 3.992049 秒，逐项核对脚本事件、截图与文件内容。截图色值经过合成，控件与 PDF 独立验证。
- AC-02 palette_rejects 0.4802345 秒、slash_keyboard 0.4788678 秒。反例跨段和围栏无部分修改。四种键盘命令经真实解析还原，取消和撤销恢复。配套原生控件 6/6 的结果复用。检查 palette.rs 和 AutoUI core.rs 的范围、文本一致性和样式刷新。
- AC-03 复核模板参数传播与缓存、单双色样、黑白的下划线与浅灰映射。复用相同宿主的 8/8 会话回归，146.3371292 秒，双栏、单栏和 6 种颜色的 PDF 实测、工具与未通过尝试均见记录。当前两种方案使用同一 academic 模板。HTML 联验由 010 负责。

SD-01 允许发布 docs/specs/native-paper-workspace.md 的「正文彩色高亮与块编辑工具」。supersedes_spec_components 仅该路径，new_spec_components 和 touched_goals 均为空。设计 §7.2、路线 009、两份 README 和验证记录按提交发布。等待 008、AutoDown 089 和配套 AutoUI 依次合入，交付前对集成后的实际依赖做统一 Rust 回归。
