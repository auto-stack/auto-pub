# PLAN-007 结果

工作树 `D:/autostack/.wt/pub-007/auto-pub`（同级仓库通过目录联接指向当前主检出），分支 `plan-007-age-workspace`，基线为 `main`（`b1644fe`，含 PLAN-006 ACE 交付）。暂存目录 `D:/autostack/plan-artifacts/plan-007/`。 [计划](../archived/007-age-native-workspace.md) · [终审](../../reviews/007-age-native-workspace.md) · [交付报告](../../reports/007-age-native-workspace.md)

## 1. T-01 AGE 页图探针（2026-12-10 ~ 2026-12-12，V-01）

### 探针

`auto-pub-age-probe`（特性 `age-probe`，`crates/auto-pub/src/bin/age_probe.rs`），两个进程经 RenderQueue 管道相连，接口与 AutoUI PLAN-169 的 `age_renderqueue` 样例相同：

- `client <pipe> <目录>`：AutoPub 的真实出版会话（AutoDown 页图）经 `View::image_styled` 录制，由 `ProbeSource`（包装 `HeadlessFrameSource`，含 `CAP_AGE_SCENE` 与脏门控 `poll_tick`）和会话泵送出。
- `host <pipe> <目录> [--no-age] [--hold] [--no-pointer]`：`AgeRenderHost` 原生窗口，记录每帧的操作计数与窗口捕获。

### 2026-12-12 Release 复测与根因关闭

环境：Windows 11（系统缩放 175%，窗口 `scale` 1.75）；AutoUI `eadc5f66`、AutoLang `13e282c444`、AutoDown `5133132`；出版会话通过 `PLAN082_AUTO` 使用 release ACE `auto.exe`（SHA-256 `e91add421e0a0f23efe43bbe218f370ab1530af5837b3dfdb56e9f44b6b9992a`）。探针 release 二进制 SHA-256 `8b094d31532c890a40059ce3e9c02ca8b52998dbe6bd147778b0b12b4ba47d67`（构建用时 `27.87 s`，探针自身 0 警告）。

前版探针停摆与编辑器无响应的 5 个根因已逐项定位并修复：
1. **Debug + 无条件 40 ms tick 重编码**：`HeadlessFrameSource::poll_tick` 每 40 ms 推进 `rev` 导致每拍重编码整页 PNG；改为脏门控 `poll_tick` +位图上传后补帧标志，并以 release 编译。
2. **默认 8 MiB/s 上传预算不足**：4 页 774×1095 位图首帧合计超 8 MiB，触发 `ResourceCache` 回滚重试；探针设 `set_upload_budget_bytes_per_window(128 * 1024 * 1024)`。
3. **键盘投递缺少 `WM_KEYDOWN`**：前版用 `post_char` 仅发 `WM_CHAR`，winit 0.30 不触发 `KeyboardInput`；改为 `wininput::post_key` 配合 `ModifiersChanged` 跟踪与 `Key::Character` 回退。
4. **`Close` 后继续转发窗口事件**：宿主发出 `ControlMsg::Close` 后若仍转发鼠标/焦点消息，客户端端点处于 `Closing` 状态会报 `WrongState` 并转 `HostLost`；在 `window_event` 按 `close_by.is_none()` 门控。
5. **回收即刻断管与滚轮方向**：`RqEvent::Reclaimed` 后保留 150 ms 等待对端读取 `BufferRelease` 闭合退出，且默认 `AUTOPUB_AGE_WHEEL="3,-3"` 向下滚动、`AUTOPUB_AGE_POINTS="200,550;220,600;240,650;260,700"` 落在预览视口内。

| 用例 | 退出码 | 实测结果 |
| --- | --- | --- |
| `full`（完整交互 + 坏帧） | `host=0`, `client=0` | `exit: "Closed"`，`ready: true`（4/4 页载入），`frames=14`（5 帧含页图），`pointerReturns=3`（`[1, 293.33, 126.52]` 等），`scroll=[[0.0, 410.2, 2140.52], [120.0, ...], [240.0, ...], [360.0, ...]]`，`editor=["a","ac","ace","ac","acp"]`（`editorFocused: true`），`badFrame: {rejected: true, presentedUnchanged: true, previousFrameKept: true, meshUploadsUnchanged: true}`，`releasedTargets: 0` |
| `no-age`（能力缺失负控） | `host=0`, `client=1` | 宿主拒绝准入；客户端记录 `exit: "CapabilityMissing"`, `hostAdvertisedAge: false`, `required: "age/static-scene/1"` |
| `no-pointer`（无输入对照） | `host=0`, `client=0` | `exit: "Closed"`，`pointerReturns: 0`，`editor: []`，`frames=13`（6 帧含页图），`releasedTargets: 0` |

### 保留的边界与记录

取证目录 [007/age-probe](007/age-probe/)（[窗口捕获](007/age-probe/pages-in-age-window.png)、[client.json](007/age-probe/client.json)、[client-no-age.json](007/age-probe/client-no-age.json)、[host-summary.json](007/age-probe/host-summary.json)、[host.log](007/age-probe/host.log)、[host-no-age.log](007/age-probe/host-no-age.log)）。

1. **AGE 仍需 RenderQueue 双进程／通道上传位图**：同进程直连路径缺少公开的 `bitmap_cache_put` 入口；生产工作区复用 RenderQueue（同进程嵌入线程跑客户端泵 + 主线程跑原生窗口宿主，以及显式 `--age-host` / `--age-client` 双进程入口）。
2. **AGE 宿主要求每帧带 `AgeScene`**：沿用左上角 1×1 逻辑像素占位场景，页图走 UI `DisplayOp::Image` 载荷。
3. **100% / 125% / 150% DPI 与完整工作区能力**：按计划归入 T-02、T-03 验证。

### 历史首轮探索（2026-12-10 基线对照）

Environment: Windows 11，系统缩放 125%（窗口 `scale` 1.25）；AutoUI `d50a3ac3`、AutoLang `f81dae3668`、AutoDown `6cdc263`；出版会话用 AutoMan `dc6edc48` 的旧执行端。探针二进制 SHA-256 `aa1affd6be7d6926c129def570fed828a0875ab09acf530c8ef242d4e1debca5`。首轮实测已证真实页图呈现、指针回传、坏帧负控与 `--no-age` 能力缺失（其滚轮与编辑器阻塞已由上方 2026-12-12 复测清零）。

## 2. T-02 AGE 工作区接入与全量测试（2026-12-12）

工作区实现位于 [crates/auto-pub/src/age_host.rs](../../../crates/auto-pub/src/age_host.rs)、[crates/auto-pub/src/app.rs](../../../crates/auto-pub/src/app.rs)、[crates/auto-pub/src/wininput.rs](../../../crates/auto-pub/src/wininput.rs)、[crates/auto-pub/src/app_script.rs](../../../crates/auto-pub/src/app_script.rs) 及 [crates/auto-pub/Cargo.toml](../../../crates/auto-pub/Cargo.toml)。

- 默认入口与特性：`default = ["ui-iced", "ui-age"]`；Windows 启用 `ui-age` 时默认走 `Backend::Age`（主线程 `HostRunner` 持有 AutoUI `SurfaceRuntime` + `WindowTarget`，工作线程 `App` 经 `AgeAppSource` 与 RenderQueue 命名管道连接），显式支持 `--backend iced` / `AUTOPUB_BACKEND=iced` 对照与回退，以及 `--age-host <pipe>`、`--age-client <pipe>`、`--report <dir>`、`--age-scale <倍率>`、`--dpi-unaware`、`--no-age`。
- 关键适配（对应 [上游观察 O-09](upstream-gaps.md#观察)）：
  - `AgeAppSource` 对 `HeadlessFrameSource` 做脏门控与 128 MiB/s 上传窗口（`set_upload_budget_bytes_per_window(128 * 1024 * 1024)`）；`HostRunner` 采用 `SurfaceRuntime` 直接支持窗口动态 `Resize` 与 DPI/倍率变化，`Finished` 守卫防止 `loop_.exit()` 后额外一拍 `about_to_wait` 误触发超时。
  - 帧身份校验 `validate_frame_binding(event_epoch, event_display_rev, current_epoch, current_display_rev)` 绑定 `viewportEpoch` 与 `displayRevision`，拒绝过期缩放/翻页期间的旧点击事件。
  - 主线程 `DialogRequest` 通道保证 `#32770` 原生打开/保存对话与 winit 窗口同线程；`wininput::active_modifiers()` 合并 `CTRL_ARMED`/`SHIFT_ARMED` 保证 `Ctrl+B/G/J/K/S/O/N/E/F/D/L` 与 `Shift+Tab` 准确路由。
- Release 构建与全量测试结果（最后一次代码改动后执行）：
  - Release 二进制 `target/release/auto-pub.exe` SHA-256：`b5ab4115f89eaf81baf178f0503003140622c3e694aa8e525a77fd160a09ee09`（改动文件 0 警告）。
  - `cargo test --release --offline -j 2`：**35 / 35 通过**（`src/lib.rs` 21/21、`src/main.rs` 5/5、`tests/editor_ime.rs` 4/4、`tests/workspace.rs` 5/5，0 失败 0 跳过）。
  - `node --test --test-concurrency=1 tests/session.test.mjs`（`PLAN082_AUTO` 指向 release `auto.exe`）：**8 / 8 通过**（`P-01..P-05`, `T-01`, `E-01..E-02`，耗时 `41,102.55 ms`）。

## 3. T-03 V-02 DPI、倍率与几何实测

环境：Windows 本机系统 DPI 为 `216`（`2.25x`）；所有运行均开启 `PLAN082_AUTO=.../auto.exe`（`e91add421e0a0f23efe43bbe218f370ab1530af5837b3dfdb56e9f44b6b9992a`），暂存目录位于 `D:/autostack/plan-artifacts/plan-007/`。遵守工作区约束，**未改动 Windows 系统“设置”中的全局显示缩放**；100% 由进程级 `--dpi-unaware` 实测，125% / 150% 由 `--dpi-unaware --age-scale 1.25 / 1.5` 覆写宿主缩放比例并实测原生高 DPI `216 (2.25x)`（前序 [001 结果](001-results.md) / [004 结果](004-results.md) 已在系统“设置”真实 125% / 150% 完成校验；若本次 AGE 仍需用户授权切换系统设置 125% / 150% 复验，见终审确认项）。

| 运行目录 | 启动模式 / 阶段 | 窗口 DPI / 倍率 | `clientPhysical` → `physicalSize` | 关键断言与关窗回收 |
| --- | --- | --- | --- | --- |
| `v02-dpi100-v01` | `--backend age --auto --dpi-unaware --stage v01` | `96` / `1.0` | `[1280, 800]` → `[1600, 1000]` | `v01.done pass=true`；12 条 `age.frame`（70 presentedFrames）；`age.shutdown reason="Closed", releasedTargets=0` |
| `v02-dpi100-age` | `--backend age --auto --dpi-unaware --stage age_v02` | `96` / `1.0` | `[1280, 800]` → `[1600, 1000]` | `age_v02.done pass=true`（缩放/适合宽度不重排、宽窄切换、第 2 页左右栏命中 `sec-intro`→`eq-proj`、旧显示修订 & 旧 `viewportEpoch` 拒绝）；`releasedTargets=0` |
| `v02-native-v01` | `--backend age --auto --stage v01` | `216` / `2.25` | `[2880, 1800]` → `[3600, 2250]` | `v01.done pass=true`；12 条 `age.frame`（71 presentedFrames）；`releasedTargets=0` |
| `v02-native-age` | `--backend age --auto --stage age_v02` | `216` / `2.25` | `[2880, 1800]` → `[3600, 2250]` | `age_v02.done pass=true`；`releasedTargets=0` |
| `v02-scale125-age` | `--backend age --auto --dpi-unaware --age-scale 1.25 --stage age_v02` | `120` / `1.25` | `[1600, 1000]` → `[2000, 1250]` | `age_v02.done pass=true`；8 条 `age.frame`（43 presentedFrames）；`releasedTargets=0` |
| `v02-scale150-age` | `--backend age --auto --dpi-unaware --age-scale 1.5 --stage age_v02` | `144` / `1.5` | `[1920, 1200]` → `[2400, 1500]` | `age_v02.done pass=true`；8 条 `age.frame`（41 presentedFrames）；`releasedTargets=0` |

## 4. T-03 V-03 原生工作区、双进程生命周期与 Iced 对照

### 单进程嵌入 AGE 工作区（全阶段 `exit 0`）

| 运行目录 | 阶段 | 实测结果 | 关窗回收 |
| --- | --- | --- | --- |
| `v03-age-main` | `--backend age --stage main` | `AP-01..05` 全部通过（0 fails / 0 aborts；含重复出现块 `ap03.occurrences`、`ap03.oldpage`、`ap04` 诊断定位与修复、`ap05.export pass=true`） | `Closed`, `releasedTargets: 0`, `presentedFrames: 392` |
| `v03-age-v02` | `--backend age --stage v02` | `v02.done pass=true`（重复出现、字号/纸张/栏数切换、`paper.autopub.json`） | `Closed`, `releasedTargets: 0`, `presentedFrames: 83` |
| `v03-age-v03` | `--backend age --stage v03` | `v03.done pass=true`（查找高亮/取消、外部冲突对比、导出覆盖保护与 Tab 焦点） | `Closed`, `releasedTargets: 0`, `presentedFrames: 50` |
| `v03-age-v04` | `--backend age --stage v04` | `v04.done pass=true`（缩放与锚点不重排、错版导出拦截与恢复） | `Closed`, `releasedTargets: 0`, `presentedFrames: 97` |
| `v03-age-v05` | `--backend age --stage v05` | `v05.done pass=true`（选区↔页面块高亮与跨块清除） | `Closed`, `releasedTargets: 0`, `presentedFrames: 62` |
| `v03-age-recover` | `crash` → `--file ... --stage recover` | `ap01.recovery pass=true, savedAfterRestore=true`（恢复后草稿内容写盘一致） | `Closed`, `releasedTargets: 0` |
| `v03-age-discard` | `crash` → `--file ... --stage discard` | `ap01.recovery pass=true`（丢弃草稿后磁盘文件不变） | `Closed`, `releasedTargets: 0` |

### 显式双进程生命周期（`--age-host` + `--age-client`）

| 场景（目录） | 执行动作与实测退出码 | 产物与资源回收 |
| --- | --- | --- |
| 正常关闭（`v03-2p-normal`） | 宿主收到 `774×1095` 页图并呈 18 帧后接收 `WM_CLOSE`：`host_rc=0`, `client_rc=0` | `host-summary.json`: `reason="Closed", releasedTargets=0`; `client-summary.json`: `exit="Closed"`; 旁车 `node.exe`（PID `13128`）已退出 |
| 异常强杀客户端（`v03-2p-killclient`） | 客户端呈 14 帧后被 `kill()`：`host_rc=0` | `host-summary.json`: `reason="Closed", releasedTargets=0`; 客户端旁车 `node.exe`（PID `47204`）随后自退（无残留） |
| 异常强杀宿主（`v03-2p-killhost`） | 宿主呈页图后被 `kill()`：`client_rc=1` | `client-summary.json`: `exit="HostLost"`; 旁车 `node.exe`（PID `27548`）随客户端退出关闭 |
| 断连后新管重开（`v03-2p-reopen`） | 新建管道 `autopub-007-reopen` 打开同稿再 `WM_CLOSE`：`host_rc=0`, `client_rc=0` | `host-summary.json`: `reason="Closed", releasedTargets=0, frames=14`; `client-summary.json`: `exit="Closed"` |
| 能力缺失负控（`v03-2p-noage`） | `--age-host --no-age` 与 `--age-client`：`host_rc=0`, `client_rc=1` | `hostDeclaresAge=false`; `client-summary.json`: `exit="CapabilityMissing", required="age/static-scene/1"`; 日志打印显式中文报错 |

### Iced 回退对照

- `v03-iced-main`（`--backend iced --auto --out .../v03-iced-main --stage main`）：退出码 `0`，`backend="iced"`, `ageCapability=null`, `engine="ace"`，0 fails / 0 aborts；`ap05.export pass=true`（`b5194e0a169ddbbc0b2cbc85fa4d9989b0c1cbb0cc0d0ae364e8864696fc5937`，194,458 字节）。

## 5. T-04 V-04 Windows 默认入口 ACE + AGE 联合验收

启动命令（不传 `--backend`）：`target\release\auto-pub.exe --auto --out D:\autostack\plan-artifacts\plan-007\v04-default --stage main`，退出码 `0`：

- **默认后端与能力协商**：`app.start.backend == "age"`，`ageCapability == "age/static-scene/1"`，`age.adopted.adopted == true`。
- **AGE 前台帧**：共记录 30 条 `age.frame`（末帧 `revision: 412`, `presentedFrames: 389`, `imageOps: 2`, `ageSceneCount: 1`, `meshUploads: 13`, `scale: 2.25`, `physicalSize: [2880, 1800]`, `targetPngSha256: "b03a0dc8b4dec1de22d44a7d1c93046643c62b97c5b4aa984b5f183f269cffc7"`）。
- **ACE 执行身份**：`session.opened` 与 16 次 `layout.settled` 均报告 `engine: "ace"`, `autoEngine: "ace"`, `autoVersion: "auto 0.1.0+v0.6-pre-1277-legacy-retire-15-ge7f219c"`, `autoSha256: "e91add421e0a0f23efe43bbe218f370ab1530af5837b3dfdb56e9f44b6b9992a"`。
- **全工作区与 PDF 导出一致性**：`AP-01..05` 共 0 个失败 / 0 个中止（单栏首次导出 `ap05.export` 散列 `30185effc752e2bf9c0dec4fb9b7a6e79122abb07f706475b9ba6f2bba6c9be6` 194,458 字节；切回双栏确认覆盖 `ap05.confirm_overwrite` 散列 `0bff7b311cd79e18682a2f06b280dde49766bea1df3e9e7c9b7e43b814b5d279` 195,355 字节，均与预览产物 `expected` 一致）。
- **PDF 几何验证**：`tests/pdfgeom.py < v04-default/export/paper.pdf` 输出 `4` 页 A4（`595.28 × 841.89` pt），第 2 页左栏 `42` 行、右栏 `15` 行，文本与散列一致。
- **退出回收**：`age.shutdown` `reason: "Closed", releasedTargets: 0, presentedFrames: 391, meshUploads: 13`，`age.client_exit` `clientExit: "Closed"`。

## 6. 规范增量与文档更新

- **SD-01**（[设计 §5](../../design.md#5-文件版本与应用边界)）：更新 Windows 默认 AGE 路径、`SurfaceRuntime` 宿主与 RenderQueue 架构、`age/static-scene/1` 能力要求及 `--backend iced` / `AUTOPUB_BACKEND=iced` 显式对照/回退。
- **SD-02**（[原生论文工作区规范](../../specs/native-paper-workspace.md)）：补充 `viewportEpoch` + `displayRevision` 绑定拒绝旧帧、`SurfaceRuntime` + RenderQueue 帧合成约束、主线程对话框桥接、键盘修饰键合并及断连回收契约。
- 同步更新 [交付路线](../../roadmap.md)、[README](../../../README.md) 与 [上游缺口 O-09](upstream-gaps.md#观察)。
