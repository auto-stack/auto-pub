# PLAN-009 · 正文调色板与块命令

2026-12-13，Windows x64。应用分支 codex/pub-009-color-and-block-tools 从 008 的复审文档提交 1a2cb98 开始。使用 `C:/Users/zhaop/.codex/worktrees/pub-009` 中的三仓代码。编译和回放分开执行，Rust 用 test/dev 增量和已准备的二进制。保留 008 的缓存，009 用单独的源码、清单、窗口和日志目录。单例时长含进程启停和清理，除表内说明外发现、清理和各组墙钟未分计。

## 共享格式和出版

AutoDown 089 的 3b45796、7e831c2 提供行内属性、模板和 Typst 输出。原始 84f67df 只有属性槽，不能直接读回颜色。两端的生成、编译失败与修复在上游计划 §9。以同一份 Auto 源码生成 Rust 和 TypeScript，普通稿源不增加任何标记或 doc-wire 字段。代码着色和私有笔记不使用这些属性。

| 测试与输入 | 准备秒 | 实测与结果 |
| --- | --- | --- |
| autodown-core `cargo test --no-run --test inline_palette`，逐例 --exact | 1.2212024 | 2/2，未知标记与代码字面量 0.1010319，中文、emoji、链接、强调及三色独立清除往返 0.2059699 秒 |
| engine `node --test scripts/inline-palette.test.mjs` | 公开解析器 esbuild 0.1767725 | 2/2，整组 0.1887557 秒，含两个语义相同的对照 |
| publishing `node --test scripts/inline-palette.test.mjs` | 复用解析器 | 2/2，整组 0.3034617 秒，检查重复段落、色样之间全角空格、黑白说明及不受信任色值 |
| TypeScript 公共入口 `tsc --noEmit --skipLibCheck --target es2022 --module ESNext --moduleResolution Bundler src/parser.ts` | 无额外准备 | 0.5476946 秒通过 |

### PDF 实物核对

样稿 [color.ad](../../../tests/fixtures/color.ad)，SHA-256 `5f3520cd082416f40473ab6078408c6eef59ae5b0be31fee9bcb0de759e8d024`。使用 tests/harness.mjs 的 start、open、settled、pdf、close，工作树 publishing、006 留存 AutoMan debug e7f219c-dirty、主检出 .tools/venv 的 Python。分别以 academic 的两种版式导出。首次双栏 16.319902 秒失败。段落有独立全角空格，原有 IR 校验按空文本拒绝。修复只允许颜色边界的非空间隔串，重验同一文件和路径。

| 参数 | 实测秒 | 页数 | 当次 PDF SHA-256 |
| --- | --- | --- | --- |
| columns=2，colorMode=color | 8.3159241 | 2 | 43fc3450ebda38ca6f67d3b4de088a0c272bfbdc9058acaed912033852dcbce1 |
| columns=1，colorMode=mono | 6.4179693 | 2 | 26288f10a19e1c6ed0f59cef19016b806a236eb7abea5b7ced4a7e740a347086 |

PDFium 将每页放大 3 倍，提取文本和精确 RGB 像素，合计 0.317788 秒。第 2 页依次有红绿蓝文字 158、262、177 像素，黄粉蓝背景 7384、6104、3425 像素。黑白版本对应 6 项均为零，浅灰 #E5E5E5 为 16679 像素，收到 I_INLINE_PALETTE_MONO。仅转换正文配色，模板其他颜色与图像不受影响。两份均提取到“相同文字”三次、中文、emoji、研究方法和链接。现有外部链接与普通强调平铺仍有 W_LINK_EXTERNAL_FLATTENED、W_INLINE_MARKS_FLATTENED。HTML 留给 010。

## 原生绘制与输入

AutoUI f70c5c05，使用 `cargo test --no-run --lib --features autodown,age-renderqueue --offline -j 2` 准备 156.7798878 秒。选取 `ui::autodown_editor::core::tests` 下 6 项，6/6。palette_runs_and_fills_follow_exact_live_text 0.5709946 秒，检查颜色和底纹的精确值、拒绝迟到样式、重读后焦点与光标位置。其余 slash_nav_cycle、slash_ops_kind_migration、slash_ops_wrap_family、slash_query_filter、styled_runs_expire 依次 0.6490025、0.5882854、0.5814753、0.5786905、0.5757234 秒。

AutoPub `cargo test --no-run --bin auto-pub --locked --offline -j 2` 两轮准备 52.6258107 与 5.6044799 秒。各选 5 项，19 项未选。下表为 app::visual::tests 的独立进程秒数。

| 名称 | 首轮 | 第二轮 |
| --- | --- | --- |
| native_ime_paste_and_selection | 0.5407809 通过 | 0.5553078 通过 |
| native_shift_selection_formats_only_the_focused_occurrence | 0.6162542 通过 | 0.6223008 通过 |
| palette_keyboard_and_native_selection_survive_history_and_reopen | 0.6691073 失败 | 1.0837139 通过 |
| palette_rejects_cross_block_and_fence_without_partial_edits | 0.5173269 通过 | 0.5708599 通过 |
| slash_keyboard_inserts_four_block_kinds_and_undo_cancels_each | 0.5044073 失败 | 0.5994623 通过 |

修复链接扫描器对无标题返回空字段和缺省字段的等价比较。键盘选择红字与黄底后分别清除，撤销、重做后给相邻链接设底色，切源码保存重开核对文件。跨块和围栏代码不修改。提示块原断言误用引用前缀，改为验证 AutoDown 的 $callout 形式，并把标题、列表、提示、代码四项都重新解析核对节点种类。

## 应用与会话复验

最终编辑与定位定向选择 13/13 通过，其他 12 项未选。测试配置准备 7.5717153 秒。新增 palette_fixture_edits_middle_run_and_keeps_code_language_separate 使用原始色样，三处“相同文字”只修改中间一处，三组字色底色、斜体和下划线均往返，更换代码语言后再次清除字色时其余内容逐字一致。

| 已准备的测试程序逐项 --exact | 秒 |
| --- | --- |
| app::age_host::tests::paper_navigation_agrees_across_age_editors | 0.7822553 |
| app::age_host::tests::visual_ime_commit_crosses_age_once_and_blocks_mid_composition_switch | 0.5594852 |
| app::visual::tests::hidden_target_opens_source_and_places_the_first_cursor | 0.4890043 |
| app::visual::tests::jump_moves_the_editing_caret_after_unicode_and_middle_split | 0.513768 |
| app::visual::tests::mode_switch_preserves_extensions_and_rejects_old_updates | 0.5131115 |
| app::visual::tests::native_ime_paste_and_selection | 0.4886389 |
| app::visual::tests::native_shift_selection_formats_only_the_focused_occurrence | 0.4878361 |
| app::visual::tests::new_manuscript_uses_native_heading_and_list_rules | 0.4801163 |
| app::visual::tests::palette_fixture_edits_middle_run_and_keeps_code_language_separate | 0.5382945 |
| app::visual::tests::palette_keyboard_and_native_selection_survive_history_and_reopen | 0.4945265 |
| app::visual::tests::palette_rejects_cross_block_and_fence_without_partial_edits | 0.4851761 |
| app::visual::tests::slash_keyboard_inserts_four_block_kinds_and_undo_cancels_each | 0.494668 |
| app::visual::tests::visual_is_the_default_and_source_is_one_switch_away | 0.5045165 |

按 008 环境，将 AUTOPUB_AUTODOWN 和 AUTOPUB_SESSION_HOST_FILE 指向 009 工作树。`node --test tests/session.test.mjs` 8/8，无跳过，146.3371292 秒。P-01～05 用时 18.9740734、35.4002233、16.8001902、18.861491、18.0666486 秒，T-01、E-01、E-02 用时 0.3318112、9.1780041、28.5934699 秒。旧论文双栏及单栏仍各四页，右栏 14／0 行。

### 真实 AGE 窗口

Windows 125%，1280 × 800 逻辑像素。每次新建输出目录，`auto-pub.exe --auto --stage palette --out <目录>`。核对原生选区字节、打开配色浮窗、确认、保存重开、会话释放和帧散列。每一行都检查事件，不以退出码认定通过。

| 回放目录 | dev 准备秒 | 运行秒 | 结果 |
| --- | --- | --- | --- |
| window-01 | 25.4816809 | 125.5518911 | 副本未同步，旧程序回退至 main 阶段，执行了原论文测试的前半部分。冲突另存副本缺图片，E_RESOURCE_MISSING。关闭此测试窗口，未执行配色用例。后续加副本逐文件散列核对 |
| window-02 | 57.1080672 | 4.198446 | 点击后焦点为块 2，不能确定选区，未写入 |
| window-03 | 6.0140487 | 3.0881153 | 改为检查块 0，实测范围仍为 3..3，缺 Windows 导航键扩展扫描码 |
| window-04 | 5.9812396 | 3.992049 | 修正 Home 与方向键事件，先核对 0..0，再按两次 Shift+右方向。浮窗打开前后均为 0..6。旧会话 released，重开成功，12 帧，退出释放目标数归零 |

最终 visual.ad 第一段为 `==研究=={fg=red}🙂方法`，第二段仍为 `==实验记录=={fg=blue bg=yellow}。`。截图确认红字、黄底蓝字和操作后的实际帧。visual.png SHA-256 `fcaa4f7face00bea73c18bea51560c3360eef28a5f039c22fdb1a7e233766983` 与第 7 次呈现的截图记录一致。AGE 截图的合成像素不等于输入 RGB，不承诺跨设备逐像素相等。精确色值另在控件绘制列表与实际 PDF 验证。
