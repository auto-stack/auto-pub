// AutoPub 出版会话旁车：以 JSON Lines（stdio）把 AutoDown 085 的 PreviewSession
// 暴露给原生壳。一个进程对应一个文档身份（资源根）；换文件或另存后由调用方
// close 再 open。协议：请求 {id, op, args} → 应答 {id, ok, result|error}。
import { createHash } from 'node:crypto';
import { execFile } from 'node:child_process';
import { access, readFile } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { promisify } from 'node:util';
import { setTimeout as delay } from 'node:timers/promises';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const AUTODOWN = process.env.AUTOPUB_AUTODOWN ?? path.resolve(HERE, '../../auto-down/autodown/prototypes/publishing');

const fail = (code, message, details) => Object.assign(new Error(message), { code, details });
const digest = (bytes) => createHash('sha256').update(bytes).digest('hex');

export const PARAMS = ['fontSize', 'columns', 'paper', 'margin', 'headerText', 'colorMode'];
/** 出版模板执行端：`legacy` 为已验旧 AutoVM，`ace` 为当前 ACE。 */
export const ENGINES = ['legacy', 'ace'];

/** 校验方案参数；返回归一化后的 params。错误码沿用出版规范的 E_OPTION_*。 */
export function validateParams(params, template = 'academic') {
  const out = {};
  for (const field of PARAMS) {
    const value = params?.[field];
    if (value === undefined || value === null || value === '') continue;
    if (typeof value !== 'string' || /[\r\n\0]/.test(value)) throw fail('E_OPTION_VALUE', `${field} 必须是单行字符串`);
    out[field] = value;
  }
  if (out.colorMode !== undefined && !['color', 'mono'].includes(out.colorMode)) {
    throw fail('E_OPTION_VALUE', 'colorMode 须为 color 或 mono');
  }
  if (out.columns !== undefined) {
    if (!/^[1-3]$/.test(out.columns)) throw fail('E_OPTION_VALUE', 'columns 取值为 1 到 3');
    if (template !== 'academic' && out.columns !== '1') throw fail('E_OPTION_UNSUPPORTED', `${template} 不支持多栏`);
  }
  if (out.paper !== undefined && !['a4', 'a5', 'iso-b5', 'us-letter', '16:9'].includes(out.paper)) {
    throw fail('E_OPTION_VALUE', 'paper 须为 a4、a5、iso-b5、us-letter 或 16:9');
  }
  for (const field of ['fontSize', 'margin']) {
    if (out[field] !== undefined && !/^(\d+(?:\.\d+)?)(pt|mm|cm|in|em)$/.test(out[field])) {
      throw fail('E_OPTION_VALUE', `${field} 须带单位（pt、mm、cm、in、em）`);
    }
  }
  return out;
}

export class SessionHost {
  constructor({ autodown = AUTODOWN, python, scratch } = {}) {
    this.autodown = autodown;
    this.python = python;
    this.scratch = scratch;
    this.session = null;
    this.sequence = 0;
    this.snapshots = new Map();
    this.ready = null;
    this.openArgs = null;
    this.engine = null;
    this.autoIdentityInfo = null;
  }

  /** 执行端由 open 参数指定，其次取 AUTOPUB_AUTO_ENGINE；默认使用当前 ACE，显式传 legacy 保留对照。 */
  resolveEngine(value) {
    const engine = value ?? process.env.AUTOPUB_AUTO_ENGINE ?? 'ace';
    if (!ENGINES.includes(engine)) throw fail('E_HOST_ENGINE', `engine 须为 ${ENGINES.join(' 或 ')}`);
    return engine;
  }

  /** `auto` 可执行文件的 SHA-256。版本串可能带 `-dirty`，散列才区分实际二进制；读不到时为 null。 */
  async autoIdentity() {
    const bin = process.env.PLAN082_AUTO ?? 'auto';
    const run = promisify(execFile);
    let version;
    try {
      version = (await run(bin, ['--version'])).stdout.trim();
    } catch {
      return { bin, version: null, sha256: null };
    }
    let resolved = bin;
    let sha256 = null;
    try {
      sha256 = digest(await readFile(resolved));
    } catch {
      try {
        const locator = process.platform === 'win32' ? 'where' : 'which';
        const hit = (await run(locator, [bin])).stdout.split(/\r?\n/).map((line) => line.trim()).find(Boolean);
        if (hit) {
          resolved = hit;
          sha256 = digest(await readFile(resolved));
        }
      } catch {
        sha256 = null;
      }
    }
    return { bin: resolved, version, sha256 };
  }

  modules() {
    return (this.ready ??= Promise.all(['host/preview-session.mjs', 'host/doc-parse.mjs']
      .map((rel) => import(pathToFileURL(path.join(this.autodown, rel)).href)))
      .then(([session, parse]) => ({ session, parse })));
  }

  async toolInfo() {
    const run = promisify(execFile);
    const python = this.python ?? process.env.PLAN085_PYTHON ?? 'python';
    const info = { node: process.version, platform: process.platform, arch: process.arch, python };
    const probe = 'import json, typst, pypdfium2 as p, PIL; print(json.dumps([str(typst.__version__), str(getattr(p, "PYPDFIUM_INFO", None) or getattr(p, "PDFIUM_INFO", None)), str(PIL.__version__)]))';
    try {
      const [typst, pdfium, pillow] = JSON.parse((await run(python, ['-c', probe])).stdout.trim());
      Object.assign(info, { typst, pdfium, pillow });
    } catch (error) { info.pythonError = String(error.message).split('\n')[0]; }
    const autoIdentity = await this.autoIdentity();
    info.auto = autoIdentity.version ?? 'unavailable';
    info.autoIdentity = autoIdentity;
    info.engine = this.engine;
    return info;
  }

  async open(args) {
    const engine = this.resolveEngine(args.engine);
    if (this.session) throw fail('E_HOST_STATE', '会话已打开，请先关闭');
    const { session: mod, parse } = await this.modules();
    const sourcePath = path.resolve(args.sourcePath);
    let source = args.source;
    if (typeof source !== 'string') {
      try { source = await readFile(sourcePath, 'utf8'); }
      catch (error) { throw fail('E_HOST_SOURCE', `无法读取 ${sourcePath}`, { cause: error.code }); }
    }
    const filename = args.filename ?? path.basename(sourcePath);
    this.session = await mod.PreviewSession.open({ source: sourcePath, python: this.python, scratch: this.scratch, debounce: args.debounce ?? 140, autoEngine: engine });
    this.sequence = 0;
    this.snapshots = new Map();
    this.openArgs = { sourcePath, filename, template: args.template ?? 'academic', params: validateParams(args.params, args.template ?? 'academic') };
    this.engine = engine;
    this.autoIdentityInfo = await this.autoIdentity();
    try {
      const outline = await this.outline({ source, filename });
      const revision = this.edit({ source, filename, template: this.openArgs.template, params: this.openArgs.params });
      return { root: this.session.root, sourcePath, filename, template: this.openArgs.template, params: this.openArgs.params, engine, autoIdentity: this.autoIdentityInfo, outline, ...revision };
    } catch (error) {
      await this.close();
      throw error;
    }
  }

  edit(args) {
    if (!this.session) throw fail('E_HOST_STATE', '没有打开的会话');
    // 执行端绑定会话：要换执行端，关闭后重新 open，旧会话的产物不会进入新会话。
    if (args.engine !== undefined && args.engine !== this.engine) {
      throw fail('E_HOST_ENGINE', `会话以 ${this.engine} 打开；切换执行端请重新打开`, { engine: this.engine, requested: args.engine });
    }
    // 未显式给出模板时沿用打开时的模板。
    const template = args.template ?? this.openArgs.template;
    const params = validateParams(args.params, template);
    this.sequence += 1;
    const revision = this.session.submit({ source: args.source, filename: args.filename, template, params });
    this.snapshots.set(revision, { source: args.source, filename: args.filename, template, params });
    for (const key of this.snapshots.keys()) if (key < revision - 8) this.snapshots.delete(key);
    return { revision, sequence: this.sequence, engine: this.engine };
  }

  async state() {
    if (!this.session) throw fail('E_HOST_STATE', '没有打开的会话');
    const state = this.session.state();
    // 页文本体量大且原生端不消费；来源映射保留。engine 是会话实际使用的执行端，
    // 与 display.manifest.autoEngine 同源；失败版的 display 是同一会话的上次成功版。
    return { ...state, engine: this.session.autoEngine, autoIdentity: this.autoIdentityInfo, display: state.display && { ...state.display,
      pages: state.display.pages.map(({ number, width, height }) => ({ number, width, height })) } };
  }

  async page(args) {
    if (!this.session) throw fail('E_HOST_STATE', '没有打开的会话');
    const { tag, png } = await this.session.page(args.revision, args.number, args.etag);
    return { tag, number: args.number, revision: args.revision, ...(png && { png: png.toString('base64') }) };
  }

  async pdf(args) {
    if (!this.session) throw fail('E_HOST_STATE', '没有打开的会话');
    const { pdf, hash, manifestHash } = await this.session.export(args.revision);
    const actual = digest(pdf);
    if (actual !== hash) throw fail('E_HOST_HASH', 'PDF 字节与预览产物散列不一致', { expected: hash, actual });
    return { pdf: pdf.toString('base64'), hash, manifestHash, bytes: pdf.length, revision: args.revision };
  }

  snapshot(args) {
    const snap = this.snapshots.get(args.revision);
    if (!snap) throw fail('E_PREVIEW_STALE', `没有 revision ${args.revision} 的源稿快照`);
    return { ...snap };
  }

  /** 章节大纲：AutoDown 引擎解析的标题块及其源范围；解析失败时退回行扫描并标记 fallback。 */
  async outline({ source, filename = 'document.ad' }) {
    const { parse } = await this.modules();
    const lineStarts = [0];
    for (let i = 0; i < source.length; i++) if (source[i] === '\n') lineStarts.push(i + 1);
    const scanned = [];
    for (let line = 0; line < lineStarts.length; line++) {
      const text = source.slice(lineStarts[line], lineStarts[line + 1] ?? source.length).replace(/\r$/, '');
      const match = /^(#{1,6})\s+(.*)$/.exec(text);
      if (!match) continue;
      const id = /\s\^([A-Za-z0-9_-]+)\s*$/.exec(match[2])?.[1] ?? null;
      scanned.push({ level: match[1].length, text: match[2].replace(/\s+\^[A-Za-z0-9_-]+\s*$/, '').trim(), id, line });
    }
    try {
      const doc = await parse.parseSourceText(path.join(this.autodown, 'samples', filename), source, { locate: true });
      const items = [];
      doc.blocks.forEach((block, index) => {
        if (block.kind !== 'heading') return;
        const range = doc.origins[index];
        // AutoDown 的 `range.line` 是 1 起的行号；统一换成按 `start` 算出的 0 起行号。
        const line0 = range?.start ? source.slice(0, range.start.utf16).split('\n').length - 1 : null;
        const hit = scanned.find((h) => h.id && h.id === block.id) ?? scanned.find((h) => line0 !== null && h.line >= line0 && h.line < line0 + 3);
        items.push({ id: block.id, level: block.level, text: block.text, line: line0 ?? hit?.line ?? null,
          start: range?.start ?? null, end: range?.end ?? null });
      });
      return { filename, fallback: false, headings: items, diagnostics: [] };
    } catch (error) {
      for (const h of scanned) {
        h.start = { utf16: lineStarts[h.line] };
        const next = scanned.find((o) => o.line > h.line);
        h.end = { utf16: lineStarts[next?.line ?? lineStarts.length] ?? source.length };
      }
      return { filename, fallback: true, headings: scanned,
        diagnostics: [{ code: error.code ?? 'E_PARSE', message: error.message }] };
    }
  }

  async close() {
    const session = this.session;
    this.session = null;
    if (!session) return { closed: true, already: true, engine: this.engine };
    this.engine = null;
    this.autoIdentityInfo = null;
    // On Windows the cancelled ACE process may briefly retain its template
    // directory. Retry the previous session's own idempotent cleanup only.
    for (let attempt = 0; ; attempt++) {
      try {
        await session.close();
        break;
      } catch (error) {
        if (process.platform !== 'win32' || attempt >= 4 ||
            !['EBUSY', 'EPERM', 'ENOTEMPTY'].includes(error.code)) throw error;
        await delay(40 * 2 ** attempt);
      }
    }
    let released = true;
    try { await access(session.root); released = false; }
    catch (error) { if (error.code !== 'ENOENT') throw error; }
    return { closed: true, root: session.root, released };
  }

  async call(op, args) {
    switch (op) {
      case 'ping': return { pong: true };
      case 'toolinfo': return this.toolInfo();
      case 'open': return this.open(args);
      case 'edit': return this.edit(args);
      case 'state': return this.state();
      case 'page': return this.page(args);
      case 'pdf': return this.pdf(args);
      case 'snapshot': return this.snapshot(args);
      case 'outline': return this.outline(args);
      case 'close': return this.close();
      default: throw fail('E_HOST_OP', '未知操作 ' + op);
    }
  }
}

export async function serveStdio(host = new SessionHost(), io = process) {
  let buffer = '';
  const send = (value) => io.stdout.write(JSON.stringify(value) + '\n');
  const handle = async (text) => {
    let request;
    try { request = JSON.parse(text); } catch { return; }
    if (!Number.isInteger(request.id) || typeof request.op !== 'string') return;
    try { send({ id: request.id, ok: true, result: await host.call(request.op, request.args ?? {}) }); }
    catch (error) {
      send({ id: request.id, ok: false, error: { code: error.code ?? 'E_HOST', message: String(error.message),
        ...(error.details !== undefined && { details: error.details }) } });
    }
  };
  for await (const chunk of io.stdin) {
    buffer += chunk;
    let index;
    while ((index = buffer.indexOf('\n')) >= 0) {
      const next = buffer.slice(0, index);
      buffer = buffer.slice(index + 1);
      await handle(next);
    }
  }
  await host.close();
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  serveStdio().catch((error) => {
    process.stderr.write(JSON.stringify({ fatal: String(error?.message ?? error), code: error?.code }) + '\n');
    process.exit(1);
  });
}
