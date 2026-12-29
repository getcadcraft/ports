// Node oracle for openbox.js (0.17.0): the sizes and refusals of an open box's extras, and its solid on the real manifold-3d wasm.
//   node tests/openbox_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/openbox_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const Wasm = await import(pathToFileURL(path.resolve(process.argv[3])).href);
const M = await Wasm.default(); M.setup();
const O = await import(url('openbox.js'));
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const summary = (m) => {
  const g = m.getMesh(), np = g.numProp, P = g.vertProperties, I = g.triVerts;
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity]; let area = 0;
  for (let i = 0; i + 2 < P.length; i += np) for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], P[i + k]); hi[k] = Math.max(hi[k], P[i + k]); }
  for (let t = 0; t < I.length; t += 3) { const a = I[t] * np, b = I[t + 1] * np, c = I[t + 2] * np; const u = [P[b] - P[a], P[b + 1] - P[a + 1], P[b + 2] - P[a + 2]], v = [P[c] - P[a], P[c + 1] - P[a + 1], P[c + 2] - P[a + 2]]; area += Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) / 2; }
  return { volume: m.volume(), numTri: m.numTri(), numVert: m.numVert(), lo, hi, area };
};
const D = { kind: 'openbox', length: 80, width: 50, height: 30, wall: 2, bottom: 2, radius: 4 };
const R = { ...D, boxShape: 'round', boxD: 70, boxFlat: 50 };
const L = { labelOn: true, labelWall: 'front', labelW: 40, labelH: 15, labelT: 0.3 };
const G = { gripOn: true, gripWall: 'front', gripW: 30, gripD: 12 };
const bases = [D, R, { ...R, boxFlat: 0 }, { ...R, boxFlat: 70 }, { ...D, ...L }, { ...D, ...G }, { ...D, ...L, ...G }, { ...R, ...L, labelWall: 'back' }, { ...R, ...G, gripWall: 'back' }, { ...R, ...L, ...G, gripWall: 'left' }, { ...D, ...L, labelWall: 'left', labelW: 30 }, { ...D, ...G, gripWall: 'right', gripW: 20 },
  { ...D, ...L, ...G, labelWall: 'back', gripWall: 'back' }, { ...D, boxShape: 'x' }, { ...D, ...L, labelWall: 'x' }, { ...D, ...G, gripWall: 'x' }, { ...D, reverse: true }, { ...R, reverse: true }, { ...D, radius: 100 }, { ...D, ...L, labelWall: 'right', length: 20, width: 20 }];
const feats = [];
for (const f of bases) feats.push(f);
for (const f of [R, { ...D, ...L, ...G }, { ...R, ...L, ...G }]) for (const k of ['boxD', 'boxFlat', 'height', 'bottom', 'wall', 'length', 'width', 'radius', 'labelW', 'labelH', 'labelT', 'gripW', 'gripD']) for (const x of [0, 3, 60, NaN]) feats.push({ ...f, [k]: x });
const calls = [], flist = [], seen = new Map();
const idOf = (f) => { const k = JSON.stringify(f); if (!seen.has(k)) { seen.set(k, flist.length); flist.push(jn(f)); } return seen.get(k); };
const call = (fn, f, arg) => {
  let out;
  try { out = jn({ openboxExtrasProblem: () => O.openboxExtrasProblem(f), labelGeometry: () => O.labelGeometry(f), labelVolume: () => O.labelVolume(f), notchGeometry: () => O.notchGeometry(f), cupArea: () => O.cupArea(f), openboxWalls: () => O.openboxWalls(f),
    notchMax: () => O.notchMax(f, arg), wallFace: () => O.wallFace(f, arg), openboxShows: () => O.openboxShows(f, arg) }[fn]()); } catch (e) { out = { threw: String(e.message) }; }
  calls.push({ fn, i: idOf(f), arg: jn(arg), out });
};
for (const f of feats) { for (const fn of ['openboxExtrasProblem', 'labelGeometry', 'labelVolume', 'notchGeometry', 'cupArea', 'openboxWalls']) call(fn, f); if (bases.includes(f)) for (const w of ['front', 'back', 'left', 'right']) { call('notchMax', f, w); call('wallFace', f, w); } }
for (const f of bases) for (const k of ['boxD', 'boxFlat', 'length', 'width', 'radius', 'labelW', 'labelH', 'labelT', 'gripW', 'gripD', 'height']) call('openboxShows', f, k);
// the solids: a hollow rectangle box as `plain` (a cup is built by the function itself)
const solids = [];
for (const f of bases.concat([{ ...R, ...L, ...G }, { ...D, ...L, ...G, gripWall: 'right', labelWall: 'left' }])) {
  if (O.openboxExtrasProblem(f)) continue;
  for (const res of [8, 16, 64]) {
    let out;
    try {
      const plain = f.boxShape === 'round' ? null : M.Manifold.cube([f.length, f.width, f.height]).translate([-f.length / 2, -f.width / 2, 0]).subtract(M.Manifold.cube([f.length - 2 * f.wall, f.width - 2 * f.wall, f.height]).translate([-f.length / 2 + f.wall, -f.width / 2 + f.wall, f.bottom]));
      const lib = { M, T: (x) => x, res, poly: (loops) => new M.CrossSection(loops, 'Positive') };
      out = jn(summary(O.openboxExtrasSolid(f, plain, lib)));
    } catch (e) { out = { threw: String(e.message) }; }
    solids.push({ f: jn(f), res, out });
  }
}
const read = [];
for (const f of [{}, { boxShape: 'round' }, { boxShape: 'x' }, { labelOn: true }, { gripOn: true, gripWall: 'left', gripW: 10 }, { boxShape: 'round', boxD: 50, labelOn: true, labelWall: 'back' }, { labelOn: 'y' }, { gripOn: true, gripWall: 'zz' }, { boxD: -4 }, { boxD: 10, labelW: 5, gripD: 3 }, { labelOn: false, labelW: 5 }]) {
  const out = {}; let err = null;
  try { O.readOpenboxExtras(f, out, (ok) => { if (!ok) throw new Error('bad'); }, (v) => Number.isFinite(v) && v >= 0 && v < 1000); } catch (e) { err = String(e.message); }
  read.push({ f: jn(f), out: jn(out), err });
}
const consts = jn({ BOX_OUTLINES: O.BOX_OUTLINES, BOX_WALLS: O.BOX_WALLS, BOX_WALL_TURN: O.BOX_WALL_TURN, LABEL_SIDE: O.LABEL_SIDE, LABEL_LIP: O.LABEL_LIP, LABEL_FACE: O.LABEL_FACE, LABEL_PLAY: O.LABEL_PLAY, LABEL_PLAY_T: O.LABEL_PLAY_T, BOX_DEFAULTS: O.BOX_DEFAULTS, BOX_NUMBERS: O.BOX_NUMBERS });
console.log(JSON.stringify({ consts, feats: flist, calls, solids, read }));
