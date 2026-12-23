# PLAN-002 交付报告 · 源稿编辑与文件工作区

2026-12-23 · 状态：已交付（合入并归档）。Plan r2（归档：`../plans/archived/002-authoring-document-workspace.md`），正式复审：[../reviews/002-authoring-document-workspace.md](../reviews/002-authoring-document-workspace.md)，规范/设计说明：`docs/design.md` §4 与 `docs/specs/native-paper-workspace.md` 双模式章节（源码着色交接口径）。原验收与尾项记录：[002 结果](../plans/evidence/002-results.md)。

## 交付范围

- 文件生命周期（新建/打开/原子保存/另存/外部冲突/草稿恢复/方案 `<稿名>.autopub.json` 持久化）与 E-01～E-05 在既有交付与后续回归中持续通过；IME 合成/提交/撤销/重做事件回归通过（微软拼音按既有裁定移出支持范围）。
- 本次收口原 T-02 唯一尾项：源码编辑器由 Markdown 近似着色切换为 AutoUI 注册的 AutoDown 专用语法 `source.autodown`（`.ad`）。上游定义落在 AutoUI `master`（提交 `e22e054fd5b5f3d03c009263013f635e0e094db5`，`codex/autopub-002-syntax` 经 `--ff-only` 合入），覆盖标题、frontmatter 键、块锚点、调色板限定符与 `==` 高亮、公式、`$callout` 指令、引文、脚注、双链及基本列表/引用/代码/粗体标记。AutoPub 以 `SOURCE_EDITOR_LANG = "autodown"` 接入。选区与页面块双向高亮沿用 008 已验机制。
- 复审基线与提交：`reviewed_commit = 0aca0498591d014d939686fb7f3133fb98374a84`，复审文档提交 `e675d6d`（纯文档后代），重基到最终 main 时以 `range-diff` 核对补丁等价且源码未变。

## 验证摘要

- 最终 main 统一 Rust 回归 dev/test：bin/库与集成测试合计 63/63 pass（详见下表分组），`tests/session.test.mjs` 8/8 pass，`tests/web-export.test.mjs` 3/3 pass。
- 002 新增日常单测 `app::tests::source_lang_uses_autodown_grammar` 在复审独立 `--exact` 进程墙钟约 1.09s（原测 0.72s）<10s 门；上游 AutoUI `code_editor::core::highlight::tests` 6/6 pass（最大单案 1.154s）。
- 原生 AGE 回放 `--stage source-syntax`：`lang=autodown`、`coloredRuns=4`、`pass=true`、退出码 0、`releasedTargets=0`，原生截图 `docs/plans/evidence/002/source-syntax-autodown.png` 经目视核对锚点/公式/标题标记着色正确。

## 剩余限制

- 源码语法着色不改变正文标记，也不写入颜色 span 到 `.ad`；未验证微软拼音、候选窗、其他操作系统与安装包分发。
