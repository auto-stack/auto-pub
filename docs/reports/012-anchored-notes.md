# PLAN-012 交付报告 · 本地笔记、私人高亮与稿件批注

2026-12-23 · 状态：已交付（合入并归档）。Plan r1（归档：`../plans/archived/012-anchored-notes.md`），正式复审：[../reviews/012-anchored-notes.md](../reviews/012-anchored-notes.md)，规范：`docs/specs/native-paper-workspace.md` 的「本地笔记、私人高亮与稿件批注」。实测明细：[012 结果](../plans/evidence/012-results.md)。

## 交付范围与提交

- 提供整稿笔记、单行块或行内选区批注与私人高亮、查看/编辑/删除/解决/重开/重连。记录存于本机用户数据目录 `AutoPub/notes-v1`（自动化隔离目录），带锁、上版备份与原子写入；规范路径与已存正文 SHA-256 共同区分稿件，另存新稿不自动复制笔记。
- 改稿后结合位置映射、原文摘录与邻文上下文重连；删除、歧义或改写进入「待定位」，可人工重连，禁止自动绑到首处同文。未保存笔记拦截切稿与另存，写失败保留会话修改可重试。
- 私人记录只由工作区绘制，不进入 `.ad`、排版请求、PDF 或 HTML 包。
- AutoPub 落地提交：`3eb94074154d06b8478a2a9c87b7e168ba37cbf7`（`reviewed_commit`），`f855753208efb69fb7595b60fd56bbc16ceb21ba`（复审文档提交，`main` 经 `--ff-only` 到达；差量仅复审文档）。
- AutoUI `master` 已落地原生选区与调色板绘制：`7d46f469`（008 选区，此前已入）与本次合入的 `b16a0d81875afb8af166c92b46c865911fc5ec7a`（009 调色板 `88835fda` 重基到 `bf82ca836` 后，`range-diff` 为 `=`）。
- AutoDown `master` 已落地 090、089 与 010 上游静态网页：代码集成顶端 `02f2a02aa832521cec6e077eadc2ab21a47f4758`（含 090 的 stdin `ace_entry.at`、平衡拼接与局部预算；089 的 fg/bg 行内配色；010 的 `static-html.mjs` 与 `publishing.md` §30），089 归档记账提交 `63299e3`（仅文档）。
- AutoMan 工具：AutoMan `fab61ef855f339363f39808d5bd959fe76b11762` + AutoLang `master` `e8fbe95a9e78b7f9b661f975b921f305cfa050dc` 重建 dev `auto.exe`，SHA-256 `fadea01a717b2863773e6749d6b1c3258116e8708668f3223f2d97e5eb2478cb`（版本 `auto 0.1.0+v0.6-pre-1277-legacy-retire-80-gfab61ef-dirty`）。既有 `auto-man/target/debug/auto.exe` 因被其他任务占用未覆盖，测试全部经 `PLAN082_AUTO` 显式绑定本二进制。

## 验证与耗时

| 范围 | 结果与逐案耗时 | 总耗时与说明 |
| --- | --- | --- |
| 私人笔记持久化与映射回归 | `tests/annotations.rs` 预编译二进制 `--test-threads=1` 4/4 pass（含移动/歧义/删除撤销/另存隔离/冲突备份恢复） | 发现 0.0656s，运行 0.0619s（单进程整组，单案远低于 10s） |
| HTML 私人隔离（跨计划） | 复用 012 V-03 出版隔离证据与本次整合后 `web-export.test.mjs` V-02（私人侧车/笔记文件不入包）：哨兵未进入 HTML/CSS/元数据与 PDF | V-02 25.3142ms（本次实跑）；012 V-03 PDF/HTML 对照原实测 8.150s / 7.648s（复用） |
`node --test --test-reporter=tap tests/session.test.mjs`（dev，PLAN082_AUTO 固定为上述二进制） | 8/8 pass，0 fail、0 skip；逐案 duration_ms 依次 16942ms、35041ms、14468ms、17390ms、17220ms、277ms、8764ms、26181ms | 墙钟 136.435s（含 Node 启动与子进程清理） |
| 012 既有原生与编辑证据（复用） | 原生 `--stage notes` 复跑 pass 4.122s；预编译编辑器定向 19/19；旧目录拒绝复用 0.076s | 详见 [012 结果](../plans/evidence/012-results.md) |

- 统一 Rust 回归（合并交付前缺口补齐）：在 012 分支顶端 `f855753`（含 008、009、010、012 全部产品代码）+ 离线刷新 `Cargo.lock`（仅新增 `ace-frontend-autoparser`、`ace-source-ast`、`auto-parser-core` 三个本地路径包，无版本替换）执行 dev/test `cargo test --no-run --offline --locked -j 2` 预编译，准备 430.912s。随后直接运行预编译测试二进制（测试体无 Cargo 调用），环境显式绑定上述 AutoMan/AutoDown，单线程 `--test-threads=1` 运行：

| 测试二进制范围 | 结果 | 发现耗时 | 运行耗时 |
| --- | --- | --- | --- |
| 库单测 `src/lib.rs` | 22/22 pass | 0.0645s | 0.0279s |
| 主程序单测 `src/main.rs` | 25/25 pass | 0.2194s | 1.0655s |
| `auto-pub-probe` / `auto-pub-winit-ping` | 各 0 用例，exit 0 | 0.1447s / 0.0645s | 0.0147s / 0.0120s |
| `tests/annotations.rs` | 4/4 pass | 0.0656s | 0.0619s |
| `tests/editor_ime.rs` | 4/4 pass | 0.0124s | 0.5068s |
| `tests/workspace.rs` | 5/5 pass | 0.0081s | 0.2154s |

合计 60 项测试全部通过（另有 2 个零用例探针目标 exit 0），无跳过失败；本次合并未新增日常单测用例（无新增 ≤10s 新用例义务）。机器在预编译前后存在其他仓编译/测试，等待未计入测试运行秒数。

## 剩余限制

- 本机明文存储，无加密、账号、同步或多人回复；支持单行块与行内选区定位，跨行块定位不在首期限定范围。
- 退出前需保存笔记修改，未提交草稿不保证跨进程恢复；其他操作系统与安装包分发未实测。
