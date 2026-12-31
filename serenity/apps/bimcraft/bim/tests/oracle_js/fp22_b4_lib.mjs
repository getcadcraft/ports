// Shared by the FP22 slice b4 Node oracles: loads a module of the BimCraft 0.17.0 release WITH extra exports and optional text replacements (a copy in a temporary folder,
// the other modules linked), for the functions the release does not export.
import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import { pathToFileURL } from 'node:url';
import { APP } from '../fp22_b2_lib.mjs';
export async function impPatched(file, names, replace = []) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'fp22b4-'));
  for (const e of fs.readdirSync(APP)) { if (path.join(APP, e) !== path.join(APP, file) && !(file.includes('/') && e === file.split('/')[0])) fs.symlinkSync(path.join(APP, e), path.join(dir, e)); }
  if (file.includes('/')) { const sub = file.split('/')[0]; fs.mkdirSync(path.join(dir, sub)); for (const e of fs.readdirSync(path.join(APP, sub))) if (sub + '/' + e !== file) fs.symlinkSync(path.join(APP, sub, e), path.join(dir, sub, e)); }
  let src = fs.readFileSync(path.join(APP, file), 'utf8');
  for (const [from, to] of replace) { if (!src.includes(from)) throw new Error('not found: ' + from); src = src.replace(from, to); }
  src += '\nexport { ' + names.join(', ') + ' };\n';
  fs.writeFileSync(path.join(dir, file), src);
  const m = await import(pathToFileURL(path.join(dir, file)).href);
  process.on('exit', () => { try { fs.rmSync(dir, { recursive: true, force: true }); } catch { /* ignore */ } });
  return m;
}
