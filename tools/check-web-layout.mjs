// Explicit browser check, outside the Node-only export suite. Never installs a browser.
import assert from 'node:assert/strict';
import path from 'node:path';
import { createRequire } from 'node:module';
import { mkdtempSync, readFileSync, renameSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { publishWeb, previewFrame } from './web-export.mjs';
const { chromium } = createRequire(import.meta.url)(process.env.AUTOPUB_PLAYWRIGHT || 'playwright');
const dir = mkdtempSync(path.join(tmpdir(), 'autopub-layout-'));
let browser;
try {
  browser = await chromium.launch();
  const page = await browser.newPage({ offline:true, viewport:{width:1360,height:930} });
  const external = [];
  page.on('request', req => { if (!req.url().startsWith('file:')) external.push(req.url()); });
  for (const name of ['classic','modern','technical','color']) {
    const document = fileURLToPath(new URL(`../tests/fixtures/${name === 'color' ? 'color' : 'blog'}.ad`,import.meta.url));
    const source = readFileSync(document,'utf8');
    let target = path.join(dir, name);
    const { key } = await publishWeb({ document, source, revision:1, target, template:name === 'color' ? 'classic' : name });
    const moved = target + '-离线';
    renameSync(target, moved);
    target = moved;
    for (const width of [375,1280]) {
      const frame = previewFrame(target, width);
      await page.goto(pathToFileURL(frame).href);
      const reader = page.frames()[1];
      const result = await reader.evaluate(() => {
        const el = s => document.querySelector(s);
        const rgb = (s,k) => getComputedStyle(el(s))[k];
        return {
          width:innerWidth, content:document.documentElement.scrollWidth,
          scale: rgb('body','fontSize'),
          images:[...document.images].map(i=>i.naturalWidth),
          math:document.querySelectorAll('math').length,
          broken:[...document.querySelectorAll('a[href^="#"]')].some(a=>!document.getElementById(a.getAttribute('href').slice(1))),
          code:el('pre') && el('pre').scrollWidth > el('pre').clientWidth,
          nav:el('nav') && el('nav').getBoundingClientRect().top < el('article').getBoundingClientRect().top,
          blue:rgb('.fg-blue','color'), yellow:rgb('.bg-yellow','backgroundColor'),
        };
      });
      console.log(name, width, key.slice(0,10), JSON.stringify(result));
      assert.equal(result.width,width);
      assert.ok(result.content<=width);
      assert.equal(result.scale,'18px');
      assert.equal(result.broken,false);
      assert.equal(result.blue,'rgb(23, 76, 162)');
      assert.equal(result.yellow,'rgb(255, 238, 153)');
      if (name !== 'color') {
        assert.deepEqual(result.images,[120]);
        assert.equal(result.math,2);
        assert.equal(result.code,true);
      }
      if (name === 'technical') assert.equal(result.nav,width === 375);
      if (process.argv[2]) await page.locator('iframe').screenshot({path:path.join(process.argv[2],`${name}-${width}.png`)});
      rmSync(frame);
    }
  }
  assert.deepEqual(external, []);
} finally {
  await browser?.close();
  rmSync(dir,{recursive:true,force:true});
}
