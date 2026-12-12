// Separate session timings from native presentation. Save a report even on failure.
import { writeFile, rm } from 'node:fs/promises';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
import { createHash } from 'node:crypto';
import { AUTODOWN, longSample, sample, settled, start, geometry } from './harness.mjs';

const output = process.argv[2];
if (!output) throw Error('usage: node tests/perf.mjs report.json [--fail=middle-2copy]');
const out = { date: new Date().toISOString(), platform: process.platform, runs: {} };
const host = name => import(pathToFileURL(path.join(AUTODOWN, 'host', name)));
const describe = bytes => ({
  chars:bytes.length, utf8:Buffer.byteLength(bytes),
  sha256:createHash('sha256').update(bytes).digest('hex'),
});
function phase(message, fallback) {
  if (/wire is empty|E_DOC_WIRE_LINE.*empty/i.test(message)) return 'input-empty';
  if (/InstrSteps|instruction steps/i.test(message)) return 'step-budget';
  if (/wall.?time|resource-Wall|wall.?clock/i.test(message)) return 'wall-budget';
  if (/E_AUTO_RUN|E_TEMPLATE|E_IR_/i.test(message)) return 'template';
  if (/E_TYPST|E_LAYOUT/i.test(message)) return 'layout';
  return fallback;
}

async function measure(name, copies, rec) {
  let fixture, driver;
  let stage = 'fixture';
  const begin = performance.now();
  const call = async (op,args) => {
    const response = await driver.call(op,args);
    if (!response.ok) throw Error(JSON.stringify(response.error));
    return response.result;
  };
  async function layout(op,args) {
    const start = performance.now();
    stage = op;
    const result = await call(op,args);
    const { revision } = result;
    if (op === 'open') {
      rec.engine = result.engine;
      rec.autoIdentity = result.autoIdentity;
    }
    stage = 'layout';
    const state = await settled(driver,revision,300_000);
    const ms = performance.now() - start;
    rec.attempts.push({ op, revision, ms, status:state.status, pages:state.display?.pages?.length ?? null });
    if (state.display?.revision !== revision || !['success','warning'].includes(state.status)) {
      rec.diagnostics = state.diagnostics;
      rec.primary = state.diagnostics?.find(d=>d.level==='error') ?? state.diagnostics?.[0];
      throw Error(JSON.stringify(rec.primary ?? state.status));
    }
    return {display:state.display,revision,ms,status:state.status};
  }
  try {
    fixture = copies ? await longSample(copies)
      : { file:path.join(AUTODOWN,'samples/paper.ad'), text:await sample('paper.ad') };
    const {file,text} = fixture;
    const filename = path.basename(file);
    rec.source = describe(text);
    rec.chars = text.length;
    stage = 'wire';
    const { parseSourceText } = await host('doc-parse.mjs');
    const { publicationInputs } = await host('evaluate-publication.mjs');
    const doc = await parseSourceText(file,text,{locate:true});
    rec.wire = describe(publicationInputs(doc,{template:'academic'}).wire);
    driver = start();
    stage = 'toolinfo';
    rec.toolinfo = await call('toolinfo');
    rec.requestedEngine = process.env.AUTOPUB_AUTO_ENGINE ?? 'ace';
    if (!out.toolinfo) out.toolinfo = rec.toolinfo;
    if (process.argv.includes('--fail='+name)) {
      stage = 'injected';
      throw Error('intentional failure to verify independent reporting');
    }
    const t0 = performance.now();
    const first = await layout('open',{sourcePath:file});
    rec.layoutReadyMs = first.ms;
    rec.pages = first.display.pages.length;
    rec.timingsFirst = first.display.timings;
    rec.origins = first.display.origins?.length;
    stage = 'first-png';
    await call('page',{revision:first.revision,number:1});
    rec.firstPngMs = performance.now()-t0;
    stage = 'middle-png';
    const mid = performance.now();
    await call('page',{revision:first.revision,number:Math.min(15,rec.pages)});
    rec.midPageMs = performance.now()-mid;
    stage = 'pdf';
    const g = await geometry((await call('pdf',{revision:first.revision})).pdf);
    const publicText = g.pages.map(p=>p.text).join('').replace(/\s/g,'');
    rec.pdf = { sha256:g.sha256, pages:g.pages.length, first:publicText.slice(0,70),
      last:publicText.slice(-70), introCount:publicText.split('Introduction').length-1 };
    if (g.pages.length !== rec.pages || !publicText) throw Error('PDF content mismatch');
    let last;
    rec.hotEditMs = [];
    for (const word of ['甲','乙','丙'].slice(0,copies ? 2 : 3)) {
      last = text + '\n\n补记 '+word+'。\n';
      const hot = await layout('edit',{source:last,filename});
      rec.hotEditMs.push(hot.ms);
    }
    const same = await layout('edit',{source:last,filename});
    rec.unchangedResubmitMs = same.ms;
    rec.timingsReuse = same.display.timings;
    rec.status = first.status;
  } catch (error) {
    rec.status = 'error';
    rec.error = error.message;
    rec.failure = phase(error.message,stage);
  } finally {
    if (driver) {
      try { rec.released = (await call('close')).released; }
      catch (error) { rec.closeError = error.message; }
      await driver.close();
    }
    if (fixture?.dir) await rm(fixture.dir,{recursive:true,force:true});
    rec.totalMs = performance.now()-begin;
  }
}

for (const [name,copies] of [['paper-4page',0],['middle-2copy',2],['long-30page',25]]) {
  const rec = out.runs[name] = { attempts:[] };
  try { await measure(name,copies,rec); }
  catch (error) { rec.cleanupError = error.message; }
  await writeFile(output, JSON.stringify(out,null,2)+'\n');
  console.log(name,rec.status,rec.failure,rec.pages,rec.totalMs,rec.error?.slice(-240));
  if (rec.status==='error' || rec.released !== true || rec.cleanupError) process.exitCode=1;
}
