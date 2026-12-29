// Node oracle for adapter-mesh.js (0.17.0): the adapter's solid, facts and named faces on the real manifold-3d wasm.
//   node tests/adapter_mesh_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/adapter_mesh_oracle.json
// (i18n is not started, so a refusal is its key.)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const Wasm = await import(pathToFileURL(path.resolve(process.argv[3])).href);
const M = await Wasm.default(); M.setup();
const AM = await import(url('adapter-mesh.js'));
const A = await import(url('adapter.js'));
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const summary = (m) => {
  const g = m.getMesh(), np = g.numProp, Pv = g.vertProperties, I = g.triVerts;
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity]; let area = 0;
  for (let i = 0; i + 2 < Pv.length; i += np) for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], Pv[i + k]); hi[k] = Math.max(hi[k], Pv[i + k]); }
  for (let t = 0; t < I.length; t += 3) { const a = I[t] * np, b = I[t + 1] * np, c = I[t + 2] * np; const u = [Pv[b] - Pv[a], Pv[b + 1] - Pv[a + 1], Pv[b + 2] - Pv[a + 2]], v = [Pv[c] - Pv[a], Pv[c + 1] - Pv[a + 1], Pv[c + 2] - Pv[a + 2]]; area += Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) / 2; }
  return { volume: m.volume(), numTri: m.numTri(), numVert: m.numVert(), lo, hi, area };
};


const base = { ...A.ADAPTER_DEFAULTS, id: 'ad1' };
const feats = [base];
const shapes = ['circle', 'rect', 'rounded', 'polygon'];
for (const a of shapes) for (const b of shapes) feats.push({ ...base, adA: a, adB: b }, { ...base, adA: a, adB: b, adSizes: 'outside', height: 12 });
feats.push({ ...base, adACol: 5, adBCol: 5 }, { ...base, adACol: 5, adBCol: 0 }, { ...base, adACol: 0, adBCol: 6, adBDia: 40 }, { ...base, adBDia: 60, height: 20, wall: 3, adACol: 4, adBCol: 4 },
  { ...base, adA: 'rect', adB: 'rect', adBLen: 40, adBWid: 30, adACol: 4 }, { ...base, adA: 'rect', adB: 'rect', adTurn: 30 }, { ...base, adOffX: 6, adOffY: -3 }, { ...base, adA: 'rounded', adB: 'rounded', adARad: 3, adBRad: 5, adACol: 3, adBCol: 3 },
  { ...base, height: 0, adA: 'rect', adB: 'rect', adALen: 30, adAWid: 20, adBLen: 30, adBWid: 20, adACol: 5, adBCol: 5 }, { ...base, height: 0, adACol: 0, adBCol: 0 }, { ...base, wall: 50 }, { ...base, adBDia: 200, height: 3 });
const calls = [];
for (const f of feats) for (const res of [16, 48]) {
  const T = (x) => x;
  const fail = (m) => { throw new Error(m); };
  let out;
  try {
    const r = AM.adapterSolid(f, { M, T, res, fail });
    const at = (p) => [p[0] + 1, p[1] - 2, p[2] + 3], dir = (d) => [d[2], d[0], d[1]];
    out = jn({ s: summary(r.m), info: r.info, surfs: r.surfs(at, dir) });
  } catch (e) { out = { threw: String(e.message) }; }
  calls.push({ f: jn(f), res, out });
}
console.log(JSON.stringify({ calls, en: jn(A.ADAPTER_EN) }));
