// The Node oracle for cam-offset.js (PartCraft 0.17.0): the offsetting half (intersect and its three cases, rawOffset,
// splitAll, offsetRegion, offsetOpen, dropOpposed, chain, mergeLoop, startNearest, orientRegion, winding, monotonePieces,
// inside, boxOf, boxOfLoops, loopArea, distToLoops, distToLineInf, limitArcs, samplePrim, mod). Some are private to the
// module, so a copy of its source is made under the OS temp directory with the imports made absolute and the private
// functions exported; the JS under test is unchanged. Writes tests/data/cam_offset_oracle.json, which
// tests/cam_offset_oracle.rs reads and compares at 1e-9.
//   node tests/cam_offset_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_offset_oracle.json
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node cam_offset_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
let src = readFileSync(new URL('cam-offset.js', appDir), 'utf8');
src = src.replace(/from '\.\/([^']+)'/g, (m, f) => `from '${new URL(f, appDir).href}'`);
src += '\nexport { rawOffset, llx, lax, aax, dropOpposed, monotonePieces, distToLineInf, mod, clamp01 };\n';
const dir = mkdtempSync(join(tmpdir(), 'co-'));
const file = join(dir, 'cam-offset-copy.mjs');
writeFileSync(file, src);
const O = await import('file://' + file);

const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? '$NaN' : x > 0 ? '$Inf' : '$-Inf') : x)) ?? 'null');
const cases = [];
const run = (fn, input, f) => { let out; try { out = { ok: f() }; } catch (e) { out = { error: e.constructor.name }; } cases.push({ fn, input: enc(input), out: enc(out) }); };
const sum = (a) => a.reduce((s, x) => s + x, 0);
// A long loop list is summarised: count, total length, area, first and last prim.
const grid = (a) => ({ n: a.length, sum: sum(a.filter(Number.isFinite)), wsum: a.reduce((s, x, i) => s + (Number.isFinite(x) ? x * (i % 17 + 1) : 0), 0), min: Math.min(...a), max: Math.max(...a), first: a[0], last: a[a.length - 1] });
const summ = (loops) => loops.map((l) => ({ n: l.length, len: O.loopLength(l), area: O.loopArea(l), first: l[0], last: l[l.length - 1], mid: l[l.length >> 1] }));

const sn = (l, q) => { const o = O.startNearest(l, q); return { d: o.d, loop: summ([o.loop])[0] }; };
const L = (a, b, c, d) => O.line([a, b], [c, d]);
const rect = (x0, y0, x1, y1) => [L(x0, y0, x1, y0), L(x1, y0, x1, y1), L(x1, y1, x0, y1), L(x0, y1, x0, y0)];
const rectCw = (x0, y0, x1, y1) => O.reverseLoop(rect(x0, y0, x1, y1));
const rounded = (w, h, r) => [L(r, 0, w - r, 0), O.arc([w - r, r], r, -Math.PI / 2, Math.PI / 2), L(w, r, w, h - r), O.arc([w - r, h - r], r, 0, Math.PI / 2), L(w - r, h, r, h), O.arc([r, h - r], r, Math.PI / 2, Math.PI / 2), L(0, h - r, 0, r), O.arc([r, r], r, Math.PI, Math.PI / 2)];
const lshape = [L(0, 0, 20, 0), L(20, 0, 20, 8), L(20, 8, 8, 8), L(8, 8, 8, 20), L(8, 20, 0, 20), L(0, 20, 0, 0)];
const star = (() => { const pts = []; for (let i = 0; i < 10; i++) { const r = i % 2 ? 4 : 12, a = i * Math.PI / 5; pts.push([r * Math.cos(a), r * Math.sin(a)]); } return pts.map((p, i) => O.line(p, pts[(i + 1) % pts.length])); })();
const slot = [L(5, 0, 25, 0), O.arc([25, 5], 5, -Math.PI / 2, Math.PI), L(25, 10, 5, 10), O.arc([5, 5], 5, Math.PI / 2, Math.PI)];
const dumb = [O.circle([0, 0], 6, true, 0.3), O.circle([9, 0], 6, true, 0)];
const regions = {
  rect: [rect(0, 0, 40, 30)], rectHole: [rect(0, 0, 40, 30), rectCw(10, 8, 30, 22)], rounded: [rounded(40, 30, 6)],
  roundedHoles: [rounded(60, 40, 8), O.reverseLoop(rounded(20, 10, 3).map((p) => p.k === 'L' ? O.line([p.s[0] + 10, p.s[1] + 10], [p.e[0] + 10, p.e[1] + 10]) : O.arc([p.c[0] + 10, p.c[1] + 10], p.r, p.a0, p.sw))), [O.circle([45, 20], 5, false, 0)]],
  l: [lshape], star: [star], slot: [slot], circle: [[O.circle([0, 0], 10, true, 0)]][0], circleHole: [[O.circle([0, 0], 20, true, 0)], [O.circle([0, 0], 8, false, 0.7)]],
  twoRects: [rect(0, 0, 10, 10), rect(14, 0, 24, 10)], thin: [rect(0, 0, 30, 2)], neck: [[L(0, 0, 10, 0), L(10, 0, 10, 4), L(10, 4, 14, 4), L(14, 4, 14, 0), L(14, 0, 24, 0), L(24, 0, 24, 10), L(24, 10, 14, 10), L(14, 10, 14, 6), L(14, 6, 10, 6), L(10, 6, 10, 10), L(10, 10, 0, 10), L(0, 10, 0, 0)]][0],
};
regions.circle = [regions.circle];
regions.twoRects = [rect(0, 0, 10, 10), rect(14, 0, 24, 10)];
regions.neck = [regions.neck];
regions.dumb = [[dumb[0]]];
run('regions', {}, () => regions);
// ---- offsetRegion
for (const [name, r] of Object.entries(regions)) for (const d of [0, 1e-13, 0.25, 1, 2.5, 4, 7, 12, -0.5, -2, -5, -9, -30]) run('offsetRegion', { name, d }, () => summ(O.offsetRegion(r, d)));
run('offsetRegion', { name: 'empty', d: 1 }, () => O.offsetRegion([], 1));
run('offsetRegionTol', { name: 'rounded', d: 2, tol: 1e-4 }, () => summ(O.offsetRegion(regions.rounded, 2, { tol: 1e-4 })));
for (const d of [1.5, 3]) run('offsetRegionFull', { name: 'rect', d }, () => O.offsetRegion(regions.rect, d));
run('offsetRegionFull', { name: 'rounded', d: 2 }, () => O.offsetRegion(regions.rounded, 2));
run('offsetRegionFull', { name: 'rounded', d: -2 }, () => O.offsetRegion(regions.rounded, -2));
run('offsetRegionFull', { name: 'dumb', d: -1 }, () => O.offsetRegion(regions.dumb, -1));
// ---- offsetOpen
const chains = {
  seg: [L(0, 0, 10, 0)], two: [L(0, 0, 10, 0), L(10, 0, 10, 10)], zig: [L(0, 0, 10, 0), L(10, 0, 10, 10), L(10, 10, 20, 10)], arcs: [L(0, 0, 10, 0), O.arc([10, 5], 5, -Math.PI / 2, Math.PI), L(10, 10, 0, 10)],
  hook: [L(0, 0, 20, 0), L(20, 0, 20, 5), L(20, 5, 2, 5), L(2, 5, 2, 20)], tight: [L(0, 0, 10, 0), L(10, 0, 10, 2), L(10, 2, 0, 2)], arcOnly: [O.arc([0, 0], 8, 0, 2)], arcCw: [O.arc([0, 0], 8, 0, -2.5)],
  back: [L(0, 0, 10, 0), L(10, 0, 0, 0.0001)],
};
for (const [name, c] of Object.entries(chains)) for (const d of [0, 1e-13, 0.5, 1, 2, 3, 6, 12, -1]) run('offsetOpen', { name, chain: c, d }, () => O.offsetOpen(c, d));
run('offsetOpen', { name: 'empty', chain: [], d: 1 }, () => O.offsetOpen([], 1));
// ---- orient / area / winding / box
const orientSets = { holeWrong: [rect(0, 0, 40, 30), rect(10, 8, 30, 22)], cwOuter: [rectCw(0, 0, 40, 30), rect(10, 8, 30, 22)], nested3: [rect(0, 0, 60, 60), rectCw(5, 5, 55, 55), rect(10, 10, 50, 50)], sep: [rect(0, 0, 5, 5), rectCw(20, 20, 30, 30)], one: [rectCw(0, 0, 5, 5)], withCircle: [rounded(40, 30, 6), [O.circle([20, 15], 5, true, 0)]] };
for (const [name, ls] of Object.entries(orientSets)) { run('orientRegion', { name, loops: ls }, () => O.orientRegion(ls)); for (const l of ls) run('loopArea', l, () => O.loopArea(l)); run('boxOfLoops', { loops: ls }, () => O.boxOfLoops(ls)); }
run('boxOfLoops', { loops: [] }, () => O.boxOfLoops([]));
for (const [name, r] of Object.entries(regions)) {
  const qs = []; for (let x = -14; x <= 62; x += 3.7) for (let y = -14; y <= 44; y += 3.1) qs.push([x, y]);
  run('windingGrid', { name, qs: qs.length }, () => qs.map((q) => O.winding(r, q)));
  run('insideGrid', { name }, () => qs.map((q) => O.inside(r, q) ? 1 : 0));
  run('distToLoopsGrid', { name }, () => grid(qs.map((q) => O.distToLoops(q, r))));
  run('distToLoopsStop', { name }, () => qs.map((q) => O.distToLoops(q, r, 3)).map((x) => Math.round(x * 1e6) / 1e6).filter((x, i) => i % 7 === 0));
  for (const l of r) for (const p of l.slice(0, 8)) run('boxOf', p, () => O.boxOf(p));
}
const exactQ = [[0, 0], [10, 10], [5, 0], [0, 5], [40, 15], [-6, 0], [6, 0], [0, 6], [0, -6], [3, 3], [20, 4]];
for (const q of exactQ) for (const name of ['rect', 'rounded', 'circle', 'l', 'dumb']) run('windingEdge', { name, q }, () => O.winding(regions[name], q));
// monotonePieces
for (const p of [O.arc([1, 2], 3, 0.3, 2), O.arc([1, 2], 3, 0.3, -5), O.arc([0, 0], 5, 0, 6.28), O.circle([0, 0], 2, false, 1), O.arc([0, 0], 5, 1, 0), O.arc([0, 0], 4, -2, 40), O.arc([3, 3], 2, 3.1, 0.1)]) run('monotonePieces', p, () => O.monotonePieces(p));
// ---- intersect: all prim kinds, random and exact
const P = [
  L(0, 0, 10, 0), L(5, -5, 5, 5), L(0, 0, 10, 10), L(2, 0, 8, 0), L(12, 0, 20, 0), L(-3, 0, 4, 0), L(0, 0, 0, 0), L(1e-16, 0, 2e-16, 0), L(0, 1e-7, 10, 1e-7), L(0, 1e-5, 10, 1e-5),
  O.arc([5, 0], 5, 0, Math.PI), O.arc([5, 0], 5, Math.PI, Math.PI), O.arc([5, 0], 5, 0, -Math.PI), O.circle([5, 0], 5, true, 0), O.circle([5, 0], 5, false, 1), O.arc([5, 0], 5, 0.5, 1), O.arc([5, 0], 5, 1.0, 1),
  O.arc([15, 0], 5, 0, Math.PI), O.arc([10, 0], 5, 0, 6), O.arc([5, 0], 2, 0, 3), O.circle([5, 5], 3, true, 0), O.arc([5, 0], 5 + 1e-8, 0, 3), O.circle([20, 0], 10, true, 0.2), O.arc([5, 10], 5, 0, 3), O.arc([0, 5], 5, -1, 3),
  L(5, 5, 5, 20), L(0, 5, 10, 5), L(-10, -5, 20, 10), L(5, 5, 10, 5),
];
P.forEach((a, i) => P.forEach((b, j) => { run('intersect', { a, b }, () => O.intersect(a, b)); if (i <= j && i < 14 && j < 14 && a.k === b.k) { const f = a.k === 'L' ? O.llx : O.aax; run(a.k === 'L' ? 'llx' : 'aax', { a, b }, () => f(a, b)); } if (a.k === 'L' && b.k === 'A' && i < 14) run('lax', { a, b }, () => O.lax(a, b)); }));
// random pairs (a seeded generator)
let seed = 12345; const rnd = () => (seed = (seed * 1103515245 + 12345) & 0x7fffffff) / 0x7fffffff;
const rl = () => L(rnd() * 20 - 5, rnd() * 20 - 5, rnd() * 20 - 5, rnd() * 20 - 5);
const ra = () => O.arc([rnd() * 14, rnd() * 14], 1 + rnd() * 8, rnd() * 6.28 - 3.14, (rnd() - 0.5) * 7);
let sumHits = 0, nr = 0;
for (let i = 0; i < 100; i++) { const a = i % 2 ? rl() : ra(), b = (i >> 1) % 2 ? rl() : ra(); run('intersect', { a, b }, () => O.intersect(a, b)); }
// ---- rawOffset / splitAll / dropOpposed / chain / mergeLoop
for (const [name, r] of Object.entries(regions)) for (const d of [0.5, 3]) { run('rawOffset', { name, d }, () => summ([O.rawOffset(r[0], d)])); run('rawOffsetOpen', { name, d }, () => summ([O.rawOffset(r[0], d, true)])); }
for (const [name, c] of Object.entries(chains)) run('rawOffsetOpen', { name: 'chain-' + name, chain: c, d: 1.5 }, () => O.rawOffset(c, 1.5, true));
const rawA = [...O.rawOffset(regions.rounded[0], 2), ...O.rawOffset(regions.l[0], 1)];
run('splitAll', { pieces: rawA }, () => O.splitAll(rawA));
const rawB = [...O.rawOffset(regions.star[0], 1), ...O.rawOffset(regions.slot[0], 3)];
run('splitAll', { pieces: rawB }, () => O.splitAll(rawB));
run('splitAll', { pieces: [] }, () => O.splitAll([]));
run('splitAll', { pieces: [P[0], P[1], P[2]] }, () => O.splitAll([P[0], P[1], P[2]]));
const dup = [L(0, 0, 5, 0), L(5, 0, 0, 0), L(0, 0, 5, 0), L(5, 0, 5, 5), O.arc([0, 0], 3, 0, 1), O.arc([0, 0], 3, 1, -1), O.arc([0, 0], 3, 0, 1)];
run('dropOpposed', { pieces: dup }, () => O.dropOpposed(dup));
run('dropOpposed', { pieces: [] }, () => O.dropOpposed([]));
const sp = O.splitAll(rawA);
run('chain', { pieces: sp }, () => summ(O.chain(sp)));
const shuffled = (() => { const a = sp.slice(); for (let i = a.length - 1; i > 0; i--) { const j = Math.floor(rnd() * (i + 1)); [a[i], a[j]] = [a[j], a[i]]; } return a; })();
run('chain', { pieces: shuffled }, () => summ(O.chain(shuffled)));
for (const [name, r] of Object.entries(regions)) { const ls = r.map((l) => l.map((p) => O.line(p.s, p.e))); run('chain', { name: 'sq-' + name, pieces: [].concat(...r) }, () => summ(O.chain([].concat(...r)))); }
run('chain', { pieces: [L(0, 0, 5, 0), L(5, 0, 5, 5)] }, () => summ(O.chain([L(0, 0, 5, 0), L(5, 0, 5, 5)])));
run('chain', { pieces: [O.circle([0, 0], 3, true, 0)] }, () => summ(O.chain([O.circle([0, 0], 3, true, 0)])));
run('chain', { pieces: [] }, () => summ(O.chain([])));
const splitSq = [L(0, 0, 3, 0), L(3, 0, 10, 0), L(10, 0, 10, 4), L(10, 4, 10, 10), L(10, 10, 0, 10), L(0, 10, 0, 0)];
run('mergeLoop', { loop: splitSq }, () => O.mergeLoop(splitSq));
const splitCirc = [O.arc([0, 0], 5, 0, 2), O.arc([0, 0], 5, 2, 2), O.arc([0, 0], 5, 4, 2.2831853071795862)];
run('mergeLoop', { loop: splitCirc }, () => O.mergeLoop(splitCirc));
const wrapLoop = [L(5, 0, 10, 0), L(10, 0, 10, 10), L(10, 10, 0, 10), L(0, 10, 0, 0), L(0, 0, 5, 0)];
run('mergeLoop', { loop: wrapLoop }, () => O.mergeLoop(wrapLoop));
run('mergeLoop', { loop: [L(0, 0, 1e-7, 0), L(1e-7, 0, 5, 0), L(5, 0, 5, 5)] }, () => O.mergeLoop([L(0, 0, 1e-7, 0), L(1e-7, 0, 5, 0), L(5, 0, 5, 5)]));
run('mergeLoop', { loop: [] }, () => O.mergeLoop([]));
run('mergeLoop', { loop: [L(0, 0, 5, 0)] }, () => O.mergeLoop([L(0, 0, 5, 0)]));
for (const [name, r] of Object.entries(regions)) run('mergeLoop', { name, loop: r[0] }, () => O.mergeLoop(r[0]));
run('mergeLoop', { loop: [L(0, 0, 5, 0), L(5, 0, 0, 0)] }, () => O.mergeLoop([L(0, 0, 5, 0), L(5, 0, 0, 0)]));
run('mergeLoop', { loop: [O.arc([0, 0], 5, 0, 4), O.arc([0, 0], 5, 4, 4)] }, () => O.mergeLoop([O.arc([0, 0], 5, 0, 4), O.arc([0, 0], 5, 4, 4)]));
// ---- distToLineInf, mod, startNearest, limitArcs, samplePrim
for (const q of [[0, 0], [5, 3], [5, -3], [100, 100]]) for (const p of [L(0, 0, 10, 0), L(0, 0, 10, 10), L(3, 3, 3, 3)]) run('distToLineInf', { q, p }, () => O.distToLineInf(q, p));
for (const [a, m] of [[7, 5], [-7, 5], [0, 5], [6.5, 2 * Math.PI], [-1, 2 * Math.PI], [1e10, 3]]) run('mod', { a, m }, () => O.mod(a, m));
for (const [name, r] of Object.entries(regions)) for (const q of [[0, 0], [5, 0], [20, 15], [-3, -3], [41, 31], [13, 0.5], [10, 10], [0, 5]]) run('startNearest', { name, q, loop: r[0] }, () => sn(r[0], q));
run('startNearest', { name: 'circle', q: [0, 0], loop: regions.circle[0] }, () => sn(regions.circle[0], [0, 0]));
run('startNearest', { name: 'circle2', q: [-30, 2], loop: regions.circle[0] }, () => sn(regions.circle[0], [-30, 2]));
run('startNearest', { name: 'empty', q: [0, 0], loop: [] }, () => sn([], [0, 0]));
run('startNearest', { name: 'one', q: [3, 3], loop: [O.circle([0, 0], 3, false, 1)] }, () => sn([O.circle([0, 0], 3, false, 1)], [3, 3]));
for (const ms of [undefined, Math.PI / 2, 1, 4, 0.1]) for (const l of [regions.rounded[0], regions.circle[0], [O.arc([0, 0], 5, 0, -5.5)], [O.arc([0, 0], 5, 0, 5.5), L(1, 1, 2, 2)]]) run('limitArcs', { ms, loop: l }, () => summ([ms === undefined ? O.limitArcs(l) : O.limitArcs(l, ms)])[0]);
for (const [tol, ms] of [[undefined, undefined], [0.001, 3], [0.1, undefined], [0.01, 1], [5, undefined], [0.01, 0.5]]) for (const p of [P[0], P[10], P[13], P[15], O.arc([0, 0], 0.001, 0, 3), O.arc([0, 0], 100, 0, 0.01)]) run('samplePrim', { tol, ms, p }, () => { const a = tol === undefined ? O.samplePrim(p) : ms === undefined ? O.samplePrim(p, tol) : O.samplePrim(p, tol, ms); return { n: a.length, first: a[0], last: a[a.length - 1], mid: a[a.length >> 1] }; });
writeFileSync(outArg, JSON.stringify(cases));
console.log(cases.length, 'cases');
