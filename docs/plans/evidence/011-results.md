# PLAN-011 r1 · 长稿与按需取页

## V-01 输入与执行端

2026-12-13 · Windows x64，Node 25.2.1、Typst 0.15.2、PDFium 5.15.2。AutoPub d975c7c，AutoDown e26c895（含 089 色彩与 010 网页），AutoUI f70c5c05。用 `node tests/perf.mjs <报告.json>`，宿主为实际的 tools/session-host.mjs。每档单独 open、state、close。报告保留传输前与实际传给模板的 doc-wire 各自的 UTF-16 长度、UTF-8 字节数和摘要。layoutReadyMs 是旁车完成时刻，firstPngMs 是请求页图并收到回复的时间，原生首帧另计。收据暂存在 `D:/autostack/plan-artifacts/plan-011/autopub`。独立性能实验包含真实外部运行时，不进入日常新增单测。

| 样稿 | 原稿字符 / 字节 | 传输字符 / 字节 | ACE 对照 |
| --- | --- | --- | --- |
| paper.ad | 3002 / 6362 | 4839 / 8187 | 成功 4 页，含原始引言与尾部参考文献 |
| longSample(2) | 5175 / 11091 | 8387 / 14291 | G-05，执行 50,000,000 步后中止 |
| longSample(25) | 54073 / 118777 | 90091 / 154783 | G-06，E_DOC_WIRE_LINE，document wire is empty |

- 默认 `D:/autostack/auto-man/target/debug/auto.exe` 5ad481d-dirty（SHA-256 ce22a3463e6c1548b47bcd7d37b8c03cfc232857c66f4e3c330478d1f35dcb37）在模板语法处先失败，三档 0/3，整组 3.3096251 秒。加 `--fail=middle-2copy` 后首尾仍有独立失败记录，注入项归为 injected，5.0310192 秒。
- 对照执行端为 `D:/autostack/plan-artifacts/plan-006/autopub/man-target/debug/auto.exe`，e7f219c-dirty（555f51059e917f32d19d00f2dba7d3b8faa4b0e286a1cc5650c93fdef63073bf）。仍走 ACE。三档 1/3，全部释放，68.8789728 秒，依次 45.6169432、14.1142583、8.7210502 秒。短稿排版 12.102，首图 12.192，热改 16.118 / 8.049 / 8.055，原样重提 0.190 秒。同一用户环境，其他工作负载存在。未推断正式性能。
- AutoLang 90a8ed8874 的 project_script.rs 仍给项目脚本设置 5000 万步。Windows sysplat_win.at 的 pf_env_get_opt 仍传 32768，AutoDown 使用 PLAN083_WIRE。先查环境传输再查执行预算。完整长稿验收取决于上游。默认安装、对照二进制、原生几何夹具分列。

## 预定测试预算

测量前约定同机、同一可运行 ACE、同一 30–50 页实稿、相同缩放和窗口做三轮配对。原生首个可见页帧及三个位置热改的中位数不高于未优化中位数的 1.10 倍，稳定后跳页不超过基线加 1 秒，前台进程峰值内存不高于基线 1.10 倍，稳定缓存不超过可见页加左右各一页（打开导出时另允许首页）。关窗后无该会话子进程或残余页缓存。保持内容与 PDF 身份。没有可运行上游时先保留未优化提交 d975c7c，绝不将模拟页图、旧 VM 或短稿时间作为默认长稿基线。
