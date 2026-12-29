// Node oracle for pulley-mesh.js (0.17.0): outlines, sections, the belt path and the solids (on the real manifold-3d wasm).
//   node tests/pulley_mesh_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/pulley_mesh_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const Wasm = await import(pathToFileURL(path.resolve(process.argv[3])).href);
const M = await Wasm.default(); M.setup();
const P = await import(url('pulley.js'));
const PM = await import(url('pulley-mesh.js'));
const H = await import(url('hardware.js'));
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const summary = (m) => {
  const g = m.getMesh(), np = g.numProp, Pv = g.vertProperties, I = g.triVerts;
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity]; let area = 0;
  for (let i = 0; i + 2 < Pv.length; i += np) for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], Pv[i + k]); hi[k] = Math.max(hi[k], Pv[i + k]); }
  for (let t = 0; t < I.length; t += 3) { const a = I[t] * np, b = I[t + 1] * np, c = I[t + 2] * np; const u = [Pv[b] - Pv[a], Pv[b + 1] - Pv[a + 1], Pv[b + 2] - Pv[a + 2]], v = [Pv[c] - Pv[a], Pv[c + 1] - Pv[a + 1], Pv[c + 2] - Pv[a + 2]]; area += Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) / 2; }
  return { volume: m.volume(), numTri: m.numTri(), numVert: m.numVert(), lo, hi, area };
};
const pos = (v) => Number.isFinite(v) && v > 0, nn = (v) => Number.isFinite(v) && v >= 0;
const D = { ...P.PULLEY_DEFAULTS, wall: 1.2 };
const T = { ...D, groove: 'teeth', grooveDepth: 0.8, bore: 5, flat: 4.5, hubOd: 10, collarD: 16 };
const C = { ...T, toothForm: 'curved', ...P.PULLEY_PROFILES.c2, beltTeeth: 24 };
const cands = [D, { ...D, groove: 'round' }, { ...D, vAngle: 5 }, { ...D, collar: 'one' }, { ...D, collar: 'both' }, { ...D, shaft: 'd' }, { ...D, shaft: 'hex' }, { ...D, shaft: 'spline' }, { ...D, shaft: 'hex', boreTurn: 30 }, { ...D, shaft: 'd', boreTurn: 30 },
  { ...D, setScrew: 'typed' }, { ...D, setScrew: 'tap', screw: 'M3' }, { ...D, centre: 'bearing' }, { ...D, centre: 'bearing', collar: 'one', collarD: 30 }, { ...D, groove: 'round', ropeD: 3 }, { ...D, hubLen: 0 },
  T, { ...T, toothForm: 'flat' }, { ...T, beltTeeth: 20 }, { ...T, collar: 'one', collarD: 18 }, { ...T, collar: 'both', collarD: 18 }, { ...T, shaft: 'spline' }, { ...T, setScrew: 'typed', shaft: 'hex', boreTurn: 20 },
  C, { ...C, beltTeeth: 40 }, { ...C, toothFit: 0.2 }, { ...C, collar: 'both', collarD: 18 },
  { ...T, mateTeeth: 30, drive: true }, { ...T, mateTeeth: 30, drive: true, driveFit: 'belt' }, { ...T, mateTeeth: 30, drive: true, beltForm: 'plain' }, { ...T, mateTeeth: 30, drive: true, centreDist: 37.3 },
  { ...T, mateTeeth: 30, drive: true, collar: 'one', collarD: 16, centreDist: 22 }, { ...C, mateTeeth: 30, drive: true }, { ...T, mateTeeth: 12, drive: true }];
const feats = cands.filter((f) => P.pulleyProblem(f, pos, nn, H.SCREWS, H.PULLEY_SHAFTS, H.KNOB_SCREWS) === null);
const guard = (fn) => { try { return jn(fn()); } catch (e) { return { threw: String(e.message) }; } };
const out = [];
for (const f of feats) {
  const o = { f: jn(f) };
  for (const res of [16, 64]) {
    if (res === 16) {
    o['outline' + res] = f.groove === 'teeth' ? guard(() => PM.pulleyOutline(f, res)) : null;
    o['section' + res] = f.groove !== 'teeth' ? guard(() => PM.pulleySection(f, res)) : null;
    if (f.groove === 'teeth') o['side' + res] = guard(() => PM.grooveSide(f, P.toothGroove(f), res));
    }
    o['solid' + res] = guard(() => summary(PM.pulleySolid(f, { M, T: (x) => x, res, E: 1e-3, screws: H.SCREWS,
      poly: (loops) => new M.CrossSection(loops, 'Positive'), up: (cs, h, z = 0) => cs.extrude(h).translate([0, 0, z]),
      circle: (r) => Array.from({ length: res }, (_, i) => [r * Math.cos(2 * Math.PI * i / res), r * Math.sin(2 * Math.PI * i / res)]), union: (l) => (l.length === 1 ? l[0] : M.Manifold.union(l)) })));
  }
  out.push(o);
}
const belts = [];
for (const [r1, r2, C2] of [[10, 10, 40], [10, 20, 50], [20, 10, 50], [6, 30, 40], [15.3, 9.7, 33]]) {
  const b = PM.beltPath(r1, r2, C2);
  belts.push({ r1, r2, C: C2, total: b.total, th1: b.th1, thb: b.thb, al: b.al, S: b.S, segs: jn(b.segs.map((q) => ({ ...q }))), at: [0, 1.5, b.total / 3, b.total / 2, b.total - 0.1, b.total + 7, -3, b.segs[2].s0, b.segs[1].s0 + 1].map((s) => ({ s, v: jn(b.at(s)) })) });
}
console.log(JSON.stringify({ feats: out, belts }));
