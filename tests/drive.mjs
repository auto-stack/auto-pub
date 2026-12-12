// 最小 stdio 驱动：node tests/drive.mjs <ops.json>，逐条发送并打印应答。
import { spawn } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
export function drive(script, env = process.env) {
  const child = spawn(process.execPath, [path.join(path.dirname(fileURLToPath(import.meta.url)), '../tools/session-host.mjs')], { env, stdio: ['pipe', 'pipe', 'pipe'] });
  let buffer = '';
  const pending = new Map();
  const stderr = [];
  child.stderr.on('data', (d) => stderr.push(String(d)));
  child.stdout.on('data', (d) => {
    buffer += d;
    let i;
    while ((i = buffer.indexOf('\n')) >= 0) {
      const msg = JSON.parse(buffer.slice(0, i)); buffer = buffer.slice(i + 1);
      pending.get(msg.id)?.(msg); pending.delete(msg.id);
    }
  });
  let id = 0;
  let closed;
  const finished = new Promise(resolve => {
    const stop = reason => {
      closed = {ok:false,error:{code:'E_SIDECAR_EXIT',message:String(reason)}};
      for (const answer of pending.values()) answer(closed);
      pending.clear();
    };
    child.once('error',stop);
    child.stdin.on('error',stop);
    child.once('close',(code,signal) => { stop(signal ?? code); resolve(code); });
  });
  const call = (op, args = {}) => new Promise(resolve => {
    if (closed) return resolve(closed);
    const n = ++id;
    pending.set(n, resolve);
    child.stdin.write(JSON.stringify({ id:n, op, args }) + '\n');
  });
  const close = () => { child.stdin.end(); return finished; };
  return { call, close, stderr, child };
}
export const wait = (ms) => new Promise((r) => setTimeout(r, ms));
if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url) && process.argv[2]) {
  const steps = JSON.parse(await readFile(process.argv[2], 'utf8'));
  const d = drive();
  for (const [op, args] of steps) {
    const r = await d.call(op, args);
    console.log(op, JSON.stringify(r, (k, v) => (k === 'png' || k === 'pdf' || k === 'templates' || k === 'initial' ? `[${String(v).length} chars]` : v)).slice(0, 1500));
  }
  const code = await d.close();
  console.log('exit', code, d.stderr.join(''));
}
