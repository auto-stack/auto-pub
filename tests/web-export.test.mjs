import assert from 'node:assert/strict';
import test from 'node:test';
import { mkdtempSync, rmSync, readFileSync, writeFileSync, copyFileSync, renameSync,
  readdirSync } from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { fileURLToPath } from 'node:url';
import { buildWeb, publishWeb, previewFrame } from '../tools/web-export.mjs';

const fixture = file => fileURLToPath(new URL('./fixtures/' + file, import.meta.url));
const source = readFileSync(fixture('blog.ad'), 'utf8');
const sample = { document: fixture('blog.ad'), revision: 1, source };
export function setup(t) {
  const dir = mkdtempSync(path.join(os.tmpdir(), 'autopub-web-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const document = path.join(dir, '草稿.ad');
  copyFileSync(sample.document, document);
  copyFileSync(fixture('diagram.svg'), path.join(dir, 'diagram.svg'));
  writeFileSync(path.join(dir, 'notes.json'), 'PRIVATE_NOTES');
  return { ...sample, document, target: path.join(dir, '文章') };
}
const inventory = dir => readdirSync(dir, {recursive: true, withFileTypes: true})
  .filter(f => f.isFile()).map(f => [f.name, readFileSync(path.join(f.parentPath, f.name), 'utf8')]).sort();

test('V-01 共享语义、来源、三种结构、双向脚注、颜色和代码转义', async () => {
  const keys = new Set();
  for (const template of ['classic','modern','technical']) {
    const { files, key } = await buildWeb({ ...sample, template, font: 21, width: 640, accent: '#224466' });
    keys.add(key);
    const html = files.get('index.html');
    assert.match(files.get('style.css'), /--size: 21px; --measure: 640px; --accent: #224466/);
    for (const s of ['林舟', 'data-source-line="9"', 'id="h-实验-2"', '<ul', 'href="#h-start"',
      'href="https://example.org/guide"', 'fg-blue bg-yellow', '<strong>直线', 'alt="两点连线"',
      'href="#ref-1-2"', 'href="#fn-line"', '&lt;script&gt;no()', '<msup>', 'display="block"'])
      assert.ok(html.includes(s), s);
    assert.doesNotMatch(html, /<script|DO_NOT_PACKAGE|file:\/\/\/|[A-Z]:\\/);
    assert.equal(html.includes('class="cover"'), template === 'modern');
    for (const s of ['<nav ', 'href="#h-实验-2"', '<figcaption>javascript'])
      assert.equal(html.includes(s), template === 'technical');
  }
  assert.equal(keys.size, 3);
  for (const [patch, pattern] of [
    [{source:'\n\n```mermaid\ngraph TD\n```'}, /第 3 行.*Mermaid/],
    [{source:'正文[^x]'}, /缺少脚注/], [{source:'[[秘密]]'}, /第 1 行/],
    [{source:'[坏](file:///a)'}, /公开网址/], [{source:'![坏](../diagram.svg)'}, /第 1 行图片/],
    [{accent:'#123456;'}, /强调色/], [{width:0}, /栏宽/],
  ]) await assert.rejects(buildWeb({ ...sample, ...patch }), pattern);
});

test('V-02 移动整个网页包，预览框和私人文件不进入产物', async t => {
  const req = setup(t);
  const { target } = req;
  const pack = await publishWeb(req);
  const preview = previewFrame(target, 375);
  assert.match(readFileSync(preview, 'utf8'), /width="375".*index.html/);
  const files = inventory(target);
  assert.equal(files.length, 3);
  assert.doesNotMatch(JSON.stringify(files), /PRIVATE_NOTES|DO_NOT_PACKAGE|草稿\.ad/);
  const moved = target + '-移动';
  renameSync(target, moved);
  assert.deepEqual(inventory(moved), files);
  assert.equal(pack.key, (await buildWeb(req)).key);
});

test('V-03 编辑、修订、目录、样式、资源使构建失效，取消和故障保留旧包', async t => {
  const req = setup(t);
  const { target, document } = req;
  const dir = path.dirname(document);
  const image = path.join(dir, 'diagram.svg');
  const original = await publishWeb(req);
  const before = inventory(target);
  const keep = () => {
    assert.deepEqual(inventory(target), before);
    assert.equal(readdirSync(dir).some(p => p.startsWith('.autopub-web-')), false);
  };
  await assert.rejects(publishWeb(req), { code:'E_CONFIRM' });
  keep();
  for (const patch of [{revision:2}, {document:document+'2'}, {font:20}, {source:source+'新段'}]) {
    await assert.rejects(publishWeb({ ...req, ...patch, replace:original.content, expected:original.key }), {code:'E_STALE'});
    keep();
  }
  const next = { ...req, replace:original.content, template:'modern' };
  await assert.rejects(publishWeb(next, { beforeCommit: () => next.revision++ }), {code:'E_STALE'});
  keep();
  await assert.rejects(publishWeb(next, { beforeCommit: () => writeFileSync(image,
    readFileSync(image, 'utf8').replace('105','111')) }), {code:'E_STALE'});
  keep();
  await assert.rejects(publishWeb(next, { write(file, ...args) {
    if (file.endsWith('.html')) throw Error('写入中断');
    writeFileSync(file, ...args);
  }}), /写入中断/);
  keep();
  rmSync(image);
  await assert.rejects(publishWeb(next), /第 13 行/);
  keep();
  copyFileSync(fixture('diagram.svg'), image);
  const fresh = await publishWeb(next);
  assert.notEqual(fresh.content, original.content);
  writeFileSync(path.join(target,'笔记.txt'), '私人文件');
  await assert.rejects(publishWeb({...next, replace:fresh.content}), {code:'E_TARGET'});
  assert.equal(readFileSync(path.join(target,'笔记.txt'),'utf8'), '私人文件');
});
