# PLAN-166 的 AutoPub 消费验收

2026-12-10 确认微软拼音移出 AutoPub 支持范围。验收覆盖编辑器接收的 IME 合成和提交事件，以及提交后的撤销和重做。其他具体输入法的现场验证本轮未执行。 [产品设计](../../design.md)

在 Windows dev 构建中验证 AutoUI 受审实现 `10393f7b`。该版本已通过 `f72a9373` 合入 AutoUI 本地 `master`。依赖为 AutoLang `f81dae3668`、AutoWeb `60ff12f`、AutoDown `6cdc263`。AutoPub 的主程序和探针均改用 PLAN-1320 提取的 `auto-host-runtime` 初始化宿主。原生出版继续使用 AutoMan `dc6edc48`。

| 关联验收 | 经过验证的表现 |
| --- | --- |
| 001 N-03 | 编辑器合成期正文保持不变；一次提交只产生一次编辑。原生文件对话框仍沿用既有实测。 [001 结果](001-results.md) |
| 002 E-01 | 连续提交能逐次撤销和重做；跨行替换可恢复原正文与选区。打开、保存、重开及 AutoDown 读取回归通过。 [002 结果](002-results.md) |
| 004 AP-01 | 撤销刚提交的多字文本保留先前换行；原生工作区在当前依赖上启动并生成真实页图。其余工作区路径沿用既有实测。 [004 结果](004-results.md) |

| 模块 | 结果 | 准备／发现 | 实际进程墙钟 |
| --- | --- | --- | --- |
| AutoPub `editor_ime` | 4/4，分别验证合成、换行、连续提交、选区 | 127.848 s／0.444 s | 分别 1.946／0.504／0.496／0.505 s |
| AutoPub `workspace` 的 E-01 | 1/1，排除其他 4 项 | 8.843 s／0.483 s | 0.475 s |
| AutoUI 编辑器核心、普通输入、只读控制 | 3/3 | 175.232 s／0.352 s | 分别 1.853／0.560／0.594 s |
| AutoPub 原生探针与原生工作区 | 各以真实样稿生成四页 | 复用测试准备产物 | 分别 5.199／5.019 s，计至排版就绪 |

测试准备分别运行 `cargo test --offline -j 2 --test editor_ime --no-run`、`cargo test --locked --offline -j 1 --test workspace --no-run` 和 AutoUI 的 `cargo test -p auto-ui-runtime --lib --offline -j 2 --no-run`。用例执行使用准备好的二进制。清理与端到端总用时未单独计时。
