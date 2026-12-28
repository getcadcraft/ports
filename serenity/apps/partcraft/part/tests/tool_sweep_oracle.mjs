// The Node oracle for tool-sweep.js (PartCraft 0.17.0): runs the module as shipped on inputs chosen here (every tool,
// level / sloped / plunging lines, arcs, helices, splines, closed runs, overlapping passes of a flat and a round tool,
// refusals) and saves what it answered (`tests/data/tool_sweep_oracle.json`); tests/tool_sweep_oracle.rs replays every
// case against the Rust and compares at 1e-9. A body whose JSON is long is summarised the same way on both sides.
//   node tests/tool_sweep_oracle.mjs /path/to/partcraft-0.17.0/app tests/data/tool_sweep_oracle.json
import { writeFileSync, readFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node tool_sweep_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const S = await import(new URL('tool-sweep.js', appDir).href);
const PI = Math.PI;

const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'function' ? undefined : x)) ?? 'null');
const fin = (x) => (typeof x === 'number' && !Number.isFinite(x) ? null : x);
function brief(t) {
  const s = enc(t);
  if (Array.isArray(s)) return s.map(brief);
  if (s && s.topo) return { ...s, topo: brief(s.topo) };
  if (!s || !s.faces) return s;
  const text = JSON.stringify(s);
  if (text.length < 3000) return s;
  const sum = [0, 0, 0];
  for (const v of s.vertices) for (let i = 0; i < 3; i++) sum[i] += v[i];
  let tsum = 0;
  for (const e of s.edges) tsum += e.t[0] + e.t[1];
  return { summary: true, nv: s.vertices.length, vsum: sum, ne: s.edges.length, tsum, nf: s.faces.length,
    faces: s.faces.map((f) => ({ name: f.name, kind: f.s.kind, out: f.out, loops: f.loops })), box: s.box, place: s.place ?? null, ridge: s.ridge ?? false };
}
// a digest of a body: counts, sums and the face list (first and last 12 when long); loops as their lengths
function digest(t) {
  const s = enc(t);
  if (Array.isArray(s)) return s.map(digest);
  if (s && s.topo) return { ...s, topo: digest(s.topo) };
  if (!s || !s.faces) return s;
  const sum = [0, 0, 0];
  for (const v of s.vertices) for (let i = 0; i < 3; i++) sum[i] += v[i];
  let tsum = 0;
  for (const e of s.edges) tsum += e.t[0] + e.t[1];
  const fs = s.faces.map((f) => ({ name: f.name, kind: f.s.kind, out: f.out, loops: f.loops.map((l) => l.length) }));
  return { digest: true, nv: s.vertices.length, vsum: sum, ne: s.edges.length, tsum, nf: s.faces.length,
    faces: fs.length > 24 ? [...fs.slice(0, 12), ...fs.slice(-12)] : fs, box: s.box, place: s.place ?? null, ridge: s.ridge ?? false };
}
// a long list of pieces: its length, the sums over all of them and the first and last five
const pieces = (list) => {
  const d = list.map((p) => ({ move: p.move ?? null, fit: p.fit, topo: digest(p.topo) }));
  const sum = (k) => d.reduce((s, p) => s + p.topo[k], 0);
  return { n: d.length, nf: sum('nf'), nv: sum('nv'), ne: sum('ne'), items: d.length > 20 ? [...d.slice(0, 5), ...d.slice(-5)] : d };
};
const cases = [];
const run = (fn, input, f) => {
  let out;
  try { out = { ok: brief(f()) }; } catch (e) { out = { error: e.code ?? e.constructor.name }; }
  cases.push({ fn, input, out });
};

const TOOLS = [
  { kind: 'flat', d: 6 }, { kind: 'ball', d: 6 }, { kind: 'bull', d: 8, cornerR: 2 }, { kind: 'sphere', d: 5 },
];
// tools and refusals
for (const t of [...TOOLS, { kind: 'bull', d: 8, cornerR: 4 }, { kind: 'bull', d: 8, cornerR: 5 }, { kind: 'bull', d: 8 }, { kind: 'bull', d: 8, cornerR: 0 },
  { kind: 'drill', d: 4 }, { kind: 'flat', d: 0 }, { kind: 'flat', d: -2 }, { kind: 'ball', d: 1e400 }]) {
  run('toolShape', { tool: t }, () => S.toolShape(t));
  run('toolVolume', { tool: t, top: 12 }, () => S.toolVolume(t, 12));
}
// straight pieces
const LINES = [
  [[0, 0, 0], [20, 5, 0]], [[0, 0, 5], [15, 10, -3]], [[15, 10, -3], [0, 0, 5]], [[0, 0, 5], [2, 0, -4]], [[1, 1, 5], [1, 1, 0]],
  [[3, 3, 0], [3, 3, 0]], [[0, 0, 2], [-12, 9, 2]], [[0, 0, 0], [10, 0, -10]], [[5, 5, 1], [5.0000001, 5, 0.5]],
];
for (const tool of TOOLS) for (const [p0, p1] of LINES) run('linePiece', { tool, p0, p1, top: 15, tag: 'tl' }, () => S.linePiece(tool, p0, p1, 15, 'tl'));
for (const tool of TOOLS) run('linePiece', { tool, p0: [0, 0, 0], p1: [10, 0, 0], top: 1, tag: 'x' }, () => S.linePiece(tool, [0, 0, 0], [10, 0, 0], 1, 'x'));
run('linePiece', { tool: TOOLS[0], p0: [0, 0, 0], p1: [10, 0, 0], top: -1, tag: 'x' }, () => S.linePiece(TOOLS[0], [0, 0, 0], [10, 0, 0], -1, 'x'));
// level arcs
for (const tool of TOOLS) {
  for (const [p0, p1, c, sweep] of [[[10, 0, 0], [0, 10, 0], [0, 0], PI / 2], [[10, 0, 1], [0, -10, 1], [0, 0], -PI / 2], [[12, 3, 0], [2, 3, 0], [7, 3], PI], [[2, 0, 0], [0, 2, 0], [0, 0], PI / 2], [[4, 0, 0], [0, 4, 0], [0, 0], PI / 2]]) {
    run('arcPiece', { tool, p0, p1, c, sweep, top: 14, tag: 'ar' }, () => S.arcPiece(tool, { p0, p1, c, sweep }, 14, 'ar'));
  }
}
// paths. A move is plain JSON; a 'curve' move names its function.
const curveOf = (m) => {
  if (m.curve === 'sine') return (u) => [[m.len * u, m.amp * Math.sin(2 * PI * u), m.z0 + m.dz * u], [m.len, m.amp * 2 * PI * Math.cos(2 * PI * u), m.dz]];
  if (m.curve === 'helix') return (u) => [[m.r * Math.cos(m.turns * 2 * PI * u), m.r * Math.sin(m.turns * 2 * PI * u), m.z0 + m.dz * u], [-m.r * m.turns * 2 * PI * Math.sin(m.turns * 2 * PI * u), m.r * m.turns * 2 * PI * Math.cos(m.turns * 2 * PI * u), m.dz]];
  if (m.curve === 'tight') return (u) => [[3 * Math.cos(2 * PI * u), 3 * Math.sin(2 * PI * u), 0], [-3 * 2 * PI * Math.sin(2 * PI * u), 3 * 2 * PI * Math.cos(2 * PI * u), 0]];
  throw new Error('curve');
};
const build = (moves) => moves.map((m) => (m.k === 'curve' ? { k: 'curve', f: curveOf(m) } : m));
const ln = (a, b) => ({ k: 'line', a, b });
const arc = (a, b, c, sweep) => ({ k: 'arc', a, b, c, sweep });
const PATHS = {
  square: [ln([0, 0, 0], [20, 0, 0]), ln([20, 0, 0], [20, 20, 0]), ln([20, 20, 0], [0, 20, 0]), ln([0, 20, 0], [0, 0, 0])],
  open: [ln([0, 0, 0], [20, 0, 0]), ln([20, 0, 0], [30, 12, 0]), ln([30, 12, 0], [30, 30, 0])],
  duplicate: [ln([0, 0, 0], [20, 0, 0]), ln([5, 0, 0], [15, 0, 0]), ln([20, 0, 0], [20, 10, 0])],
  rounded: [ln([0, 0, 0], [20, 0, 0]), arc([20, 0, 0], [30, 10, 0], [20, 10], PI / 2), ln([30, 10, 0], [30, 30, 0])],
  halfturn: [arc([20, 0, 0], [-20, 0, 0], [0, 0], PI), arc([-20, 0, 0], [20, 0, 0], [0, 0], PI)],
  longarc: [arc([15, 0, 0], [-10, 0, 0], [0, 0], 1.5 * PI)],
  tightarc: [arc([2, 0, 0], [0, 2, 0], [0, 0], PI / 2)],
  fillsector: [arc([2, 0, 0], [-2, 0, 0], [0, 0], PI)],
  zigzag: [ln([0, 0, 0], [30, 0, 0]), ln([30, 0, 0], [30, 4, 0]), ln([30, 4, 0], [0, 4, 0]), ln([0, 4, 0], [0, 8, 0]), ln([0, 8, 0], [30, 8, 0])],
  pocket2: [ln([0, 0, -2], [30, 0, -2]), ln([30, 0, -2], [30, 4, -2]), ln([30, 4, -2], [0, 4, -2]), ln([0, 4, -2], [0, 4, -4]), ln([0, 4, -4], [30, 4, -4]), ln([30, 4, -4], [30, 9, -4])],
  ring: [arc([10, 0, 0], [-10, 0, 0], [0, 0], PI), arc([-10, 0, 0], [10, 0, 0], [0, 0], PI), ln([10, 0, 0], [10, 3, 0]), arc([13, 0, 0], [-13, 0, 0], [0, 0], PI)],
  ramp: [ln([0, 0, 5], [20, 0, 0]), ln([20, 0, 0], [20, 15, 0]), ln([20, 15, 0], [5, 15, 3])],
  plunge: [ln([0, 0, 8], [0, 0, 0]), ln([0, 0, 0], [20, 0, 0]), ln([20, 0, 0], [20, 0, 8])],
  helixdown: [{ k: 'arc', a: [10, 0, 4], b: [10, 0, 0], c: [0, 0], sweep: 4 * PI }],
  helixup: [{ k: 'arc', a: [10, 0, 0], b: [10, 0, 4], c: [0, 0], sweep: -3 * PI }],
  arc3tilt: [{ k: 'arc3', a: [10, 0, 0], b: [0, 0, 10], c: [0, 0, 0], n: [0, 1, 0], sweep: -PI / 2 }],
  arc3level: [{ k: 'arc3', a: [10, 0, 0], b: [0, 10, 0], c: [0, 0, 0], n: [0, 0, 1], sweep: PI / 2 }],
  arc3down: [{ k: 'arc3', a: [10, 0, 0], b: [10, 0, -3], c: [0, 0, 0], n: [0, 0, -1], sweep: 3 * PI }],
  sine: [{ k: 'curve', curve: 'sine', len: 40, amp: 6, z0: 0, dz: 0 }],
  sinedown: [{ k: 'curve', curve: 'sine', len: 40, amp: 6, z0: 3, dz: -6 }],
  sinehill: [{ k: 'curve', curve: 'sine', len: 40, amp: 0, z0: 0, dz: 0 }, { k: 'curve', curve: 'sine', len: 40, amp: 10, z0: 0, dz: 5 }],
  helixcurve: [{ k: 'curve', curve: 'helix', r: 12, turns: 1.5, z0: 6, dz: -6 }],
  tightcurve: [{ k: 'curve', curve: 'tight' }],
  spheremix: [ln([0, 0, 0], [10, 0, 0]), ln([10, 0, 0], [10, 10, 3]), ln([10, 10, 3], [0, 10, 3]), ln([0, 10, 3], [0, 0, 0]), ln([0, 0, 0], [0, 0, 0])],
  spherecomeback: [ln([0, 0, 0], [30, 0, 0]), ln([30, 0, 0], [30, 2, 0]), ln([30, 2, 0], [0, 2, 0])],
  parallel: [ln([0, 0, 0], [30, 0, 0]), ln([30, 0, 0], [30, 0, 8]), ln([30, 0, 8], [30, 4, 8]), ln([30, 4, 8], [30, 4, 0]), ln([30, 4, 0], [0, 4, 0])],
  parallel2: [ln([0, 0, -2], [30, 0, -2]), ln([30, 0, -2], [30, 0, 8]), ln([30, 0, 8], [30, 3, 8]), ln([30, 3, 8], [30, 3, -2]), ln([30, 3, -2], [0, 3, -2]), ln([0, 3, -2], [0, 3, 8]), ln([0, 3, 8], [5, 3, 8]), ln([5, 3, 8], [5, 3, -1]), ln([5, 3, -1], [25, 3, -1])],
  empty: [],
  zero: [ln([1, 1, 1], [1, 1, 1])],
};
for (const [name, moves] of Object.entries(PATHS)) for (const tool of TOOLS) {
  run('pathPieces', { name, tool, moves, top: 12, tag: 'pp' }, () => pieces(S.pathPieces(tool, build(moves), 12, 'pp')));
}
// overlapping passes straight: the outline and the bodies
const SEGS = {
  two: [{ a: [0, 0], b: [30, 0] }, { a: [0, 4], b: [30, 4] }],
  three: [{ a: [0, 0], b: [30, 0] }, { a: [30, 4], b: [0, 4] }, { a: [0, 8], b: [30, 8] }],
  cross: [{ a: [0, 0], b: [30, 0] }, { a: [15, -10], b: [15, 10] }],
  ringseg: [{ c: [0, 0], rho: 10, t0: 0, span: PI }, { c: [0, 0], rho: 13, t0: 0, span: PI }],
  island: [{ a: [0, 0], b: [20, 0] }, { a: [20, 0], b: [20, 20] }, { a: [20, 20], b: [0, 20] }, { a: [0, 20], b: [0, 0] }],
  apart: [{ a: [0, 0], b: [10, 0] }, { a: [0, 30], b: [10, 30] }],
  oneline: [{ a: [0, 0], b: [20, 0] }, { a: [10, 0], b: [30, 0] }, { a: [30, 0], b: [40, 0] }],
  arcline: [{ c: [0, 0], rho: 8, t0: 0, span: 2 * PI }, { a: [-20, 0], b: [20, 0] }],
  tangent: [{ a: [0, 0], b: [20, 0] }, { a: [0, 6], b: [20, 6] }],
  skew: [{ a: [0, 0], b: [30, 2] }, { a: [0, 5], b: [30, 5] }],
};
for (const [name, segs] of Object.entries(SEGS)) {
  for (const R of [3, 4]) run('regionOutline', { name, segs, R }, () => S.regionOutline(segs, R).map((l) => ({ edges: l.edges.map((e) => ({ line: !!e.line, c: e.c ?? null, r: e.r ?? null, t0: e.t0 ?? null, t1: e.t1 ?? null, from: e.from, to: e.to, id: e.prim.id })), area: l.area, npoly: l.poly.length, points: l.points })));
  run('levelRegion', { name, segs, R: 3, z: 0, top: 10, tag: 'lr' }, () => S.levelRegion(segs, 3, 0, 10, 'lr'));
  for (const tool of [TOOLS[1], TOOLS[2]]) {
    const T = S.toolShape(tool);
    run('ridgeRegion', { name, tool, segs, z: 0, top: 12, tag: 'rr' }, () => S.ridgeRegion(T, segs, 0, 12, 'rr'));
  }
}
// small helpers
run('arcPath', { a: [10, 0, 0], b: [0, 10, 2], c: [0, 0, 0], n: [0, 0, 1], sweep: PI / 2, rise: 2, us: [0, 0.25, 0.5, 1] }, () => { const p = S.arcPath([10, 0, 0], [0, 10, 2], [0, 0, 0], [0, 0, 1], PI / 2, 2); return [0, 0.25, 0.5, 1].map(p); });
run('bsPoint', {}, () => { const knots = [0, 0, 0, 1, 1, 1], cps = [[0, 0, 0], [1, 2, 0], [3, 0, 1]]; return [0, 0.3, 1].map((u) => [S.bsPoint(2, knots, cps, null, u), S.bsPoint(2, knots, cps, [1, 2, 1], u)]); });
run('consts', {}, () => ({ FIT_TOL: S.FIT_TOL, KINDS: S.KINDS }));

// the private helpers, through a copy of the module with its imports made absolute and the helpers exported
let src = readFileSync(new URL('tool-sweep.js', appDir), 'utf8');
src = src.replace(/from '\.\/([^']+)'/g, (m, f) => `from '${new URL(f, appDir).href}'`);
src += '\nexport { sectionCurves, turnOf, arcBs, ballFollows, chords, bend, segDist, meets, slopeSpans, cornerPoint, fitError, frameOf, under, nurbsSide, drawn };\n';
const dir = mkdtempSync(join(tmpdir(), 'ts-'));
writeFileSync(join(dir, 'tool-sweep-copy.mjs'), src);
const P = await import('file://' + join(dir, 'tool-sweep-copy.mjs'));
for (const tool of TOOLS.slice(0, 3)) {
  const T = S.toolShape(tool);
  for (const [p, dir2] of [[[0, 0, 0], [1, 0, 0]], [[1, 2, 3], [0.3, -0.8, 0.2]]]) run('sectionCurves', { tool, p, dir: dir2, top: 9 }, () => P.sectionCurves(T, p, P.frameOf(dir2), 9));
  for (const beta of [0, 0.3, 1.2]) for (const psi of [0, 0.7, 2.5, PI]) run('cornerPoint', { tool, beta, psi, dir: [1, 0.2, -0.3] }, () => P.cornerPoint(T, [1, 2, 3], P.frameOf([1, 0.2, -0.3]), beta, psi));
  for (const name of ['sine', 'sinedown', 'helix', 'tight']) {
    const m = { curve: name === 'helix' ? 'helix' : name === 'tight' ? 'tight' : 'sine', len: 40, amp: 6, z0: name === 'sinedown' ? 3 : 0, dz: name === 'sinedown' ? -6 : name === 'helix' ? -6 : 0, r: 12, turns: 1.5 };
    if (name === 'helix') m.z0 = 6;
    const path = curveOf(m);
    for (const n of [5, 9, 17]) run('fitError', { tool, m, n }, () => P.fitError(T, path, 0, 1, n));
    run('slopeSpans', { m }, () => P.slopeSpans(path));
    run('chords', { m }, () => { const c = P.chords(path, 0.1, 0.9); return { n: c.length, sum: c.reduce((a, q) => [a[0] + q[0], a[1] + q[1], a[2] + q[2]], [0, 0, 0]), first: c[0], last: c[c.length - 1] }; });
    for (const level of [true, false]) run('bend', { m, level }, () => P.bend(path, 0, 1, level));
  }
}
for (const [t1, t2] of [[[1, 0, 0], [0, 1, 0]], [[1, 0, 0], [-1, 0, 0]], [[0, 1, 0], [1, 0.001, 0]], [[1, 1, 0], [1, -1, 0]]]) run('turnOf', { t1, t2 }, () => P.turnOf(t1, t2));
for (const [c, x, y, r, t0, t1] of [[[0, 0, 0], [1, 0, 0], [0, 1, 0], 3, 0, PI], [[1, 2, 3], [0, 1, 0], [0, 0, 1], 2, -PI / 2, PI / 2], [[0, 0, 0], [1, 0, 0], [0, 1, 0], 1, 0, 0.3]]) run('arcBs', { c, x, y, r, t0, t1 }, () => P.arcBs(c, x, y, r, t0, t1));
for (const [g, h, gl, hl] of [[[[0, 0, 0], [10, 0, 0]], [[10, 0, 0], [10, 10, 0]], 10, 10], [[[0, 0, 0], [10, 0, 0]], [[10, 0, 0], [20, 0, 0]], 10, 10], [[[0, 0, 0], [10, 0, 0]], [[10, 0, 0], [0.1, 0.5, 0]], 10, 9], [[[0, 0, 0], [10, 0, 0]], [[11, 0, 0], [20, 0, 0]], 10, 9], [[[0, 0, 0], [10, 0, 0]], [[10, 0, 0], [10.2, 0.4, 0]], 10, 0.5]]) run('ballFollows', { R: 2, g, h, gl, hl }, () => P.ballFollows(2, g, h, gl, hl));
const FS = [{ a: [0, 0], b: [10, 0] }, { c: [0, 0], rho: 5, t0: 0.5, span: 2 }, { c: [3, 3], rho: 2, t0: -1, span: 6 }, { a: [4, 4], b: [4, 4] }];
for (const g of FS) for (const pt of [[0, 0], [3, 4], [-2, 7], [5, -1], [3, 3], [6, 2]]) run('segDist', { g, p: pt }, () => P.segDist(g.rho ? { c: g.c, rho: g.rho, t0: g.t0, span: g.span } : g, pt));
const PR = [{ a: [0, 0], b: [10, 0] }, { a: [5, -5], b: [5, 5] }, { a: [0, 1], b: [10, 1] }, { a: [1, 1], b: [3, 1] }, { c: [5, 0], r: 3, t0: 0, span: 6.283185307179586 }, { c: [0, 0], r: 4, t0: 0.5, span: 2 }, { c: [8, 0], r: 3, t0: 0, span: 6.283185307179586 }, { c: [5, 0], r: 3, t0: 1, span: 6.283185307179586 }, { c: [5, 3], r: 1, t0: 0, span: 6.283185307179586 }, { c: [5, 3], r: 4, t0: 0, span: 6.283185307179586 }];
for (let i = 0; i < PR.length; i++) for (let j = 0; j < PR.length; j++) run('meets', { g: PR[i], h: PR[j] }, () => P.meets(PR[i], PR[j]));
for (const dir2 of [[1, 0, 0], [1, 0, -1], [0.3, 0.9, -0.2]]) for (const beta of [0.2, 0.9]) run('nurbsSide', { dir: dir2, beta }, () => { const F = P.frameOf(dir2); const g = P.arcBs([0, 0, 0], F.X, F.Y, 3, Math.PI / 2, 3 * Math.PI / 2); const sf = P.drawn(g, [4, 0, -1]); return [P.nurbsSide(sf, P.under(F, beta)), P.nurbsSide(sf, [0, 0, -1]), P.nurbsSide(sf, [0, 0, 1])]; });

const text = JSON.stringify({ app: '0.17.0', cases }, (k, x) => fin(x));
writeFileSync(outArg, text);
console.error(`cases ${cases.length}, ${text.length} bytes`);
