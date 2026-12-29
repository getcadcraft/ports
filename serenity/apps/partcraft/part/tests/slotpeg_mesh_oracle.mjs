// Node oracle for slotpeg-mesh.js (0.17.0): the Slot peg's solid and its named faces on the real manifold-3d wasm.
//   node tests/slotpeg_mesh_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/slotpeg_mesh_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const Wasm = await import(pathToFileURL(path.resolve(process.argv[3])).href);
const M = await Wasm.default(); M.setup();
const SM = await import(url('slotpeg-mesh.js'));
const S = await import(url('slotpeg.js'));
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const summary = (m) => {
  const g = m.getMesh(), np = g.numProp, Pv = g.vertProperties, I = g.triVerts;
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity]; let area = 0;
  for (let i = 0; i + 2 < Pv.length; i += np) for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], Pv[i + k]); hi[k] = Math.max(hi[k], Pv[i + k]); }
  for (let t = 0; t < I.length; t += 3) { const a = I[t] * np, b = I[t + 1] * np, c = I[t + 2] * np; const u = [Pv[b] - Pv[a], Pv[b + 1] - Pv[a + 1], Pv[b + 2] - Pv[a + 2]], v = [Pv[c] - Pv[a], Pv[c + 1] - Pv[a + 1], Pv[c + 2] - Pv[a + 2]]; area += Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) / 2; }
  return { volume: m.volume(), numTri: m.numTri(), numVert: m.numVert(), lo, hi, area };
};

const base = { ...S.SLOTPEG_DEFAULTS, id: 'peg1' };
const feats = [];
for (const op of ['new', 'add']) for (const front of ['peg', 'hook', 'none']) for (const legs of [1, 2]) for (const flatSide of [true, false]) feats.push({ ...base, op, front, legs, flatSide });
feats.push({ ...base, slotW: 5, slotH: 5 }, { ...base, slotW: 8, slotH: 8, op: 'add' }, { ...base, pegTilt: 0 }, { ...base, pegTilt: 30, flatSide: false }, { ...base, legL: 4 }, { ...base, clearance: 0, margin: 0 }, { ...base, boardT: 12, flangeT: 4 }, { ...base, id: 'a.b' });
const calls = [];
for (const f of feats) for (const res of [16, 64]) {
  const T = (x) => x;
  const poly = (loops) => new M.CrossSection(loops, 'Positive');
  const union = (l) => (l.length === 1 ? l[0] : M.Manifold.union(l));
  const along = (cs, len) => cs.extrude(len).rotate([90, 0, 90]).translate([-len / 2, 0, 0]);
  let out;
  try {
    const r = SM.slotPegSolid(f, { M, T, res, along, union, poly });
    const at = (p) => [p[0] + 1, p[1] - 2, p[2] + 3], dir = (d) => [d[2], d[0], d[1]];
    out = jn({ s: summary(r.m), k: r.k, zc: r.zc, faces: r.faces(at, dir) });
  } catch (e) { out = { threw: String(e.message) }; }
  calls.push({ f: jn(f), res, out });
}
console.log(JSON.stringify({ calls }));
