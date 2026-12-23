# PLAN-003 交付报告 · 排版会话接入与论文版式

2026-12-23 · 状态：已交付（合入并归档）。Plan r1（归档：`../plans/archived/003-publishing-session-and-presets.md`），正式复审：[../reviews/003-publishing-session-and-presets.md](../reviews/003-publishing-session-and-presets.md)。原实测：[003 结果](../plans/evidence/003-results.md)；后续执行端与取页证据：[006 报告](006-ace-publishing-runtime.md)、[011 结果](../plans/evidence/011-results.md)。

## 交付范围

- 建立可复用出版会话旁路与客户端：打开、完整快照编辑、状态、页图与来源、当前 PDF、关闭；参数校验、请求合并/过期隔离、资源根切换重建会话、原子文件/方案边界。
- 双栏论文与单栏报告共用同一 `.ad` 并输出可核对不同栏结构的 PDF；P-01～P-05 契约场景全部通过。
- 原 T-04 遗留的「原生应用端仍请求全部页图」尾项随 011 交付并按可见页 + 前后各一邻页按需取页、有界缓存；本次在最终 main 上复跑统一 Rust 与 `session.test.mjs`（8/8，墙钟 173.4372s）确认会话契约未回退。

## 验证摘要

- 最终 main Rust dev/test 预编译 19.9648s，预编译二进制合计 63/63 pass（分组表见正式复审）；`session.test.mjs` 8/8 pass（0 跳过），`web-export.test.mjs` 3/3 pass。
- 011 原生几何与真实长稿验收确认：首屏只等可见页、稳定缓存 ⊆ 可见±1、旧/迟到页不污染前台、预览 PDF 与导出文件 SHA-256 一致、关闭释放干净。

## 剩余限制

- 003 原性能基线以旧 AutoVM 记录；现行默认执行端为 ACE（006 交付），`legacy` 在现行 AutoMan 退役并具名失败。
- 长稿模板求值耗时（34/41 页单次百秒量级）仍由 AutoDown 088 跟踪；`news` 复杂复合条目完整性等非本计划验收项按路线跨仓记录跟进。
