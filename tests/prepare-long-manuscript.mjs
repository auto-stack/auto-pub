// PLAN-011 V-03: render a fixed, non-repeating technical reader from tracked
// documents only. Never include local edits, unpublished notes or absolute paths.
import { execFileSync } from 'node:child_process';
import { mkdir, writeFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { ROOT, AUTODOWN } from './harness.mjs';

if (!process.argv[2]) throw Error('Specify a new output directory');
const out = resolve(process.argv[2]);
const down = resolve(AUTODOWN, '../../..');
const parts = [
  [down, 'e8f052feb8df8e537a865ff033a30922295116f9', '出版设计'],
  [down, '3c636bafcf75fada15f27e631dc3df4f33877924', '出版原型规范'],
  [ROOT, 'f4d9f11e678951297196410aebdfa0a555666083', '写作与工作区设计'],
  [ROOT, '1f3b2ee24dd52c0a91138842d40247532ad79223', '原生工作区规范'],
  [ROOT, '14e1352babe9c88684489588edf44c0250811211', '分页验证'],
  [ROOT, 'e794197bf4c642f6a174051cd7d6080ace1ca702', '工作区验证'],
  [ROOT, 'c0a42f8e2884fca3b624dc08fddfee34c76ff4f4', '可视化写作验证'],
  [ROOT, '602c649491f3a6336a9968b2afd3d597c0777907', '色彩与块工具验证'],
  [down, 'aa79356a1b9d6dcbc1b5f29575fff0f45616ef70', '引擎统一文档设计'],
  [down, '88df81d6548e74a0bb89bcfb6c422cd086f5738b', '引擎架构说明'],
  [down, '36f1d3ac802770ec444861bdbae0b9e6ce3f64f1', '出版规范'],
];
const unique = new Set();
const blocks = [];
function inline(s) {
  return s.replace(/!?\[([^\]]+)\]\([^)]+\)/g, '$1')
    .replace(/[`*_]/g, ' ').replace(/(?:[a-z]:[\\/]|\/Users\/)\S+/ig,'本机目录')
    .replace(/[\[\]{}<>#$^|\\~]/g,' ').replace(/==+/g,' ').replace(/\s+/g,' ').trim();
}
for (const [cwd, blob, title] of parts) {
  if (unique.has(blob)) throw Error('duplicate document');
  unique.add(blob);
  const original = execFileSync('git',['cat-file','blob',blob],{cwd,encoding:'utf8'});
  blocks.push('# '+title);
  const body = original.replace(/^```[^\n]*\n[\s\S]*?^```[ \t]*$/gm,'');
  const paragraphs=body.replace(/\r\n/g,'\n').replace(/^> ?/gm,'')
    .replace(/^(?=(?:#+ |[-+] |\d+\. |\||!\[))/gm,'\n');
  for (const line of paragraphs.split(/\n{2,}/).map(s=>s.trim())) {
    if (/^(# |[|]|---|!\[)/.test(line)) continue;
    const value = inline(line.replace(/^(?:#+|[-+>])\s*/,'').replace(/^(\d+)\. /,'$1．'));
    if (!value) continue;
    if (/^##+ /.test(line)) blocks.push('## '+value);
    else blocks.push(value);
  }
}
const edits = [
  ['首段校读记录', '首段复核记录'],
  ['中段校读记录', '中段复核记录'],
  ['末段校读记录', '末段复核记录'],
];
const half = blocks.join('\n\n').length / 2;
let offset=0;
const middle=blocks.findIndex(b=>(offset+=b.length+2)>=half);
blocks.splice(middle,0,edits[1][0]+'。');
blocks.splice(1,0,edits[0][0]+'。');
blocks.push(edits[2][0]+'。');
const text=['---','title: AutoDown 出版与原生写作技术资料选编','lang: zh',
  'abstract: 本文按设计、实现规范及验证记录编排，选录历史版本的正文，保留各阶段交付范围与限制。','---','',
  blocks.join('\n\n'),''].join('\n');
const file=join(out,'reader.ad');
const host=name=>import(pathToFileURL(join(AUTODOWN,'host',name)));
const { parseSourceText }=await host('doc-parse.mjs');
const { publicationInputs }=await host('evaluate-publication.mjs');
const describe=s=>({utf16:s.length,utf8:Buffer.byteLength(s),sha256:createHash('sha256').update(s).digest('hex')});
const doc=await parseSourceText(file,text,{locate:true});
const wire=publicationInputs(doc,{template:'academic'}).wire;
const report={sources:parts.map(([,blob,title])=>({blob,title})),source:describe(text),wire:describe(wire),
  edits:edits.map(([before,after])=>{
    if (text.split(before).length!==2 || text.includes(after) || !wire.includes(before)) throw Error(before);
    return {before,after,byte:Buffer.byteLength(text.slice(0,text.indexOf(before)))};
  })};
await mkdir(out);
await writeFile(file,text,{flag:'wx'});
await writeFile(join(out,'reader.json'),JSON.stringify(report,null,2)+'\n',{flag:'wx'});
console.log(report.source,report.wire,report.edits);
