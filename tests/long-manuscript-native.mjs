// PLAN-011 V-03 explicit native real-manuscript perf/acceptance lane.
// Runs release auto-pub.exe (AGE default + ACE session) in fresh per-round directories.
// Pairing order B1,C1,B2,C2,... ; budgets are fixed before running (see 011-results.md).
import { spawn, execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { createWriteStream, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..');
const sha256File = p => createHash('sha256').update(readFileSync(p)).digest('hex');
const median = xs => {
  if (!xs.length) return null;
  const s = [...xs].sort((a, b) => a - b);
  const m = s.length >> 1;
  return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2;
};
const arg = (name, fallback) => {
  const i = process.argv.indexOf(name);
  return i >= 0 ? process.argv[i + 1] : fallback;
};

function processCountMatching(regexText) {
  try {
    const out = execFileSync('powershell', ['-NoProfile', '-Command',
      `Get-CimInstance Win32_Process | Where-Object { $_.Name -match 'cargo|rustc|link|nextest' } | Measure-Object | Select-Object -ExpandProperty Count`],
    { encoding: 'utf8', windowsHide: true }).trim();
    return { buildProcesses: Number(out) };
  } catch (e) {
    return { buildProcesses: null, error: String(e.message || e) };
  }
}

function sidecarGone(pid) {
  if (!pid) return { ok: false, reason: 'missing sidecarPid' };
  try {
    const out = execFileSync('powershell', ['-NoProfile', '-Command',
      `$p = Get-CimInstance Win32_Process -Filter "ProcessId=${pid}" -ErrorAction SilentlyContinue; ` +
      `$c = @(Get-CimInstance Win32_Process -Filter "ParentProcessId=${pid}" -ErrorAction SilentlyContinue).Count; ` +
      `if ($p) { 'alive' } else { 'gone' }; "children=$c"`],
    { encoding: 'utf8', windowsHide: true }).trim().split(/\r?\n/);
    const state = out[0];
    const children = Number((out[1] || 'children=0').split('=')[1] || 0);
    return { ok: state === 'gone' && children === 0, state, residualChildren: children };
  } catch (e) {
    return { ok: false, error: String(e.message || e) };
  }
}

function runOne({ exe, label, index, inputDir, outRoot, envBase }) {
  return new Promise(resolveDone => {
    const runDir = join(outRoot, `${label}-round-${index}`);
    if (existsSync(runDir)) {
      resolveDone({ label, index, ok: false, infraError: `run directory already exists: ${runDir}` });
      return;
    }
    mkdirSync(runDir, { recursive: false });
    const outStream = createWriteStream(join(runDir, 'stdout.log'));
    const errStream = createWriteStream(join(runDir, 'stderr.log'));
    const env = { ...envBase, AUTOPUB_LONG_FILE: join(inputDir, 'reader.ad') };
    const started = Date.now();
    const child = spawn(exe, ['--auto', '--stage', 'long-manuscript', '--out', runDir], {
      env, cwd: ROOT, stdio: ['ignore', 'pipe', 'pipe'], windowsHide: false,
    });
    child.stdout.pipe(outStream);
    child.stderr.pipe(errStream);
    let timedOut = false;
    const timer = setTimeout(() => {
      timedOut = true;
      try { execFileSync('taskkill', ['/PID', String(child.pid), '/T', '/F'], { windowsHide: true }); } catch {}
    }, 2_700_000);
    child.once('close', (code, signal) => {
      clearTimeout(timer);
      outStream.end();
      errStream.end();
      try {
        const elapsedMs = Date.now() - started;
        let result = null;
        try { result = JSON.parse(readFileSync(join(runDir, 'long-result.json'), 'utf8')); } catch {}
        let eventRows = [];
        try {
          eventRows = readFileSync(join(runDir, 'events.jsonl'), 'utf8').split(/\r?\n/).filter(Boolean)
            .map(line => { try { return JSON.parse(line); } catch { return null; } }).filter(Boolean);
        } catch {}
        const shutdowns = eventRows.filter(r => r.kind === 'age.shutdown');
        const ageReleaseOk = shutdowns.length > 0 && shutdowns.some(r => r.releasedTargets === 0 && (r.releaseError === null || r.releaseError === undefined));
        const abort = eventRows.find(r => r.kind === 'script.abort');
        const sidecar = sidecarGone(result?.sidecarPid);
        const isCandidate = label === 'candidate';
        const ok = !timedOut && code === 0 && Boolean(result?.pass)
          && result.backend === 'age' && result.engine === 'ace'
          && ageReleaseOk && sidecar.ok && !abort
          && (isCandidate ? result.cacheBounded === true && result.visualAtOpen === true : result.cacheBounded === null);
        const record = { label, index, runDir, ok, exitCode: code, signal, timedOut, elapsedMs,
          abort: abort ? { reason: abort.reason } : null, ageReleaseOk, ageShutdown: shutdowns.at(-1) || null,
          sidecarRelease: sidecar, result };
        writeFileSync(join(runDir, 'driver-record.json'), JSON.stringify(record, null, 2) + '\n');
        console.log(`[long-native] ${label}#${index} ok=${ok} code=${code} wallMs=${elapsedMs} pages=${result?.totalPages} firstFrameMs=${Math.round(result?.firstNativeFrameMs || 0)} hotMs=${(result?.hotEdits || []).map(h => Math.round(h.ms)).join(',')}`);
        resolveDone(record);
      } catch (e) {
        resolveDone({ label, index, runDir, ok: false, infraError: String(e?.stack || e), exitCode: code, signal });
      }
    });
  });
}

function summarizeSide(records) {
  const okRecords = records.filter(r => r.ok && r.result);
  const pick = fn => okRecords.map(fn);
  const hotAll = okRecords.flatMap(r => r.result.hotEdits.map(h => h.ms));
  const hotSiteMedians = [0, 1, 2].map(i => median(okRecords.map(r => r.result.hotEdits[i]?.ms).filter(Number.isFinite)));
  return {
    rounds: records.length, okRounds: okRecords.length,
    firstNativeFrameMs: median(pick(r => r.result.firstNativeFrameMs)),
    firstPageImageMs: median(pick(r => r.result.firstPageImageMs)),
    settledMs: median(pick(r => r.result.settledMs)),
    hotMedianOfSiteMedians: median(hotSiteMedians.filter(Number.isFinite)),
    hotSiteMedians,
    hotMedianOfAll9: median(hotAll),
    jumpCombinedMs: median(okRecords.flatMap(r => [r.result.jumpMid?.ms, r.result.jumpLast?.ms]).filter(Number.isFinite)),
    jumpMidMs: median(pick(r => r.result.jumpMid?.ms).filter(Number.isFinite)),
    jumpLastMs: median(pick(r => r.result.jumpLast?.ms).filter(Number.isFinite)),
    appPeakKiB: median(pick(r => r.result.appPeakKiB).filter(Number.isFinite)),
    treePeakKiB: median(pick(r => r.result.treePeakKiB).filter(Number.isFinite)),
    restoreMs: median(pick(r => r.result.restoreMs).filter(Number.isFinite)),
    pages: okRecords.map(r => r.result.totalPages),
    cacheBoundedAll: okRecords.every(r => r.result.cacheBounded !== false),
    editedPdfShaMatchAll: okRecords.every(r => r.result.editedExport?.ok === true),
    restoredPdfShaMatchAll: okRecords.every(r => r.result.restoredExport?.ok === true),
    contentAppliedAll: okRecords.every(r => r.result.hotEdits?.every(h => h.ok)),
    pageTagChangedRounds: okRecords.filter(r => r.result.hotEdits?.every(h => h.pageTagChanged)).length,
  };
}

function compare(baselineRecords, candidateRecords, extra = {}) {
  const b = summarizeSide(baselineRecords);
  const c = summarizeSide(candidateRecords);
  const checks = {
    allRoundsPassed: b.okRounds === b.rounds && c.okRounds === c.rounds && b.rounds >= 3 && c.rounds >= 3,
    firstNativeFrameWithin110: c.firstNativeFrameMs !== null && b.firstNativeFrameMs !== null && c.firstNativeFrameMs <= b.firstNativeFrameMs * 1.10,
    hotEditSiteMedianWithin110: c.hotMedianOfSiteMedians !== null && b.hotMedianOfSiteMedians !== null && c.hotMedianOfSiteMedians <= b.hotMedianOfSiteMedians * 1.10,
    hotEditAll9MedianWithin110: c.hotMedianOfAll9 !== null && b.hotMedianOfAll9 !== null && c.hotMedianOfAll9 <= b.hotMedianOfAll9 * 1.10,
    jumpWithinBaselinePlus1s: c.jumpCombinedMs !== null && b.jumpCombinedMs !== null && c.jumpCombinedMs <= b.jumpCombinedMs + 1000,
    appPeakMemoryWithin110: c.appPeakKiB !== null && b.appPeakKiB !== null && c.appPeakKiB <= b.appPeakKiB * 1.10,
    candidateCacheBounded: c.cacheBoundedAll === true,
    candidatePdfIdentity: c.editedPdfShaMatchAll && c.restoredPdfShaMatchAll,
    candidateContentApplied: c.contentAppliedAll,
    candidatePages30to50: c.pages.every(n => n >= 30 && n <= 50) && c.pages.length >= 3,
    candidateDefaultVisual: candidateRecords.every(r => r.result?.visualAtOpen === true),
  };
  return {
    date: new Date().toISOString(),
    formulas: {
      firstFrame: 'median(firstNativeFrameMs) <= 1.10 * baseline',
      hotEdit: 'median(3 per-site medians of 3 rounds) <= 1.10 * baseline (hotMedianOfAll9 also recorded and checked)',
      jump: 'median(jumpMid.ms, jumpLast.ms across rounds) <= baseline + 1000ms',
      memory: 'median(per-round appPeakKiB) <= 1.10 * baseline appPeakKiB median',
      cache: 'candidate cached/wanted subset of visible +/- 1 page at stable points; candidate only',
    },
    ...extra, baseline: b, candidate: c, checks,
    pass: Object.values(checks).every(Boolean),
  };
}

async function main() {
  const mode = process.argv[2] || 'run';
  if (mode === 'compare') {
    const bDir = resolve(arg('--baseline-dir'));
    const cDir = resolve(arg('--candidate-dir'));
    const out = resolve(arg('--out'));
    const load = (dir, label, n) => Array.from({ length: n }, (_, i) =>
      JSON.parse(readFileSync(join(dir, `${label}-round-${i + 1}`, 'driver-record.json'), 'utf8')));
    const n = Number(arg('--rounds', '3'));
    const report = compare(load(bDir, 'baseline', n), load(cDir, 'candidate', n));
    mkdirSync(dirname(out), { recursive: true });
    writeFileSync(out, JSON.stringify(report, null, 2) + '\n');
    console.log('verdict pass=', report.pass, JSON.stringify(report.checks));
    if (!report.pass) process.exitCode = 1;
    return;
  }

  const inputDir = resolve(arg('--input'));
  const outRoot = resolve(arg('--out'));
  const baselineExe = resolve(arg('--baseline-exe', ''));
  const candidateExe = resolve(arg('--candidate-exe'));
  const smoke = process.argv.includes('--smoke-candidate');
  const rounds = Number(arg('--rounds', '3'));
  if (!existsSync(inputDir + '/reader.ad') || !existsSync(inputDir + '/reader.json')) throw Error('input reader.ad / reader.json missing');
  if (!smoke && !existsSync(baselineExe)) throw Error('baseline exe missing');
  if (!existsSync(candidateExe)) throw Error('candidate exe missing');
  if (existsSync(outRoot)) throw Error('out root must be fresh: ' + outRoot);
  mkdirSync(outRoot, { recursive: true });

  const sessionHost = join(ROOT, 'tools/session-host.mjs');
  const autodown = process.env.AUTOPUB_AUTODOWN || 'D:/autostack/auto-down/autodown/prototypes/publishing';
  const python = process.env.PLAN085_PYTHON || 'D:/autostack/auto-pub/.tools/venv/Scripts/python.exe';
  const autoBin = process.env.PLAN082_AUTO || process.env.AUTOPUB_ACE_AUTO;
  if (!autoBin || !existsSync(autoBin)) throw Error('PLAN082_AUTO must point to rebuilt AutoMan auto.exe');
  const envBase = {
    ...process.env,
    AUTOPUB_SESSION_HOST_FILE: sessionHost,
    AUTOPUB_AUTODOWN: autodown,
    AUTOPUB_PYTHON: python,
    PLAN085_PYTHON: python,
    PLAN082_AUTO: autoBin,
    AUTOPUB_ACE_AUTO: autoBin,
    AUTOPUB_AUTO_ENGINE: 'ace',
  };
  delete envBase.AUTOPUB_BACKEND;
  const meta = {
    date: new Date().toISOString(), platform: process.platform, arch: process.arch, node: process.version,
    baselineExe: smoke ? null : baselineExe, baselineExeSha256: smoke ? null : sha256File(baselineExe),
    candidateExe, candidateExeSha256: sha256File(candidateExe),
    autoBin, autoSha256: sha256File(autoBin), sessionHost, sessionHostSha256: sha256File(sessionHost),
    autodown, python, inputReaderSha256: sha256File(join(inputDir, 'reader.ad')),
    inputManifest: JSON.parse(readFileSync(join(inputDir, 'reader.json'), 'utf8')),
  };
  writeFileSync(join(outRoot, 'meta.json'), JSON.stringify(meta, null, 2) + '\n');

  const baselineRecords = [], candidateRecords = [];
  const save = () => {
    if (smoke) return;
    writeFileSync(join(outRoot, 'paired-partial.json'), JSON.stringify(compare(baselineRecords, candidateRecords, { partial: true, meta }), null, 2) + '\n');
  };
  if (smoke) {
    const load0 = processCountMatching();
    const r = await runOne({ exe: candidateExe, label: 'candidate', index: 1, inputDir, outRoot, envBase: { ...envBase, AUTOPUB_LONG_SMOKE: '1' } });
    writeFileSync(join(outRoot, 'smoke-result.json'), JSON.stringify({ meta, loadBefore: load0, record: r }, null, 2) + '\n');
    console.log('smoke ok=', r.ok, r.abort ? JSON.stringify(r.abort) : '');
    if (!r.ok) process.exitCode = 1;
    return;
  }
  for (let i = 1; i <= rounds; i++) {
    const loadB = processCountMatching();
    baselineRecords.push(await runOne({ exe: baselineExe, label: 'baseline', index: i, inputDir, outRoot, envBase: { ...envBase, AUTOPUB_LONG_LOAD: JSON.stringify(loadB) } }));
    const loadC = processCountMatching();
    candidateRecords.push(await runOne({ exe: candidateExe, label: 'candidate', index: i, inputDir, outRoot, envBase }));
    save();
  }
  const verdict = compare(baselineRecords, candidateRecords, { meta, roundsPlanned: rounds });
  writeFileSync(join(outRoot, 'verdict.json'), JSON.stringify(verdict, null, 2) + '\n');
  console.log('VERDICT pass=', verdict.pass, JSON.stringify(verdict.checks));
  if (!verdict.pass) process.exitCode = 1;
}

main().catch(e => { console.error(e); process.exitCode = 2; });
