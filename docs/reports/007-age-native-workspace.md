# AutoPub PLAN-007 交付报告

2026-12-12 已完成终审并合入 `main`，受审实现为 `7b2023d`。四项任务（T-01～T-04）与 V-01～V-04 联合验收全部完成。 [归档计划](../plans/archived/007-age-native-workspace.md) · [终审记录](../reviews/007-age-native-workspace.md)

Windows 原生论文工作区默认后端已由 Iced 切换为 AGE RenderQueue + `SurfaceRuntime` 窗口宿主（[age_host.rs](../../crates/auto-pub/src/age_host.rs)、[app.rs](../../crates/auto-pub/src/app.rs)）。宿主声明 `age/static-scene/1` 能力并承载 Typst 真实页图帧、`viewportEpoch` + `displayRevision` 绑定防旧帧错跳、主线程 `#32770` 系统对话框桥接与断连靶标回收；`--backend iced` / `AUTOPUB_BACKEND=iced` 保留为显式对照与回退路径。 [产品与界面设计 §5](../design.md#5-文件版本与应用边界) · [原生论文工作区规范](../specs/native-paper-workspace.md)

## 验收

| 范围 | 结果 | 实测摘要 |
| --- | --- | --- |
| V-01 AGE 探针 | 通过 | `auto-pub-age-probe`（release `8b094d31...`）：`full` / `no-age` / `no-pointer` 全过，坏帧保留上一可见帧，`releasedTargets: 0` |
| V-02 DPI / 倍率与定位 | 通过（6 / 6） | `--dpi-unaware`（96 DPI / `1.0x`）、本机原生（216 DPI / `2.25x`）、`--age-scale 1.25` 与 `1.5` 全过，旧显示修订与旧 `viewportEpoch` 拒绝，`releasedTargets: 0` |
| V-03 单进程与双进程 | 全通过 | `main`、`v02`～`v05`、`crash → recover/discard`、双进程（`normal`/`kill-client`/`kill-host`/`reopen`/`--no-age`）与 `--backend iced` 对照全过 |
| V-04 Windows 默认入口 | 通过（ACE + AGE） | 无 `--backend`：`backend="age"`, `autoEngine="ace"`, 30 条 `age.frame`, `AP-01..05` 与 PDF 散列/`pdfgeom.py` 4 页 A4 一致，`releasedTargets: 0` |
| Rust 与 Node 回归 | 35 / 35 · 8 / 8 | `cargo test --release --offline -j 2` 35/35 通过；`node --test --test-concurrency=1 tests/session.test.mjs` 8/8 通过 |

详细数据与命令见 [007 结果](../plans/evidence/007-results.md)。

## 约束说明与归档清理

- 系统 DPI 说明：遵守不未经同意更改主机显示设置的规则，Windows“设置”滑块维持本机 `225%`（`216 DPI`），100% / 125% / 150% 由进程级 `--dpi-unaware` 与 `--age-scale 1.25 / 1.5` 实测覆盖。
- 上游观察 [O-09](../plans/evidence/upstream-gaps.md#观察) 记录了 AutoUI `AgeRenderHost`、`HeadlessFrameSource`、`8 MiB/s` 默认上传窗口与 `bitmap_cache_put` 可见性观察，无阻塞残余。
- 计划文档已归档至 [007-age-native-workspace.md](../plans/archived/007-age-native-workspace.md)，相对 Markdown 链接检查通过（280 / 280 正常，0 断链），并在合入 `main` 后清理工作树 `D:/autostack/.wt/pub-007/auto-pub` 及本地特性分支。
