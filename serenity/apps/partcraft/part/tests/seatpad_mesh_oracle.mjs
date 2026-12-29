// Node oracle for seatpad-mesh.js (0.17.0): the pad's tools and notes over a few bodies, on the real manifold-3d wasm.
//   node tests/seatpad_mesh_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/seatpad_mesh_oracle.json
// (i18n is not started, so a message is its key.)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const Wasm = await import(pathToFileURL(path.resolve(process.argv[3])).href);
const M = await Wasm.default(); M.setup();
const SM = await import(url('seatpad-mesh.js'));
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const summary = (m) => {
  const g = m.getMesh(), np = g.numProp, Pv = g.vertProperties, I = g.triVerts;
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity]; let area = 0;
  for (let i = 0; i + 2 < Pv.length; i += np) for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], Pv[i + k]); hi[k] = Math.max(hi[k], Pv[i + k]); }
  for (let t = 0; t < I.length; t += 3) { const a = I[t] * np, b = I[t + 1] * np, c = I[t + 2] * np; const u = [Pv[b] - Pv[a], Pv[b + 1] - Pv[a + 1], Pv[b + 2] - Pv[a + 2]], v = [Pv[c] - Pv[a], Pv[c + 1] - Pv[a + 1], Pv[c + 2] - Pv[a + 2]]; area += Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) / 2; }
  return { volume: m.volume(), numTri: m.numTri(), numVert: m.numVert(), lo, hi, area };
};
// bodies: a list of boxes { size, at, turn }, unioned
const bodies = [
  { name: 'block', boxes: [{ size: [40, 40, 20], at: [-20, -20, 0], turn: [0, 0, 0] }] },
  { name: 'tilted', boxes: [{ size: [40, 40, 20], at: [-20, -20, 0], turn: [8, 12, 0] }] },
  { name: 'stepped', boxes: [{ size: [40, 40, 20], at: [-20, -20, 0], turn: [0, 0, 0] }, { size: [14, 40, 8], at: [0, -20, 20], turn: [0, 0, 0] }] },
  { name: 'small', boxes: [{ size: [8, 8, 20], at: [-4, -4, 0], turn: [0, 0, 0] }] },
  { name: 'empty', boxes: [] },
];
const build = (b) => (b.boxes.length ? M.Manifold.union(b.boxes.map((x) => M.Manifold.cube(x.size).translate(x.at).rotate(x.turn))) : null);
const D = { type: 'hardware', kind: 'seatpad', id: 'h1', wallAt: [3, 2, 40], wallDir: [0, 0, -1], shape: 'round', size: 12, length: 20, width: 10, height: 3, draft: 5, fillet: 1, holeMode: 'none', hole: 3, depth: 0, wall: 1.2, sink: 1, op: 'add', angle: 0, facing: 'face', facePlane: 'front', faceAxis: 'z' };
const feats = [D, { ...D, height: 8 }, { ...D, height: 8, fillet: 0 }, { ...D, height: 8, shape: 'rect' }, { ...D, height: 8, shape: 'rect', angle: 30 }, { ...D, height: 8, holeMode: 'typed' }, { ...D, height: 8, holeMode: 'typed', depth: 3 }, { ...D, height: 8, holeMode: 'typed', depth: 30 },
  { ...D, height: 8, facing: 'plane', facePlane: 'top' }, { ...D, height: 8, facing: 'plane', facePlane: 'front' }, { ...D, height: 8, facing: 'axis', faceAxis: 'z' }, { ...D, height: 8, facing: 'axis', faceAxis: 'x' }, { ...D, height: 8, draft: 0 }, { ...D, height: 8, draft: 25, size: 20 },
  { ...D, op: 'cut' }, { ...D, op: 'cut', shape: 'rect', angle: 20 }, { ...D, op: 'cut', sink: 4 }, { ...D, height: 8, wallAt: [0, -40, 10], wallDir: [0, 1, 0] }, { ...D, height: 8, wallAt: [30, 30, 40] }, { ...D, height: 8, wallAt: [0, 0, 40], wallDir: [1, 0, 0] },
  { ...D, bumper: 'r10x3', op: 'cut' }, { ...D, bumper: 's10x3', op: 'cut' }, { ...D, bumper: 'r10x3', op: 'cut', printedPad: true }, { ...D, bumper: 's12.7x6', op: 'cut', printedPad: true, proud: 2 }, { ...D, bumper: 'r22x10', op: 'cut' },
  { ...D, wallAt: [0, 0, 40], wallDir: [0, 0, 0] }, { ...D, size: 0 }, { ...D, shape: 'x' }, { ...D, wallAt: [3, 2, 40], wallDir: [0, 0, -1], height: 1 }, { ...D, height: 21, fillet: 6 }, { ...D, height: 8, fillet: 3, wallAt: [9, 9, 40] }, { ...D, wallAt: [1, 1, 15], wallDir: [0, 0, -1], height: 8 }];
const calls = [];
for (const [bi, b] of bodies.entries()) for (const [fi, f] of feats.entries()) {
  if (bi >= 3 && fi % 3) continue;
  for (const res of fi % 4 === 0 ? [16, 64] : [24]) {
    const tools = [];
    const body = build(b);
    const ctx = { M, T: (x) => x, body, part: { resolution: res }, candidates: new Map() };
    let out;
    try {
      const r = SM.seatpadTools(f, ctx, { fail: (m) => { throw new Error(m); } });
      out = jn({ tools: r.tools.map((q) => ({ op: q.op, surfs: q.surfs, s: summary(q.m) })), info: r.info, warning: r.warning ?? null, cand: ctx.candidates.has(f.id) });
    } catch (e) { out = { threw: String(e.message) }; }
    calls.push({ body: bi, f: jn(f), res, out });
  }
}
console.log(JSON.stringify({ bodies, calls }));
