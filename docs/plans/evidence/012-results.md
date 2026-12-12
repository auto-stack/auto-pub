# PLAN-012 r1 · 私人笔记与可变稿件

2026-12-13，Windows x64，开发与测试配置。基线 AutoPub d975c7c、AutoDown e26c895、AutoUI f70c5c05。原生与浏览器沿用 010 的依赖。工作树 `C:/Users/zhaop/.codex/worktrees/pub-012/auto-pub`，输出 `D:/autostack/plan-artifacts/plan-012/autopub`。本次在 010 上独立验证，未引入 011 未通过的长稿改动。

## T-01 来源和身份

[AutoNotes 的来源快照](../../../../auto-notes/docs/specs/notes/featurepack-service-and-editor.md)规定受管书目身份、内容散列和不可变 locator。[Reader](../../../../auto-reader/docs/specs/reader/notes-featurepack-host.md) 返回时依赖书库复核。AutoPub 的 anchors.rs 对应一次显示结果，008 的 LeafMap 可将当前可视选区映射到稿源 UTF-8 字节。文件读取和另存沿用 doc.rs 的换行归一化。用 `node` 读取[重复句样稿](../../../tests/fixtures/annotations.ad)，0.0475566 秒。SHA-256 407dcab630da1ccb267ae1cad18620cf2bbb5afb36585c02ff2a6e7010d64006。两句分别从字节 105 和 188 开始。

### 给 Notes 的扩展样例

建议支持可变稿件来源与书籍来源并列。下面仅描述字段和样例。当前落盘使用本地结构，尚未发布跨应用协议。

| 信息 | 样例 | 规则 |
| --- | --- | --- |
| 来源类型 | AutoPub 本地稿件 | 不伪造 book_id。文件路径的散列只在本机有意义。 |
| 保存身份 | 规范路径摘要 + 已存正文 SHA-256 | 同名替换分开存储。另存开启目标稿件自己的记录。 |
| 锚点 | 第二个“风速保持稳定。”，UTF-8 范围 [188,209) | 保存原摘录、行内左右文各最多 32 字及正文版本。界面可跨样式显示，定位不以页码为依据。 |
| 迁移 | 前插新段，交换两个观测段 | 逐次映射未改变的区间或复核上下文唯一候选。相同上下文、删除或改写后保留摘录，允许主动重连，撤销可核对旧版本。 |
| 记录 | 递增编号、种类、内容、解决状态 | 整稿笔记无需锚点。当前版本单用户、本机明文，未加密或联网。 |

## T-02 离线持久化与反例

先运行 `cargo test --no-run --locked --offline --test annotations -j 2`，准备 41.0769794 秒。再按 `--list` 发现的四项各自 `--exact`，包含进程退出和临时目录清理。4/4，无跳过。首次发现未单计。

| 测试 | 墙钟秒 | 核对 |
| --- | --- | --- |
| offline_create_edit_filter_resolve_reopen_and_remove | 0.0372498 | 稳定编号、整稿笔记、批注、整段标记、编辑、删除、解决、筛选和重开。拒绝切开 UTF-8 字符。 |
| remap_movement_rewrite_delete_undo_ambiguous_and_reconnect | 0.0135634 | 插段、移动、改写、删除、同文歧义、撤销、手工重连后落盘再读。 |
| same_name_replacement_and_save_as_are_separate | 0.0230047 | 相同正文另存到新路径及同一路径替换为另一份稿件均不自动附着旧笔记。 |
| write_failure_retries_conflicts_preserve_disk_and_corruption_recovers_backup | 0.0352879 | 目录写入受阻后保留内存修改，可重试。旧窗口写入冲突不覆盖磁盘，主文件损坏可回到上一个有效备份。 |

## T-03 原生工作区、撤销和出版隔离

实施 0fc63d5。与 010 相同，隔离副本仅重定向本地 Cargo 依赖，Windows AGE 使用开发配置。执行 `cargo build --locked --offline --bin auto-pub -j 2`，再单独运行 `auto-pub --auto --stage notes --out <全新目录>`，以 events.jsonl 的 notes.roundtrip.pass 为准。脚本使用原生应用消息和控件，未覆盖鼠标逐点操作。

| 轮次 | 准备秒 | 执行秒 | 结果 |
| --- | --- | --- | --- |
| window-01 | 416.4881976 | 4.6234275 | 重复句重开通过，保留基准画面。 |
| window-02 | 24.2963381 | 3.2526455 | 加入整行混合样式后，脚本错误地要求折叠光标具有非空选区。进程正常退出但事件失败。 |
| window-03 | 5.7346048 | 4.2426154 | 核对折叠光标、两处标记与删除后仅剩一处。解决、重开、改写批注、切回第一句、重开文档、定位第二句、删除整稿笔记。正文不变，改笔记期间排版修订保持 2。 |

`cargo test --no-run --bin auto-pub --locked --offline -j 2` 准备 14.773136 秒。再用预编译文件列出可视化与样式组，逐项 --exact，19/19。选区边界例增加包含中文、表情和隐藏加粗符号的可见片段断言。发现未单计。以下各项含进程退出，单位秒。

```text
app::app_view::style_tests::view_style_classes_are_known elapsed=0.0139039 exit=0
app::visual::source_edit::tests::grouped_commit_undo_redo_across_modes elapsed=0.0107914 exit=0
app::visual::source_edit::tests::hidden_or_ambiguous_text_is_not_replaced elapsed=0.012485 exit=0
app::visual::source_edit::tests::never_use_a_hidden_destination_as_visible_context elapsed=0.0131857 exit=0
app::visual::source_edit::tests::preserve_markup_around_chinese_insertion elapsed=0.0135649 exit=0
app::visual::source_edit::tests::real_autodown_positions_keep_utf8_and_hidden_prefixes_distinct elapsed=0.0125987 exit=0
app::visual::source_edit::tests::repeated_characters_across_a_hidden_mark_do_not_guess_the_edit elapsed=0.0114599 exit=0
app::visual::source_edit::tests::selection_and_insertion_respect_adjacent_mark_boundaries elapsed=0.0110678 exit=0
app::visual::tests::hidden_target_opens_source_and_places_the_first_cursor elapsed=0.4857976 exit=0
app::visual::tests::jump_moves_the_editing_caret_after_unicode_and_middle_split elapsed=0.4918174 exit=0
app::visual::tests::mode_switch_preserves_extensions_and_rejects_old_updates elapsed=0.5187129 exit=0
app::visual::tests::native_ime_paste_and_selection elapsed=0.5211925 exit=0
app::visual::tests::native_shift_selection_formats_only_the_focused_occurrence elapsed=0.6597903 exit=0
app::visual::tests::new_manuscript_uses_native_heading_and_list_rules elapsed=0.7368154 exit=0
app::visual::tests::palette_fixture_edits_middle_run_and_keeps_code_language_separate elapsed=0.775935 exit=0
app::visual::tests::palette_keyboard_and_native_selection_survive_history_and_reopen elapsed=0.5259519 exit=0
app::visual::tests::palette_rejects_cross_block_and_fence_without_partial_edits elapsed=0.497887 exit=0
app::visual::tests::slash_keyboard_inserts_four_block_kinds_and_undo_cancels_each elapsed=0.6136926 exit=0
app::visual::tests::visual_is_the_default_and_source_is_one_switch_away elapsed=1.0224657 exit=0
```

### V-03 交付物对照

指定 010 的 Python、KaTeX、AutoDown 和 006 留存 debug ACE。先执行 `node tools/check-notes-publication.mjs <新目录>`，随后 `node tools/check-notes-publication.mjs <同目录> <window-03>`。每次独立创建并关闭会话，含 PDFium 3 倍像素、文本和文件核对。首次基线与 window-01 分别 7.9520615、6.1888762 秒。误复用旧目录失败 11.3860925 秒，网页包触发覆盖保护。工具现先独占输出目录，重复路径 0.0761005 秒拒绝，无需启动排版。全新 isolation2 前后分别 8.1500851、7.6481477 秒，均通过。

- 检查落盘批注正文与第二处字节 188、私人高亮、输入正文、排版清单、PDF 原始字节及提取文本、网页包各文件。两次文本相同，均为 2 页，含两句和公开脚注。公开绿色 50、黄色 2389 像素，私人粉色 0，未检出私人哨兵。
- 两次 PDF 摘要 8aa1bee81bc04c62aecbd7df7d64f1c347512fd5f81a1f2e0b0ed1d49a2e4194 和 5f2bcc06f6a155a9d23107ea8605355555fab06f33d0e3dc1e43b50c7e13a586 各自与本次显示一致，跨会话不要求字节相同。技术文章包摘要均为 25c8f049c21e2adf2725ca323e4ee5fd4058f9b238478c4917466cb323be95b9。
- 样稿、原生日志、notes.png 与导出文件位于上述输出路径。仅测试合成笔记。未验证 Linux、macOS、生产安装包、多人同步或强制退出后的未提交编辑。私人记录明文，仅适合本机个人场景。
