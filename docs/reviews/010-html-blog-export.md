# PLAN-010 r1 · 网页出版复审

2026-12-13 · review_scope: final · verdict: pass。实施会话 Codex 冻结后复查，未指定独立评审人。计划 git 对象 1398ae5fa239a2f595536ea0fe6ed2f11689f728。执行状态和 §9 在主检出单写。复查时两个工作树均干净，位于 `C:/Users/zhaop/.codex/worktrees/pub-010`。

| 仓库与分支 | 基线 | reviewed_commit |
| --- | --- | --- |
| auto-pub · codex/pub-010-html-blog-export | faba6a7e44c92b0350438c32cdc2ba34b8f0b275 | a2dec5b4cdea4e9d57a69f93c07c22e819526dc4 |
| auto-down · codex/pub-010-static-html | 877942795a1dbf2d7f8d773a78cc88c558980e20 | e26c895687ef12af62fa17840ba57c9bb0224e58 |

开发与手工证据、失败轮次、准备及复现命令见[记录](../plans/evidence/010-results.md)。复用同一解析器、AutoUI f70c5c05、0.1372368 秒准备和 6.4144346 秒最终开发构建。以下墙钟含发现与清理，均无跳过。

- AC-01，追踪源行、转义、标题去重、MathML、脚注回链、配色和三套模板。复跑 web-export.test.mjs 3/3，0.1775788 秒，单项 0.0333928、0.0113047、0.034955。缺失图片及不支持的 Mermaid 定位，无部分产物。
- AC-02，复跑 check-web-layout.mjs，离线 Chromium 8/8 共 1.3783974 秒。375 / 1280 的滚动宽度与视口一致，目录布局切换、独立代码滚动、相对图、蓝字黄底、标题和脚注有效。核对 window-03 画面、原生记录与工作树中生成规则，复用 AGE 3.193255 秒。未验证系统默认浏览器关联。
- AC-03，检查 web.rs 投票、工作进程二次构建及目标内容验证。另起真实 Node CLI 进程，首次投票取消、正常提交、覆盖前否决三个断言路径 1/1 共 0.2232885 秒。原包内容未改。复用独立 PDF 会话往返，两次均相同。自动化导出与临时包替换不承诺断电恢复，已入规范。

SD-01 允许发布 native-paper-workspace.md 的网页章节、设计 §7、路线和两份 README。supersedes_spec_components 仅上述规范，new_spec_components 与 touched_goals 为空。上游 publishing.md §30 同步发布。依赖 009、AutoDown 089 与 010 共享渲染器。真实批注隔离交 012。统一 Rust 回归由 merge 在机器空闲后执行。
