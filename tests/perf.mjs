// PLAN-003 T-05 性能观测：node tests/perf.mjs <out.json>
// 4 页与约 30 页样稿的首个可见页、热改、原样重复提交（复用排版）与关闭回收。
import { writeFile } from 'node:fs/promises';
import path from 'node:path';
import { AUTODOWN, editAndSettle, longSample, sample, settled, start } from './harness.mjs';

const PAPER = path.join(AUTODOWN, 'samples/paper.ad');
const out = { date: new Date().toISOString(), platform: process.platform, runs: {} };

async function hotEdits(d, text, filename, count, limit) {
  const ms = [];
  let last = text;
  for (const word of ['甲', '乙', '丙'].slice(0, count)) {
    last = `${text}

补记 ${word}。
`;
    const t0 = Date.now();
    const e = await d.call('edit', { source: last, filename });
    await settled(d, e.result.revision, limit);
    ms.push(Date.now() - t0);
  }
  return { hot: ms, last };
}

for (const [name, file, text, filename] of [['paper-4page', PAPER, await sample('paper.ad'), 'paper.ad']]) {
  const d = start();
  out.toolinfo = (await d.call('toolinfo')).result;
  let t0 = Date.now();
  const open = await d.call('open', { sourcePath: file });
  const s = await settled(d, open.result.revision);
  const firstPage = Date.now() - t0;
  await d.call('page', { revision: 1, number: 1 });
  const firstPng = Date.now() - t0;
  const { hot, last } = await hotEdits(d, text, filename, 3, 120_000);
  // 原样重复提交：新修订号，但排版复用。
  t0 = Date.now();
  const same = await d.call('edit', { source: last, filename });
  const sSame = await settled(d, same.result.revision);
  const noop = Date.now() - t0;
  const closed = await d.call('close');
  out.runs[name] = { pages: s.display.pages.length, timingsFirst: s.display.timings, firstVisiblePageMs: firstPage, firstPngMs: firstPng, hotEditMs: hot, unchangedResubmitMs: noop, timingsReuse: sSame.display.timings, released: closed.result.released };
  await d.close();
}

const long = await longSample();
{
  const d = start();
  let t0 = Date.now();
  const open = await d.call('open', { sourcePath: long.file });
  const s = await settled(d, open.result.revision, 300_000);
  const firstPage = Date.now() - t0;
  let firstPng = null;
  let midPage = null;
  let hot = null;
  if (s.display) {
    await d.call('page', { revision: 1, number: 1 });
    firstPng = Date.now() - t0;
    const tPage = Date.now();
    await d.call('page', { revision: 1, number: Math.min(15, s.display.pages.length) });
    midPage = Date.now() - tPage;
    hot = await hotEdits(d, long.text, 'long-paper.ad', 2, 300_000);
  }
  const closed = await d.call('close');
  out.runs['long-30page'] = { chars: long.text.length, pages: s.display?.pages.length, status: s.status, diagnostics: s.diagnostics, timingsFirst: s.display?.timings, firstVisiblePageMs: firstPage, firstPngMs: firstPng, midPageMs: midPage, hotEditMs: hot, origins: s.display?.origins.length, released: closed.result.released };
  await d.close();
}
await writeFile(process.argv[2], JSON.stringify(out, null, 2) + '\n');
console.log(JSON.stringify({ ...out, runs: Object.fromEntries(Object.entries(out.runs).map(([k, v]) => [k, { pages: v.pages, status: v.status, firstVisiblePageMs: v.firstVisiblePageMs, firstPngMs: v.firstPngMs, midPageMs: v.midPageMs, hotEditMs: v.hotEditMs, unchangedResubmitMs: v.unchangedResubmitMs, released: v.released, diagnostics: Array.isArray(v.diagnostics) ? v.diagnostics.map((x) => x.code) : undefined }])) }, null, 1));
