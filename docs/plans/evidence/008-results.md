# PLAN-008 可视化编辑验证记录

本记录区分源码保护、原生控件、AGE 窗口和出版会话。待验证项保留空缺，启动默认值仍为源码。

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
| V-02 文件往返 | 原生控件与真实磁盘通过。将编辑样稿复制到临时目录，三次切换不改文件字节或修订号。局部修改、撤销恢复、CRLF 保存、重开及换稿后的迟到事件均通过。待独立复验 |
| V-03 定位与导出 | 待验。两种模式分别打开 paper.ad，核对大纲、查找、双向跳转和诊断。在编辑后和恢复后分别检查导出状态、修订号及 PDF 散列 |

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
