# AutoPub PLAN-007 终审

2026-12-12，同会话终审。工作树为 `D:/autostack/.wt/pub-007/auto-pub`，分支为 `plan-007-age-workspace`，基线为 `b1644fe`。

- `review_scope: final`，`outcome: pass`。AC-01～AC-04 与 V-01～V-04 在受审实现上全部通过。
- 受审实现提交：`7b2023d`（`crates/auto-pub/Cargo.toml`、`Cargo.lock`、`crates/auto-pub/src/age_host.rs`、`crates/auto-pub/src/app.rs`、`crates/auto-pub/src/wininput.rs`、`crates/auto-pub/src/app_script.rs`、`crates/auto-pub/src/bin/age_probe.rs` 与文档/规范基线；改动文件 0 警告、0 调试残留，未改动同级仓库）。
- Release 二进制：`target/release/auto-pub.exe` SHA-256 `b5ab4115f89eaf81baf178f0503003140622c3e694aa8e525a77fd160a09ee09`；`auto-pub-age-probe.exe` SHA-256 `8b094d31532c890a40059ce3e9c02ca8b52998dbe6bd147778b0b12b4ba47d67`；ACE 执行端 release `auto.exe` SHA-256 `e91add421e0a0f23efe43bbe218f370ab1530af5837b3dfdb56e9f44b6b9992a`。
- 规范增量：SD-01 已写入 [产品与界面设计 §5](../design.md#5-文件版本与应用边界)，SD-02 已写入 [原生论文工作区规范](../specs/native-paper-workspace.md)。

## 验收与复验矩阵

| 项 | 证据与复验结果 |
| --- | --- |
| AC-01 / V-01 探针 | `auto-pub-age-probe`（release）三项全过：`full`（`exit="Closed"`, 4/4 页载入、`pointerReturns=3`、`scroll` 递增、编辑器键入/撤销/重做通过、`badFrame.rejected=true` 且保留上一可见帧、`releasedTargets=0`）、`no-age`（`host=0, client=1, CapabilityMissing age/static-scene/1`）、`no-pointer`（`host=0, client=0, pointerReturns=0, releasedTargets=0`）。 |
| AC-02 / V-02 DPI 与定位 | 六组 AGE 运行全部退出码 `0` 且 `releasedTargets: 0`：`--dpi-unaware`（96 DPI / `1.0x`，`[1280,800] -> [1600,1000]`）、本机原生高 DPI（216 DPI / `2.25x`，`[2880,1800] -> [3600,2250]`）、`--dpi-unaware --age-scale 1.25`（120 DPI、`[2000,1250]`）与 `--age-scale 1.5`（144 DPI、`[2400,1500]`）；缩放/适合宽度不重排、宽窄窗口切换、第 2 页左右栏命中、旧 `displayRevision` 与旧 `viewportEpoch` 拒绝均通过。遵守不未经同意修改 OS 显示设置策略，未切换 Windows 设置滑块（100%/125%/150%/225% 由 `--dpi-unaware`、`--age-scale` 与原生高 DPI 覆盖）。 |
| AC-03 / V-03 单进程与双进程 | 单进程 AGE 覆盖 `main`、`v02`～`v05`、`crash -> recover`、`crash -> discard` 全部通过且 `releasedTargets: 0`；显式双进程（`--age-host` + `--age-client`）实证正常关窗（`0/0, releasedTargets=0`）、强杀客户端（`host=0, releasedTargets=0, node.exe` 无残留）、强杀宿主（`client=1, HostLost`, 旁车退出）、新管重开（`0/0`）与 `--no-age` 能力缺失（`CapabilityMissing`）；`--backend iced --stage main` 回退对照全通过（`exit 0`）。 |
| AC-04 / V-04 默认入口与回归 | Windows 默认入口不传 `--backend` 执行 `auto-pub.exe --auto --stage main`：`backend="age"`, `ageCapability="age/static-scene/1"`, `age.frame` 30 条（`presentedFrames=389, meshUploads=13, scale=2.25`）, `autoEngine="ace"`（`e91add42...`）, `AP-01..05` 全通过，单栏/双栏导出 PDF 散列与预览一致，[tests/pdfgeom.py](../../tests/pdfgeom.py) 验得 4 页 A4（第 2 页右栏 15 行），`age.shutdown reason="Closed", releasedTargets=0`。`cargo test --release --offline -j 2` **35 / 35 通过**，`node --test --test-concurrency=1 tests/session.test.mjs` **8 / 8 通过**（`41.10 s`）。 |

上游观察 [O-09](../plans/evidence/upstream-gaps.md#观察)（`AgeRenderHost` 固定尺寸、默认 `8 MiB/s` 上传预算、`poll_tick` 无脏门控、`bitmap_cache_put` 可见性）已准确归属并以 `auto-pub` 侧公开 API 闭环。详细实测数据见 [007 结果](../plans/evidence/007-results.md)，归档计划与交付报告见 [归档计划](../plans/archived/007-age-native-workspace.md) 与 [交付报告](../reports/007-age-native-workspace.md)。
