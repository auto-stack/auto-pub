# PLAN-003 排版会话接入与论文版式：结果

执行日期：2026-12-04 · 平台：Windows 10.0.26200 x64 · 测试：`node --test tests/session.test.mjs`、`node tests/perf.mjs <out.json>`、`cargo test --release --lib`

## 1. 交付

| 件 | 内容 |
| --- | --- |
| `tools/session-host.mjs` | 会话适配器：以 JSON Lines（stdio）把 AutoDown 085 的 `PreviewSession` 暴露给原生壳。操作 `ping / toolinfo / open / edit / state / page / pdf / snapshot / outline / close`；每个进程一个文档身份（资源根）；参数校验沿用出版规范错误码 |
| `crates/auto-pub/src/session.rs` | 原生端 `SessionClient`（无窗口子进程、读线程、优雅关闭） |
| `crates/auto-pub/src/preview.rs` | `PreviewModel`：修订号/待应答表/旧结果隔离/页图有界缓存/大纲与快照请求 |
| `tests/session.test.mjs` | 真实会话契约回放 P-01～P-05 + 依赖自检 |
| `tests/harness.mjs`、`tests/pdfgeom.py` | 夹具（环境、等待、PDF 几何核对、约 30 页样稿生成） |
| `tests/perf.mjs` | 首个可见页、热改、复用与回收的观测，结果 [`003/perf.json`](003/perf.json) |

## 2. 版本（`toolinfo`）

Node v25.2.1 · typst 0.15.2 · pypdfium2 5.15.2 · Pillow 12.3.0 · auto `0.1.0+plan-890-verified-r7-t19-116-gc879b3e` · AutoDown `680255b3`

## 3. 结果

| 验收 | 测试 | 结果 | 证据 |
| --- | --- | --- | --- |
| P-01 | `P-01 …2 栏及 1 栏` | 通过 | 同一 `paper.ad`：双栏 4 页，第 2 页起右半栏起始正文行 15 行；单栏 4 页，右栏行 0。两份 PDF 散列与清单散列均不同；六个标题（中文按原文、拉丁按字母多重集）在两份 PDF 里都存在；纸张尺寸相同；`.ad` 字节不变；修订各自的快照记录自己的 `columns` |
| P-02 | `P-02 …版本竞争` + Rust `preview::tests`（5 项） | 通过 | 连续提交修订 2/3/4 后，修订 2、3 的 `page`/`pdf` 返回 `E_PREVIEW_STALE`；修订 4 的页图带新 ETag；换方案后快照记录新参数；关闭后在另一目录重开，来源文件全部指向新文档，旧会话的修订号查不到快照。客户端侧：`stale_page_and_pdf_replies_are_dropped_after_the_display_moves`、`replies_from_the_previous_document_are_ignored`、`page_cache_is_bounded_to_wanted_pages_of_the_display_revision` |
| P-03 | `P-03 …悬空引用` + Rust `failed_revision_keeps_last_good_pages_and_blocks_export`、`pending_revision_is_not_exportable` | 通过 | `(#sec-nope)` → 修订 2 `error`，诊断含 `E_REF_DANGLING`；显示仍是修订 1（散列不变），修订 1 的页图仍可取；修订 2 与不存在的修订都拿不到 PDF 或页面；修复后进入修订 3 成功版，散列回到初版，可导出 |
| P-04 | `P-04 …关闭回收` | 通过 | 导出字节 SHA-256 = `pdfHash` = 页面所依据的 PDF 散列 = 几何核对脚本读到的散列；页数在页图清单、来源映射与 PDF 三方一致；来源页码不越界且与 PDF 文本对得上；`close` 后会话目录被删除，重复关闭返回 `already:true`，再 `state` 返回 `E_HOST_STATE`；重开后排版成功 |
| P-05 | `P-05 …资源与版式参数` | 通过 | 原样重复提交：新修订号、`timings.layout.hit:true`、PDF 散列不变（排版复用）；替换图片：清单记录新图片散列、生成新排版；图片损坏 → `E_TYPST_COMPILE`，图片缺失 → `E_RESOURCE_MISSING`，都保留上次成功页且不可导出，修复后恢复；`paper: a5` 页面宽度 595.28 → 419.53 pt |
| T-01 | `T-01 依赖自检` | 通过 | `toolinfo` 报告上表版本；缺依赖时 `pythonError` 字段给出命令与原因，不崩溃 |

```
ℹ tests 6   ℹ pass 6   ℹ fail 0        (tests/session.test.mjs)
test result: ok. 21 passed; 0 failed    (cargo test --release --lib，含 preview::tests 5 项)
```

## 4. 性能观测（`node tests/perf.mjs`）

| 样稿 | 页数 | 首个可见页（含首张页图） | 热改一次 | 原样重复提交 | 其中 Auto 模板求值 / Typst 排版 |
| --- | --- | --- | --- | --- | --- |
| `paper.ad` | 4 | 3.0 s | 2.4–2.6 s | 0.19 s | 2.0 s / 0.26 s |
| 生成的长样稿（25 份正文，5.4 万字符） | 34 | 76.7 s | 80–82 s | — | 64.5 s / 0.7 s |

长样稿的数字与并行编译同时测得，单独测得约 65 s。两档的瓶颈都在 **Auto 模板求值**（`timings.auto`），且随篇幅超线性增长；Typst 排版 34 页只需 0.7 s。

## 5. 给上游的缺口与观察

| 编号 | 仓库 | 现象 | 复现 | 建议 |
| --- | --- | --- | --- | --- |
| G-03 | auto-man / auto-down | Auto 模板求值随篇幅超线性增长：4 页 2.0 s，34 页 64.5 s，长文档每次修改都要等一分钟以上，实时预览不成立 | `node tests/perf.mjs out.json`；`docs/plans/evidence/003/perf.json` 的 `timingsFirst.auto.ms` | 分析 `templates/main.at` 求值的热点（重复正文被多次遍历？），或对未变章节做增量求值 |
| O-03 | auto-down | 同一稿件跨会话重新排版，PDF **字节**散列不同（页数与提取文本一致），应是每次编译写入新的时间戳；同一会话内复用排版时散列一致 | `tests/session.test.mjs` P-04 末尾的断言 | 若需要可复现构建，固定 Typst 的 `creationTimestamp` |
| O-04 | auto-down | `E_RESOURCE_MISSING` 只有相对名（`Image not found: assets/fusion.svg`），不带解析后的绝对路径；`E_TYPST_COMPILE` 的路径指向会话临时目录 `images/assets/fusion.svg`，不是作者的源目录。另存后「归因到新根」因此只能靠相对名 + 文档路径自行拼出 | P-05 的 `missing`/`corrupt` 两步 | 诊断的 `details` 带上 `resolvedPath` |
| O-05 | AutoPub 侧车（已修） | `toolinfo` 的 Python 探针把 pdfium 版本对象直接放进 JSON，报 `pythonError` | `d.call('toolinfo')` | 改为 `str()`（本次已修） |

「仅倍率复用排版」在本会话里对应两件事：客户端缩放不改修订号（001 的 N-01 已证）；原样重复提交复用排版（P-05 已证）。会话本身没有倍率参数。

## 6. 范围说明

- 传输方式选 stdio 子进程：可直接从仓库启动、随应用退出回收、关闭行为可复现（P-04）。未使用本地 HTTP 端点。
- 页图按「需要的页」请求并带 ETag；应用端缓存只保留当前显示版本（Rust 单测覆盖）。长文档的按需取页在 004 里仍是全量页图，见 004 的未完成项。
- 未改 AutoDown 任何文件。
