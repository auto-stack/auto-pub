# PLAN-008 可视化编辑验证记录

本记录区分源码保护、原生控件、AGE 窗口和出版会话。Windows AGE 默认可视化，`--source` 直接进入源码。

## AutoDown 行为对照

对照范围为 [demo 的 e2e 目录](../../../../auto-down/autodown/demo/e2e) 中的脚本。AutoPub 使用 AutoUI 的原生控件和 AutoDown Rust 引擎，不加载网页。以下是阅读用例后确定的验证范围，未运行浏览器套件。

| demo 用例 | AutoPub 操作与观察 | 验证进度 |
| --- | --- | --- |
| inline-marks 的 rich host、跨块点击 | 工具栏选中加粗，同段再选取消。Ctrl+B 保留到页面，Ctrl+G 返回原稿。切换焦点或保存不重复提交 | 原生控件加粗、反选取消、重复段落已通过。AGE 实际键入与保存通过，双向定位另验 |
| inline-marks 的 CJK 输入 | 组合输入时禁止切换。提交“研究🙂”后检查原文和修订号。IME 候选窗需另看真实输入法 | 原生控件预编辑不改稿，一次提交与重复通知仅增一次修订。尚无实机候选窗结论 |
| undo 的 rich host | 已提交的键入、IME、粘贴和格式操作进入同一历史。验证跨模式撤销、重做和新分支 | 独立历史测试通过。连续键入按控件实际变更通知记录，未实现 demo 的整串分组 |
| undo 的代码块、inline-marks 的链接及代码样式 | 源码入口保留原有编辑能力。遇到无法唯一映射的标记范围，保留原稿并转源码 | 已有隐藏地址、歧义和反选边界测试。未证明可视化代码块编辑或链接对话框 |
| host-protocol 的表格、围栏语言和折叠块 | 008 核对未改动内容保真，结构工具的支持范围另见 009 | 未验结构命令 |
| inline-marks 的浮动工具、下划线和快捷链接 | 008 先验证加粗按钮，后续样式入口由 009 验证 | 未宣称和 demo 全部对齐 |

## 分层证据

| 范围 | 复现与结果 |
| --- | --- |
| 原稿投影与历史 | 工作树 `f6e7f25`，用真实 autodown_core 独立编译 source_edit.rs 并逐例运行，6/6 通过。覆盖重复内容、隐藏地址、相邻标记、中文与 emoji、元数据保留、跨模式撤销分支 |
| 客户端预览与坐标 | `3d1a745`，独立编译预览与锚点模块，12/12 通过。包含本地已改但未发请求、等待确认、迟到 PDF 和乱序修订。单例及准备耗时见计划 §9 |
| 出版会话定向检查 | 指定 006 的 AutoMan debug `e7f219c-dirty`，样稿 4 页。P-03 通过，E-01 首轮失败，单跑通过。默认 PATH 中的早期二进制不能解析多模块模板 |
| V-01 AGE 窗口 | `9eae5ef` 配套 AutoUI `02722d41`，空目录执行 `auto-pub.exe --auto --stage visual --out <目录>`。窗口回放通过。按键及跨模式撤销证据见下方 |
| V-02 文件往返 | 原生控件与真实磁盘通过。将编辑样稿复制到临时目录，三次切换不改文件字节或修订号。局部修改、撤销恢复、CRLF 保存、重开及换稿后的迟到事件均通过 |
| V-03 定位与导出 | 两种模式使用 paper.ad 和实际页锚点验证大纲、查找、双向跳转和诊断。预览模块验证待确认禁用导出，出版会话另验身份与 PDF 散列 |

## 2026-12-13 原生实测

Windows x64，使用 Cargo 开发与测试配置。主程序与测试先分别用 `cargo build --bin auto-pub` 和 `cargo test --no-run --bin auto-pub` 生成。证据目录为 `D:/autostack/plan-artifacts/plan-008/autopub`。各案均独立启动进程，计入清理时间。

- `window-01` 在首帧到达前断言失败。第 2.816 秒报告零块，第 5.345 秒才呈现首帧，进程共 10.5029485 秒，超过新用例上限。修复后等待 AGE 呈现信号及三个叶块，使用与已编辑修订绑定的 AGE 表面截图，移除额外截图子进程与固定等待。
- `window-02` 用时 4.3011466 秒，默认 AGE，缩放 125%，1280 × 800 逻辑像素。第 14 帧修订中的截图与事件所记 SHA-256 一致，值为 `34421620b4a8bba555e50abc711e70919ac8679301d455684e118be96ffc5490`。可见标题“q研究🙂方法”、正文及列表。撤销后切源码重做，保存再开后内容与操作前缀精确一致。退出时 12 帧已呈现，宿主回收后目标数为 0。
- 原生控件以 `app::visual::tests` 下对应名称单独运行。首次 Shift+右箭头没有取得本地选区，原控件只记录了起点。AutoUI `0e9d7b55` 将起点同步至原生缓冲区，此后 AutoPub 使用同一测试重新验证。

| 用例 | AutoPub bb5e2c9 与 AutoUI 02722d41 | AutoPub 9eae5ef 与 AutoUI 0e9d7b55 |
| --- | --- | --- |
| jump_moves_the_editing_caret_after_unicode_and_middle_split | 0.9231191 秒通过 | 0.9638122 秒通过 |
| mode_switch_preserves_extensions_and_rejects_old_updates | 0.8168556 秒通过 | 0.981142 秒通过 |
| native_ime_paste_and_selection | 0.7870917 秒通过 | 0.960788 秒通过 |
| native_shift_selection_formats_only_the_focused_occurrence | 0.7994338 秒失败 | 1.0207462 秒通过 |
| new_manuscript_uses_native_heading_and_list_rules | 0.7843753 秒通过 | 1.028317 秒通过 |

### 标题定位数据的来源

从 `tests/harness.mjs` 调用 `start`、`sample('paper.ad')`。使用原始源稿和完整路径打开会话，调用 `settled`、`outline` 和 `pdf`，核对解码后的 PDF 与 display.pdfHash。将四页尺寸、九个 sec- 标题锚点和完整大纲存入 `tests/fixtures/editor-paper.json`，去掉绝对路径与 Typst 内部位置。测试在本机样稿内容与 sourceHash 一致时恢复当前路径。诊断定位使用另造的一条带关键词的诊断，真实悬空引用的错误和恢复链由 P-03 覆盖。

## 默认模式与恢复复验

原生核心使用 AutoUI 的 autodown_editor 与 age-renderqueue。AutoPub 依赖 AutoUI 工作树快照，在隔离目录只重定向 Cargo 本地路径。原生组件准备使用 `cargo test --no-run --lib --features autodown,age-renderqueue --offline -j 2`，两次分别耗时 512.5773967 和 46.4200277 秒。两列是 0e9d7b55 与 03d36422。表中用例相对 `ui::autodown_editor::core::tests`，单位秒，均逐案 `--exact` 单进程计启动至退出，含清理。未单独计发现、清理及批次墙钟。横线表示该轮未运行。

| 控件行为 | 首轮 7/7 | 最新 8/8 |
| --- | --- | --- |
| cross_block_copy_joins_leaf_texts | 1.2511878 | 0.9139094 |
| ctrl_a_selects_all_then_typing_replaces | 2.0570425 | 0.7948027 |
| ime_commit_inserts_at_focused_caret | 1.1877413 | 0.8275269 |
| mouse_drag_across_blocks_sets_doc_selection | 1.3023829 | 0.7966168 |
| navigation_reads_native_utf8_selection_without_click_or_text_edit | — | 0.8322092 |
| shift_down_across_boundary_extends_selection | 1.1440716 | 0.6406223 |
| shift_horizontal_motion_selects_and_reverses_in_native_buffer | 0.9406409 | 0.6710023 |
| undo_restores_typing | 0.9067279 | 0.7500532 |

新增 shift_horizontal 检查同一段中方向键扩选和反向收回。navigation_reads 检查字节选区、光标与内容不变，定位不向控件发送鼠标事件。

### AutoPub 测试配置

新增 AGE 用例经过 482.6448507 秒准备（含等锁）。首次组合输入通过 1.2360128 秒。一次准备耗时 150.7729672 秒，但列举用例发现复用了旧入口。更新隔离副本入口时间并重新准备 21.85 秒。首次三例中 IME 1.1342253 秒和隐藏目标 1.0074776 秒通过。大纲定位 1.3842856 秒失败，期望第 25 行，首次进入源码时落在首行。修复为先注册并同步源码控件，再设置光标。准备 18.7788162 秒，定位复测 1.4246678 秒通过。切换默认值和改用原生选区后准备分别为 22.3935574、35.3582011 秒。

下表前两项属于 `app::age_host::tests`，其余属于 `app::visual::tests`。前两次为定位修复与切换默认后的快照，第三次为 AutoPub 840eda1 和 AutoUI 03d36422。所有新增用例最终进程耗时小于 10 秒。

| 用例 | 定位修复 8/8 | 默认切换 9/9 | 原生选区 9/9 |
| --- | --- | --- | --- |
| paper_navigation_agrees_across_age_editors | 1.4296898 | 1.4596637 | 1.0392286 |
| visual_ime_commit_crosses_age_once_and_blocks_mid_composition_switch | 1.0107664 | 1.1161889 | 0.8463174 |
| hidden_target_opens_source_and_places_the_first_cursor | 0.8289413 | 0.7861124 | 0.5934 |
| jump_moves_the_editing_caret_after_unicode_and_middle_split | 0.8174192 | 0.7495889 | 0.6124471 |
| mode_switch_preserves_extensions_and_rejects_old_updates | 1.0152936 | 0.7285365 | 0.7824595 |
| native_ime_paste_and_selection | 1.0537912 | 0.7682549 | 0.7400075 |
| native_shift_selection_formats_only_the_focused_occurrence | 1.0072915 | 0.9751441 | 0.7824441 |
| new_manuscript_uses_native_heading_and_list_rules | 0.9454513 | 1.00607 | 0.7111652 |
| visual_is_the_default_and_source_is_one_switch_away | — | 1.0963074 | 0.7404387 |

### 真实窗口回放

相同 AGE 命令，每次给一个新的输出目录。运行列计时含进程退出，阶段未单独计时。窗口 08 与 10 加 `--source`，其余使用当时默认值。

| window | dev 准备秒 | 运行秒 | 结果与处理 |
| --- | --- | --- | --- |
| 03 | 26.709509 | 4.0736196 | 41b3716 与 0e9d7b55 通过 |
| 04 | 20.4899243 | 4.6058532 | 默认可视化后按键未到达编辑区 |
| 05 | 18.9871384 | 4.1533844 | 点击命中分隔条。补发窗口内移动事件，同步 AGE 最后指针位置 |
| 06 | 11.7012714 | 5.3872482 | 编辑成功，会话关闭报 EBUSY，未通过。临时模板目录 autodown-preview-Qn62wh 留存，自动审批拒绝删除 |
| 07 | 21.0710482 | 4.5229439 | 有限次数重试忙文件，核查会话已释放和新会话已打开，通过 |
| 08 | 复用 | 3.0141612 | 源码切入时定位用的模拟点击与真实点击构成双击，首字被替换 |
| 09 | 14.360581 | 3.8827127 | 使用控件公开的 leaf_order、text_selection、focus_text_range，默认可视化通过 |
| 10 | 复用 | 3.5658444 | 源码启动通过 |

09／10 分别呈现 15／16 帧，退出后渲染目标数均为 0。两次均验证保存重开后标题为“# q研究🙂方法”，余文和 CRLF 保持，旧会话确已关闭。visual.png SHA-256 依次为 `3955e0143108c39dfaa58290d5bd2210c04ad0c0dfbc3604550cd57467bb1cde` 和 `4a43a567ef998b7b7745d5ced2874ab8c055db1aced692b9cf77231b8413436b`，与呈现事件相符。paper.ad 采集时 PDF 散列为 `dcbd0a1eb9e5e96d1462ec1df7f58e185bed3976f2ca41c46a9970ea6cbc4874`，跨次排版以当次清单为准。

修复会话回收后单独复验 `node --test --test-name-pattern 'P-04|E-02' tests/session.test.mjs`，2/2 通过，6 项未选。墙钟 69.932055 秒，其中 P-04 为 23.5194829 秒、E-02 为 45.3042104 秒。两项是既有出版测试。

### 出版会话模块

AutoPub 840eda1，AutoMan debug e7f219c-dirty，AutoDown 84f67df。设置 PLAN082_AUTO、AUTOPUB_AUTODOWN、PLAN085_PYTHON 和 AUTOPUB_PYTHON（值见计划 §9），从工作树根执行 `node --test tests/session.test.mjs`。8/8 通过，0 跳过，墙钟 170.9205961 秒，Node 报告 170.8226257 秒，启动、发现与清理未分计，使用已准备工具。P-01～05 依次为 21.6891814、40.3049989、18.9591251、23.204598、21.495679 秒，T-01 为 0.3864101 秒，E-01、02 为 10.3699626 和 34.2876614 秒。默认双栏与单栏均 4 页，右栏行数分别为 14 和 0，失败版与旧页的身份、修复后 PDF、关闭再开、切方案和资源更新均符合断言。

### 相邻同字的歧义

以 `甲**甲**` 显示为“甲甲”，删除一个字，未修复时误指向原稿字节 5..8。单测 repeated_characters_across_a_hidden_mark_do_not_guess_the_edit 由 rustc --test 关联同一 autodown_core。首次准备 0.6481514 秒，失败 0.1626526 秒。修复后准备 0.5636641 秒，通过 0.2151702 秒。复验删除和插入两个方向。跨标记不猜位置，两个字共同加粗时仍允许编辑。代码提交 21e55cd。AutoUI 在仅增加上游文档的 7eaa00c2 上变基，range-diff 显示两个补丁等价，0e9d7b55 对应 e192065d，03d36422 对应 6f36112b，crates 无差异。

### 最终编辑路径复测

AutoPub 21e55cd，AutoUI 6f36112b，AutoDown 84f67df，AutoLang 7b52d1239b。测试配置增量准备 37.7440669 秒，按 --exact 逐例运行，16/16 通过，其他 5 项未选。下表含进程启停及清理，发现和清理未分计。

| 测试路径 | 秒 |
| --- | --- |
| app::age_host::tests::paper_navigation_agrees_across_age_editors | 1.2569305 |
| app::age_host::tests::visual_ime_commit_crosses_age_once_and_blocks_mid_composition_switch | 0.8498764 |
| app::visual::source_edit::tests::grouped_commit_undo_redo_across_modes | 0.1906545 |
| app::visual::source_edit::tests::hidden_or_ambiguous_text_is_not_replaced | 0.4583548 |
| app::visual::source_edit::tests::never_use_a_hidden_destination_as_visible_context | 0.5491324 |
| app::visual::source_edit::tests::preserve_markup_around_chinese_insertion | 0.3921346 |
| app::visual::source_edit::tests::real_autodown_positions_keep_utf8_and_hidden_prefixes_distinct | 0.1302107 |
| app::visual::source_edit::tests::repeated_characters_across_a_hidden_mark_do_not_guess_the_edit | 0.1358621 |
| app::visual::source_edit::tests::selection_and_insertion_respect_adjacent_mark_boundaries | 0.2989336 |
| app::visual::tests::hidden_target_opens_source_and_places_the_first_cursor | 0.9510287 |
| app::visual::tests::jump_moves_the_editing_caret_after_unicode_and_middle_split | 0.9178299 |
| app::visual::tests::mode_switch_preserves_extensions_and_rejects_old_updates | 0.9079875 |
| app::visual::tests::native_ime_paste_and_selection | 0.8363414 |
| app::visual::tests::native_shift_selection_formats_only_the_focused_occurrence | 0.8322842 |
| app::visual::tests::new_manuscript_uses_native_heading_and_list_rules | 0.79248 |
| app::visual::tests::visual_is_the_default_and_source_is_one_switch_away | 0.8288179 |

同一提交 dev 准备 14.3788009 秒。在 125% AGE 中，window-11 默认可视化，4.0267354 秒通过，13 帧。window-12 源码启动，3.207298 秒通过，14 帧。各次均有 visual.roundtrip pass、session.closed released 及 releasedTargets=0。截图 SHA-256 分别与 window-09、window-02 相同，并与本轮 AGE 事件相符。
