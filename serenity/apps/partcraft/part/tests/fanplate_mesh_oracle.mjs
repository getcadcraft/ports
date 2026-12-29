// Node oracle for fanplate-mesh.js (0.17.0): fan mounts (over a few bodies), fan blanks and monitor plates, on the real manifold-3d wasm.
//   node tests/fanplate_mesh_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/fanplate_mesh_oracle.json
// (i18n is not started, so a message is its key; a refusal is saved as the message.)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const Wasm = await import(pathToFileURL(path.resolve(process.argv[3])).href);
const M = await Wasm.default(); M.setup();
const FM = await import(url('fanplate-mesh.js'));
const F = await import(url('fanplate.js'));
const HM = await import(url('hardware-mesh.js'));
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const summary = (m) => {
  const g = m.getMesh(), np = g.numProp, Pv = g.vertProperties, I = g.triVerts;
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity]; let area = 0;
  for (let i = 0; i + 2 < Pv.length; i += np) for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], Pv[i + k]); hi[k] = Math.max(hi[k], Pv[i + k]); }
  for (let t = 0; t < I.length; t += 3) { const a = I[t] * np, b = I[t + 1] * np, c = I[t + 2] * np; const u = [Pv[b] - Pv[a], Pv[b + 1] - Pv[a + 1], Pv[b + 2] - Pv[a + 2]], v = [Pv[c] - Pv[a], Pv[c + 1] - Pv[a + 1], Pv[c + 2] - Pv[a + 2]]; area += Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) / 2; }
  return { volume: m.volume(), numTri: m.numTri(), numVert: m.numVert(), lo, hi, area };
};
const bodies = {
  block: [{ size: [120, 120, 20], at: [-60, -60, 0], turn: [0, 0, 0] }],
  small: [{ size: [60, 60, 20], at: [-30, -30, 0], turn: [0, 0, 0] }],
  stepped: [{ size: [120, 120, 20], at: [-60, -60, 0], turn: [0, 0, 0] }, { size: [20, 120, 8], at: [-60, -60, 20], turn: [0, 0, 0] }],
  tilted: [{ size: [120, 120, 20], at: [-60, -60, 0], turn: [6, 0, 0] }],
  empty: [], none: null,
};
const build = (b) => (b && b.length ? M.Manifold.union(b.map((x) => M.Manifold.cube(x.size).translate(x.at).rotate(x.turn))) : null);
const frames = { top: { o: [0, 0, 20], x: [1, 0, 0], y: [0, 1, 0], n: [0, 0, 1] }, low: { o: [0, 0, 0], x: [1, 0, 0], y: [0, 1, 0], n: [0, 0, 1] } };
const base = { wall: 1.2, at: [0, 0], angle: 0 };
const mount = { kind: 'fanmount', ...base, ...F.FANPLATE_DEFAULTS.fanmount };
const blank = { kind: 'fanblank', ...base, ...F.FANPLATE_DEFAULTS.fanblank };
const plate = { kind: 'monitorplate', ...base, ...F.FANPLATE_DEFAULTS.monitorplate };
const feats = [];
for (const grille of ['round', 'rings', 'bars', 'hex']) for (const guard of [0, 2]) feats.push({ ...mount, grille, guard });
feats.push({ ...mount, frame: 40 }, { ...mount, frame: 120, grille: 'hex', cell: 6 }, { ...mount, depth: 5 }, { ...mount, depth: 5, grille: 'bars', angle: 30, at: [3, -2] }, { ...mount, grille: 'rings', rib: 2.2, air: 6 }, { ...mount, grille: 'hex', cell: 2, rib: 0.6 }, { ...mount, grille: 'hex', cell: 0.3, rib: 0.1 },
  { ...mount, fanPitch: 40, holeD: 3, openD: 30 }, { ...mount, at: [30, 0] }, { ...mount, at: [80, 0] }, { ...mount, angle: 45, frame: 120 });
for (const frame of [40, 60, 80, 120, 140]) feats.push({ ...blank, frame }, { ...blank, frame, height: 4 });
feats.push({ ...blank, fanPitch: 30, holeD: 3, openD: 25 });
for (const squares of ['75', '100', 'both']) for (const radius of [0, 5, 20]) feats.push({ ...plate, squares, radius });
feats.push({ ...plate, holeD: 6, length: 150, width: 90 }, { ...plate, squares: 'x' });
const calls = [];
for (const f of feats) for (const [bn, fn] of f.kind === 'fanmount' ? [['block', 'top'], ['small', 'top'], ['stepped', 'top'], ['tilted', 'top'], ['empty', 'top'], ['none', 'top'], ['block', 'low']] : [['none', 'top']]) {
  for (const res of f.kind === 'fanmount' && bn !== 'block' ? [24] : [16, 64]) {
    const body = build(bodies[bn]);
    const fail = (m) => { throw new Error(m); };
    const T = (x) => x;
    const poly = (loops) => new M.CrossSection(loops, 'Positive');
    const up = (cs, h, z = 0) => cs.extrude(h).translate([0, 0, z]);
    const circle = (r) => Array.from({ length: res }, (_, i) => [r * Math.cos(2 * Math.PI * i / res), r * Math.sin(2 * Math.PI * i / res)]);
    const union = (l) => (l.length === 1 ? l[0] : M.Manifold.union(l));
    const ctx = { M, T, body, part: { resolution: res } };
    let out;
    try { const r = FM.fanplateSolid(f, { M, T, res, E: 1e-3, poly, up, circle, union, ctx, frame: frames[fn], castWall: HM.castWall, fail }); out = jn({ s: summary(r.m), info: r.info ?? null, warn: r.warn ?? null }); } catch (e) { out = { threw: String(e.message) }; }
    calls.push({ f: jn(f), body: bn, frame: fn, res, out });
  }
}
console.log(JSON.stringify({ calls, frames, bodies: Object.fromEntries(Object.entries(bodies).map(([k, v]) => [k, v])) }));
