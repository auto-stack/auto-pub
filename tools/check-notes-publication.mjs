// Manual PLAN-012 integration check. Compare the original fixture with the
// native --stage notes output. Use actual PDF text and pixels, never raw binary
// equality across sessions, as the PDF metadata may include a new build time.
import assert from 'node:assert/strict';
import { mkdir, readFile, readdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { start, settled, env, geometry } from '../tests/harness.mjs';
import { publishWeb } from './web-export.mjs';

const control = fileURLToPath(new URL('../tests/fixtures/annotations.ad',import.meta.url));
const dir = path.resolve(process.argv[2]);
const source = await readFile(control,'utf8');
const work = process.argv[3] && path.resolve(process.argv[3]);
const document = work ? path.join(work,'annotations.ad') : control;
const label = work ? 'with-notes' : 'before';
const out = path.join(dir,label);
const privateText = /PRIVATE_(COMMENT|DOCUMENT)_012/;
assert.equal(await readFile(document,'utf8'),source);
if (work) {
  const root = path.join(work,'private');
  const names = (await readdir(root)).filter(n=>n.endsWith('.json'));
  assert.equal(names.length,1);
  const json = JSON.parse(await readFile(path.join(root,names[0]),'utf8'));
  const notes = Object.values(json.documents).flat();
  assert.ok(notes.some(n=>n.kind==='Comment' && n.body==='PRIVATE_COMMENT_012_EDIT' && n.anchor.start===188));
  assert.ok(notes.some(n=>n.kind==='Highlight' && n.anchor.start===188));
}
await mkdir(dir,{recursive:true});
// Reserve a fresh output before starting the host or writing the PDF.
await mkdir(out);
const driver = start();
const pdfPath = path.join(out,'article.pdf');
const snapshot = {};
try {
  const open = await driver.call('open',{sourcePath:document});
  assert.ok(open.ok,JSON.stringify(open.error));
  const revision=open.result.revision;
  const state=await settled(driver,revision);
  assert.equal(state.display?.revision,revision,JSON.stringify(state.diagnostics));
  const pdf = await driver.call('pdf',{revision});
  assert.ok(pdf.ok,JSON.stringify(pdf.error));
  const bytes=Buffer.from(pdf.result.pdf,'base64');
  assert.doesNotMatch(bytes.toString('latin1'),privateText);
  assert.doesNotMatch(JSON.stringify(state.display.manifest),privateText);
  const g=await geometry(pdf.result.pdf);
  assert.equal(g.sha256,state.display.pdfHash);
  await writeFile(pdfPath,bytes);
  snapshot.pdfPages=g.pages.length;
  snapshot.pdfText=g.pages.map(p=>p.text).join('');
  assert.doesNotMatch(snapshot.pdfText,privateText);
  const target=path.join(out,'web');
  const web=await publishWeb({document,source,revision,target,template:'technical'});
  snapshot.htmlHash=web.content;
  const html=await readFile(path.join(target,'index.html'),'utf8');
  assert.match(html,/fg-green bg-yellow/);
  assert.match(html,/role="doc-backlink"/);
  for (const name of await readdir(target,{recursive:true})) {
    if(name!=='assets') assert.doesNotMatch(await readFile(path.join(target,name),'utf8'),privateText);
  }
  assert.ok((await driver.call('close')).result.released);
  console.log(label,open.result.engine,revision,g.sha256,web.content);
} finally {
  await driver.close();
}

const inspect = String.raw`
import sys, json, pypdfium2 as pdf
colors = {k:0 for k in ['086B4C','FFEE99','FFD5E1']}
text=''
for page in pdf.PdfDocument(sys.argv[1]):
    text += page.get_textpage().get_text_bounded()
    pixels = page.render(scale=3).to_pil().convert('RGB')
    counts = {color:n for n,color in pixels.getcolors(1000000)}
    for k in colors:
        colors[k] += counts.get(tuple(bytes.fromhex(k)),0)
print(json.dumps([colors, text]))
`;
const { stdout } = await promisify(execFile)(env().PLAN085_PYTHON,['-c',inspect,pdfPath]);
const [pixels,text]=JSON.parse(stdout);
assert.ok(pixels['086B4C']>0 && pixels.FFEE99>0 && pixels.FFD5E1===0,JSON.stringify(pixels));
assert.equal(text.split('风速保持稳定').length,3);
assert.match(text.replace(/\s/g,''),/同一套仪器/);
assert.doesNotMatch(text,privateText);
snapshot.pixels=pixels;
console.log(label,pixels,snapshot.pdfPages);
if (work) {
  const before=JSON.parse(await readFile(path.join(dir,'before','content.json'),'utf8'));
  assert.deepEqual(snapshot,before);
}
await writeFile(path.join(out,'content.json'),JSON.stringify(snapshot,null,2)+'\n');
