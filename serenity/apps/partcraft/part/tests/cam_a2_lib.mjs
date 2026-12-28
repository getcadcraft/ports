// Shared by the wave-3 slice a2 oracles (cam_*_a2_oracle.mjs): loads the 0.17.0 JS modules unchanged (copied to the OS temp
// directory with imports made absolute and private names exported) and records cases as {fn, input, out}.
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
export async function start(importMeta, argv) {
  const [appArg, outArg] = argv.slice(2);
  if (!appArg || !outArg) { console.error('usage: node <oracle>.mjs <app dir> <out.json>'); process.exit(2); }
  const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
  const langDir = new URL('../lang/', importMeta.url);
  const I18N = await import(new URL('i18n.js', appDir).href);
  I18N.init({ locale: 'en', strings: { ...JSON.parse(readFileSync(new URL('0.14.0/en.json', langDir), 'utf8')), ...JSON.parse(readFileSync(new URL('en.json', langDir), 'utf8')) } });
  const dir = mkdtempSync(join(tmpdir(), 'ca2-'));
  const copy = (name, extra = '') => {
    const s = readFileSync(new URL(name, appDir), 'utf8').replace(/from '\.\/([^']+)'/g, (m, f) => `from '${new URL(f, appDir).href}'`).replace(/from '\.\.\/([^']+)'/g, (m, f) => `from '${new URL('../' + f, appDir).href}'`) + (extra ? '\nexport { ' + extra + ' };\n' : '');
    const f = join(dir, name.replace(/[\/]/g, '_').replace('.js', '-copy.mjs'));
    writeFileSync(f, s);
    return import('file://' + f);
  };
  const imp = (name) => import(new URL(name, appDir).href);
  const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? '$undef' : typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? '$NaN' : x > 0 ? '$Inf' : '$-Inf') : (x instanceof Float64Array || x instanceof Float32Array || x instanceof Int32Array || x instanceof Uint8Array ? Array.from(x) : x))) ?? 'null');
  const cases = [];
  const run = (fn, input, f) => { let out; try { out = { ok: f() }; } catch (e) { out = { error: e.message }; } cases.push({ fn, input: enc(input), out: enc(out) }); };
  let seed = 4242;
  const rnd = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };
  const finish = () => { writeFileSync(outArg, JSON.stringify(cases)); console.log(cases.length, 'cases,', JSON.stringify(cases).length, 'bytes'); };
  return { appDir, copy, imp, enc, run, rnd, finish, cases };
}
