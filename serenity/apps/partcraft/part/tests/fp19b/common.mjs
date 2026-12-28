// Shared by the FP19 slice b oracles (sheet metal): the JS app and manifold-3d are loaded here, results are encoded the
// way tests/fp19b/mod.rs decodes them ("$NaN", "$Inf", "$-Inf", "$undef").
import { readFileSync, writeFileSync } from 'node:fs';
export async function setup(argv, { manifold = false } = {}) {
  const [appArg, outArg, manArg] = argv.slice(2);
  if (!appArg || !outArg || (manifold && !manArg)) { console.error('usage: node <oracle>.mjs <app dir> <out.json>' + (manifold ? ' <manifold-3d/manifold.js>' : '')); process.exit(2); }
  const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
  const langDir = new URL('../../lang/', import.meta.url);
  const I18N = await import(new URL('i18n.js', appDir).href);
  const json05 = JSON.parse(readFileSync(new URL('en.json', langDir), 'utf8'));
  const json014 = JSON.parse(readFileSync(new URL('0.14.0/en.json', langDir), 'utf8'));
  I18N.init({ locale: 'en', strings: { ...json014, ...json05 } });
  let M = null;
  if (manifold) { const mod = (await import('file://' + manArg)).default; M = await mod(); M.setup(); }
  const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? '$undef' : typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? '$NaN' : x > 0 ? '$Inf' : '$-Inf') : x)) ?? 'null');
  const cases = [];
  const run = (fn, input, f) => { let out; try { out = { ok: f() }; } catch (e) { out = { error: String(e.message) }; } cases.push({ fn, input: enc(input), out: enc(out) }); };
  const save = () => { const s = JSON.stringify(cases); writeFileSync(outArg, s); console.log(cases.length + ' cases, ' + s.length + ' bytes'); };
  return { appDir, I18N, M, run, save, imp: (f) => import(new URL(f, appDir).href) };
}
/** A manifold's summary: volume, area, bbox, tri count (the figures a rebuild is judged on). */
export const sum = (m) => { const b = m.boundingBox(); return { empty: m.isEmpty(), volume: m.volume(), area: m.surfaceArea(), min: b.min, max: b.max, tris: m.numTri() }; };
