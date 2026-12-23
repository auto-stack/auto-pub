# PLAN-011 交付报告 · 长稿排版复验与原生按需取页

2026-12-23 · 状态：已交付（合入并归档）。Plan r1（归档：`../plans/archived/011-long-document-preview.md`），正式复审：[../reviews/011-long-document-preview.md](../reviews/011-long-document-preview.md)，规范：`docs/specs/native-paper-workspace.md` 的「长稿排版复验与原生按需取页」。完整逐轮与预算记录：[011 结果](../plans/evidence/011-results.md)。

## 交付范围与提交

- 原生工作区改为按视口计算可见页并按「可见页优先、前后各一邻页」请求页图；未加载页保留排版尺寸，就绪只等可见页（导出弹窗另保留首页）。页图与请求以 `(displayRevision, number)` 和显示身份清理，迟到旧页不污染前台。
- 上游输入与预算阻塞 G-05/G-06 由 AutoDown PLAN-090 解除：默认 ACE 出版使用 `ace_entry.at` 单参数经 stdin 接收完整 UTF-8 wire，宿主对自带入口注入局部 800M 步 / 64 MiB 槽预算。本次将 AutoDown 089 配色、010 静态 HTML 与 090 线性整合进 AutoDown `master`（代码 `02f2a02`，089 归档 `63299e3`），AutoUI 008 选区与 009 调色板、002 语法均在 `master`。
- 工具身份：AutoMan dev `auto.exe` 在 AutoMan `fab61ef` + AutoLang `master` `e8fbe95a9` 下以隔离 target 目录重建，SHA-256 `fadea01a717b2863773e6749d6b1c3258116e8708668f3223f2d97e5eb2478cb`（未覆盖被其他任务占用的默认 debug 路径）。
- AutoPub 011 分支线性叠在已合入的 008–012 之后：按需取页与模型提交经重基等价映射（`range-diff` 原 8 提交全 `=`），测量驱动、扩充实稿与规范提交见最终合入链；代码复审提交与文档后代的差量已在复审中验证。

## 验收结果摘要

| 范围 | 结果 | 关键实测与耗时 |
| --- | --- | --- |
| V-01 三档与失败隔离 | 默认 ACE 三档全 `success`（`engine=ace`、同一 AutoMan 散列、PDF 页数一致、`released=true`）；注入失败退出码 1 且另两档独立成功 | 正常 `paper` 4 页（排版就绪 13.93s，热改约 9.3–9.6s）、`middle` 5 页（18.79s，热改 18.0/21.6s）、`long` 34 页（113.31s，热改约 94–96s），正常总墙钟 409.433s；注入总墙钟 79.426s（long 记 `injected`、0 次尝试） |
| 上游 V-01 边界契约 | AutoDown `long-manuscripts.test.mjs` 9/9 pass（含 >32K stdin、取消、破管、预算反例） | 套件 23.081s，进程墙钟 23.160s，最大单例 5.699s <10s |
| V-02 按需几何 | 预览模型测试 8/8（复用未变 `preview.rs` 证据）；原生 `page-window` 终版构建通过 | 原生独立重跑 5.5795s：首屏缓存 `[15]`、末页 `[29,30]`、`releasedTargets=0` |
| V-03 真实长稿三轮配对 | 11 个固定历史来源、非重复真实选编稿；三轮页数 `[41, 41, 41]`（30–50 内）；候选全部预算与身份断言通过 | 首屏原生可见帧 141347.5ms vs 基线 138546.0ms（×1.020）；三处热改中位数 142308.7ms vs 144273.8ms（×0.986）；跳页 849.0ms vs 44635.0ms（基线跳页需等全稿页图）；app 峰值内存比值 ×0.752；编辑/恢复 PDF 均散列一致且 `cacheBounded=true`，退出 `releasedTargets=0`、无旁车残留 |

## 剩余限制

- 长稿实时编辑仍慢：dev AutoMan 模板求值使 41 页热改布局在百秒量级（基线与候选接近，011 优化的是取页/跳页/可见响应而非模板求值本身），内部归因与优化由 AutoDown 088 跟踪。
- 原生 V-03 按 011 §6 用显式 release `auto-pub.exe` 完成，日常 Rust 回归为 dev/test；未制作安装包或声明 Linux 桌面通过。Typst PDF 身份按同会话 `pdfHash` 与导出字节核对，不承诺跨进程字节稳定。
