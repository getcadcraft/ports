// Node oracle for drawerbox-mesh.js (0.17.0): the Drawer box's solid, facts and named faces on the real manifold-3d wasm.
//   node tests/drawerbox_mesh_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/drawerbox_mesh_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const Wasm = await import(pathToFileURL(path.resolve(process.argv[3])).href);
const M = await Wasm.default(); M.setup();
const DM = await import(url('drawerbox-mesh.js'));
const D = await import(url('drawerbox.js'));
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const summary = (m) => {
  const g = m.getMesh(), np = g.numProp, Pv = g.vertProperties, I = g.triVerts;
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity]; let area = 0;
  for (let i = 0; i + 2 < Pv.length; i += np) for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], Pv[i + k]); hi[k] = Math.max(hi[k], Pv[i + k]); }
  for (let t = 0; t < I.length; t += 3) { const a = I[t] * np, b = I[t + 1] * np, c = I[t + 2] * np; const u = [Pv[b] - Pv[a], Pv[b + 1] - Pv[a + 1], Pv[b + 2] - Pv[a + 2]], v = [Pv[c] - Pv[a], Pv[c + 1] - Pv[a + 1], Pv[c + 2] - Pv[a + 2]]; area += Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) / 2; }
  return { volume: m.volume(), numTri: m.numTri(), numVert: m.numVert(), lo, hi, area };
};



const base = { ...D.DRAWER_DEFAULTS, id: 'dw1' };
const feats = [];
for (const pull of D.DRAWER_PULLS) for (const frontStyle of D.DRAWER_FRONTS) feats.push({ ...base, pull, frontStyle });
for (const dbShow of D.DRAWER_SHOWS) for (const rails of D.DRAWER_RAILS) feats.push({ ...base, dbShow, rails });
for (const rails of D.DRAWER_RAILS) for (const pull of ['bar', 'bow', 'cup']) feats.push({ ...base, rails, pull, drStop: false, radius: 0, overlap: 0 });
feats.push({ ...base, overlap: 0 }, { ...base, overlap: 0, frontStyle: 'bevel', pull: 'bow' }, { ...base, radius: 0 }, { ...base, length: 120, width: 140, height: 60, railW: 6, pull: 'bar', pullLen: 70 }, { ...base, pullZ: 5, knobD: 20 },
  { ...base, frontStyle: 'frame', frameW: 8, frameD: 2, pull: 'cup', cupW: 20 }, { ...base, pull: 'notch', notchW: 40, notchD: 6, dbShow: 'drawer' }, { ...base, clearance: 0.4, drWall: 2, drFloor: 2 });
const calls = [];
for (const f of feats) for (const res of [16, 48]) {
  const T = (x) => x;
  let out;
  try {
    const r = DM.drawerSolid(f, { M, T, res });
    const at = (p) => [p[0] + 1, p[1] - 2, p[2] + 3], dir = (d) => [d[2], d[0], d[1]];
    out = jn({ s: summary(r.m), info: r.info, drawerAt: r.drawerAt, surfs: res === 16 ? r.surfs(at, dir) : null });
  } catch (e) { out = { threw: String(e.message) }; }
  calls.push({ f: jn(f), res, out });
}
console.log(JSON.stringify({ calls }));
