# AutoPub

AutoPub 是基于 AutoUI 的 AutoOS 文档创作与出版应用。它与知识库应用 AutoJade 共享 AutoDown 文档格式，独立支持本地稿件。作者在同一份源稿中写作，可交付 PDF 或离线网页。

打开 [blog.ad](tests/fixtures/blog.ad)，点“网页”，选择经典随笔、现代博客或技术文章。可调整字号、栏宽和强调色。点“手机 375”或“桌面 1280”在本机浏览器预览。确认输出目录后点“导出网页”，复制整个目录即可离线阅读 `index.html`。数学内容使用 AutoDown 引擎的 KaTeX 生成 MathML。网页单独判断是否可交付，PDF 模板有诊断时也能使用。[支持范围和验证](docs/plans/evidence/010-results.md)

Windows AGE 默认打开 AutoDown 可视化编辑器。点击稿件旁的“源码”可切到同一份原稿，也可用 `auto-pub --source` 启动。选中文字后用“加粗”按钮设置或取消强调。Ctrl+B 和 Ctrl+G 继续在稿件与 PDF 间定位。若选区跨过无法还原的标记，应用保留原稿并提示改用源码。

先保存稿件，再选中文字点“批注”或“私人标记”。只放置光标时，操作作用于当前源行。侧栏“笔记”可添加整稿笔记、定位、解决或重开。原句改写后，在正文选中新位置，再到“待定位”点“重连”。私人记录以明文保存在本机，另存新稿不会带走笔记。退出前请确认保存成功。[存储与导出验证](docs/plans/evidence/012-results.md)

选中文字后用“配色”（Ctrl+Shift+H）设置字色和底色。方向键选择，Enter 应用，Esc 取消。版式面板的“黑白”将字色改为下划线、底色改为浅灰。输入 `/` 搜索标题、列表、提示或代码块。

构建需要同级 `auto-down`（`master` 已含 089 配色、010 静态 HTML 与 090 长稿 stdin 入口）、含原生选区/调色板/`source.autodown` 语法的 `auto-ui`，以及内置预算支持的 `auto-lang`（`e8fbe95a9` 及以上代码）。除完整 `pnpm --filter @autodown/engine build` 外，也可用引擎目录下的 esbuild 0.28.1 显式重打解析器：`./node_modules/.bin/esbuild src/parser.ts --bundle --format=esm --platform=node --outfile=dist/parser.js`。长稿已支持按需取页与 41 页真实稿验收（[011 交付报告](docs/reports/011-long-document-preview.md)）；各已归档计划见[计划索引](docs/plans/README.md)。

- [产品与界面设计](docs/design.md)
- [交付路线](docs/roadmap.md)
- [实施计划](docs/plans/README.md)
- [界面参考图索引](docs/ui-references.md)
- [原生论文工作区规范](docs/specs/native-paper-workspace.md)

## 运行（阶段 1，Windows）

AutoPub 在 Windows 上默认以 AGE RenderQueue + `SurfaceRuntime` 原生窗口运行（启用 `ui-age` 特性；`--backend iced` 或 `AUTOPUB_BACKEND=iced` 保留 Iced 对照与回退路径；也支持 `--age-host <pipe>` / `--age-client <pipe>` 独立双进程与 `--age-scale <倍率>`、`--dpi-unaware`、`--no-age` 调试参数），排版经 `tools/session-host.mjs` 旁车复用同机 AutoDown 085 的 `PreviewSession`。需要同级的 `../auto-ui`、`../auto-lang`、`../auto-down` 检出，以及 `../auto-man` 构建出的 `auto` 可执行文件。

编辑器依赖已包含 AutoUI PLAN-168、PLAN-166、RenderQueue `SurfaceRuntime` 和 AutoLang PLAN-1320 的同级源码，宿主初始化使用 `auto-host-runtime`。微软拼音兼容性移出支持范围。默认出版会话现已切换为 ACE（AutoMan `e7f219c` 及之后含多模块脚本入口的 release 构建，`../auto-man/target/release/auto.exe` 优先于 `target/debug`；也可用 `PLAN082_AUTO` 指定）；需要对照旧 AutoVM 路径时，可在打开会话时传入 `engine: 'legacy'` 或设置 `AUTOPUB_AUTO_ENGINE=legacy` 并把 `PLAN082_AUTO` 指向旧版构建（如 AutoMan `dc6edc48`）。`paper.ad` 4 页样稿、4/5/34 页三档压力稿及 41 页非重复真实选编稿均已通过默认 ACE + AGE 路径验收；G-05/G-06 已由 AutoDown PLAN-090 解除（默认入口经标准输入传正文，宿主注入局部 800M 步 / 64 MiB 槽预算）。长稿单次模板求值本身仍较慢（AutoDown 088 跟踪）；旧 `legacy` 在现行 AutoMan 上退役。

`../auto-down` 必须先装依赖并构建引擎：出版层的 `host/doc-parse.mjs` 引用未入库的 `packages/engine/dist/parser.js`，缺少时会话打不开文档。

```powershell
cd ../auto-down/autodown
pnpm install --frozen-lockfile
pnpm --filter @autodown/engine build
```

```powershell
# 1) 排版环境（一次性，在仓库根目录执行）：typst 0.15.2 / pypdfium2 5.15.2 / Pillow 12.3.0
python -m venv .tools/venv
.tools/venv/Scripts/python.exe -m pip install --only-binary=:all: -r ../auto-down/autodown/prototypes/publishing/host/preview-requirements.txt
# 2) 模板执行端（ACE）：默认取 PLAN082_AUTO（未设则 'auto'；harness 优先 release 后 debug）。
#    本机 ../auto-man/target/debug/auto.exe 仍为旧版（他任务基线占用未覆盖），已验证含 090 预算与 AutoLang e8fbe95a 的 dev 二进制位于：
$env:PLAN082_AUTO = "D:/autostack/plan-artifacts/autopub-011-tools/auto.exe"
$env:AUTOPUB_ACE_AUTO = $env:PLAN082_AUTO     # SHA-256 fadea01a717b2863773e6749d6b1c3258116e8708668f3223f2d97e5eb2478cb
$env:AUTOPUB_AUTO_ENGINE = "ace"
# 3) 解析器准备（确认 AutoDown parser.ts 变更后 dist/parser.js 最新）：在 ../auto-down/autodown/packages/engine 执行
#    ./node_modules/.bin/esbuild src/parser.ts --bundle --format=esm --platform=node --outfile=dist/parser.js
# 4) 构建与启动（长稿正式验收用 release；日常回归用 dev/test）
cargo build --release --offline --locked
target/release/auto-pub.exe [路径\稿件.ad]
# 5) 测试（日常 dev/test 配置）
cargo test --offline --locked -- --test-threads=1
node --test tests/session.test.mjs            # 出版会话契约 P-01～P-05、T-01、E-01～E-02（默认 ACE）
node --test tests/web-export.test.mjs         # 三套离线网页与配色、失败回滚
node tests/perf.mjs out.json                  # 4 / 5 / 34 页三档 ACE 观测（默认三档均可成功并释放）
```

换 Python 或样稿位置时用环境变量：`AUTOPUB_PYTHON`、`AUTOPUB_AUTODOWN`、`AUTOPUB_SESSION_HOST_FILE`。缺依赖时应用的诊断面板会给出旁车错误，`node tests/drive.mjs` 可直接向旁车发请求排查。

| 快捷键 | 操作 |
| --- | --- |
| Ctrl+O / Ctrl+N | 打开 / 新建 |
| Ctrl+S | 保存（未命名稿转入另存） |
| Ctrl+B / Ctrl+G | 源稿光标处 → 页面；选中的页面块 → 源稿 |
| Ctrl+J / Ctrl+K | 下一个 / 上一个页面块 |
| Ctrl+D | 诊断抽屉（收起 / 展开） |
| Ctrl+L | 导航栏「文件」页里的版式方案面板；版式工作区在顶部「版式」页签 |
| Ctrl+F | 查找栏（正则高亮，「下一个」跳转） |
| Ctrl+E | 导出 PDF |

另存、版式方案文件（`<稿名>.autopub.json`，用「保存为默认方案」写入）与恢复草稿（`%LOCALAPPDATA%\AutoPub\recovery`）的规则见 [002 结果](docs/plans/evidence/002-results.md)。当前状态与未完成项见 [实施计划](docs/plans/README.md) 与各计划的结果文档。

## Linux

在 WSL2 Ubuntu 22.04（WSLg）上验证过：`cargo build --release`、`cargo test --release` 与 `node --test tests/session.test.mjs`（6 / 6）通过；应用启动 10 次里 6 次在 2～3 秒自行退出，原因在后端、未定位（[上游观察 O-07](docs/plans/evidence/upstream-gaps.md)）。真实 Linux 桌面未测，原生取证脚本（`--auto` 各阶段）在 Linux 上不可用。

与 Windows 不同的准备步骤：

- Python 依赖装进某个 Python 环境（如 `pip install --user -r ../auto-down/autodown/prototypes/publishing/host/preview-requirements.txt`），`auto` 优先取 `../auto-man/target/release/auto`（其次 `target/debug`）；不在默认位置时设置 `AUTOPUB_PYTHON`、`PLAN082_AUTO`。
- `node` 要在 `PATH` 上，或设置 `AUTOPUB_NODE`；跑测试时 `PLAN085_PYTHON`、`PLAN082_AUTO`、`AUTOPUB_AUTODOWN` 同样生效。
- 模板使用 Noto Serif SC / Noto Sans SC。缺字体时仍能排版，但状态是 `warning`（`unknown font family`），版式与 Windows 不同。
- WSL 里 cargo 会继承 Windows 侧 git 配置的 `http.proxy`；代理在 WSL 里不可达时先执行 `export CARGO_HTTP_PROXY=""`。

记录见 [005 结果 §12](docs/plans/evidence/005-results.md)。
