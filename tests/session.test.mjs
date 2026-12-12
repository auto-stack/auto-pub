// PLAN-003 契约回放 P-01～P-05：对真实 AutoDown 085 出版会话（经 tools/session-host.mjs）
// 验证栏结构、版本竞争、错误绑定、导出散列、关闭回收与资源失效。
// 运行：node --test tests/session.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { copyFile, mkdir, mkdtemp, readFile, rm, unlink, writeFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { AUTODOWN, ROOT, editAndSettle, env, geometry, sample, settled, sha256, start } from './harness.mjs';
import { drive } from './drive.mjs';

const PAPER = path.join(AUTODOWN, 'samples/paper.ad');
const FILENAME = 'paper.ad';
const HEADING_TEXT = ['Introduction', 'Related Work', 'Method', 'Time Base', 'Spatial Calibration', 'Conclusion'];
const RED_SQUARE = '<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><rect width="10" height="10" fill="red"/></svg>';

/** 把样稿连同图片复制到临时目录，得到可改动的独立资源根。 */
async function copyPaper() {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'autopub-p0-'));
  await mkdir(path.join(dir, 'assets'), { recursive: true });
  await copyFile(path.join(AUTODOWN, 'samples/assets/fusion.svg'), path.join(dir, 'assets/fusion.svg'));
  const target = path.join(dir, FILENAME);
  await copyFile(PAPER, target);
  return { dir, target, image: path.join(dir, 'assets/fusion.svg') };
}

async function exportGeometry(d, state) {
  const reply = await d.call('pdf', { revision: state.display.revision });
  assert.equal(reply.ok, true, JSON.stringify(reply.error));
  return { reply, geometry: await geometry(reply.result.pdf) };
}

/** 断言 `revision` 是当前已完成的成功版。 */
function assertCurrent(state, revision) {
  assert.equal(state.revision, revision);
  assert.ok(['success', 'warning'].includes(state.status), JSON.stringify(state.diagnostics));
  assert.equal(state.display.revision, revision);
}


/** 页面是否包含某个标题：中文按原文比对；拉丁字母的提取顺序不可靠
 * （pdfium 对该字体逐字返回的顺序被打乱），按字母多重集比对。 */
function containsHeading(pageText, heading) {
  const page = pageText.replace(/\s+/g, '');
  const cjk = heading.replace(/[A-Za-z\s]/g, '');
  if (cjk && !page.includes(cjk)) return false;
  const letters = heading.replace(/[^A-Za-z]/g, '').split('').sort().join('');
  if (!letters) return true;
  const have = page.replace(/[^A-Za-z]/g, '').split('').sort();
  let at = 0;
  for (const letter of have) if (letter === letters[at]) at += 1;
  return at === letters.length;
}

/** 右半栏起始的正文行数（第 2 页起），用来区分多栏与单栏。 */
function rightColumnLines(g) {
  return g.pages.slice(1).reduce((sum, p) => sum + p.rightColumnLines, 0);
}

test('P-01 同一稿件以 2 栏及 1 栏分别排版：栏结构不同、源稿字节一致、文本保留', async (t) => {
  const d = start();
  t.after(() => d.close());
  const before = await readFile(PAPER);
  const open = await d.call('open', { sourcePath: PAPER, params: { columns: '2' } });
  assert.equal(open.ok, true, JSON.stringify(open.error));
  const two = await settled(d, open.result.revision);
  assertCurrent(two, 1);
  const twoPdf = await exportGeometry(d, two);

  const { revision, state: one } = await editAndSettle(d, { source: before.toString('utf8'), filename: FILENAME, params: { columns: '1' } });
  assertCurrent(one, revision);
  const onePdf = await exportGeometry(d, one);

  assert.ok(rightColumnLines(twoPdf.geometry) > 10, `双栏正文应有右栏行：${JSON.stringify(twoPdf.geometry.pages.map((p) => [p.leftColumnLines, p.rightColumnLines]))}`);
  assert.equal(rightColumnLines(onePdf.geometry), 0, '单栏正文不应有右栏行');
  assert.notEqual(twoPdf.reply.result.hash, onePdf.reply.result.hash);
  assert.notEqual(twoPdf.reply.result.manifestHash, onePdf.reply.result.manifestHash);
  for (const text of HEADING_TEXT) {
    assert.ok(twoPdf.geometry.pages.some((p) => containsHeading(p.text, text)), `双栏 PDF 缺少 ${text}`);
    assert.ok(onePdf.geometry.pages.some((p) => containsHeading(p.text, text)), `单栏 PDF 缺少 ${text}`);
  }
  for (const g of [twoPdf.geometry, onePdf.geometry]) {
    assert.equal(g.pages[0].width, twoPdf.geometry.pages[0].width, '两种方案纸张相同');
    assert.equal(g.pages[0].height, twoPdf.geometry.pages[0].height);
  }
  // 每个修订绑定的快照记录自己的方案参数。
  assert.deepEqual((await d.call('snapshot', { revision: 1 })).result.params, { columns: '2' });
  assert.deepEqual((await d.call('snapshot', { revision })).result.params, { columns: '1' });
  assert.ok(before.equals(await readFile(PAPER)), '源稿文件字节保持一致');
  t.diagnostic(`双栏 ${two.display.pages.length} 页 / 单栏 ${one.display.pages.length} 页；右栏行 ${rightColumnLines(twoPdf.geometry)} / ${rightColumnLines(onePdf.geometry)}`);
});

test('P-02 版本竞争：旧修订不能冒充当前页；换方案、换文件与资源根后结果绑定新身份', async (t) => {
  const d = start();
  t.after(() => d.close());
  const source = await sample('paper.ad');
  const open = await d.call('open', { source, sourcePath: PAPER });
  assert.equal(open.ok, true, JSON.stringify(open.error));
  await settled(d, open.result.revision);
  const page = await d.call('page', { revision: 1, number: 1 });
  assert.equal(page.ok, true, JSON.stringify(page.error));
  assert.equal(page.result.revision, 1);
  const etag = page.result.tag;

  // 快速连续提交三次，旧结果晚到也不能成为当前页。
  const edits = [];
  for (const columns of ['1', '2', '3']) {
    const reply = await d.call('edit', { source, filename: FILENAME, params: { columns } });
    assert.equal(reply.ok, true, JSON.stringify(reply.error));
    edits.push(reply.result.revision);
  }
  assert.deepEqual(edits, [2, 3, 4]);
  const last = await settled(d, 4);
  assertCurrent(last, 4);
  for (const stale of [2, 3]) {
    const p = await d.call('page', { revision: stale, number: 1 });
    assert.equal(p.ok, false);
    assert.equal(p.error.code, 'E_PREVIEW_STALE');
    const x = await d.call('pdf', { revision: stale });
    assert.equal(x.ok, false);
  }
  const current = await d.call('page', { revision: 4, number: 1, etag });
  assert.equal(current.ok, true, JSON.stringify(current.error));
  assert.equal(current.result.revision, 4);
  assert.notEqual(current.result.tag, etag, '版式变了，页图 ETag 必须变');
  assert.ok(current.result.png.length > 1000);

  // 换方案：新修订的快照记录新参数，页面来自新修订。
  const switched = await editAndSettle(d, { source, filename: FILENAME, params: { columns: '1' } });
  assertCurrent(switched.state, switched.revision);
  assert.deepEqual((await d.call('snapshot', { revision: switched.revision })).result.params, { columns: '1' });
  const after = await d.call('page', { revision: switched.revision, number: 1, etag: current.result.tag });
  assert.equal(after.result.revision, switched.revision);

  // 换文件与资源根：关闭后在另一目录重开，来源与快照都指向新文档。
  const closed = await d.call('close');
  assert.equal(closed.result.released, true);
  const { target } = await copyPaper();
  const again = await d.call('open', { sourcePath: target });
  assert.equal(again.ok, true, JSON.stringify(again.error));
  assert.notEqual(path.resolve(again.result.root), path.resolve(open.result.root));
  const state = await settled(d, again.result.revision);
  assertCurrent(state, 1);
  assert.ok(state.display.origins.length > 0);
  assert.ok(state.display.origins.every((o) => path.resolve(o.origin.file) === path.resolve(target)), '来源文件必须是新文档');
  assert.equal((await d.call('snapshot', { revision: 1 })).result.source, await readFile(target, 'utf8'));
  assert.equal((await d.call('snapshot', { revision: 4 })).ok, false, '旧会话的快照不进入新会话');
});

test('P-03 悬空引用：诊断与当前请求绑定，上次成功页保留独立身份，失败版拿不到 PDF，修复后进入新成功版', async (t) => {
  const d = start();
  t.after(() => d.close());
  const source = await sample('paper.ad');
  const open = await d.call('open', { source, sourcePath: PAPER });
  const good = await settled(d, open.result.revision);
  assertCurrent(good, 1);
  const goodPdf = await d.call('pdf', { revision: 1 });

  const broken = source.replace('(#sec-calib)', '(#sec-nope)');
  assert.notEqual(broken, source);
  const bad = await editAndSettle(d, { source: broken, filename: FILENAME });
  assert.equal(bad.state.revision, 2);
  assert.equal(bad.state.status, 'error', JSON.stringify(bad.state));
  assert.ok(bad.state.diagnostics.some((diag) => diag.code === 'E_REF_DANGLING'), JSON.stringify(bad.state.diagnostics));
  // 最后成功页有独立身份：显示仍是修订 1，页图与来源仍按修订 1 提供。
  assert.equal(bad.state.display.revision, 1);
  assert.equal(bad.state.display.pdfHash, goodPdf.result.hash);
  const lastGood = await d.call('page', { revision: 1, number: 1 });
  assert.equal(lastGood.ok, true, JSON.stringify(lastGood.error));
  assert.equal(lastGood.result.revision, 1);
  // 失败版与不存在的修订都拿不到可导出的 PDF 或页面。
  for (const revision of [2, 99]) {
    const x = await d.call('pdf', { revision });
    assert.equal(x.ok, false);
    assert.ok(['E_EXPORT_REVISION', 'E_PREVIEW_STALE'].includes(x.error.code), JSON.stringify(x.error));
    assert.equal((await d.call('page', { revision, number: 1 })).ok, false);
  }

  // 修复：进入新的成功版，可导出；内容回到初版，散列一致。
  const fixed = await editAndSettle(d, { source, filename: FILENAME });
  assertCurrent(fixed.state, fixed.revision);
  assert.ok(fixed.revision > 2);
  assert.equal(fixed.state.display.pdfHash, goodPdf.result.hash);
  assert.equal(fixed.state.display.manifestHash, goodPdf.result.manifestHash);
  assert.equal((await d.call('pdf', { revision: fixed.revision })).ok, true);
});

test('P-04 页图、来源、PDF 与清单关联一致；关闭回收并可重开', async (t) => {
  const d = start();
  t.after(() => d.close());
  const source = await sample('paper.ad');
  const open = await d.call('open', { source, sourcePath: PAPER });
  const state = await settled(d, open.result.revision);
  assertCurrent(state, 1);
  const pdf = await d.call('pdf', { revision: 1 });
  assert.equal(pdf.ok, true);
  assert.equal(await sha256(pdf.result.pdf), pdf.result.hash, '导出字节散列等于页面所依据 PDF 的散列');
  assert.equal(pdf.result.hash, state.display.pdfHash);
  assert.equal(pdf.result.manifestHash, state.display.manifestHash);
  assert.match(pdf.result.hash, /^[0-9a-f]{64}$/);
  const geometryOfPdf = await geometry(pdf.result.pdf);
  assert.equal(geometryOfPdf.sha256, pdf.result.hash);
  // 页数：页图清单、来源映射与 PDF 三方一致。
  assert.equal(geometryOfPdf.pages.length, state.display.pages.length);
  for (const o of state.display.origins) {
    assert.ok(o.page >= 1 && o.page <= state.display.pages.length, `来源 ${o.node} 的页号越界`);
    assert.ok(o.origin.start && o.origin.end, '来源带源范围');
  }
  const intro = state.display.origins.find((o) => o.node === 'sec-intro');
  assert.ok(intro, '来源里有 sec-intro');
  assert.ok(containsHeading(geometryOfPdf.pages[intro.page - 1].text, '引言 Introduction'), '来源页号与 PDF 文本对得上');
  // 同一页重复请求：ETag 相同时不再返回字节。
  const first = await d.call('page', { revision: 1, number: 2 });
  const again = await d.call('page', { revision: 1, number: 2, etag: first.result.tag });
  assert.equal(again.result.tag, first.result.tag);
  assert.equal(again.result.png, undefined);
  assert.equal(first.result.number, 2);

  const closed = await d.call('close');
  assert.equal(closed.result.released, true, '会话目录已删除');
  await assert.rejects(readFile(path.join(open.result.root, 'publication.typ')), '关闭后产物目录不可访问');
  const twice = await d.call('close');
  assert.equal(twice.result.already, true, '重复关闭可复现');
  assert.equal((await d.call('state')).error.code, 'E_HOST_STATE');
  const reopened = await d.call('open', { source, sourcePath: PAPER });
  assert.equal(reopened.ok, true);
  assert.notEqual(reopened.result.root, open.result.root);
  const again2 = await settled(d, reopened.result.revision);
  assertCurrent(again2, 1);
  assert.equal(again2.display.pages.length, state.display.pages.length);
  // 观测 O-03：同一稿件跨会话重新排版，PDF 字节散列不同（Typst 每次编译写入新的时间戳），
  // 页数与提取文本一致。字节级可复现只在同一会话内成立。
  const reopenedGeometry = await geometry((await d.call('pdf', { revision: 1 })).result.pdf);
  assert.deepEqual(reopenedGeometry.pages.map((p) => p.text), geometryOfPdf.pages.map((p) => p.text), '重开后的页面文本一致');
  assert.notEqual(again2.display.pdfHash, state.display.pdfHash);
});

test('P-05 资源与版式参数：图片变化生成新排版；重复提交复用排版；纸张与栏数改变版式', async (t) => {
  const d = start();
  t.after(() => d.close());
  const { target, image } = await copyPaper();
  const open = await d.call('open', { sourcePath: target });
  const first = await settled(d, open.result.revision);
  const pdf1 = await d.call('pdf', { revision: 1 });
  const source = (await d.call('snapshot', { revision: 1 })).result.source;
  assert.equal(first.display.timings.layout.hit, false);

  // 原样重复提交：新修订号，排版复用，PDF 散列不变。
  const same = await editAndSettle(d, { source, filename: FILENAME });
  assertCurrent(same.state, same.revision);
  assert.equal(same.state.display.timings.layout.hit, true, '仅重复提交应复用排版');
  assert.equal((await d.call('pdf', { revision: same.revision })).result.hash, pdf1.result.hash);

  // 图片变化：清单记录新散列，生成新排版。
  const imageBefore = first.display.manifest.images.find((m) => m.name === 'assets/fusion.svg').sha256;
  await writeFile(image, RED_SQUARE);
  const changed = await editAndSettle(d, { source, filename: FILENAME });
  assertCurrent(changed.state, changed.revision);
  assert.equal(changed.state.display.timings.layout.hit, false);
  assert.notEqual(changed.state.display.manifest.images.find((m) => m.name === 'assets/fusion.svg').sha256, imageBefore);
  assert.notEqual((await d.call('pdf', { revision: changed.revision })).result.hash, pdf1.result.hash);

  // 图片损坏与缺失：失败版保留上次成功页，诊断可见，修复后恢复导出。
  await writeFile(image, 'not an svg at all');
  const corrupt = await editAndSettle(d, { source, filename: FILENAME });
  assert.equal(corrupt.state.status, 'error');
  assert.ok(corrupt.state.diagnostics.some((diag) => diag.code === 'E_TYPST_COMPILE'), JSON.stringify(corrupt.state.diagnostics));
  assert.equal(corrupt.state.display.revision, changed.revision, '失败版的显示仍是上次成功版');
  assert.equal((await d.call('pdf', { revision: corrupt.revision })).ok, false);
  await unlink(image);
  const missing = await editAndSettle(d, { source, filename: FILENAME });
  assert.equal(missing.state.status, 'error');
  assert.ok(missing.state.diagnostics.some((diag) => diag.code === 'E_RESOURCE_MISSING'), JSON.stringify(missing.state.diagnostics));
  await writeFile(image, RED_SQUARE);
  const restored = await editAndSettle(d, { source, filename: FILENAME });
  assertCurrent(restored.state, restored.revision);
  const restoredPdf = await d.call('pdf', { revision: restored.revision });
  assert.equal(restoredPdf.ok, true, '修复后恢复导出');
  assert.notEqual(restoredPdf.result.hash, pdf1.result.hash);

  // 真实版式设置：纸张与栏数都会生成新排版。
  const a5 = await editAndSettle(d, { source, filename: FILENAME, params: { paper: 'a5', columns: '1' } });
  assertCurrent(a5.state, a5.revision);
  assert.equal(a5.state.display.timings.layout.hit, false);
  assert.ok(Math.abs(a5.state.display.pages[0].width - 419.53) < 0.1, `a5 宽度 ${a5.state.display.pages[0].width}`);
  assert.ok(rightColumnLines((await exportGeometry(d, a5.state)).geometry) <= 1, 'a5 单栏没有成栏的右半栏');
});

test('T-01 依赖自检：toolinfo 报告实际工具版本', async (t) => {
  const d = start();
  t.after(() => d.close());
  const info = await d.call('toolinfo');
  assert.equal(info.ok, true);
  assert.equal(info.result.typst, '0.15.2');
  assert.match(info.result.auto, /^auto 0\.1\.0/);
  t.diagnostic(JSON.stringify(info.result));
});

// ---- PLAN-006 执行端与会话身份 ------------------------------------------------
// 当前默认执行端为 ACE；二进制取 AUTOPUB_ACE_AUTO，未设置时取测试夹具解析的 release/debug auto。
const ACE_AUTO = process.env.AUTOPUB_ACE_AUTO ?? env().PLAN082_AUTO;
const { createHash } = await import('node:crypto');
const fileSha256 = async (file) => createHash('sha256').update(await readFile(file)).digest('hex');
const hostWith = (auto) => drive(new URL('../tools/session-host.mjs', import.meta.url), { ...env(), PLAN082_AUTO: auto });

test('E-01 执行端与会话身份：默认 ACE，state／edit／toolinfo 报告同一身份，会话内不能切换执行端', async (t) => {
  const d = hostWith(ACE_AUTO);
  t.after(() => d.close());
  const expectedSha = await fileSha256(ACE_AUTO);
  const info = await d.call('toolinfo');
  assert.equal(info.ok, true, JSON.stringify(info.error));
  assert.equal(info.result.engine, null, '未开会话时没有执行端');
  assert.match(info.result.auto, /^auto 0\.1\.0/);
  assert.equal(info.result.autoIdentity.sha256, expectedSha, 'toolinfo 报告实际二进制的散列');

  const open = await d.call('open', { sourcePath: PAPER, params: { columns: '2' } });
  assert.equal(open.ok, true, JSON.stringify(open.error));
  assert.equal(open.result.engine, 'ace');
  assert.equal(open.result.autoIdentity.sha256, expectedSha);
  const state = await settled(d, open.result.revision);
  assertCurrent(state, 1);
  assert.equal(state.engine, 'ace');
  assert.equal(state.autoIdentity.sha256, expectedSha);
  assert.equal(state.display.manifest.autoEngine, 'ace', '旁车的执行端与 AutoDown 清单同源');
  assert.match(state.display.manifest.autoVersion, /^auto 0\.1\.0/);

  const text = await readFile(PAPER, 'utf8');
  const switched = await d.call('edit', { source: text, filename: FILENAME, engine: 'legacy' });
  assert.equal(switched.ok, false);
  assert.equal(switched.error.code, 'E_HOST_ENGINE');
  assert.equal(switched.error.details.engine, 'ace');
  const same = await d.call('edit', { source: text, filename: FILENAME, engine: 'ace' });
  assert.equal(same.ok, true, JSON.stringify(same.error));
  assert.equal(same.result.engine, 'ace');
  const after = await d.call('toolinfo');
  assert.equal(after.result.engine, 'ace');
  const bad = await d.call('open', { sourcePath: PAPER, engine: 'turbo' });
  assert.equal(bad.ok, false);
  assert.equal(bad.error.code, 'E_HOST_ENGINE');
});

test('E-02 ACE 故障隔离与负控：缺失工具时当前版失败并阻断导出，已有成功页保留原身份，重开不串会话', async (t) => {
  // 1) 新会话缺少 ACE 工具：诊断可识别当前失败，无 display 且不可导出。
  const missing = hostWith(path.join(os.tmpdir(), 'autopub-missing-auto-bin.exe'));
  t.after(() => missing.close());
  const openMissing = await missing.call('open', { sourcePath: PAPER, params: { columns: '2' }, engine: 'ace' });
  assert.equal(openMissing.ok, true, JSON.stringify(openMissing.error));
  assert.equal(openMissing.result.engine, 'ace');
  const failedMissing = await settled(missing, openMissing.result.revision, 30_000);
  assert.equal(failedMissing.status, 'error', JSON.stringify(failedMissing.diagnostics));
  assert.equal(failedMissing.engine, 'ace');
  assert.equal(failedMissing.display, null, '缺失 ACE 工具时没有成功版，不得显示任何页');
  assert.ok(failedMissing.diagnostics.some((item) => ['E_AUTO_PREPARE', 'E_AUTO_RUN'].includes(item.code)),
    `诊断须能识别工具缺失：${JSON.stringify(failedMissing.diagnostics)}`);
  assert.equal((await missing.call('pdf', { revision: openMissing.result.revision })).ok, false, '失败版不能导出');
  assert.equal((await missing.call('close')).result.released, true);

  // 2) 成功版之后工具缺失：旧页保留原身份且可查看，失败版与旧版均不可导出。
  const tmpDir = await mkdtemp(path.join(os.tmpdir(), 'autopub-ace-bin-'));
  t.after(() => rm(tmpDir, { recursive: true, force: true }));
  const tmpAuto = path.join(tmpDir, path.basename(ACE_AUTO));
  await copyFile(ACE_AUTO, tmpAuto);
  const isolated = hostWith(tmpAuto);
  t.after(() => isolated.close());
  const openGood = await isolated.call('open', { sourcePath: PAPER, params: { columns: '2' } });
  assert.equal(openGood.ok, true, JSON.stringify(openGood.error));
  const good = await settled(isolated, openGood.result.revision);
  assertCurrent(good, 1);
  assert.equal(good.display.manifest.autoEngine, 'ace');
  const goodHash = good.display.pdfHash;

  await unlink(tmpAuto);
  const source = await readFile(PAPER, 'utf8');
  const rev2 = await editAndSettle(isolated, { source: `${source}\n\n补一段验证缺失工具。\n`, filename: FILENAME });
  assert.equal(rev2.revision, 2);
  assert.equal(rev2.state.status, 'error', JSON.stringify(rev2.state.diagnostics));
  assert.ok(rev2.state.diagnostics.some((item) => item.code === 'E_AUTO_RUN'), JSON.stringify(rev2.state.diagnostics));
  assert.equal(rev2.state.display.revision, 1, '失败后仍保留上次成功页');
  assert.equal(rev2.state.display.pdfHash, goodHash);
  assert.equal(rev2.state.display.manifest.autoEngine, 'ace');
  const keptPage = await isolated.call('page', { revision: 1, number: 1 });
  assert.equal(keptPage.ok, true, JSON.stringify(keptPage.error));
  assert.equal(keptPage.result.revision, 1);
  assert.equal((await isolated.call('pdf', { revision: 2 })).ok, false);
  assert.equal((await isolated.call('pdf', { revision: 1 })).ok, false);
  assert.equal((await isolated.call('close')).result.released, true);

  // 3) 关闭重开与切换执行端：旧会话产物不进入新会话。
  const ace = hostWith(ACE_AUTO);
  t.after(() => ace.close());
  const open1 = await ace.call('open', { sourcePath: PAPER, params: { columns: '2' } });
  assert.equal(open1.ok, true, JSON.stringify(open1.error));
  const ok1 = await settled(ace, open1.result.revision);
  assertCurrent(ok1, 1);
  assert.equal((await ace.call('close')).result.released, true);

  const openLegacy = await ace.call('open', { sourcePath: PAPER, params: { columns: '2' }, engine: 'legacy' });
  assert.equal(openLegacy.ok, true, JSON.stringify(openLegacy.error));
  assert.notEqual(openLegacy.result.root, open1.result.root, '新会话使用新的资源根');
  const legacyFail = await settled(ace, openLegacy.result.revision, 30_000);
  assert.equal(legacyFail.status, 'error', JSON.stringify(legacyFail.diagnostics));
  assert.equal(legacyFail.engine, 'legacy');
  assert.equal(legacyFail.display, null, '旧 ACE 会话的页不得进入新会话');
  assert.ok(legacyFail.diagnostics.some((item) => item.code === 'E_AUTO_RUN'), JSON.stringify(legacyFail.diagnostics));
  assert.equal((await ace.call('pdf', { revision: 1 })).ok, false);
  assert.equal((await ace.call('close')).result.released, true);

  const reopenAce = await ace.call('open', { sourcePath: PAPER, params: { columns: '2' }, engine: 'ace' });
  assert.equal(reopenAce.ok, true, JSON.stringify(reopenAce.error));
  assert.notEqual(reopenAce.result.root, openLegacy.result.root);
  const ok2 = await settled(ace, reopenAce.result.revision);
  assertCurrent(ok2, 1);
  assert.equal(ok2.engine, 'ace');
  assert.equal(ok2.display.manifest.autoEngine, 'ace');
  assert.equal(ok2.diagnostics.length, 0, JSON.stringify(ok2.diagnostics));
});
