# PLAN-002 源稿编辑与文件工作区：结果

执行日期：2026-12-04 · 平台：Windows 10.0.26200 x64 · 测试：`cargo test --release --test workspace`、`cargo test --release --lib`、`cargo test --release --test editor_ime`

## 1. 交付

| 模块 | 内容 |
| --- | --- |
| `crates/auto-pub/src/doc.rs` | `DocumentState`：新建/打开/保存/另存；换行探测与保留；同目录临时文件 + 改名的原子替换；写入前核对打开或上次保存时的文件版本，写入后回读核对；`EditSnapshot`（修订号、路径、资源根、文本）与 `DocumentEvent`；行号 ↔ UTF-16 偏移 |
| `crates/auto-pub/src/outline.rs` | 源稿大纲：消费旁车 `outline` 返回的 AutoDown 真实标题与范围；范围过期时退回标题行 |
| `crates/auto-pub/src/presets.rs` | 可选的 `<稿名>.autopub.json`（schema 1、选中方案、名称、模板与版本、显式参数）；内置「学术论文」（2 栏）与「单栏报告」（1 栏）；参数校验规则与 `tools/session-host.mjs` 一致 |
| `crates/auto-pub/src/recover.rs` | 恢复草稿存 `%LOCALAPPDATA%/AutoPub/recovery/<路径散列>.draft.json`，记录草稿文本、已保存文本与磁盘身份；恢复/丢弃都是显式选择 |
| `crates/auto-pub/tests/workspace.rs` | E-01～E-05，全部在临时目录执行 |

## 2. 结果

| 验收 | 测试 | 结果 | 说明 |
| --- | --- | --- | --- |
| E-01 | `e01_open_edit_save_reopen_round_trip` | 通过 | CRLF 中文样稿打开→编辑→保存→重开内容一致，磁盘仍是 CRLF；保存结果经旁车 `outline` 由 AutoDown 解析，`fallback:false`，标题 `intro/method/conclusion` 带真实范围。IME 写入/撤销/重做在编辑器核心层由 `editor_ime` 覆盖（撤销受 G-02 阻断）；「选择大纲标题」、键入/撤销/重做、保存与重开的原生操作已在 004 取证（[004 结果](004-results.md) 的 `ap01.outline`、`ap01.typing`、`ap01.save`、`ap01.reopen`）；真实输入法仍未验证 |
| E-02 | `e02_save_as_switches_resource_root` | 通过 | 另存到含不同同名图片的目录后 `resource_root()` 指向新目录；再另存到无图片目录后图片缺失；原文件散列不变。**「出版层归因到新根」在 003 的会话层验证**，本测试只验证资源根切换 |
| E-03 | `e03_external_change_conflicts_without_losing_either_side` | 通过 | 外部改写 → `Conflict(Modified)`，外部移走 → `Conflict(Removed)`；磁盘与编辑内容都保留；另存可用；模拟写入失败 → `Failed`，目标散列不变、无残留临时文件、编辑内容保留 |
| E-04 | `e04_presets_round_trip_and_corrupt_file` | 通过 | 两套方案保存、切换、重开；`.ad` 散列不变；缺省读取不写盘；损坏文件返回行列号与原文且文件保持原样；不兼容 schema 返回 `Incompatible{schema:99}` |
| E-05 | `e05_recovery_offers_restore_or_discard` | 通过 | 草稿与磁盘稿不同；选择前磁盘散列不变；恢复只把文本交给编辑器（未保存状态）；丢弃删除草稿；未命名稿与有路径稿的草稿互不串扰 |

```
test result: ok. 16 passed; 0 failed   (--lib)
test result: ok.  2 passed; 0 failed; 1 ignored   (--test editor_ime，忽略项即 G-02)
test result: ok.  5 passed; 0 failed   (--test workspace)
```

## 3. 未完成与上游缺口

| 项 | 状态 |
| --- | --- |
| T-02 编辑控件界面接线 | **部分**：行号、撤销/重做、大纲定位到源稿、查找（Ctrl+F，正则高亮）、选区起点显示已在 004 接线并取证；语法高亮用的是 Markdown 着色近似，AutoDown 自己的语法定义与「选区 ↔ 页面块」高亮未做 |
| E-01「以 IME 写入」 | **未验证**（脚本无法合成真实输入法）；IME 提交后撤销受 [G-02](001-results.md) 阻断。E-01 因此未完全满足 |
| T-04 冲突/恢复的对话框 | 状态机与数据已验证；对话框界面在 004 |
| 125%/150% DPI、真实输入法 | 125%/150% DPI 已于 2026-12-05 在 001 探针与 004 主流程实测通过，本计划的 E-01～E-05 没有在这两档重放；真实输入法经用户人工验证不通过（G-02，见 001/004 结果） |
