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
/** A copy of an app module with its imports made absolute and its private names exported (the module itself is unchanged). */
export async function withExports(appDir, file, names) {
  const { mkdtempSync, writeFileSync } = await import('node:fs');
  const { tmpdir } = await import('node:os');
  const { join } = await import('node:path');
  let src = readFileSync(new URL(file, appDir), 'utf8');
  src = src.replace(/from '\.\/([^']+)'/g, (m, f) => `from '${new URL(f, appDir).href}'`);
  src += `\nexport { ${names.join(', ')} };\n`;
  const dir = mkdtempSync(join(tmpdir(), 'fp19b-'));
  const out = join(dir, file.replace(/\.js$/, '') + '-copy.mjs');
  writeFileSync(out, src);
  return import('file://' + out);
}
/** A manifold's mesh as the punch code reads it: positions, indices, and a face number per triangle (same plane, same face). */
export const meshOf = (m) => {
  const g = m.getMesh(), np = g.numProp, pos = [], nv = g.vertProperties.length / np;
  for (let i = 0; i < nv; i++) pos.push(g.vertProperties[i * np], g.vertProperties[i * np + 1], g.vertProperties[i * np + 2]);
  const idx = Array.from(g.triVerts), triFace = [], keyOf = new Map();
  for (let t = 0; t < idx.length / 3; t++) {
    const p = [0, 1, 2].map((k) => [pos[idx[t * 3 + k] * 3], pos[idx[t * 3 + k] * 3 + 1], pos[idx[t * 3 + k] * 3 + 2]]);
    const u = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]], v = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
    const n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]], l = Math.hypot(...n) || 1;
    const k = n.map((x) => Math.round(x / l * 1e3)).join(',') + '|' + Math.round((p[0][0] * n[0] + p[0][1] * n[1] + p[0][2] * n[2]) / l * 1e3);
    if (!keyOf.has(k)) keyOf.set(k, keyOf.size);
    triFace.push(keyOf.get(k));
  }
  return { positions: pos, indices: idx, triFace };
};
