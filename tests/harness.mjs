// PLAN-003 契约回放的公共夹具：旁车环境、等待某修订排版完成、PDF 几何核对。
import { execFile } from 'node:child_process';
import { existsSync } from 'node:fs';
import { mkdtemp, readFile, writeFile, mkdir, copyFile } from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { drive } from './drive.mjs';

export const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
export const AUTODOWN = path.resolve(process.env.AUTOPUB_AUTODOWN ?? path.join(ROOT, '../auto-down/autodown/prototypes/publishing'));
const PYTHON = process.env.PLAN085_PYTHON ?? process.env.AUTOPUB_PYTHON ?? path.join(ROOT, '.tools/venv', process.platform === 'win32' ? 'Scripts/python.exe' : 'bin/python');
const AUTO_BIN = process.platform === 'win32' ? 'auto.exe' : 'auto';
const AUTO_RELEASE = path.resolve(ROOT, '../auto-man/target/release', AUTO_BIN);
const AUTO_DEBUG = path.resolve(ROOT, '../auto-man/target/debug', AUTO_BIN);
const AUTO = process.env.PLAN082_AUTO ?? (existsSync(AUTO_RELEASE) ? AUTO_RELEASE : AUTO_DEBUG);

export function env() {
  return { ...process.env, PLAN085_PYTHON: PYTHON, PLAN082_AUTO: AUTO, AUTOPUB_AUTODOWN: AUTODOWN };
}

/** 启动旁车；`onStderr` 收集诊断。 */
export function start() {
  return drive(path.join(ROOT, 'tools/session-host.mjs'), env());
}

export const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/** 轮询直到 `revision` 的排版结束（成功、警告或错误；失败版的 display 仍是上次成功版）。 */
export async function settled(d, revision, timeoutMs = 120_000) {
  const deadline = Date.now() + timeoutMs;
  for (;;) {
    const reply = await d.call('state');
    const state = reply.result;
    if (state?.revision === revision && !['pending', 'running'].includes(state.status)) return state;
    if (Date.now() > deadline) throw new Error(`revision ${revision} 未在 ${timeoutMs}ms 内完成：${JSON.stringify(state)}`);
    await wait(40);
  }
}

/** 提交完整快照并等待结束。 */
export async function editAndSettle(d, args) {
  const reply = await d.call('edit', args);
  if (!reply.ok) throw new Error(`edit 失败：${JSON.stringify(reply.error)}`);
  return { revision: reply.result.revision, state: await settled(d, reply.result.revision) };
}

export async function geometry(pdfBase64) {
  const run = promisify(execFile);
  const child = run(PYTHON, [path.join(ROOT, 'tests/pdfgeom.py')], { maxBuffer: 64 << 20 });
  child.child.stdin.end(Buffer.from(pdfBase64, 'base64'));
  return JSON.parse((await child).stdout);
}

export async function sha256(base64) {
  return (await import('node:crypto')).createHash('sha256').update(Buffer.from(base64, 'base64')).digest('hex');
}

export async function sample(name) {
  return readFile(path.join(AUTODOWN, 'samples', name), 'utf8');
}

/** 在临时目录里生成约 30 页的样稿（正文节重复、锚点唯一），并带上同名图片。 */
/** 在临时目录里生成长样稿：前言 + `copies` 份正文（锚点加序号，引用指向同一份内的锚点）
 * + 脚注/文献/演示分镜结尾，并带上同名图片。`copies` = 25 时约 30 页。 */
export async function longSample(copies = 25) {
  const dir = await mkdtemp(path.join(os.tmpdir(), 'autopub-long-'));
  await mkdir(path.join(dir, 'assets'));
  await copyFile(path.join(AUTODOWN, 'samples/assets/fusion.svg'), path.join(dir, 'assets/fusion.svg'));
  const paper = await sample('paper.ad');
  const head = paper.slice(0, paper.indexOf('\n# ') + 1);
  const rest = paper.slice(paper.indexOf('\n# ') + 1);
  const cut = rest.indexOf('[^weather]:');
  const body = rest.slice(0, cut);
  const tail = rest.slice(cut);
  const parts = [head];
  for (let i = 1; i <= copies; i++) {
    const n = String(i).padStart(2, '0');
    parts.push(body
      .replace(/\^(sec|fig|eq)-([a-z-]+)/g, (_m, kind, id) => `^${kind}-${id}-${n}`)
      .replace(/\(#((?:sec|fig|eq)-[a-z-]+)\)/g, (_m, id) => `(#${id}-${n})`)
      .replace(/\[\^weather\]/g, () => (i === 1 ? '[^weather]' : '')));
  }
  parts.push(tail);
  const text = parts.join('\n');
  const file = path.join(dir, 'long-paper.ad');
  await writeFile(file, text);
  return { dir, file, text };
}
