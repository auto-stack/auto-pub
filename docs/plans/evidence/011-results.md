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


补测 28d51e9 的执行身份与独立失败。注入中档失败后，对照 ACE 短稿仍为 4 页，长稿仍报输入空。三个记录齐全，共 44.9878726 秒。报告的 engine 来自 open 回执，避免把尚未打开会话的 toolinfo.engine 空值当作实际引擎。

## V-02 原生按需页面

206428f 的 PreviewModel 按可见页顺序请求后再加一侧各一页，PDF 导出面板另保留首页。按滚动偏移、视口、缩放、逐页高度和页间距计算，未加载的页保留尺寸。跨页移除图片、去重标记和请求编号，旧回包即使在重新进入同一页后也不会命中新请求。切稿和换修订按显示身份清理。此处约束 AutoPub 前台页图集合，未证明旁车及 GPU 内部缓存有相同界限。

- 先独立 `cargo test --no-run --lib --locked --offline -j 2`，40.9942794 秒。随后逐一运行 `preview::tests`，8/8，单案含启动与清理分别 0.0108312、0.0068751、0.0067650、0.0126073、0.0067529、0.0064096、0.0064669、0.0063707 秒。第 4、5 项为新增几何和延迟应答。发现未单计。
- dev 构建与运行分开。仅为 V-02 将 AUTOPUB_SESSION_HOST_FILE 指向 `tests/page-window-host.mjs`，启动 `auto-pub --auto --stage page-window --out <新目录>`。测试夹具使用 30 个 540×840 的带页码图，14、16 页响应延迟 600 ms。实际呈现经 AGE。首轮构建 19.228889 秒，window-01 用时 5.1636538，失败在旧跳转每 1200 单位只滚动 400 px。按有符号 16 位的滚轮消息分段并依实测校准，末页目标限制在可滚动区内。
- 重建 5.4914361 秒。window-02 用时 4.2951498 秒，已核对 page15.png 的 15 / 30 页及可见数字 15。夹具未声明大纲 fallback，补齐后复跑 window-03 共 4.2767458 秒，1/1，无跳过。第 15 页到达时缓存仅 [15] 且已就绪，稳定后 [14,15,16]。跳到第 30 页仅留 [29,30]。两次目标分别为 12096、25056，偏差均为 0。缩放及重新开稿后可见 25，缓存 [24,25,26] 全属新纪元，无旧选区。关窗 AGE releasedTargets=0、releaseError=null，进程已退出。未将几何夹具作为真实长稿或实际内存测量。

## V-03 仍待上游

真实稿三轮配对、热改、导出、内存、首帧及 AC-03 尚不可判通过。等待可运行的 Windows 默认 ACE 长稿路径。003、004 的原始未验记录继续有效，未发布 SD-01 为既成事实。

真实旁车回归 node --test tests/session.test.mjs，使用上述对照 ACE。8/8，零跳过，独立墙钟 143.0073419 秒，含启动和关闭。P-01～05、T-01、E-01～02 依次 16907.8632、35414.6412、15162.2366、18272.3445、18032.023、332.9777、9467.1087、29296.1163 毫秒。双栏与单栏仍各 4 页，右栏行数 14 / 0。

### V-03 待测实稿

用 `node tests/prepare-long-manuscript.mjs <全新目录>` 准备《AutoDown 出版与原生写作技术资料选编》。需要 AutoPub 与 AutoDown 完整本地 Git 历史及上述可用的解析器。八份固定文档对象来自 AutoDown e26c895 和 AutoPub d975c7c。只选正文与标题，排除表格、代码块和图片，简化内联格式并替换本机路径。此稿独立于 V-01 的复制稿和 V-02 的页图夹具。清单 reader.json 记录来源与三个唯一编辑点。原始按行抽取 0.3404341 秒，改为段落后两次分别 0.5115866、0.3794594 秒。两个目录中正文与清单逐字节一致，未发现用户目录、盘符路径或私人哨兵，检查 0.0221469 秒。

- reader.ad 为 46,003 个 UTF-16 单位、95,444 字节，SHA-256 3795068ac645a945b7f5050055a8cdac27785e0ef371041f9e3b53b6d73b3730。academic 的输入为 65,964 个 UTF-16 单位、115,467 字节，SHA-256 dbd3f355dbd3429b529c0802d276f7ebf926784ac6fbbe2d783853edf2beb116。
- 首中末三个“校读记录”的前缀分别在 UTF-8 字节 224、46554、95422 起。核对它们都在传输前的输入中。实际运行时，先确认默认引擎完成排版并符合 30–50 页要求，然后每次只替换清单指定的“校读”为“复核”，恢复并校验原文后再做下一处。若页数不符，先调整选编范围并重新冻结两组输入。
- 到此只完成真实稿输入准备和传输前的检查。没有拿推算页数、复制稿或模拟页图替代实际出版、三轮配对和资源验证。AC-03 继续未通过。

### 与 012 共用原生工作区

将 011 从 d975c7c 移到 012 复审提交 f855753 之上。range-diff 中 28d51e9、78b3bf5、c31b603、6da722f 分别等价于 9159c8e、db5d645、2808240、d0d9405。206428f 对应 baa5ee9，保留两组原生回放入口和截帧条件。预览模型文件不变，早期模型测试为复用。后续未优化对照使用 f855753，以便两侧都有本地笔记。

d0d9405 开发构建 28.4565393 秒。用同一二进制先连接几何夹具执行 page-window，window-04 共 4.9589048 秒。第 15 页在邻页之前就绪，跳到末页仅留 29、30，缩放切稿后显示 25、缓存 24–26。再恢复真实旁车执行 notes，window-05 共 4.4452998 秒，重复句批注定位、混合样式标记、重开均通过。两轮进程退出正常，均以事件断言通过为准。以上不影响 V-03 待验结论。

### G-06 最小复现与 G-05 区分

Windows x64，`node tests/check-wire-boundary.mjs`，0.4020821 秒，4/4，发现与清理计入。使用实际 publicationInputs 和 Node execFile 的环境传递，改以独立 Python 子进程测量 GetEnvironmentVariableW 的返回值，并核对按需读取后的 SHA-256。该命令不启动 Auto 编译或模板。首两项末尾含汉字和非 BMP 表情。长度均为 UTF-16 单位。

| 输入 | 容量 32,768 时函数返回值 | 按需读取后正文长度 | 内容核对 |
| --- | --- | --- | --- |
| 32,767 | 32,767 | 32,767 | 一致 |
| 32,768 | 32,769 | 32,768 | 一致 |
| 中稿 | 8,387 | 8,387 | 与 V-01 相同，31d131cad4189bca1c2f68d9cab30ceb9ea485f69f6c5e25cc518621c4e54a73 |
| 长稿 | 90,092 | 90,091 | 与 V-01 相同，37cb6d15831da22f8d5b0a8a5641bef5208d64a7db667a3b046efa15f9985031 |

再用 V-01 的 006 留存 ACE 对照，逐次启动下面的最小入口。只打印长度，不含模板、版面、参考文献和 AutoPub 逻辑。在单独 PowerShell 进程中运行，PLAN082_AUTO 指向上述二进制。

```powershell
$env:AUTO_ACE_CANDIDATE = '1'
$env:AUTO_ACE_SCRIPT_SYS = '1'
$env:AUTO_ACE_WALL_MS = '30000'
foreach ($size in 32767,32768,90091) {
    $env:PLAN083_WIRE = 'a' * $size
    & $env:PLAN082_AUTO (Resolve-Path tests/fixtures/wire_length.at).Path
}
```

首试的模块名带连字符，三个进程均在模块名校验失败，0.1334727、0.0529515、0.0545072 秒。改用下划线后，三次退出码均为 0，实测 32,767 → 32,767（1.9842761 秒）、32,768 → 0（0.8313171 秒）、90,091 → 0（0.6463801 秒）。进程成功退出不能证明数据已读全。修复验收要求三个值都与输入一致，或者由上游更换输入契约并在真实模板入口验证同一摘要。

AutoLang 90a8ed8874 的 av-core/src/platform_io.rs 在返回值超过可用容量时映射为错误 234，sysplat_win.at 的 pf_env_get_opt 传 32,768 并在失败时返回 None，env.at 的 get 对 None 返回空串。独立子进程能够完整接收长稿。中稿在这个阈值以内，增加输入容量不会解决 G-05。只放宽执行步数也不会恢复已经读空的长稿。本次没有修改 AutoLang 或 AutoDown 的传输及执行策略。

### 多模块脚本标准输入对照

当前 AutoMan 的 ace_candidate.rs 按入口签名读取标准输入，AutoLang 的 project_script.rs 支持 request.input。AutoDown 的 parse_doc_with_sources 也接收 str。使用与 V-01 相同的 006 留存二进制，在独立双模块入口 [echo_wire.at](../../../tests/fixtures/ace_stdin/echo_wire.at) 和 [wire_helper.at](../../../tests/fixtures/ace_stdin/wire_helper.at) 验证 stdin。由宿主把同一份 longSample(25) 的 wire 作为 UTF-8 管道输入，独立进程原样打印，核对原始字节与打印换行。首次在暂存目录 0.2058727 秒，固定样本准备 0.0189139 秒，复跑 0.2503572 秒。都是 154,783 字节正文加一个 LF。两次正文散列均与上表长稿相同。

复现时，在 AutoPub 根目录指定 PLAN082_AUTO 与 AUTOPUB_AUTODOWN，使用 `node --input-type=module` 手工运行下面的单次诊断。需要预先准备的解析器及 AutoMan。没有向正式出版模板注入替代实现。

```js
import {execFileSync} from 'node:child_process';
import {longSample,AUTODOWN} from './tests/harness.mjs';
import {rm} from 'node:fs/promises';
import {join} from 'node:path';
import {pathToFileURL} from 'node:url';
import {createHash} from 'node:crypto';
const host=name=>import(pathToFileURL(join(AUTODOWN,"host",name)));
const {parseSourceText}=await host("doc-parse.mjs");
const {publicationInputs}=await host("evaluate-publication.mjs");
const tmp=await longSample(25);
try {
  const doc=await parseSourceText(tmp.file,tmp.text,{locate:true});
  const input=Buffer.from(publicationInputs(doc,{template:'academic'}).wire,'utf8');
  const cwd=join(process.cwd(),'tests/fixtures/ace_stdin');
  const output=execFileSync(process.env.PLAN082_AUTO,[join(cwd,'echo_wire.at')],{input,cwd,windowsHide:true,env:{...process.env,AUTO_ACE_CANDIDATE:'1',AUTO_ACE_SCRIPT_SYS:'1',AUTO_ACE_WALL_MS:'30000'}});
  const digest=bytes=>createHash('sha256').update(bytes).digest('hex');
  console.log(input.length,output.length,digest(input),digest(output.subarray(0,input.length)),output.subarray(input.length,input.length+4).toString('hex'));
  if(!output.subarray(0,input.length).equals(input)||!['','0a','0d0a'].includes(output.subarray(input.length).toString('hex'))) process.exitCode=1;
} finally {await rm(tmp.dir,{recursive:true,force:true})}
```

上游可先评估单参数标准输入入口，检查旧执行端、伴随模板、取消及超时兼容性。若采用该路线，正文不再依赖 Windows 环境变量上限，仍需单独验证请求和样式字段的长度。这个对照未调用出版模板，不证明长稿排版、性能或预算达标。正式合同仍由上游确认。

## T-03 实现与开发版冒烟记录（2026-12-23）

上游条件已满足：AutoDown PLAN-090 已合入 `master`（stdin `ace_entry.at` 与宿主局部 800M 步/64 MiB 槽预算，G-05/G-06 解除），本次再与 AutoDown 089 配色、010 静态 HTML 整合（AutoDown `master` 代码 `02f2a02`），AutoUI 含 008 选区与 009 调色板（`b16a0d818`）。AutoMan dev `auto.exe` 在 AutoMan `fab61ef` + AutoLang `e8fbe95a9` 下用隔离 `CARGO_TARGET_DIR` 重建，SHA-256 `fadea01a717b2863773e6749d6b1c3258116e8708668f3223f2d97e5eb2478cb`（版本 `auto 0.1.0+v0.6-pre-1277-legacy-retire-80-gfab61ef-dirty`）。因其他 agent 持续占用 `auto-man/target/debug/auto.exe`，该共享路径保留未覆盖，全部测试显式设置 `PLAN082_AUTO`/`AUTOPUB_ACE_AUTO`。

- 实稿扩充：`tests/prepare-long-manuscript.mjs` 在原 8 个固定历史 blob 基础上增补 3 个固定真实文档 blob（`aa79356a…` 引擎设计、`88df81d6…` 引擎架构、`36f1d3ac…` 出版规范），共 11 个非重复固定来源。生成源 UTF-16 84,949 / UTF-8 162,280 字节（SHA-256 `a740320b9ccea69db25751324ec65d5fc962fa29666f134f0d61d59a5e091030`），wire UTF-16 117,073 / UTF-8 194,558 字节（SHA-256 `2dda76abcc7f9d5e3b552a773ceaa4a8505b244acae0da93bbf20067ca25cb15`）。单独 sidecar 预检（非原生计时）：默认 academic 实际 **41 页**（30–50 区间内），`status=success`，预览 `pdfHash` 与 PDF 几何散列均为 `dd5c8d3d8032688e595b9e5d2bcfa1d10671cb737262ba3af4f48e7fc4843c71`，三处标记均在 PDF 中，`close.released=true`。相对原 8 篇 24 页稿（95,444 字节）与合成复制稿（34 页）分别独立记录。
- 原生测量驱动：新增 `--auto --stage long-manuscript`（环境变量 `AUTOPUB_LONG_FILE` 指定输入，避免 `App` 对 `--file` 自动二次打开）与编排脚本 `tests/long-manuscript-native.mjs`（显式 release 验收道，不属于日常新增单测；每次运行全新目录与全新进程，计时均用 `Instant` 包住真实状态/事件观测，截图在计时区间外）。热改以新修订 `displayIsCurrent` + `settled` + `pages_loaded` 为完成条件，同时记录排版完成 `layoutMs` 与页图就绪 `ms`；内容硬断言由真实导出 PDF 文本包含全部 `after` 且不含 `before`、文件 SHA-256 等于会话预览 `pdfHash` 承担。基线 `f855753` 编译同一 `long_manuscript.rs` 与同一 `age_host` 光学开关代码（`LONG_FRAME_EVIDENCE` 默认 `false`，仅本阶段置 `true`；开关关闭时所有其他阶段保持原有 `age.frame` 发射条件），基线生产代码（`app.rs`/`preview.rs`/`app_view.rs`）保持 `f855753` 不变。跨工作树共享 Cargo target 时曾观察到 mtime 旧指纹误判 Fresh，后续所有切换工作树的构建均先 `cargo clean -p auto-pub` 并核验二进制含 `AUTOPUB_LONG_FILE` 字节。
- 开发版冒烟保留的失败与修复（驱动层问题，非模板失败）：首轮冒烟 `smoke-dev-01` 因旧 `age.frame` 仅在 `imageOps` 计数变化时记录而页图全在 `AgeScene`（首帧 `imageOps=0`）导致首屏帧等待超时；`smoke-dev-03` 三处热改均实际排版成功（05:24:28、05:26:48、05:29:27，状态均 Success，41 页），但用“最近前序标题所在页 tag 必须变化”近似定位标记页导致第 3 处等待条件 360s 超时主动中止（该轮 `releasedTargets=0`、`releaseError=null`、退出码 0）。改为精确就绪条件与 PDF 全文标记核对后，**`smoke-dev-05`（dev 配置增量构建）完整通过**：`driver-record.ok=true`、`result.pass=true`、41 页、首屏原生帧 142,765.3ms、首轮排版 142,266.4ms、首图入模型 142,520.7ms、三处热改就绪 138,228.9 / 160,998.8 / 146,950.1ms（排版就绪 138,014.8 / 160,908.0 / 146,652.4ms）、恢复 142,346.3ms、跳页中/末 3,885.4 / 4,656.6ms（均含机器外部负载），`cacheBounded=true`、`restoreOk=true`、两次 PDF 导出散列与预览一致且标记文本正确，进程退出码 0、`age.shutdown.releasedTargets=0`、`releaseError=null`、旁车 PID 退出后查询无残余进程/子进程，峰值 app 工作集 1,004,204 KiB、含旁车子进程树 1,126,356 KiB（278 次采样）（逐轮精确值与三轮正式 release 结果见后文 V-03 验收节）。
- 交叉原生回放（同一 opt-in 光学开关构建的 dev 二进制，逐阶段全新目录）：V-02 `page-window` 一次批量构建后冷启动 2.6s 超时失败一次（未出 `window.result`），独立重跑通过（墙钟 5.5795s，`pass=true`，首屏缓存 `[15]`，末页缓存 `[29,30]`，`releasedTargets=0`）；008 `visual` 6.069s `pass=true`；009 `palette` 5.424s `pass=true`；010 `web` 4.109s `pass=true`；012 `notes` 4.696s `pass=true`。所有通过轮均退出码 0、`age.shutdown` 释放正常且无 `script.abort`。原始输出保留于 `D:/autostack/plan-artifacts/plan-011/` 的对应目录。

## V-03 原生真实长稿三轮配对验收（2026-12-23）

### 实稿、工具与固定身份

- 真实独立选编稿由扩充后的 `node tests/prepare-long-manuscript.mjs <新目录>` 生成：11 个互不相同的固定历史 git blob（原 8 个加 AutoDown 引擎设计、引擎架构与出版规范 3 个），无正文重复复制，非 `longSample` 压力稿。`reader.ad` 源 UTF-16 84949 / UTF-8 162280，SHA-256 `a740320b9ccea69db25751324ec65d5fc962fa29666f134f0d61d59a5e091030`；academic 模板 wire UTF-16 117073 / UTF-8 194558，SHA-256 `2dda76abcc7f9d5e3b552a773ceaa4a8505b244acae0da93bbf20067ca25cb15`（wire UTF-16 长度超过 32,768 上限约 3.6 倍，覆盖 G-06 输入通道修复）。
- 三个唯一编辑点（清单 `edits` 校验源中各出现且仅出现一次、`after` 初始不存在且在 wire 中）：首段校读记录 → 首段复核记录（UTF-8 字节 224）；中段校读记录 → 中段复核记录（UTF-8 字节 88861）；末段校读记录 → 末段复核记录（UTF-8 字节 162258）。
- 候选三轮实测页数：`[41, 41, 41]`（均在 30–50 页区间）；`engine=ace`，原生后台为 `age`，`visualAtOpen=true`（默认 AutoDown 可视化工作区）。AutoMan dev `auto.exe` SHA-256 `fadea01a717b2863773e6749d6b1c3258116e8708668f3223f2d97e5eb2478cb`（AutoMan `fab61ef` + AutoLang master `e8fbe95a9` 重建），旁车 `tools/session-host.mjs` SHA-256 `fdcbc7c70af135d432f753e4ee91c3289601f6869877bb2ca3600f8c28c4bb34`（两侧共用同一旁车脚本绝对路径与同一 `AUTOPUB_AUTODOWN`）。
- 候选 `auto-pub.exe` SHA-256 `1f20232216604f17493b1295c185b0475b4b78d24cec0806b4dfe88b0bf320d8`；基线 `auto-pub.exe` SHA-256 `c983fe1b8d932426774b866fa307c066dc72ef046435b84a8a39b0e39a4b8f7b`（两个隔离 target 目录独立构建，散列不同，杜绝跨工作树共享 release 产物；构建时曾发现共享 target 下跨工作树 mtime 导致候选 Fresh 复用基线二进制，已废弃该次产物并改独立目录重编，且验收脚本对基线要求 `pageWindow` 为 null、对候选要求 `cacheBounded=true`，从运行时行为反向证明两侧各自身份）。 隔离 target 目录构建耗时：基线 894.4969s（`D:\autostack\plan-artifacts\plan-011\rt-baseline`，HEAD `f855753208efb69fb7595b60fd56bbc16ceb21ba`，候选构建时 `git status --porcelain` 为空），候选 1135.4679s（`D:\autostack\plan-artifacts\plan-011\rt-candidate`，HEAD `a8ee54336a98a8d42922e5fb6d7e3c6a1a3cabef`）。基线生产代码为 `f855753`（008–012 已复审代码，011 按需取页优化之前）；基线与候选编译同一 `long_manuscript.rs` 测量阶段（仅挂在各自 `app_script.rs`），同一 `Cargo.lock` 与同一上游依赖，基线 `age_host.rs` 仅同步了每次实际呈现新内容帧记录 `age.frame` 的纯观测补丁（两侧逐字相同）。两份二进制均为显式 release 验收构建（011 §6 指定 release `auto-pub.exe` 原生门，区别于日常 dev/test 回归），随后复制到独立路径运行，不在测试运行体内编译。

### 预算公式与三轮配对结果

预算沿用本文件前文 `## 预定测试预算`（测量前已约定）：首屏原生可见页帧与三处热改中位数 ≤ 基线 1.10 倍，稳定后跳页 ≤ 基线 + 1s，前台进程峰值内存 ≤ 基线 1.10 倍；候选稳定缓存 ⊆ 可见页左右各一页（导出弹窗开启另允首页）；关窗后无残余旁车子进程或 GPU 靶标泄漏；PDF 导出散列等于同会话预览 `pdfHash`。

公式口径（与 `verdict.json` 的 `formulas` 字段一致）：
- `firstFrame`: median(firstNativeFrameMs) <= 1.10 * baseline
- `hotEdit`: median(3 per-site medians of 3 rounds) <= 1.10 * baseline (hotMedianOfAll9 also recorded and checked)
- `jump`: median(jumpMid.ms, jumpLast.ms across rounds) <= baseline + 1000ms
- `memory`: median(per-round appPeakKiB) <= 1.10 * baseline appPeakKiB median
- `cache`: candidate cached/wanted subset of visible +/- 1 page at stable points; candidate only

| 指标 | 基线中位数（三轮） | 候选中位数（三轮） | 比值/差值 | 预算判定 |
| --- | --- | --- | --- | --- |
| 首屏原生可见页帧 firstNativeFrameMs | 138546.0 | 141347.5 | ×1.020 | PASS（≤1.10×） |
| 三处热改中位数 hotMedianOfSiteMedians（各位中位数 142308.7, 137406.5, 144956.9） | 144273.8 | 142308.7 | ×0.986 | PASS（≤1.10×；另记录 9 值中位数 142308.7 vs 144273.8，check=PASS） |
| 跳页 jumpMid/jumpLast 合并中位数 | 44635.0（中 43649.0 / 末 46894.4） | 849.0（中 859.3 / 末 838.8） | +-43786.0ms | PASS（≤基线+1000ms） |
| 前台进程峰值工作集 appPeakKiB（KiB） | 1326608.0 | 997492.0 | ×0.752 | PASS（≤1.10×；含旁车进程树中位数 KiB：基线 1425720.0 / 候选 1101184.0） |

### 逐轮原始记录

| 轮次 | 侧 | 页数 | 首轮排版就绪 ms | 首张页图入模型 ms | 首屏原生帧 ms | 三处热改就绪 ms | 三处热改排版 ms | 恢复 ms | 中/末跳页 ms | 缩放放大/恢复 ms | 峰值 app KiB | 缓存 wanted/cached | 编辑/恢复 PDF 散列一致 | 总墙钟 ms |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | baseline | 41 | 153099.6 | 153240.8 | 153275.0 | 138054.4/137904.2/141711.9 | 136428.6/137869.3/140103.1 | 136412.7 | 44600.7/46894.4 | 700.4/567.4 | 1372936 | （基线无 pageWindow 字段，全量取页） | True | 820682 |
| 2 | baseline | 41 | 127765.8 | 127927.1 | 127991.4 | 153592.7/151977.3/144273.8 | 151629.3/150149.0/142884.6 | 141302.0 | 40548.1/44669.4 | 906.3/480.3 | 1276488 | （基线无 pageWindow 字段，全量取页） | True | 825405 |
| 3 | baseline | 41 | 138313.4 | 138443.9 | 138546.0 | 150780.9/143002.5/162929.8 | 149254.5/141030.9/161053.2 | 154103.9 | 43649.0/47281.1 | 823.1/481.4 | 1326608 | （基线无 pageWindow 字段，全量取页） | True | 863705 |
| 1 | candidate | 41 | 147878.5 | 147989.1 | 148118.3 | 142471.8/137406.5/127756.5 | 142339.4/137271.7/127597.1 | 134160.4 | 859.3/838.8 | 127.1/227.0 | 997492 | [1, 2]/[1, 2] | True | 712913 |
| 2 | candidate | 41 | 138898.7 | 139029.1 | 139139.8 | 142308.7/146598.6/145979.4 | 142140.2/146462.9/145850.8 | 147136.4 | 773.4/793.3 | 101.3/243.5 | 965388 | [1, 2]/[1, 2] | True | 744281 |
| 3 | candidate | 41 | 141165.1 | 141313.1 | 141347.5 | 139899.4/135768.2/144956.9 | 139796.0/135699.0/144791.5 | 148368.4 | 940.8/1029.8 | 216.8/283.7 | 998172 | [1, 2]/[1, 2] | True | 733800 |

### 内容、身份与释放核对

- 三轮每轮独立新目录与新进程打开未修改磁盘副本；未保存热改过程中磁盘源 SHA-256 保持原值，热改后 `editor_text` 含三处 `after` 文本。每轮修改后及恢复后各导出一次 PDF：导出文件回读 SHA-256 均等于写入事件 `sha256` 与当前显示修订的会话预览 `pdfHash`，且与 PDF 页数、提取文本中的三处标记一致（候选 `candidatePdfIdentity=True`，内容应用 `candidateContentApplied=True`）。
- 候选缓存有界 `candidateCacheBounded=True`；所有进程退出码 0，`age.shutdown` 均 `releasedTargets=0`、`releaseError=null`，退出后按 PID 查询旁车进程与残留子进程均为 0。候选默认工作区为可视化编辑（`visualAtOpen`）；可视化真实按键编辑、撤销重做、斜杠块命令与 PDF/HTML 输出的跨计划复跑见下节交叉验证记录。

## V-01 三档压力稿与交叉原生回归补充（2026-12-23）

- **V-01 `tests/perf.mjs` 三档（dev 会话旁车道，脚本写报告不在单测内）**：正常退出码 0、墙钟 409.433s；4/5/34 页三档全 `success`、`engine=ace`、`autoSha256=fadea01a…`、`pdfPages==pages`、`released=true`。open/排版就绪 ms：paper 13934.4、middle 18786.8、long 113310.4；34 页热改 ms = 95765.8/93886.6。注入 `--fail=long-30page` 退出码 1（预期非零）、墙钟 79.426s：long `status=error`、`failure=injected`、0 次排版尝试，paper 与 middle 均 `success` 且 `released=true`。
- **上游传输与预算 V-01 契约**：AutoDown `long-manuscripts.test.mjs` 在整合后 AutoDown master 与重建 AutoMan 上 9/9 pass，最大单例 5,699.3536ms（<10s），套件 23.081s，进程墙钟 23.160s
- **早期 012 同基线会话回归（复用记录）**：`session.test.mjs` 8/8 于合并 008–012 时实测通过（墙钟 136.4351s，绑定同一 AutoMan 二进制）；011 最终 main 统一回归另在合并后归档前复跑并记入交付报告。
- **交叉原生回放（dev 候选构建，阶段全新目录）**：`page-window` 5.5795s（缓存 [15] 与 [29,30]）、`visual` 6.069s、`palette` 5.424s、`web` 4.109s、`notes` 4.696s 均 `pass=true`、退出码 0、`releasedTargets=0`（首次批量冷启动 page-window 2.6s 超时一次已如实保留）。

总判定 `verdict.pass=True`，`checks={"allRoundsPassed": true, "firstNativeFrameWithin110": true, "hotEditSiteMedianWithin110": true, "hotEditAll9MedianWithin110": true, "jumpWithinBaselinePlus1s": true, "appPeakMemoryWithin110": true, "candidateCacheBounded": true, "candidatePdfIdentity": true, "candidateContentApplied": true, "candidatePages30to50": true, "candidateDefaultVisual": true}`。原始逐轮目录、PNG 截图、事件流与 JSON 在验收运行目录中；关键汇总与逐值已折叠进本节。perf 阶段外部机器负载记录在 `verdict.json` 各轮环境字段中。

机器可读汇总副本已入库：[011-v03-verdict.json](011-v03-verdict.json)（含三轮中位数、各项检查布尔值与两侧二进制/AutoMan/输入散列）。
