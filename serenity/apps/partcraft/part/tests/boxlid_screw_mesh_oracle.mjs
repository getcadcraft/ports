// Node oracle for boxlid-screw.js (0.17.0), the solids: the screw plug and socket, and the grip outlines, on the real manifold-3d wasm.
//   node tests/boxlid_screw_mesh_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/boxlid_screw_mesh_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const Wasm = await import(pathToFileURL(path.resolve(process.argv[3])).href);
const M = await Wasm.default(); M.setup();
const S = await import(url('boxlid-screw.js'));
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
const base = { ...BL.BOXLID_DEFAULTS.boxlid(), style: 'screw' };
const dims = [];
for (const [o, ro, wallT] of [[{}, 20, 2], [{}, 20, 0.5], [{ pitch: 3 }, 30, 3], [{ turns: 1.5 }, 12, 1.2], [{ threadDepth: 0.5, pitch: 2 }, 25, 4], [{ ring: true }, 30, 2], [{}, 45, 2.5], [{ pitch: 4, turns: 3 }, 40, 0.8]]) {
  const f = { ...base, ...o };
  dims.push({ f: jn(f), ro, wallT, d: jn(S.screwDims(f, ro, wallT)) });
}
const calls = [];
for (const c of dims) {
  if (!c.d || c.d.error) continue;
  for (const res of [16, 48]) {
    const d = S.screwDims(c.f, c.ro, c.wallT);
    const sock = S.screwSocket(M, T, d, { res });
    calls.push({ kind: 'plug', f: c.f, ro: c.ro, wallT: c.wallT, res, opts: { z0: 0.7, ext: 0 }, out: jn(summary(S.screwPlug(M, T, d, { z0: 0.7, res, ext: 0 }))) });
    calls.push({ kind: 'plug', f: c.f, ro: c.ro, wallT: c.wallT, res, opts: { z0: 0, ext: 0.4 }, out: jn(summary(S.screwPlug(M, T, d, { z0: 0, res, ext: 0.4 }))) });
    calls.push({ kind: 'socket', f: c.f, ro: c.ro, wallT: c.wallT, res, out: jn({ cut: sock.cut ? summary(sock.cut) : null, add: sock.add ? summary(sock.add) : null }) });
  }
}
const poly = (pts) => new M.CrossSection([pts], 'Positive');
const circle = (r, n = 64) => Array.from({ length: n }, (_, i) => [r * Math.cos(2 * Math.PI * i / n), r * Math.sin(2 * Math.PI * i / n)]);
const rrect = (l, w, r) => { const x = l / 2, y = w / 2, pts = []; for (const [cx, cy, a0] of [[x - r, -y + r, -0.5], [x - r, y - r, 0], [-x + r, y - r, 0.5], [-x + r, -y + r, 1]]) for (let i = 0; i <= 6; i++) { const a = Math.PI * (a0 + 0.5 * i / 6); pts.push([cx + r * Math.cos(a), cy + r * Math.sin(a)]); } return pts; };
const outlines = { circle: circle(30), small: circle(12, 48), rect: [[-25, -15], [25, -15], [25, 15], [-25, 15]], rounded: rrect(60, 40, 8), off: circle(25).map(([x, y]) => [x + 5, y - 3]) };
const grips = [{ grip: 'plain' }, { grip: 'knurl' }, { grip: 'flats' }, { grip: 'flats', flats: 8 }, { grip: 'notches' }, { grip: 'notches', notches: 6, notchW: 8, notchD: 1.2 }, { grip: 'notches', tether: true }, { grip: 'notches', notchD: 30 }, { grip: 'notches', notches: 50 }, {}, { grip: 'zzz' }];
for (const [name, pts] of Object.entries(outlines)) for (const g of grips) for (const keep of [0, 8]) {
  let out;
  try { const r = S.gripOutline(M, T, poly(pts), g, keep); out = jn({ polys: r.toPolygons(), area: r.area() }); } catch (e) { out = { threw: String(e.message) }; }
  calls.push({ kind: 'grip', name, g, keep, out });
}
console.log(JSON.stringify({ calls, outlines: jn(outlines) }));
