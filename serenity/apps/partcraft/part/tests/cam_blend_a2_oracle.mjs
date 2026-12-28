// Oracle for cam-blend.js (+ chain, edgePoints of flow-curve.js), PartCraft 0.17.0, run unchanged under node.
//   node tests/cam_blend_a2_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_blend_a2_oracle.json
import { start } from './cam_a2_lib.mjs';
const { run, imp, rnd, finish } = await start(import.meta, process.argv);
const B = await imp('cam-blend.js');
const FC = await imp('flow-curve.js');
const circle = (n, r, cx, cy, z = 0, a0 = 0) => Array.from({ length: n + 1 }, (_, i) => [cx + r * Math.cos(a0 + 2 * Math.PI * i / n), cy + r * Math.sin(a0 + 2 * Math.PI * i / n), z]);
const wave = (n, x0, x1, y, amp, z = 0) => Array.from({ length: n }, (_, i) => [x0 + (x1 - x0) * i / (n - 1), y + amp * Math.sin(i / 3), z]);
// ---- flow-curve pieces
const edges = [
  { type: 'line', a: [0, 0, 0], b: [3, 4, 5] },
  { type: 'circle', a: [5, 0, 0], b: [0, 5, 0], at: [3.5355339, 3.5355339, 0], circ: { c: [0, 0, 0], n: [0, 0, 1], r: 5 } },
  { type: 'circle', a: [5, 0, 0], b: [5, 0, 0], at: [-5, 0, 0], circ: { c: [0, 0, 0], n: [0, 0, 1], r: 5 } },
  { type: 'circle', a: [0, 5, 0], b: [5, 0, 0], at: [-5, 0, 0], circ: { c: [0, 0, 0], n: [0, 0, 2], r: 5 } },
  { type: 'circle', a: [5, 0, 0], b: [0, 5, 0], at: [0, -5, 0], circ: { c: [0, 0, 0], n: [0, 0, -1], r: 5 } },
  { type: 'circle', a: [1, 0, 0], b: [0, 1, 0] },
  { type: 'curve', pts: [[0, 0, 0], [1, 1, 1], [2, 0, 3]] },
  { type: 'curve', pts: [[0, 0, 0]] }, { type: 'curve' }, { type: 'spline' }, {},
];
edges.forEach((e, i) => { run('edgePoints', { e }, () => FC.edgePoints(e)); run('edgePath', { e }, () => B.edgePath(e)); });
const seg = (a, b) => [a, b];
const chains = {
  one: [seg([0, 0, 0], [1, 0, 0])],
  open3: [seg([0, 0, 0], [1, 0, 0]), seg([2, 0, 0], [1, 0, 0]), seg([2, 0, 0], [2, 3, 0])],
  open3shuffled: [seg([2, 0, 0], [2, 3, 0]), seg([0, 0, 0], [1, 0, 0]), seg([1, 0, 0], [2, 0, 0])],
  square: [seg([0, 0, 0], [4, 0, 0]), seg([4, 0, 0], [4, 4, 0]), seg([4, 4, 0], [0, 4, 0]), seg([0, 4, 0], [0, 0, 0])],
  ring: [circle(12, 5, 0, 0)],
  gap: [seg([0, 0, 0], [1, 0, 0]), seg([3, 0, 0], [4, 0, 0])],
  branch: [seg([0, 0, 0], [1, 0, 0]), seg([1, 0, 0], [2, 0, 0]), seg([1, 0, 0], [1, 5, 0])],
  none: [], single: [[[0, 0, 0]]],
  closedGap: [seg([0, 0, 0], [4, 0, 0]), seg([4, 0, 0], [4, 4, 0]), seg([4, 4, 0], [0, 4, 0])],
  dup: [seg([0, 0, 0], [1, 0, 0]), seg([1, 0, 0], [1, 0, 0.0000000001]), seg([1, 0, 0], [2, 0, 0])],
};
for (const [k, c] of Object.entries(chains)) run('chain', { k, pieces: c.map((p) => ({ pts: p })) }, () => FC.chain(c.map((p) => ({ pts: p }))));
// ---- gatherLines
const gl = (name, pieces, prefs) => run('gatherLines', { name, pieces, prefs }, () => B.gatherLines(pieces, prefs));
const P = (i, pts) => ({ i, pts });
gl('empty', [], []);
gl('two', [P(0, [[0, 0, 0], [5, 0, 0]]), P(1, [[5, 0, 0], [5, 5, 0]])], []);
gl('twoSeparate', [P(0, [[0, 0, 0], [5, 0, 0]]), P(1, [[0, 9, 0], [5, 9, 0]])], []);
gl('prefs', [P(0, [[0, 0, 0], [5, 0, 0]]), P(1, [[0, 9, 0], [5, 9, 0]]), P(2, [[0, 20, 0], [5, 20, 0]])], [{ i: 2, rev: true }, { i: 0, rev: false }, { i: 77, rev: true }]);
gl('ring', [P(3, circle(8, 4, 0, 0).slice(0, 5)), P(4, circle(8, 4, 0, 0).slice(4))], [{ i: 4, rev: 1 }]);
gl('branch', [P(0, [[0, 0, 0], [1, 0, 0]]), P(1, [[1, 0, 0], [2, 0, 0]]), P(2, [[1, 0, 0], [1, 3, 0]])], []);
gl('big', [P(0, [[0, 0, 1e5], [1e5, 0, 1e5]]), P(1, [[1e5 + 0.05, 0, 1e5], [2e5, 0, 1e5]])], []);
for (const [a, b] of [[0.5, 1], [0.001, 3]]) run('nearMiss', { gap: a }, () => { const L = B.gatherLines([P(0, [[0, 0, 0], [5, 0, 0]]), P(1, [[5.4, 0, 0], [9, 0, 0]])], []); return B.nearMiss(L, a); });
// ---- blendPasses
// passes summarised: count, points per pass (first/last), the sum of every coordinate, the first and last pass
const summ = (r) => ({ ...r, passes: undefined, n: r.passes.length, len0: r.passes.length ? r.passes[0].length : 0, sum: r.passes.reduce((a, p) => a + p.reduce((b, q) => b + q[0] + 2 * q[1], 0), 0), first: r.passes[0] || null, last: r.passes[r.passes.length - 1] || null });
const bp = (name, lines, opts) => run('blendPasses', { name, lines, opts }, () => summ(B.blendPasses(lines, opts)));
const L = (pts, rev, closed) => ({ pts, rev: !!rev, closed: !!closed });
const A = wave(20, 0, 40, 0, 2), Bw = wave(15, 0, 40, 20, 3), C = wave(25, 0, 40, 50, 1, 2);
bp('open2', [L(A), L(Bw)], { stepover: 5 });
bp('open2rev', [L(A), L(Bw, true)], { stepover: 5 });
bp('open2revFirst', [L(A, true), L(Bw)], { stepover: 5 });
bp('open2flipped', [L(A), L(Bw.slice().reverse())], { stepover: 5 });
bp('open3', [L(A), L(Bw), L(C)], { stepover: 4 });
bp('open3across', [L(A), L(Bw), L(C)], { stepover: 6, along: false });
bp('open3acrossDs', [L(A), L(Bw), L(C)], { stepover: 3, along: false, ds: 3 });
bp('open2ds', [L(A), L(Bw)], { stepover: 2, ds: 0.5 });
bp('ticktwice', [L(A, true), L(Bw.slice().reverse(), true), L(C)], { stepover: 5 });
bp('few', [L(A)], { stepover: 5 }); bp('fewStep', [L(A), L(Bw)], { stepover: 0 }); bp('fewNaN', [L(A), L(Bw)], { stepover: NaN }); bp('fewNeg', [L(A), L(Bw)], { stepover: -2 });
bp('mixed', [L(A), L(circle(12, 5, 0, 0), false, true)], { stepover: 3 });
bp('point', [L(A), L([[1, 1, 0], [1, 1, 0]])], { stepover: 3 });
bp('stacked', [L(A), L(A.map((p) => [p[0], p[1] + 0.001, p[2]]))], { stepover: 3 });
bp('cap', [L(A), L(Bw.map((p) => [p[0], p[1] + 4000, p[2]]))], { stepover: 1 });
bp('capAcross', [L([[0, 0, 0], [1e5, 0, 0]]), L([[0, 10, 0], [1e5, 10, 0]])], { stepover: 10, along: false });
bp('capPoints', Array.from({ length: 200 }, (_, i) => L([[0, i * 3, 0], [50, i * 3 + 1, 0], [100, i * 3, 0]])), { stepover: 5, ds: 0.01 });
bp('tooMany', Array.from({ length: 201 }, (_, i) => L([[0, i * 3, 0], [50, i * 3 + 1, 0]])), { stepover: 5 });
bp('ring2', [L(circle(24, 10, 0, 0), false, true), L(circle(24, 20, 0, 0, 0, 0.7), false, true)], { stepover: 4 });
bp('ringReversed', [L(circle(24, 10, 0, 0), false, true), L(circle(24, 20, 0, 0).reverse(), false, true)], { stepover: 4 });
bp('ringTick', [L(circle(24, 10, 0, 0), false, true), L(circle(24, 20, 0, 0), true, true)], { stepover: 4 });
bp('ringTick3', [L(circle(24, 10, 0, 0), true, true), L(circle(24, 20, 0, 0), false, true), L(circle(30, 33, 0, 0, 0, 2), false, true)], { stepover: 5 });
bp('ringAcross', [L(circle(24, 10, 0, 0), false, true), L(circle(24, 20, 0, 0), false, true)], { stepover: 4, along: false });
bp('ringAcrossHuge', [L(circle(24, 10, 0, 0), false, true), L(circle(24, 20, 0, 0), false, true)], { stepover: 0.01, along: false });
bp('ringSquare', [L(circle(24, 10, 0, 0), false, true), L([[0, 0, 0], [30, 0, 0], [30, 30, 0], [0, 30, 0], [0, 0, 0]], false, true)], { stepover: 5 });
for (let t = 0; t < 12; t++) {
  const n = 2 + Math.floor(rnd() * 3), closed = t % 3 === 0;
  const lines = Array.from({ length: n }, (_, i) => L(closed ? circle(8 + Math.floor(rnd() * 10), 5 + i * (6 + rnd() * 6), rnd() * 4, rnd() * 4, 0, rnd() * 6) : wave(5 + Math.floor(rnd() * 20), 0, 30 + rnd() * 20, i * (8 + rnd() * 10), rnd() * 4), rnd() < 0.3, closed));
  bp('rand' + t, lines, { stepover: 1.5 + rnd() * 4, along: t % 4 !== 1, ds: t % 2 ? 0.7 : 1 });
}
// ---- blendProblem
for (const [e, info] of [['few', {}], ['mixed', {}], ['point', {}], ['stacked', { lines: [2, 3] }], ['stacked', {}], ['cap', {}], ['branch', { line: 4 }], ['branch', {}], ['weird', {}]]) run('blendProblem', { e, info }, () => B.blendProblem(e, info));
// ---- cutPass: a drop cutter from plain arithmetic
const mkDr = (R, cx, cy, rad2, wave) => ({ R, ok: (x, y) => (x - cx) * (x - cx) + (y - cy) * (y - cy) < rad2, tip: (x, y) => 2 + 0.03 * x * y - 0.012 * x * x + 0.008 * y * y + wave * Math.abs((x - cx) % 3 - 1.5) });
const drs = { smooth: [4, 10, 8, 60, 0], rough: [2, 10, 8, 80, 0.4], tiny: [1, 3, 3, 4, 0.1], big: [8, 10, 8, 500, 0] };
const passes = { across: [[0, 8], [20, 8]], bent: [[0, 0], [10, 12], [20, 4], [20, 16]], dup: [[3, 3], [3, 3], [15, 9]], out: [[-30, 0], [-20, 0]], short: [[10, 8]], poly: Array.from({ length: 30 }, (_, i) => [i * 0.7, 8 + 4 * Math.sin(i / 3)]) };
for (const [dn, spec] of Object.entries(drs)) for (const [pn, pts] of Object.entries(passes)) for (const tol of [0.01, 0.1]) run('cutPass', { dn, pn, tol }, () => B.cutPass(mkDr(...spec), pts, tol));
finish();
