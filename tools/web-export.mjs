// The public package contains only index.html, style.css and referenced images.
import { createHash } from 'node:crypto';
import { createInterface } from 'node:readline';
import { lstatSync, mkdirSync, mkdtempSync, readFileSync, readdirSync,
  realpathSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const here = path.dirname(fileURLToPath(import.meta.url));
const host = process.env.AUTOPUB_AUTODOWN ?? path.resolve(here, '../../auto-down/autodown/prototypes/publishing');
const { staticArticle, escapeHtml: esc } = await import(pathToFileURL(path.join(host, 'host/static-html.mjs')));
const hash = value => createHash('sha256').update(value).digest('hex');
const fail = (code, reason) => { throw Object.assign(new Error(reason), { code }); };
const stat = file => lstatSync(file, { throwIfNoEntry: false });
const inside = (root, file) => {
  const rel = path.relative(root, file);
  return rel && !path.isAbsolute(rel) && rel !== '..' && !rel.startsWith('..' + path.sep);
};

function normalize({ template = 'classic', font = 18, width = 720, accent = '#116559' }) {
  if (!['classic', 'modern', 'technical'].includes(template)
      || !Number.isInteger(font) || font < 14 || font > 24
      || !Number.isInteger(width) || width < 480 || width > 960
      || !/^#[a-f0-9]{6}$/i.test(accent) || typeof accent !== 'string')
    fail('E_STYLE', '请检查网页模板、字号 (14–24)、栏宽 (480–960) 和强调色 (#RRGGBB)');
  return { template, font, width, accent };
}

function imageAsset(root, src, line, files) {
  const bad = msg => fail('E_IMAGE', `第 ${line} 行图片${msg}`);
  if (!root || !src || path.isAbsolute(src) || /[?#:\0]/.test(src)) bad('需要稿件目录内的相对路径');
  const file = path.resolve(root, src);
  if (!inside(root, file) || !stat(file)?.isFile() || !inside(realpathSync(root), realpathSync(file)))
    bad('缺失或超出稿件目录');
  const ext = path.extname(file).toLowerCase();
  const data = readFileSync(file);
  // A referenced note or text file must not pass as an image by extension alone.
  const ok = (ext === '.png' && data.subarray(0,8).toString('hex') === '89504e470d0a1a0a')
    || (['.jpg','.jpeg'].includes(ext) && data.subarray(0,3).toString('hex') === 'ffd8ff')
    || (ext === '.gif' && /^GIF8[79]a/.test(data.subarray(0,6).toString()))
    || (ext === '.webp' && data.subarray(0,4).toString() === 'RIFF' && data.subarray(8,12).toString() === 'WEBP');
  if (ext === '.svg') {
    const svg = data.toString('utf8');
    if (!/^\s*<svg[\s>][\s\S]*<\/svg>\s*$/i.test(svg)
        || /<(?!\/?(?:svg|title|desc|g|path|circle|ellipse|polygon|polyline|line|rect|text|tspan)\b)|\b(?:on\w+|href|src|style)\s*=|url\s*\(|[&\\]/i.test(svg))
      bad('只接受自包含的简单 SVG 图形，请转换为 PNG');
  } else if (!ok) bad('格式无效，请使用 PNG、JPEG、GIF、WebP 或简单 SVG');
  const name = `assets/${hash(data)}${ext}`;
  files.set(name, data);
  return name;
}

function markup(doc, template) {
  const modern = template === 'modern';
  const nav = template === 'technical' && doc.headings.length
    ? `<nav aria-label="文章目录"><b>目录</b>${doc.headings.map(h =>
      `<a href="#${esc(h.id)}" data-level="${esc(h.level)}">${esc(h.text)}</a>`).join('\n')}</nav>` : '';
  const by = doc.authors.length ? `<div class="byline">${esc(doc.authors.join(' · '))}</div>` : '';
  const intro = doc.abstract ? `<p class="summary">${esc(doc.abstract)}</p>` : '';
  return `<!doctype html>
<html lang="${esc(doc.lang)}"><head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src 'self' file:; style-src 'self' file:; base-uri 'none'">
<title>${esc(doc.title)}</title>
<link rel="stylesheet" href="style.css">
</head><body class="${template}"><main>${nav}<article>
<header${modern ? ' class="cover"' : ''}><h1>${esc(doc.title)}</h1>${by}${intro}</header>
${doc.html}
</article></main></body></html>\n`;
}

const digest = files => hash(JSON.stringify([...files].map(([name, bytes]) =>
  [name, hash(bytes)]).sort(([a],[b]) => a.localeCompare(b, 'en'))));

export async function buildWeb(request) {
  const { source, document, revision } = request;
  const params = normalize(request);
  const root = document ? path.dirname(path.resolve(document)) : null;
  const files = new Map();
  const doc = await staticArticle(source, {
    technical: params.template === 'technical',
    image: (src, {line}) => imageAsset(root, src, line, files),
  });
  const css = `:root { --size: ${params.font}px; --measure: ${params.width}px; --accent: ${params.accent} }\n`
    + readFileSync(path.join(here, 'article.css'), 'utf8');
  files.set('style.css', css);
  files.set('index.html', markup(doc, params.template));
  const content = digest(files);
  const key = hash(JSON.stringify([document, revision, hash(source), params, content]));
  files.set('index.html', files.get('index.html') + `<!-- AutoPub ${content} -->\n`);
  return { key, content, files };
}

// Never replace an unrecognised folder, manually edited package or symlink.
function verify(dir) {
  if (!stat(dir)?.isDirectory()) fail('E_TARGET', '目标必须是普通目录');
  const files = new Map();
  function scan(root, prefix) {
    for (const name of readdirSync(root)) {
      const file = path.join(root, name);
      if (!prefix && name === 'assets' && stat(file)?.isDirectory()) scan(file, 'assets/');
      else if ((prefix ? /^[a-f0-9]{64}\.(svg|png|jpe?g|gif|webp)$/.test(name)
          : ['index.html','style.css'].includes(name)) && stat(file)?.isFile()) {
        files.set(prefix + name, readFileSync(file));
      } else fail('E_TARGET', '目录含其他内容，请另选新目录');
    }
  }
  scan(dir, '');
  const html = files.get('index.html')?.toString('utf8');
  const tag = html?.match(/<!-- AutoPub ([a-f0-9]{64}) -->\n$/);
  if (!tag || !files.has('style.css')) fail('E_TARGET', '请选择新目录或已有的 AutoPub 网页包');
  files.set('index.html', html.slice(0, tag.index));
  if (digest(files) !== tag[1]) fail('E_TARGET', '网页包已更改，请保留原目录');
  return tag[1];
}

export async function publishWeb(request, { beforeCommit, write = writeFileSync } = {}) {
  const { target, replace, expected } = request;
  if (!target || !path.isAbsolute(target)) fail('E_TARGET', '请指定完整输出目录');
  const out = path.resolve(target);
  const prior = stat(out) ? verify(out) : null;
  if (prior && replace !== prior) throw Object.assign(new Error(`请确认覆盖 ${out}`),
    { code:'E_CONFIRM', prior });
  const pack = await buildWeb(request);
  if (expected && expected !== pack.key) fail('E_STALE', '稿件、样式或图片已变，请重新预览');
  const temp = mkdtempSync(path.join(path.dirname(out), '.autopub-web-'));
  const backup = temp + '-prior';
  try {
    for (const [name, data] of pack.files) {
      const file = path.join(temp, name);
      mkdirSync(path.dirname(file), { recursive: true });
      write(file, data, { flag: 'wx' });
    }
    if (verify(temp) !== pack.content) fail('E_WRITE', '新包校验失败');
    await beforeCommit?.();
    if ((await buildWeb(request)).key !== pack.key) fail('E_STALE', '构建期间稿件、样式或图片已变');
    if (prior !== (stat(out) ? verify(out) : null)) fail('E_TARGET', '目标目录已经改变');
    if (prior) renameSync(out, backup);
    try {
      renameSync(temp, out);
    } catch (err) {
      if (prior) renameSync(backup, out);
      throw err;
    }
    if (prior) {
      try { rmSync(backup, { recursive: true }); }
      catch { return { key: pack.key, content: pack.content, backup }; }
    }
    return { key: pack.key, content: pack.content };
  } finally {
    if (stat(temp)) rmSync(temp, { recursive: true, force: true });
  }
}

export function previewFrame(target, width) {
  if (![375,1280].includes(width)) fail('E_STYLE', '预览宽度无效');
  const frame = path.join(path.dirname(target), `preview-${width}.html`);
  const src = encodeURIComponent(path.basename(target)) + '/index.html';
  writeFileSync(frame, `<!doctype html><meta charset="utf-8"><title>AutoPub · ${width}px</title>
<style>body{margin:0;background:#dce3e7}iframe{display:block;border:0;height:100vh;margin:auto}</style>
<iframe title="网页预览" width="${width}" src="${esc(src)}"></iframe>`, { flag: 'wx' });
  return frame;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    const lines = createInterface({ input:process.stdin, crlfDelay:Infinity })[Symbol.asyncIterator]();
    const request = JSON.parse((await lines.next()).value);
    if (request.inspect) {
      console.log(JSON.stringify({ prior: stat(request.target) ? verify(request.target) : null }));
    } else {
      const beforeCommit = request.interactive ? async () => {
        console.log(JSON.stringify({ ready:true }));
        if ((await lines.next()).value !== 'commit') fail('E_STALE', '稿件或网页设置已变，已取消交付');
      } : undefined;
      const result = await publishWeb(request, { beforeCommit });
      if (request.viewport) result.frame = previewFrame(request.target, request.viewport);
      console.log(JSON.stringify(result));
    }
  } catch (err) {
    console.log(JSON.stringify({ error: err.message, code: err.code, prior: err.prior }));
    process.exitCode = 1;
  } finally {
    process.stdin.destroy();
  }
}
