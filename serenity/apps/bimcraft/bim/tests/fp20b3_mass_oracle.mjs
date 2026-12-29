// Node oracle for mass-link.js (BimCraft 0.17.0): node tests/fp20b3_mass_oracle.mjs <out-file> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { load, clean } from './fp19f3_lib.mjs';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const E = await load(APP, 'mass-link.js', { exports: ['compassOf', 'freeLine', 'judgeFree', 'sideMatch', 'wallEdited', 'freeMatch', 'cutLevels', 'levelAt', 'rightOf', 'outer', 'findMass', 'centreLine', 'judge', 'current', 'writeLink', 'toStorey', 'toWorld'] });
const cases = [];
const REFS = {};
const shrink = (a) => { const j = JSON.stringify(a); for (const [n, v] of Object.entries(REFS)) if (JSON.stringify(v) === j) return { $ref: n }; return a; };
const rec = (fn, args, f) => { let out; try { out = clean(f(...JSON.parse(JSON.stringify(args)))); } catch (e) { out = { $throws: true, key: e.key ?? null }; } cases.push({ fn, args: args.map(shrink), out }); };
let seed = 12345; const rnd = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };
const M = [0, 1, 0, 0, -1, 0, 0, 0, 0, 0, 1, 0, 500, -300, 100, 1];   // storey world: (x, y) → (−y + 500, x − 300), up 100
const W = { storeyWorld: () => M };
const toLocal = (p) => [p[1] + 300, 500 - p[0]];
for (const [x, y] of [[1, 0], [0, 1], [-1, 0], [0, -1], [0.7071, 0.7071], [-0.7071, 0.7071], [0.38, 0.92], [-0.38, -0.92], [0.924, -0.383], [0, 0], [0.3827, 0.9239], [-1, -1e-12]]) rec('compassOf', [[x, y]], (n) => E.compassOf(n));
for (const [a, b] of [[[0, 0], [10, 0]], [[0, 0], [0, 10]], [[5, 5], [5, 5]], [[1, 2], [-3, 7]]]) rec('rightOf', [a, b], (p, q) => E.rightOf(p, q));
const SHAPES = {
  rect: [[0, 0], [10000, 0], [10000, 6000], [0, 6000]],
  L: [[0, 0], [10000, 0], [10000, 3000], [5000, 3000], [5000, 6000], [0, 6000]],
  trap: [[0, 0], [12000, 0], [9000, 6000], [2000, 6000]],
  pent: [[0, 0], [8000, 0], [10000, 4000], [4000, 8000], [-1000, 4000]],
  tri: [[0, 0], [9000, 0], [0, 5000]],
};
const sideFaces = (pts) => pts.map((a, i) => { const b = pts[(i + 1) % pts.length], n = E.rightOf(a, b); return { i, a, b, len: Math.hypot(b[0] - a[0], b[1] - a[1]), n }; });
for (const [k, P] of Object.entries(SHAPES)) for (let i = 0; i < P.length; i++) for (const t of [100, 200, 305.5]) rec('centreLine', [P, i, t], (p, ii, tt) => E.centreLine(p, ii, tt));
const LEVELS = [{ id: 11, guid: 'L0', elevation: 0 }, { id: 12, guid: 'L1', elevation: 3000 }, { id: 13, guid: 'L2', elevation: 6000 }, { id: 14, guid: 'L3', elevation: 9000 }, { id: 15, guid: 'Lm', elevation: -500 }]; REFS.LEVELS = LEVELS; REFS.MASSES = [{ guid: 'm1', massId: 'A' }, { guid: 'm2', massId: 'B' }, { guid: 'm3' }];
for (const [z0, z1] of [[0, 9000], [0, 9001], [-500, 6000], [100, 2000], [3000, 6000]]) rec('cutLevels', [LEVELS, { z0, z1 }], (l, s) => E.cutLevels(l, s));
for (const z of [-1000, -500, -499.5, 0, 2999.5, 3000, 8999, 100000]) { rec('levelAt', [LEVELS, z], (l, zz) => E.levelAt(l, zz)); rec('levelAt', [LEVELS.slice().sort((a, b) => a.elevation - b.elevation), z], (l, zz) => E.levelAt(l, zz)); }
const MASSES = [{ guid: 'm1', massId: 'A' }, { guid: 'm2', massId: 'B' }, { guid: 'm3' }];
for (const l of [{ mass: 'm1' }, { mass: 'zz', massId: 'B' }, { mass: 'zz', massId: 'Q' }, { mass: 'zz' }, { mass: 'm2', massId: 'A' }, { mass: '', massId: '' }]) rec('findMass', [MASSES, l], (m, ll) => E.findMass(m, ll));
for (const x of [1, 2, 'a']) rec('toWorld', [[1000, 2000]], (p) => E.toWorld(W, 1, p));
rec('toStorey', [[1000, 2000]], (p) => E.toStorey(W, 1, p)); rec('toStorey', [[-5.5, 77.7]], (p) => E.toStorey(W, 1, p));
// walls: made from a mass, then the mass changes and/or the wall is edited
const wallMade = (P, i, t, z0, z1) => { const line = E.centreLine(P, i, t); return { a: line.a, b: line.b, t, z: z0, h: z1 - z0 }; };
const edgeOf = (P, i) => [P[i], P[(i + 1) % P.length]];
const wallLink = (P, i, t, z0, z1, count = P.length) => ({ kind: 'wall', face: 'side', index: i, count, edge: edgeOf(P, i), level: '', mass: 'm1', massId: 'A', made: wallMade(P, i, t, z0, z1) });
const elOf = (made, o = {}) => ({ storey: 11, a: toLocal(made.a), b: toLocal(made.b), t: made.t, baseOffset: made.z - 100, height: made.h, extSide: 'right', ...o });
const grow = (P, k, dx, dy) => P.map((p, j) => (j === k ? [p[0] + dx, p[1] + dy] : p));
let n = 0;
for (const [name, P] of Object.entries(SHAPES)) if (name !== 'trap' && name !== 'tri') for (let i = 0; i < P.length; i++) for (const t of [200]) {
  const link = wallLink(P, i, t, 0, 9000);
  const muts = [
    ['same', P, {}, [0, 9000]], ['grown', grow(P, i, 500, -300), {}, [0, 9000]], ['grown-next', grow(P, (i + 1) % P.length, 0, 900), {}, [0, 9000]], ['taller', P, {}, [0, 10500]], ['raised', P, {}, [300, 9000]],
    ['edited-ext', grow(P, i, 400, 0), { extSide: 'left' }, [0, 9000]], ['edited-a', grow(P, i, 400, 0), { _a: [77, 88] }, [0, 9000]], ['retyped', grow(P, i, 400, 0), { t: 300 }, [0, 9000]], ['retyped-same', P, { t: 300 }, [0, 9000]],
    ['edited-h', grow(P, i, 400, 0), { height: 2000 }, [0, 9000]], ['fewer', P.slice(0, -1), {}, [0, 9000]], ['more', [...P.slice(0, i + 1), [(P[i][0] + P[(i + 1) % P.length][0]) / 2 + 300, (P[i][1] + P[(i + 1) % P.length][1]) / 2 - 800], ...P.slice(i + 1)], {}, [0, 9000]],
  ];
  for (const [mn, P2, ed, [z0, z1]] of muts) {
    const el = elOf(link.made, ed); if (ed._a) { el.a = ed._a; delete el._a; } if (ed.t) el.t = ed.t;
    const l = { ...link, el };
    rec('judge', [l, { pts: P2, z0, z1 }, LEVELS], (ll, s, lv) => E.judge(W, ll, {}, s, lv));
    if (mn === 'same' || mn === 'edited-ext') rec('current', [l], (ll) => E.current(W, ll)); n++;
  }
}
// floors and roofs
const slabMade = (P, t, z) => ({ pts: P, t, z });
for (const [name, P] of Object.entries(SHAPES)) if (name === 'rect' || name === 'tri') for (const face of ['floor', 'roof']) for (const level of ['L0', 'L1', 'Lx']) {
  const t = 150, z = face === 'roof' ? 9000 : level === 'L1' ? 3000 : 0;
  const made = slabMade(P, t, z);
  const mk = (pts, thick, top) => ({ kind: 'slab', face, index: 0, count: P.length, edge: null, level: face === 'floor' ? level : '', mass: 'm1', massId: 'A', made, el: { storey: 11, points: pts.map(toLocal), thickness: thick, offset: top - 100 } });
  for (const [mn, P2, [z0, z1], pts, thick, top] of [
    ['same', P, [0, 9000], P, 150, z], ['grown', grow(P, 1, 700, 300), [0, 9000], P, 150, z], ['edited-pts', P, [0, 9000], grow(P, 0, 50, 50), 150, z], ['raised', P, [0, 12000], P, 150, z], ['retyped', P, [0, 9000], P, 250, face === 'roof' ? z : z], ['retyped-roof', grow(P, 1, 300, 0), [0, 9000], P, 250, z],
    ['edited-z', P, [0, 9000], P, 150, z + 400], ['mass-moved-back', P, [0, 9000], grow(P, 2, 900, 0), 150, z], ['short', P, [0, 2000], P, 150, z],
  ]) { const l = mk(pts, thick, top); rec('judge', [l, { pts: P2, z0, z1 }, LEVELS], (ll, s, lv) => E.judge(W, ll, {}, s, lv)); if (mn === 'same' || mn === 'retyped') rec('current', [l], (ll) => E.current(W, ll)); }
}
// freeform masses
const FS = [
  { i: 0, a: [0, 0], b: [8000, 0], n: [0, -1], z0: 0, z1: 6000 }, { i: 1, a: [8000, 0], b: [8000, 5000], n: [1, 0], z0: 0, z1: 6000 }, { i: 2, a: [8000, 5000], b: [0, 5000], n: [0, 1], z0: 0, z1: 6000 }, { i: 3, a: [0, 5000], b: [0, 0], n: [-1, 0], z0: 0, z1: 6000 }, { i: 4, a: [2000, 0], b: [6000, 0], n: [0, -1], z0: 6000, z1: 9000 }, { i: 5, a: [8000, 2500], b: [8000, 4000], n: [1, 0], z0: 6000, z1: 8000 },
].map((s) => ({ ...s, len: Math.hypot(s.b[0] - s.a[0], s.b[1] - s.a[1]), compass: E.compassOf(s.n) }));
REFS.FS = FS;
for (const f of FS) for (const t of [200, 300]) rec('freeLine', [FS, f, t], (sides, ff, tt) => { const g = sides.find((x) => x.i === ff.i); const r = E.freeLine(sides, g, tt); return r; });
const LOOPS = { 0: [[[0, 0], [8000, 0], [8000, 5000], [0, 5000]], [[9000, 9000], [9500, 9000], [9500, 9500]]], 3000: [[[0, 0], [8000, 0], [8000, 5000], [0, 5000]]], 6000: [[[0, 0], [8000, 0], [8000, 5000], [0, 5000]], [[2000, 0], [6000, 0], [6000, 100]]], 9000: [] };
const loopsAt = (z) => LOOPS[z] || []; REFS.LOOPS = LOOPS;
const ROOFS = [{ pts: [[0, 0], [8000, 0], [8000, 5000], [0, 5000]], z: 6000 }, { pts: [[2000, 0], [6000, 0], [6000, 3000], [2000, 3000]], z: 9000 }, { pts: [[8000, 2500], [8500, 2500], [8500, 4000]], z: 8000 }];
const freeS = (sides, roofs = ROOFS) => ({ free: true, sides, roofs, z0: 0, z1: 9000 }); REFS.FS = FS; REFS.ROOFS = ROOFS; REFS.FREE_S = freeS(FS);
REFS.FS = FS;
const freeEdge = (f) => [f.a, f.b];
for (const f of FS.slice(0, 6)) for (const t of [200]) {
  const line = E.freeLine(FS, f, t), made = { a: line.a, b: line.b, t, z: f.z0, h: f.z1 - f.z0 };
  const link = { kind: 'wall', face: 'side', index: f.i, count: FS.length, edge: freeEdge(f), level: '', mass: 'm1', massId: 'A', made };
  const sidesMut = { same: FS, moved: FS.map((g) => (g.i === f.i ? { ...g, a: [g.a[0] + 400, g.a[1] + 100] } : g)), taller: FS.map((g) => (g.i === f.i ? { ...g, z1: g.z1 + 800 } : g)), gone: FS.filter((g) => g.i !== f.i), turned: FS.map((g) => (g.i === f.i ? { ...g, n: [-g.n[0], -g.n[1]] } : g)) };
  for (const [mn, sides] of Object.entries(sidesMut)) for (const ed of [{}, { t: 300 }]) {
    const l = { ...link, el: elOf(made, ed) };
    rec('judgeFree', [l, freeS(sides), LEVELS], (ll, s, lv) => { const loops = { ...s, loopsAt }; return E.judgeFree(W, ll, E.current(W, ll), loops, lv); });
    rec('freeMatch', [l, sides], (ll, ss) => E.freeMatch(ll, ss));
  }
}
for (const face of ['floor', 'roof']) for (const level of ['L0', 'L1', 'L2', 'L3']) for (const [mn, ring0, z, pts] of [['loop', LOOPS[0][0], 0, LOOPS[0][0]], ['small', LOOPS[0][1], 0, LOOPS[0][1]], ['roof1', ROOFS[1].pts, 9000, ROOFS[1].pts], ['roof0', ROOFS[0].pts, 6000, ROOFS[0].pts], ['odd', [[1, 1], [2, 2], [3, 1]], 4500, [[1, 1], [2, 2], [3, 1]]]]) {
  const made = { pts: ring0, t: 150, z };
  for (const [vn, el] of [['same', { points: pts.map(toLocal), thickness: 150, offset: z - 100 }], ['moved', { points: pts.map((p) => toLocal([p[0] + 300, p[1]])), thickness: 150, offset: z - 100 }], ['retype', { points: pts.map(toLocal), thickness: 250, offset: z + 100 - 100 }]]) {
    const l = { kind: 'slab', face, index: 0, count: 6, edge: null, level: face === 'floor' ? level : '', mass: 'm1', massId: 'A', made, el: { storey: 11, ...el } };
    rec('judgeFree', [l, freeS(FS), LEVELS], (ll, s, lv) => E.judgeFree(W, ll, E.current(W, ll), { ...s, loopsAt }, lv));
    rec('judgeFree', [l, freeS(FS, []), LEVELS], (ll, s, lv) => E.judgeFree(W, ll, E.current(W, ll), { ...s, loopsAt }, lv));
  }
}
// outer / wallEdited
const WV = (o = {}) => ({ a: [0, 0], b: [4000, 0], t: 200, z: 0, h: 3000, ext: 'right', ...o });
for (const [c, made] of [[WV(), WV()], [WV({ ext: 'left' }), WV()], [WV({ z: 5 }), WV()], [WV({ h: 2990 }), WV()], [WV({ a: [0.5, 0] }), WV()], [WV({ a: [2, 0] }), WV()], [WV({ t: 300 }), WV()], [WV({ t: 300, a: [0, 50], b: [4000, 50] }), WV()], [WV({ t: 300, a: [0, 50], b: [4000, 50.2] }), WV()], [WV({ t: 301 }), WV({ a: [0, 100], b: [4000, 100] })]]) { rec('wallEdited', [c, made], (a, b) => E.wallEdited(a, b)); rec('outer', [c], (a) => E.outer(a)); }
// sideMatch on its own: edges against changed outlines
for (const [name, P] of Object.entries(SHAPES)) for (let i = 0; i < P.length; i++) for (const P2 of [P, grow(P, i, 500, 0), P.slice(1), [...P, [P[0][0] - 100, P[0][1] - 100]], P.map(([x, y]) => [x * 1.5, y])]) rec('sideMatch', [{ edge: edgeOf(P, i), index: i, count: P.length }, P2], (l, p) => E.sideMatch(l, p));
// writeLink / follows
for (const [link, made] of [[{ mass: 'm1', massId: 'A', face: 'side', index: 2, count: 4, edge: [[0, 0.0004], [10000.1234567, 6000]], level: '' }, { a: [1, 2], b: [3, 4], t: 200, z: 0, h: 3000 }], [{ mass: 'm1', massId: 'A', face: 'floor', index: 0, count: 6, edge: null, level: 'L1' }, { pts: [[0, 0], [1, 1]], t: 150, z: 3000 }], [{ mass: 'm2', massId: '', face: 'roof', index: 1, count: 3, edge: undefined, level: '' }, {}]]) rec('writeLink', [link, made], (l, m) => { const rows = []; E.writeLink({ upsertPset: (id, name, r) => rows.push({ id, name, rows: r }) }, 77, l, m); return rows; });
for (const v of ['T', 't', '.T.', '.t.', 'true', 'TRUE', 'True', 'F', '.F.', 'false', '', 'yes', '1', 'tr', 'ttrue', ' true']) rec('follows', [v], (x) => E.follows({ readPset: () => ({ FollowFaces: x }) }, 1));
rec('follows', [null], () => E.follows({ readPset: () => null }, 1));
fs.writeFileSync(process.argv[2], JSON.stringify({ refs: REFS, cases }));
