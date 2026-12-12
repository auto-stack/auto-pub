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
