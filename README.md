# AutoPub

AutoPub 是基于 AutoUI 的 AutoOS 专业文档创作与排版应用。作者在同一份 AutoDown 源稿中写作，通过切换 Auto 模板预览不同版式，并导出 PDF。

首个目标是论文写作与排版，之后扩展到书籍、报纸及其他专业文档。

- [产品与界面设计](docs/design.md)
- [交付路线](docs/roadmap.md)
- [实施计划](docs/plans/README.md)
- [界面参考图索引](docs/ui-references.md)
- [原生论文工作区规范](docs/specs/native-paper-workspace.md)

## 运行（阶段 1，Windows）

AutoPub 是 Rust 原生窗口（auto-ui-runtime 的 iced 后端），排版经 `tools/session-host.mjs` 旁车复用同机 AutoDown 085 的 `PreviewSession`。需要同级的 `../auto-ui`、`../auto-lang`、`../auto-down` 检出，以及 `../auto-man` 构建出的 `auto` 可执行文件。

编辑器依赖已包含 AutoUI PLAN-168、PLAN-166 和 AutoLang PLAN-1320 的同级源码，宿主初始化使用 `auto-host-runtime`。微软拼音兼容性移出支持范围。当前出版会话仍使用已验的 AutoVM 路径。AutoMan 已退役旧执行端的版本会报告 `ace.engine/legacy-retired`，此时把 `PLAN082_AUTO` 指向从 AutoMan `dc6edc48` 等支持该项目模板的版本构建的可执行文件。ACE 路径对当前样稿仍有模板语法诊断。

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
# 2) 模板执行端（AutoVM）：../auto-man/target/debug/auto.exe；不在该位置时设置 PLAN082_AUTO
# 3) 构建与启动（取证一律用 release，debug 帧耗时过高）
cargo build --release
target/release/auto-pub.exe [路径\稿件.ad]
# 4) 测试
cargo test --release                          # 文档状态、锚点、会话模型、工作区 E-01～E-05、编辑器输入法契约
node --test tests/session.test.mjs            # 出版会话契约 P-01～P-05
node tests/perf.mjs out.json                  # 4 页与约 30 页样稿的性能观测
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

- Python 依赖装进某个 Python 环境（如 `pip install --user -r ../auto-down/autodown/prototypes/publishing/host/preview-requirements.txt`），`auto` 是 `../auto-man/target/debug/auto`；不在默认位置时设置 `AUTOPUB_PYTHON`、`PLAN085_AUTO`。
- `node` 要在 `PATH` 上，或设置 `AUTOPUB_NODE`；跑测试时 `PLAN085_PYTHON`、`PLAN082_AUTO`、`AUTOPUB_AUTODOWN` 同样生效。
- 模板使用 Noto Serif SC / Noto Sans SC。缺字体时仍能排版，但状态是 `warning`（`unknown font family`），版式与 Windows 不同。
- WSL 里 cargo 会继承 Windows 侧 git 配置的 `http.proxy`；代理在 WSL 里不可达时先执行 `export CARGO_HTTP_PROXY=""`。

记录见 [005 结果 §12](docs/plans/evidence/005-results.md)。
