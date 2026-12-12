# PLAN-010 r1 · 网页输出验证

2026-12-13，Windows x64。AutoPub c01fe24、9ce0284 和 AutoDown 34116a6、e26c895。使用 AutoUI f70c5c05 与 AutoDown 089 解析器。工作树根 `C:/Users/zhaop/.codex/worktrees/pub-010`，临时目录 `D:/autostack/plan-artifacts/plan-010/autopub`。日常开发与测试用 dev 配置，未测 release。Cargo 暂存仅重定向同级仓库依赖，源文件逐一校验，沿用 008 增量缓存。以下计时单位秒，包含进程启动、退出与清理。准备分列，未单计发现和清理，不扣等待。各组均无跳过。

## V-01 与 V-03

- 用现有 esbuild 打包 engine/src/parser.ts 至 dist/parser.js，0.1372368。用 AutoDown 引擎依赖的 KaTeX，通过 AUTODOWN_KATEX 指向已准备的本机包，AUTOPUB_AUTODOWN 指向工作树 publishing。直接回放 [blog.ad](../../../tests/fixtures/blog.ad) 为 0.0986768。技术版标题在 9、18、31 行，两个重复标题可独立到达。引用同一脚注两次均有回链。额外拒绝 Mermaid、表格、知识库及查询的探查 0.1289196。
- 运行 `node --test tests/web-export.test.mjs`，初次 3/3 共 0.1977286。接入交付确认后复跑 3/3 共 0.1819335（0.0344488、0.0105499、0.0315997）。可复制代码中的尖括号被转义。未知节点、错误脚注、越界图片与无效样式拒绝。更改修订、路径、正文、参数、构建中替图均失效。覆盖前取消、缺图、注入写入失败和已有陌生文件都保留旧包。恢复后交付成功。
- 用 tests/harness.mjs 的真实旁车打开 [color.ad](../../../tests/fixtures/color.ad)，同修订取 PDF、生成 HTML 再取 PDF，逐字节相同。使用 006 留存的 AutoMan e7f219c-dirty、主检出 .tools/venv 与当前工作树的 session-host。首次独立集成探查 10.5388934 超过 10 秒，复测分段 6.7394459，排版 6.6174666，首次 PDF 到生成网页 0.0207758，含关闭 6.6817337。两次运行各自内部散列相等，跨会话不要求 PDF 字节相等。此项是独立全链路测量，非日常新增自动用例。

## V-02 与原生接入

- 设置 AUTOPUB_PLAYWRIGHT 为现有 Playwright 1.61.1 安装目录。运行 `node tools/check-web-layout.mjs <截图目录>`，离线 Chromium 8/8 组合共 2.4257786。三模板及 009 色样均在包改名后读取，375 与 1280 的文档滚动宽度分别等于视口。脚注、目录无断链，图片宽度 120，行内和块级 MathML 共 2 处，代码框单独滚动。蓝字和黄底为 #174CA2 和 #FFEE99。无外部资源请求。私有侧车与未知元数据哨兵均未入包，真实私人批注由 012 复验。
- 先 `cargo build --bin auto-pub --offline --locked -j 2`，再单独运行 `auto-pub --auto --stage web --out <新目录>`。初次构建 36.0333884，按钮参数类型推断失败，无执行。修复后构建 17.0890808，window-01 原生 1/1 共 4.4297257，关闭早于面板帧，未作画面证据。新增等候 AGE 实际呈现后构建 6.8287349，window-02 原生 1/1 共 3.474479。截图发现 PDF 诊断挤压，改为分行并区分导出目标。最终构建 6.4144346，window-03 原生 1/1 共 3.193255，web.roundtrip.pass 为真。预览、导出、取消覆盖、回版式和内容保留通过，web.png 已检查。样稿围栏让 PDF 单独报告 E_NODE_UNSUPPORTED，不影响网页交付。自动脚本直接检查外框和网页包，不弹出默认浏览器。真实浏览器加载上述网页由独立 Chromium 测量。
- 仅验 Windows AGE 和本机 Chromium。浏览器默认关联、其他平台、复杂 SVG、外部图片、表格和图形节点未纳入支持。移动网页包要复制整个目录。未做断电恢复、网络发布或真实用户资料测试。
