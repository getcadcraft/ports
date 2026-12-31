// Shared by the FP22 slice b2 Node oracles: loads a module of the BimCraft 0.17.0 release, runs cases and writes them as JSON.
//   the release folder comes from the command line (argument 3) or the BIMCRAFT_RELEASE variable; the default is a relative placeholder.
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
export const OUT = process.argv[2] || 'tests/data';
export const APP = path.join(path.resolve(process.argv[3] || process.env.BIMCRAFT_RELEASE || 'bimcraft-0.17.0'), 'app');
export const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
export const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
export const cases = [];
/** run('fn', args, f): records { fn, args, out: { ok } | { throws } }; f gets the args spread. */
export const run = (fn, args, f) => { let out; try { out = { ok: clean(f(...args)) }; } catch (e) { out = { throws: String(e.key ?? e.message) }; } cases.push({ fn, args: clean(args), out }); };
export function save(name, extra = {}) {
  fs.mkdirSync(OUT, { recursive: true });
  const text = JSON.stringify({ ...extra, cases });
  fs.writeFileSync(path.join(OUT, name), text);
  console.log(name, cases.length, 'cases', text.length, 'bytes');
}
