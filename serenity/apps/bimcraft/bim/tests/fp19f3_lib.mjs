// Shared by the fp19f3 oracles: a scratch copy of a BimCraft 0.17.0 module with its relative imports pointing into the release (and
// some imports replaced by a stub module), plus extra exports for private functions, so the JavaScript itself is what runs.
import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import { pathToFileURL } from 'node:url';
export const stubFile = path.join(os.tmpdir(), 'fp19f3-stub.mjs');
fs.writeFileSync(stubFile, "export const op = () => { throw new Error('op is not run by the oracle'); };\nexport const round = (x, d = 0) => Math.round(x * 10 ** d) / 10 ** d;\n");
export async function load(appDir, mod, { exports = [], stubs = [] } = {}) {
  let src = fs.readFileSync(path.join(appDir, mod), 'utf8');
  src = src.replace(/from '\.\/([^']+)'/g, (m, f) => `from '${stubs.includes(f) ? pathToFileURL(stubFile).href : pathToFileURL(path.join(appDir, f)).href}'`);
  if (exports.length) src += `\nexport { ${exports.join(', ')} };\n`;
  const out = path.join(os.tmpdir(), `fp19f3-${process.pid}-${mod.replace(/\W/g, '_')}.mjs`);
  fs.writeFileSync(out, src);
  try { return await import(pathToFileURL(out).href); } finally { fs.rmSync(out, { force: true }); }
}
export const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v instanceof Set ? [...v] : v instanceof Map ? Object.fromEntries(v) : v)));
export function recorder(cases) {
  return (fn, args, f) => { let out; try { out = clean(f(...JSON.parse(JSON.stringify(args)))); } catch (e) { out = { $throws: true, key: e.key ?? null }; } cases.push({ fn, args, out }); };
}
