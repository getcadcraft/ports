// Node oracle for boxlid-caps.js (0.17.0), capSolids: the screw cap and the bayonet cap with their neck, on the real manifold-3d wasm.
//   node tests/boxlid_caps_mesh_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/boxlid_caps_mesh_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const Wasm = await import(pathToFileURL(path.resolve(process.argv[3])).href);
const M = await Wasm.default(); M.setup();
const C = await import(url('boxlid-caps.js'));
const BL = await import(url('boxlid.js'));
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const summary = (m) => {
  const g = m.getMesh(), np = g.numProp, Pv = g.vertProperties, I = g.triVerts;
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity]; let area = 0;
  for (let i = 0; i + 2 < Pv.length; i += np) for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], Pv[i + k]); hi[k] = Math.max(hi[k], Pv[i + k]); }
  for (let t = 0; t < I.length; t += 3) { const a = I[t] * np, b = I[t + 1] * np, c = I[t + 2] * np; const u = [Pv[b] - Pv[a], Pv[b + 1] - Pv[a + 1], Pv[b + 2] - Pv[a + 2]], v = [Pv[c] - Pv[a], Pv[c + 1] - Pv[a + 1], Pv[c + 2] - Pv[a + 2]]; area += Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) / 2; }
  return { volume: m.volume(), numTri: m.numTri(), numVert: m.numVert(), lo, hi, area };
};





const T = (x) => x;
const base = { ...BL.BOXLID_DEFAULTS.boxlid(), ...C.CAP_DEFAULTS, mode: 'sizes', style: 'screwcap', length: 40, width: 40, height: 30, wall: 2, floor: 2, radius: 20, thick: 2, clearance: 0.2 };
const feats = [];
for (const style of ['screwcap', 'bayonet']) for (const grip of ['plain', 'knurl', 'flats', 'notches']) feats.push({ ...base, style, grip });
feats.push({ ...base, tether: true }, { ...base, style: 'bayonet', tether: true, tetherLen: 80 }, { ...base, style: 'bayonet', lugs: 3 }, { ...base, pitch: 3, turns: 2 }, { ...base, length: 60, height: 40 }, { ...base, tether: true, grip: 'notches' },
  { ...base, wall: 0.4 }, { ...base, tether: true, tetherLen: 5 });
const calls = [];
for (const f of feats) for (const res of [16, 48]) {
  const d = C.capDims(f);
  if (d.error) { calls.push({ f: jn(f), res, out: { threw: d.error[0] } }); continue; }
  const box = M.Manifold.cylinder(f.height, f.length / 2 + 2, f.length / 2 + 2, res).subtract(M.Manifold.cylinder(f.height + 2, f.length / 2, f.length / 2, res).translate([0, 0, -1]));
  let out;
  try { const r = C.capSolids(M, T, f, box, { res }); out = jn({ box: summary(r.box), lid: summary(r.lid), past: r.past }); } catch (e) { out = { threw: String(e.message) }; }
  calls.push({ f: jn(f), res, out });
}
console.log(JSON.stringify({ calls }));
