# 给上游的缺口与观察（取号用）

汇总 001～004 执行中发现的、需要在上游仓库处理的问题。每条都附本仓库里的复现方式；本仓库没有改动任何上游文件。

共同环境：Windows 10.0.26200 x64 · auto-ui `6540e53c` · auto-lang `042fb226` · auto-down `680255b3` · auto-man `dc6edc48`（auto `0.1.0+plan-890-verified-r7-t19-116-gc879b3e`）· iced 0.14 / winit 0.30.13 · typst 0.15.2 · Node v25.2.1。

## 缺口

| 编号 | 仓库 | 级别 | 现象 | 复现 | 建议修复位置 |
| --- | --- | --- | --- | --- | --- |
| G-01 | auto-ui | 阻断程序化滚动 | Rust 组件入口（`HostBackend::Iced.run`）没有程序化滚动通道。`View::scrollable().offset()` 的待处理队列只在桌面宿主会话路径排空（`ui/iced/renderer/host.rs:4733`）；`ScrollControllerBinding` 的意图队列同样不在该路径消费（`host.rs:4795`）。 | 组件里对 scrollable 设 `.offset((0.0, y))`，窗口内视口不动。AutoPub 目前用「向自身窗口投递 `WM_MOUSEWHEEL` + `on_scroll` 读回」绕行（`crates/auto-pub/src/app.rs` 的 `drive_scroll`）。 | `ui/iced/renderer/devtools.rs` 的 `TickWrap::update` 末尾排空 `drain_pending_scroll_offsets()` 并以 `iced::Task` 发出 `scroll_to`，与 `renderer/host.rs:4733` 同形。 |
| G-02 | auto-ui | 阻断「中文输入 + 撤销」 | 输入法提交（`ImeCommit`）的文本不在撤销历史里：提交后按 Ctrl+Z 无效。 | `cargo test --release --test editor_ime`：`ime_commit_is_not_undoable_current_behaviour` 通过、`ime_commit_should_be_undoable`（忽略用例）失败。2026-12-05 用户用真实中文输入法人工复现：只写一行时 Ctrl+Z 无作用；回车换行再输入后 Ctrl+Z 回退，但有时删掉的是上一行的回车而不是刚提交的中文。 | `ui/code_editor/core/mod.rs:1617` 的 `ImeCommit` 臂：`insert_string` 直接写缓冲，未形成可撤销事务。 |
| G-03 | auto-man / auto-down | 长文档不可实时预览 | Auto 模板求值耗时随篇幅超线性增长：4 页样稿 `timings.auto` 约 2.0 s，34 页样稿约 64.5 s（Typst 排版只需 0.7 s），每次修改都要等一分钟以上。 | `node tests/perf.mjs out.json`；记录见 [`003/perf.json`](003/perf.json) 的 `runs.long-30page.timingsFirst.auto.ms`。样稿由 `tests/harness.mjs` 的 `longSample()` 生成（`paper.ad` 正文重复 25 份，锚点加序号）。 | 分析 `templates/main.at` 求值的热点（是否对正文重复遍历），或对未变章节做增量求值。 |

| G-04 | auto-ui | 阻断「选区 ↔ 页面块」双向高亮 | 组件入口的 `code_editor` 读不到选区两端（`code_editor_cursor` 只给光标和选中字节数），不能设置选区，也没有任意范围的高亮接口。 | `code_editor::code_editor_cursor(key)` 对任意选区只返回 `(行, 列, 字节数)`；`code_editor/core/mod.rs` 没有公开的选区方法。AutoPub 目前按光标所在块标记页面，用 `.search()` 着色范围首行。 | `ui/code_editor/core/mod.rs` 增加选区读写（如 `code_editor_selection` / `code_editor_set_selection`）和范围高亮；`AutodownEditor` 的 `doc_selection` 可作参考。005 T-01 发现。 |
| G-05 | auto-lang | 阻断多页文档 ACE 模板求值 | 项目脚本车道硬编码 50M 指令步数上限且无环境变量覆盖，超过 4 页样稿规模即中止求值。 | `node tests/perf.mjs` 或使用 `longSample(2)`（`5,175` 字符、`PLAN083_WIRE` 长度 `8,387`）：`2,055 ms` 报 `ace.sys/resource-InstrSteps: execution exceeded 50000000 instruction steps`（`copies = 3 / 6 / 8` 均在 ~2.65 s 报同错）。 | `auto-lang/crates/auto-lang-ace-host/src/project_script.rs:330`（`limits.max_steps`）支持宿主配置或放宽预算，并配合 G-03 优化模板步数。006 T-04 发现。 |
| G-06 | auto-lang / auto-down | 阻断 30 页长稿 ACE 输入传递 | Windows 平台库 `pf_env_get_opt` 固定分配 32,768 UTF-16 单位缓冲，超长环境变量返回 `ERROR_MORE_DATA (234)` 并被 `env.get` 转为空串。 | `node tests/perf.mjs out.json` 中的 `long-30page`（`54,073` 字符、`PLAN083_WIRE` `90,091` 字符 / `154,783` 字节）：`1,725 ms` 报 `E_DOC_WIRE_LINE: document wire is empty`。 | `auto-lang/stdlib/ace/sys/sysplat_win.at:769-774` 按返回长度重试/扩容读取，或 `auto-down` 宿主改用文件/分片传递 `PLAN083_WIRE`。006 T-04 发现。 |

## 跟踪决定

2026-12-23，G-05 与 G-06 已由 AutoDown PLAN-090 修复并合入 AutoDown `master`（修复提交 `cf76cb7`，集成 089/010 后 `master` `02f2a02`），配套 AutoLang `master` `e8fbe95a9e78b7f9b661f975b921f305cfa050dc`。修复方式是默认 ACE 出版改走 `ace_entry.at` 标准输入传完整 UTF-8 正文（消除 32,768 环境变量容量截断），宿主对自带入口设置局部 800M 步 / 64 MiB 槽预算（原默认 50M 步与 8 MiB 槽仍保留且超限仍拒绝），不再扩大全局环境变量缓冲或取消预算保护。011 以重新构建的 AutoMan dev `auto.exe`（SHA-256 `fadea01a717b2863773e6749d6b1c3258116e8708668f3223f2d97e5eb2478cb`）做消费端复验，实测见 [011 结果](011-results.md)；模板求值耗时本身仍由 AutoDown 088 跟踪。

2026-12-13，AutoPub 011 已隔离复现 G-05 和 G-06。Windows 子进程收到的长稿与原始 90,091 个 UTF-16 单位的输入摘要一致。绕开模板单独调用 ACE 的 `env.get`，32,767 个 ASCII 字符仍能读全，32,768 个即读为空串。中稿只有 8,387 个单位，仍在模板求值时耗尽步数。两个问题分别复验，不能相互替代。[复现命令、边界值和实测](011-results.md#g-06-最小复现与-g-05-区分)

2026-12-10 已在目标仓建立下列计划。AutoDown 088 的诊断证据若指向 AutoMan，再在 AutoMan 关联修复号。

| 缺口 | 首个跟踪仓库 | 优先级和交付边界 |
| --- | --- | --- |
| G-02 输入法提交后的撤销 | AutoUI PLAN-166 | 已修复。Core 与 AutoPub 回归验证一次提交、一次撤销和重做，微软拼音移出支持范围。 [消费验收](ime-undo-166.md) |
| G-01 原生程序化滚动 | AutoUI PLAN-167 | 以 Rust 组件入口可设置视口偏移并读取实际位置收口，兼容路径由 005 实测。 |
| G-04 编辑器选区端点与范围高亮 | AutoUI PLAN-168 | 已合入 AutoUI 本地 `master`，受审实现 `b193c0af`。AutoPub 的 V-05 七项通过。 |
| G-03 长文档模板求值 | AutoDown PLAN-088 | 用已有 4 页和 34 页样稿区分模板与 AutoVM 运行时开销。性能取证由 003、004 跟踪。 |
| G-05 多页文档 50M 指令步数上限 | AutoLang（待取号） | 为项目脚本车道提供可配置步数预算并与 G-03 联动控制模板步数；当前 `paper.ad`（4 页）以下不受影响。 |
| G-06 长文档环境变量 32K 上限 | AutoLang / AutoDown（待取号） | 支持 >32,768 UTF-16 单位的 `env.get` 或改用分片／文件传递 `PLAN083_WIRE`。 |

## 观察

| 编号 | 仓库 | 现象 | 复现 | 备注 |
| --- | --- | --- | --- | --- |
| O-01 | auto-ui | 带 `text` 载荷的 `KeyPressed` 在合成期间不被抑制。Windows 输入法消费按键时不产生该事件，暂不影响。 | `tests/editor_ime.rs` 的 `preedit_keeps_text_and_commit_inserts_once` 注释。 | `KeyPressed` 臂加 `preedit.is_none()` 判断。 |
| O-02 | auto-ui | 合成消息下点击编辑器不改变核心的聚焦标志（`is_focused()` 为假），显式 `set_focused(true)` 后键入正常。 | 001 的 `editor.keys`：`focusedByClick: false`。 | 待真实输入复验。 |
| O-03 | auto-down | 同一稿件跨会话重新排版，PDF **字节**散列不同（页数与文本一致），应是每次编译写入新的时间戳；同一会话内复用排版时散列一致。 | `tests/session.test.mjs` 的 P-04 末尾断言。 | 需要可复现构建时固定 Typst 的 `creationTimestamp`。 |
| O-04 | auto-down | `E_RESOURCE_MISSING` 只有相对名（`Image not found: assets/x.svg`），不带解析后的绝对路径；`E_TYPST_COMPILE` 的路径指向会话临时目录而不是作者源目录。出版层诊断都不带源位置，只有消息里的块出现号与名字。 | `tests/session.test.mjs` 的 P-05（`missing` / `corrupt` 两步）；`probe`：`E_REF_DANGLING` 的 `details` 只有 `{"from":"auto templates/main.at"}`。 | 诊断的 `details` 带上 `resolvedPath` 与源范围；AutoPub 目前靠在源稿里查找消息中的名字来定位。 |
| O-05 | auto-down | AutoDown `origins[].origin.line` 是 1 起的行号，而 `start`/`end` 是精确的 0 起偏移；两者语义不一致，容易误用。 | `node probe`：`outline` 的 `range.line` 比按 `start.utf16` 算出的行号大 1。 | 本仓库旁车已改为按 `start` 计算 0 起行号。 |

| O-06 | auto-down | `origins[]` 只有块起点的页内坐标（`x`、`y`、`page`），没有范围尺寸，页面上无法给块着色。 | `state.display.origins[0]`。 | 锚点带块终点或页内矩形。005 T-01 发现。 |

| O-07 | auto-ui | Linux（WSL2 Ubuntu 22.04 / WSLg）上 auto-pub 启动后约 2～3 秒以退出码 0 自行结束，stderr 打印三行 `Io error: Broken pipe (os error 32)`；先后 10 次启动（不带旁车 5 次、带旁车 5 次）中 6 次如此，其余存活到时限。窗口已创建（标题 AutoPub，1280×800，Wayland）。 | `auto-pub` 的 release 二进制直接启动，输出到文件，看退出时间与 stderr；记录见 [005 结果](005-results.md) 第 12 节。 | 消息来自窗口后端，auto-pub 没有输出。尚未在真实 Linux 桌面上复现，可能是 WSLg 特有；复现后再决定取修复号。005 T-06 后发现。 |
| O-08 | auto-down | 新检出的源码缺少未入库的构建产物：`prototypes/publishing/host/doc-parse.mjs` 引用 `packages/engine/dist/parser.js`，直接运行会话时文档解析不可用。 | 干净检出后 `node --test tests/session.test.mjs`（auto-pub 侧）只过 1 / 6；执行 `pnpm install --frozen-lockfile` 与 `pnpm --filter @autodown/engine build` 后 6 / 6。 | 发布原型的 README 写明需要先构建引擎，或在 `fetch` 类准备脚本里带上这一步。另外 `scripts/fetch-typst.mjs` 回落失败后打印「failed」但退出码为 0。005 Linux 验证发现。 |
| O-09 | auto-ui | AGE `AgeRenderHost` 构造固定窗口逻辑尺寸且不暴露 `resize` 接口，另 RenderQueue 默认位图上传预算为 `8 MiB/s`（多页 PNG 首帧超过上限触发回滚重试），`HeadlessFrameSource::poll_tick` 在无实质改动时也每拍推进 `rev`，且 `bitmap_cache_put` 为 `pub(crate)`。 | `auto-pub` 接入 AGE 工作区时改由公开的 `SurfaceRuntime` + `WindowTarget` 承载可缩放宿主，客户端经 RenderQueue `BitmapReady` 上传位图，对 `HeadlessFrameSource` 包装脏门控并设置 `set_upload_budget_bytes_per_window(128 * 1024 * 1024)`；见 [007 结果](007-results.md)。 | 上游文件：`age_render_host.rs:34-75`、`headless.rs:247` / `1593`、`broker_surface.rs:173`。若后续统一收口，可由 `auto-ui` 为 `AgeRenderHost` 增加 `resize` 与按帧预算配置。007 T-01/T-02 发现。 |

## 需要人工完成的验证

| 项 | 为什么需要人 | 怎么做 |
| --- | --- | --- |
| ~~125% / 150% DPI~~（2026-12-05 已完成） | 需要用户同意改系统显示缩放 | 用户同意后经「设置」应用切换到 125%、150%，两档的 `auto-pub.exe --auto --out <abs>/run --stage main` 与 `auto-pub-probe.exe --auto --out <abs>/run` 全部通过，见 [001 结果](001-results.md)、[004 结果](004-results.md) |
| 真实 Linux 桌面上的启动与界面 | 005 只在 WSLg 上验证过：构建与测试通过，但启动 6 / 10 次自行退出（O-07），窗口内容未截图核实；`wininput` 在非 Windows 下是空实现，取证脚本不适用 | 在 Linux 桌面上按根 `README.md` 准备依赖并启动，看窗口是否稳定、内容是否渲染；多次启动记录 O-07 是否复现 |
