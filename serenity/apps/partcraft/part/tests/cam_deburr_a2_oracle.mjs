// Oracle for the model-free parts of cam-deburr.js (PartCraft 0.17.0), run unchanged under node: placeAt, chainEdges, chainPath,
// surfaceGuard, splitPath, thin, deburrCutter and the small helpers (circleThrough, closestOnTri, pointOnPrim, loopArea,
// segDistance, crossing, joinTol).
//   node tests/cam_deburr_a2_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_deburr_a2_oracle.json
import { start } from './cam_a2_lib.mjs';
const { run, copy, rnd, finish } = await start(import.meta, process.argv);
const D = await copy('cam-deburr.js', 'circleThrough, closestOnTri, pointOnPrim, loopArea, chainPath, crossing, segDistance, thin, joinTol');
const rv = (s = 1) => [(rnd() * 2 - 1) * s, (rnd() * 2 - 1) * s, (rnd() * 2 - 1) * s];
const unit = (a) => { const l = Math.hypot(...a); return a.map((x) => x / l); };
const r3 = (v) => v.map((x) => Math.round(x * 1000) / 1000);
// ---- placeAt
const cutters = [{ kind: 'ball', R: 1.5 }, { kind: 'ball', R: 0.1 }, { kind: 'chamfer', beta: Math.PI / 4, rt: 0, tipOffset: 0.2 }, { kind: 'chamfer', beta: Math.PI / 6, rt: 1, tipOffset: 0 }, { kind: 'chamfer', beta: (60 * Math.PI) / 180, rt: 0.5, tipOffset: 0.5 }];
const edges = [
  { E: [0, 0, 5], tan: [1, 0, 0], n1: [0, 0, 1], n2: [0, 1, 0], u1: [0, -1, 0], u2: [0, 0, -1] },
  { E: [0, 0, 5], tan: [0, 1, 0], n1: [0, 0, 1], n2: [1, 0, 0], u1: [-1, 0, 0], u2: [0, 0, -1] },
  { E: [1, 2, 3], tan: unit([1, 1, 0]), n1: [0, 0, 1], n2: unit([1, -1, 0]), u1: unit([-1, 1, 0]), u2: [0, 0, -1] },
  { E: [0, 0, 0], tan: [0, 0, 1], n1: [1, 0, 0], n2: [0, 1, 0], u1: [0, -1, 0], u2: [-1, 0, 0] },
  { E: [0, 0, 0], tan: unit([1, 0, 0.3]), n1: unit([-0.3, 0, 1]), n2: [0, 1, 0], u1: [0, -1, 0], u2: [0, 0, -1] },
  { E: [0, 0, 0], tan: [1, 0, 0], n1: [0, 0, -1], n2: [0, -1, 0], u1: [0, 1, 0], u2: [0, 0, 1] },
  { E: [0, 0, 0], tan: unit([1, 0, 0.9]), n1: [0, 0, 1], n2: [0, 1, 0], u1: [0, -1, 0], u2: [0, 0, -1] },
  { E: [0, 0, 0], tan: [1, 0, 0], n1: [0, 0, 1], n2: [0, 0.01, 1], u1: [0, -1, 0], u2: [0, -1, 0] },
];
for (let c = 0; c < 30; c++) { const tan = unit(rv()), n1 = unit(rv()), n2 = unit(rv()); edges.push({ E: rv(10), tan, n1, n2, u1: unit(rv()), u2: unit(rv()) }); }
for (const [ei, e] of edges.entries()) for (const [ci, cu] of cutters.entries()) for (const width of [0.2, 0.8]) {
  run('placeAt', { ei, e, ci, cu, width }, () => D.placeAt(e.E, e.tan, e.n1, e.n2, e.u1, e.u2, width, cu));
}
// ---- helpers
run('helpers', {}, () => ({
  circle: [D.circleThrough([1, 0, 0], [0, 1, 0], [-1, 0, 0]), D.circleThrough([0, 0, 0], [1, 0, 0], [2, 0, 0]), D.circleThrough([2, 1, 0], [5, 3, 1], [4, -2, 2])],
  tri: [[0.2, 0.2, 1], [-1, -1, 0], [3, 0, 0], [0, 3, 0], [2, 2, 0], [0.5, 0.5, 4], [1.2, -0.5, 0], [-0.5, 1.2, 0], [5, 5, 5]].map((p) => D.closestOnTri(p, [0, 0, 0], [2, 0, 0], [0, 2, 0])),
  prim: [D.pointOnPrim({ k: 'L', s: [0, 0], e: [4, 2] }, 0.25), D.pointOnPrim({ k: 'A', c: [1, 1], r: 2, a0: 0.5, sw: 2 }, 0.5)],
  area: [D.loopArea([{ k: 'L', s: [0, 0], e: [4, 0] }, { k: 'L', s: [4, 0], e: [4, 3] }, { k: 'L', s: [4, 3], e: [0, 3] }, { k: 'L', s: [0, 3], e: [0, 0] }]), D.loopArea([{ k: 'A', c: [0, 0], r: 2, a0: 0, sw: 6.283185307179586 }]), D.loopArea([{ k: 'A', c: [0, 0], r: 2, a0: 0, sw: -6.283185307179586 }])],
  seg: [D.segDistance([1, 1, 0], [0, 0, 0], [2, 0, 0]), D.segDistance([5, 1, 1], [0, 0, 0], [2, 0, 0]), D.segDistance([1, 1, 1], [0, 0, 0], [0, 0, 0])],
  cross: [D.crossing([0, 0, 0], [2, 2, 2], [0, 2, 4], [2, 0, 0]), D.crossing([0, 0, 0], [1, 0, 0], [0, 1, 0], [1, 1, 0]), D.crossing([0, 0, 0], [1, 0, 0], [2, -1, 0], [2, 1, 0]), D.crossing([0, 0, 0], [2, 0, 0], [1, -1, 6], [1, 1, 2])],
  joinTol: [D.joinTol({ tol: 0 }), D.joinTol({ tol: 0.01 }), D.joinTol({ tol: 1e-5 })],
}));
// ---- chainEdges / chainPath
const seg = (i, pts, off = null, nullAt = -1) => ({ i, line: pts, at: pts.map((p, k) => (k === nullAt ? null : { T: off ? [p[0] + off[0], p[1] + off[1], p[2] + off[2]] : p.slice(), L: 0.3, depth: 0.1 })) });
const sq = (s, z = 0) => [[0, 0, z], [s, 0, z], [s, s, z], [0, s, z]];
const sqEdges = (s, off, inward) => { const P = sq(s); return [0, 1, 2, 3].map((k) => { const a = P[k], b = P[(k + 1) % 4]; const mid = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2, 0]; const dx = b[0] - a[0], dy = b[1] - a[1], l = Math.hypot(dx, dy), nx = (inward ? 1 : -1) * (-dy / l), ny = (inward ? 1 : -1) * (dx / l); return seg(k, [a, [a[0] + dx / 2, a[1] + dy / 2, 0], b], [nx * off, ny * off, 0.2]); }); };
const shuffle = (a) => { const o = a.slice(); for (let i = o.length - 1; i > 0; i--) { const j = Math.floor(rnd() * (i + 1)); [o[i], o[j]] = [o[j], o[i]]; } return o; };
const rev = (e) => ({ ...e, line: e.line.slice().reverse(), at: e.at.slice().reverse() });
const sets = {
  square: sqEdges(10, 0.5, true), squareOut: sqEdges(10, 0.5, false), squareBig: sqEdges(10, 3, true), squareShuffled: shuffle(sqEdges(10, 0.5, false)).map((e, k) => (k % 2 ? rev(e) : e)),
  open: [seg(0, [[0, 0, 0], [5, 0, 0]], [0, 0.3, 0.1]), seg(1, [[5, 0, 0], [5, 4, 0]], [-0.3, 0, 0.1]), seg(2, [[5, 4, 0], [9, 4, 0]], [0, -0.3, 0.1])],
  openRev: [seg(0, [[0, 0, 0], [5, 0, 0]], [0, 0.3, 0.1]), rev(seg(1, [[5, 0, 0], [5, 4, 0]], [-0.3, 0, 0.1])), seg(2, [[5, 4, 0], [9, 4, 0]], [0, -0.3, 0.1])],
  branch: [seg(0, [[0, 0, 0], [5, 0, 0]]), seg(1, [[5, 0, 0], [10, 0, 0]]), seg(2, [[5, 0, 0], [5, 6, 0]]), seg(3, [[5, 0, 0], [8, -3, 0]])],
  single: [seg(0, [[0, 0, 0], [5, 0, 0], [5, 5, 0], [0, 5, 0], [0, 0, 0]], [0.4, 0.4, 0.1])],
  singleOpen: [seg(0, [[0, 0, 0], [5, 0, 0], [5, 5, 0]], [0, 0.4, 0.1])],
  nulls: [seg(0, [[0, 0, 0], [5, 0, 0], [10, 0, 0]], [0, 0.3, 0.1], 1), seg(1, [[10, 0, 0], [10, 5, 0]], [-0.3, 0, 0.1]), seg(2, [[10, 5, 0], [0, 5, 0]], [0, -0.3, 0.1], 0)],
  two: [...sqEdges(4, 0.3, true), ...sqEdges(4, 0.3, true).map((e) => ({ ...e, i: e.i + 10, line: e.line.map((p) => [p[0] + 20, p[1], p[2]]), at: e.at.map((a) => a && { ...a, T: [a.T[0] + 20, a.T[1], a.T[2]] }) }))],
  loop3: [seg(0, [[0, 0, 0], [4, 0, 0]], [0, 0.2, 0]), seg(1, [[4, 0, 0], [2, 3.4, 0]], [-0.2, 0, 0]), seg(2, [[2, 3.4, 0], [0, 0, 0]], [0, -0.2, 0])],
  empty: [], tiny: [seg(0, [[0, 0, 0], [0, 0, 0]])],
};
for (const [name, es] of Object.entries(sets)) for (const tol of [1e-3, 0.5]) {
  run('chainEdges', { name, tol, es }, () => D.chainEdges(es, tol));
  run('chainPath', { name, tol, es }, () => D.chainEdges(es, tol).map((c) => D.chainPath(c)));
}
// ---- splitPath / thin
for (let c = 0; c < 12; c++) {
  const n = 3 + Math.floor(rnd() * 25);
  const pts = Array.from({ length: n }, (_, k) => (rnd() < 0.15 ? null : [k * 0.7, Math.sin(k * 0.5) * 3, rnd() * 4]));
  for (const closed of [false, true]) for (const lim of [1, 2.5]) run('splitPath', { pts, closed, lim, minLen: 1.5 }, () => D.splitPath(pts, closed, (p) => p[2] > lim * 1.4, 1.5));
  const real = pts.filter(Boolean);
  for (const tol of [0.01, 0.3]) run('thin', { pts: real, tol }, () => D.thin(real, tol));
}
run('splitPath', { pts: [], closed: false }, () => D.splitPath([], false, () => false, 1));
run('splitPath', { pts: [[0, 0, 0], [1, 0, 0]], closed: true, all: true }, () => D.splitPath([[0, 0, 0], [1, 0, 0]], true, () => false, 1));
// ---- deburrCutter
const tools = [{ kind: 'ball', d: 6 }, { kind: 'ball', d: 2 }, { kind: 'chamfer', d: 12, angle: 90, tipD: 0 }, { kind: 'chamfer', d: 4, angle: 60, tipD: 1 }, { kind: 'flat', d: 6 }, { kind: 'chamfer', d: 12, angle: 120, tipD: 3 }];
for (const [ti, tool] of tools.entries()) for (const p of [{ breakWidth: 0.2, tipOffset: 0 }, { breakWidth: 3, tipOffset: 1 }, { breakWidth: 1, tipOffset: 4 }, { breakWidth: 2.2, tipOffset: 0.1 }]) run('deburrCutter', { ti, tool, p }, () => D.deburrCutter(tool, p));
// ---- surfaceGuard
const bx = (x0, y0, z0, x1, y1, z1) => ({ positions: [x0, y0, z0, x1, y0, z0, x1, y1, z0, x0, y1, z0, x0, y0, z1, x1, y0, z1, x1, y1, z1, x0, y1, z1], indices: [0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7] });
const cat = (...ms) => { const P = [], I = []; for (const m of ms) { const o = P.length / 3; P.push(...m.positions); I.push(...m.indices.map((i) => i + o)); } return { positions: P, indices: I }; };
const meshes = { box: bx(0, 0, 0, 20, 12, 6), step: cat(bx(0, 0, 0, 20, 12, 3), bx(6, 3, 3, 14, 9, 8)), thin: { positions: [0, 0, 0, 30, 0, 0, 0, 0.3, 4], indices: [0, 1, 2] } };
const zonesOf = { none: [], top: [{ a: [0, 0, 6], b: [20, 0, 6], L: 0.5 }, { a: [20, 0, 6], b: [20, 12, 6], L: 0.5 }], all: [{ a: [-5, -5, 0], b: [40, 20, 9], L: 2 }] };
const hs = { flat: () => 0, ball: (R) => (p) => R - Math.sqrt(Math.max(0, R * R - p * p)) };
for (const [mn, m] of Object.entries(meshes)) for (const [zn, zones] of Object.entries(zonesOf)) for (const near of ['all', 'box']) for (const R of [1, 3]) {
  const nearFn = near === 'all' ? () => true : (x0, y0, x1, y1) => x1 >= 2 && x0 <= 12 && y1 >= 1 && y0 <= 8;
  run('surfaceGuard', { mn, zn, near, R }, () => {
    const g = D.surfaceGuard({ mesh: { positions: Float64Array.from(m.positions), indices: Uint32Array.from(m.indices) } }, zones, R, nearFn);
    const out = [];
    for (let k = 0; k < 24; k++) {
      const T = [(k % 6) * 4 - 1, Math.floor(k / 6) * 3 - 0.5, [-1, 2.5, 6.1, 9][k % 4]];
      out.push(g.hits(T, hs.flat), g.hits(T, hs.ball(R)));
    }
    return out;
  });
}
finish();
