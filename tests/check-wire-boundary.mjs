// PLAN-011 diagnostic. Exercise the Windows hand-off without compiling or
// invoking the template. Never print the payload or change the parent env.
import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { createHash } from 'node:crypto';
import { rm } from 'node:fs/promises';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { promisify } from 'node:util';
import { AUTODOWN, env, longSample } from './harness.mjs';

if (process.platform !== 'win32') throw Error('Windows probe requires GetEnvironmentVariableW');
const host = name => import(pathToFileURL(join(AUTODOWN,'host',name)));
const { parseSourceText } = await host('doc-parse.mjs');
const { publicationInputs } = await host('evaluate-publication.mjs');
const run = promisify(execFile);
const probe = String.raw`
import ctypes as c, hashlib, json
get = c.WinDLL('kernel32', use_last_error=True).GetEnvironmentVariableW
get.argtypes = [c.c_wchar_p, c.POINTER(c.c_wchar), c.c_uint32]
get.restype = c.c_uint32
key = 'PLAN083_WIRE'
buf = c.create_unicode_buffer(32768)
fixed = get(key, buf, len(buf))
# Size query includes the NUL. A successful read returns length without it.
need = get(key, None, 0)
if not need or need > 1000000:
    raise RuntimeError(('missing or unexpected input size', need))
full = c.create_unicode_buffer(need)
actual = get(key, full, need)
if actual + 1 != need:
    raise RuntimeError(('read mismatch', actual, need))
if fixed < len(buf) and buf.value != full.value:
    raise RuntimeError('short read lost text')
print(json.dumps(dict(fixed=fixed, need=need, actual=actual,
  sha256=hashlib.sha256(full.value.encode('utf-8')).hexdigest())))
`;

async function check(name,wire) {
  const { stdout } = await run(env().PLAN085_PYTHON,['-c',probe],{
    windowsHide:true, encoding:'utf8', timeout:3000,
    env:{...process.env, PLAN083_WIRE:wire},
  });
  const receipt = JSON.parse(stdout);
  assert.equal(receipt.actual,wire.length,name);
  assert.equal(receipt.need,wire.length+1,name);
  assert.equal(receipt.sha256,createHash('sha256').update(wire).digest('hex'),name);
  assert.equal(receipt.fixed,wire.length < 32768 ? wire.length : wire.length+1,name);
  console.log(JSON.stringify({name,...receipt}));
}

// The suffix is three UTF-16 units. Test the exact boundary with non-BMP text.
for (const size of [32767,32768]) await check('boundary-'+size,'a'.repeat(size-3)+'中🙂');
for (const copies of [2,25]) {
  const {dir,file,text}=await longSample(copies);
  try {
    const doc = await parseSourceText(file,text,{locate:true});
    await check('copies-'+copies,publicationInputs(doc,{template:'academic'}).wire);
  } finally {
    await rm(dir,{recursive:true,force:true});
  }
}
