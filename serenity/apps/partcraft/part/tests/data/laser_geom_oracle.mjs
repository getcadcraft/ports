// Oracle for laser/laser-geom.js (0.17.0): runs every exported function on chosen and hostile inputs and writes the cases as JSON.
// usage: JSAPP=<folder holding the 0.17.0 app/> node laser_geom_oracle.mjs > laser_geom_oracle.json   (default folder: partcraft-0.17.0)
// each case: { fn, args, out }; points are { x, y, b? }.
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const app = process.env.JSAPP || 'partcraft-0.17.0';
const G = await import(pathToFileURL(path.resolve(app, 'app/laser/laser-geom.js')).href);
const cases = [];
const P = (x, y, b) => (b === undefined ? { x, y } : { x, y, b });
const poly = (...a) => a.map(([x, y, b]) => P(x, y, b));
const rect = (x0, y0, x1, y1) => poly([x0, y0], [x1, y0], [x1, y1], [x0, y1]);
const cwRect = (x0, y0, x1, y1) => rect(x0, y0, x1, y1).reverse();
const circle = (cx, cy, r, n = 24) => Array.from({ length: n }, (_, i) => P(cx + r * Math.cos(2 * Math.PI * i / n), cy + r * Math.sin(2 * Math.PI * i / n)));
const star = (cx, cy, r, k = 5) => Array.from({ length: k }, (_, i) => { const a = 2 * Math.PI * (i * 2 % k) / k + 0.3; return P(cx + r * Math.cos(a), cy + r * Math.sin(a)); });
const Lshape = poly([0, 0], [10, 0], [10, 4], [4, 4], [4, 10], [0, 10]);
const U = poly([0, 0], [12, 0], [12, 10], [8, 10], [8, 3], [4, 3], [4, 10], [0, 10]);
const clean = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Infinity' : '-Infinity') : x === undefined ? null : x)));
const add = (fn, args, f) => { let out; try { out = f(...args); } catch (e) { out = { error: String(e.message).slice(0, 60) }; } cases.push({ fn, args: clean(args), out: clean(out) }); };

// flatten: arcs
const arcPath = poly([0, 0, Math.tan(Math.PI / 4)], [10, 0, 0], [10, 10, -0.5], [0, 10, 1.2]);
for (const tol of [undefined, 0.01, 0.001, 1, 100]) add('flatten', [arcPath, true, tol], (p, c, t) => G.flatten(p, c, t));
add('flatten', [arcPath, false], (p, c) => G.flatten(p, c));
add('flatten', [poly([0, 0, 1e-9], [0, 0, 5], [3, 0, 2]), true], G.flatten);
add('flatten', [poly([0, 0], [1, 1, 0]), true], G.flatten);
add('flatten', [[], true], G.flatten);
add('flatten', [poly([0, 0, -1], [4, 0, 3], [4, 3]), false, 0.05], G.flatten);
// area, bounds, length, inside
for (const [n, pl] of Object.entries({ rect: rect(0, 0, 4, 3), cw: cwRect(0, 0, 4, 3), L: Lshape, U, star: star(0, 0, 5), circle: circle(1, 1, 3), one: poly([1, 1]), empty: [] })) {
  add('area', [pl], G.area); add('bounds', [pl], G.bounds); add('length', [pl, true], G.length); add('length', [pl, false], G.length); add('length', [pl], G.length);
  for (const pt of [P(1, 1), P(5, 5), P(-1, 0), P(2, 2), P(0, 0), P(10, 4), P(6, 1)]) add('inside', [pt, pl], G.inside);
}
// depths
const nest = [rect(0, 0, 20, 20), cwRect(2, 2, 18, 18), rect(4, 4, 8, 8), rect(10, 10, 14, 14), rect(30, 30, 31, 31), circle(10, 10, 1.5, 12)];
add('depths', [nest], G.depths); add('depths', [[]], G.depths); add('depths', [[rect(0, 0, 1, 1)]], G.depths);
add('depths', [[rect(0, 0, 4, 4), rect(1, 1, 3, 3), rect(1, 1, 3, 3)]], G.depths);
add('depths', [nest.map((pts) => ({ pts, closed: true }))], G.depths);
// rotate / unrotate
for (const a of [0, 30, 90, -45, 180, 359.5, 1e3]) { add('rotate', [P(3, 4), a], G.rotate); add('unrotate', [P(3, 4), a], G.unrotate); }
// hatch
for (const [loops, o] of [[[rect(0, 0, 10, 10)], {}], [[rect(0, 0, 10, 10)], { interval: 0.5, angle: 0 }], [[rect(0, 0, 10, 10)], { interval: 0.7, angle: 45 }], [[rect(0, 0, 10, 10), cwRect(3, 3, 7, 7)], { interval: 1, angle: 0, offset: 0.25 }],
  [[Lshape], { interval: 0.3, angle: 90 }], [[U], { interval: 0.4, angle: 20, offset: 0.1 }], [[star(5, 5, 4)], { interval: 0.35, angle: -33 }], [[circle(0, 0, 5, 40)], { interval: 0.2 }], [[], {}], [[rect(0, 0, 1, 1)], { interval: 0 }], [[rect(0, 0, 1, 1)], { interval: -2 }], [[poly([0, 0], [1, 1])], {}],
  [[rect(0, 0, 10, 10)], { interval: 2, angle: 0 }], [[rect(0, 0, 10, 10), rect(5, 5, 15, 15)], { interval: 0.9, angle: 10 }], [nest.slice(0, 4).map((pts) => ({ pts, closed: true })), { interval: 1.1, angle: 7 }]]) add('hatch', [loops, o], G.hatch);
// orderPaths
const paths = [{ pts: rect(0, 0, 1, 1), closed: true }, { pts: poly([5, 5], [6, 5], [7, 6]), closed: false }, { pts: rect(10, 0, 12, 2), closed: true, fixed: true }, { pts: poly([2, 8], [3, 8]), closed: false, tag: 'x' }, { pts: circle(4, 4, 1, 6), closed: true }];
add('orderPaths', [paths], G.orderPaths); add('orderPaths', [paths, P(11, 1)], G.orderPaths); add('orderPaths', [paths, P(-5, -5)], G.orderPaths); add('orderPaths', [[]], G.orderPaths); add('orderPaths', [[paths[1]], P(7, 6)], G.orderPaths);
// loop start and leads
for (const pl of [rect(0, 0, 10, 6), Lshape, circle(0, 0, 3, 8), star(0, 0, 5)]) {
  for (const at of [P(5, 0), P(11, 3), P(0, 0), P(-2, -2), P(10, 6), P(3, 3.3)]) {
    add('nearestOnLoop', [pl, at], G.nearestOnLoop);
    const near = G.nearestOnLoop(pl, at);
    add('rotateTo', [pl, near], G.rotateTo);
    add('alongLoop', [pl, at], G.alongLoop);
  }
  add('reverseLoop', [pl], G.reverseLoop); add('orient', [pl, 'cw'], G.orient); add('orient', [pl, 'ccw'], G.orient); add('orient', [pl, 'drawn'], G.orient); add('orient', [pl.slice().reverse(), 'cw'], G.orient);
  const L = G.length(pl, true);
  for (const d of [0, 0.5, 3, L / 2, L, L * 2, -1]) add('walkLoop', [pl, d], G.walkLoop);
  for (const s of [0, 0.5, 3, L / 2, L, L * 2.5, -1, -L - 2]) add('pointAlong', [pl, s], G.pointAlong);
  add('startTangent', [pl], G.startTangent); add('smoothStartTangent', [pl], G.smoothStartTangent); add('corners', [pl], G.corners); add('corners', [pl, 80], G.corners); add('corners', [pl, 0], G.corners);
}
add('startTangent', [poly([1, 1], [1, 1], [1, 1])], G.startTangent); add('smoothStartTangent', [poly([1, 1], [1, 1], [1, 1])], G.smoothStartTangent); add('startTangent', [[]], G.startTangent);
add('smoothStartTangent', [circle(0, 0, 5, 64)], G.smoothStartTangent); add('smoothStartTangent', [poly([0, 0], [4, 0], [4, 0], [4, 3])], G.smoothStartTangent); add('walkLoop', [poly([0, 0], [0, 0], [2, 0]), 1], G.walkLoop);
add('nearestOnLoop', [[], P(0, 0)], G.nearestOnLoop); add('nearestOnLoop', [poly([1, 1], [1, 1]), P(0, 0)], G.nearestOnLoop);
const loopsC = nest.slice(0, 4).map((pts) => ({ pts, closed: true })).concat([{ pts: poly([0, 0], [30, 0]), closed: false }]);
for (const pt of [P(5, 5), P(1, 1), P(12, 12), P(25, 25), P(9, 9)]) add('holders', [pt, loopsC], G.holders);
for (const t of [P(1, 0), P(0, 1), P(-1, 0), P(0.6, 0.8)]) for (const s of [1, -1, 0]) for (const dp of [0, 1, 2, 3]) add('scrapNormal', [t, s, dp], G.scrapNormal);
for (const kind of ['arc', 'line', 'none', undefined]) for (const out of [false, true]) for (const len of [1, 0.25, 0, -1, 5]) add('leadPoints', [P(2, 3), P(1, 0), P(0, 1), kind, len, out], G.leadPoints);
add('leadPoints', [P(2, 3), P(0.6, 0.8), P(-0.8, 0.6), 'arc', 2, true, 0.001], G.leadPoints); add('leadPoints', [P(0, 0), P(1, 0), P(0, -1), 'arc', 3, false, 1], G.leadPoints);
// crossesLoops
const lp2 = [{ pts: rect(0, 0, 10, 10), closed: true }, { pts: poly([20, 0], [20, 10]), closed: false }];
for (const [pts, at, skip, adj] of [[poly([-1, 5], [5, 5]), P(5, 5), 1e-6, false], [poly([-1, 5], [5, 5]), P(0, 5), 1e-6, false], [poly([2, 2], [8, 8]), P(2, 2), undefined, false], [poly([0, 5], [-3, 5]), P(0, 5), undefined, false], [poly([0, 5], [-3, 5]), P(0, 5), undefined, true], [poly([15, 5], [25, 5]), P(15, 5), undefined, false], [poly([0, 0], [-2, -2], [-4, 0]), P(0, 0), undefined, true], [poly([-5, -5], [-1, -1]), P(-5, -5), undefined, false], [poly([10, 0], [14, 0]), P(10, 0), undefined, true], [[], P(0, 0), undefined, false]])
  add('crossesLoops', [pts, lp2, at, skip, adj], G.crossesLoops);
// loopsCross, offsets, regions
const loopSets = { rect: [rect(0, 0, 10, 10)], rectHole: [rect(0, 0, 10, 10), cwRect(3, 3, 7, 7)], L: [Lshape], U: [U], star: [star(0, 0, 5)], bowtie: [poly([0, 0], [4, 4], [4, 0], [0, 4])], two: [rect(0, 0, 4, 4), rect(10, 0, 14, 4)], overlap: [rect(0, 0, 6, 6), rect(4, 4, 10, 10)], touch: [rect(0, 0, 4, 4), rect(4, 0, 8, 4)], circle: [circle(0, 0, 5, 36)], nest: nest.slice(0, 4), tiny: [rect(0, 0, 0.0005, 0.0005)], line: [poly([0, 0], [1, 0])], empty: [] };
for (const [n, ls] of Object.entries(loopSets)) {
  add('loopsCross', [ls], G.loopsCross); add('leftRegion', [ls], G.leftRegion); add('regionParts', [ls], G.regionParts);
}
const meter0 = () => ({ work: 0 });
for (const [n, ls] of Object.entries(loopSets)) {
  const lr = G.leftRegion(ls);
  for (const d of [1, 0.5, 2.5, -1, -0.3, 0, 1e-7, 5, -3]) {
    const m = meter0(); const out = (() => { try { return G.offsetLoops(lr, d, { meter: m }); } catch (e) { return { error: String(e.message).slice(0, 50) }; } })();
    cases.push({ fn: 'offsetLoops', args: clean([lr, d, { meter: true }]), out: clean(out), work: m.work });
  }
  add('offsetLoops', [lr, 0.5, { tol: 0.05 }], G.offsetLoops); add('offsetLoops', [lr, -0.5, { tol: 0.001, bothSides: true }], G.offsetLoops); add('offsetLoops', [ls, 0.4, { bothSides: true }], G.offsetLoops);
}
add('offsetLoops', [[rect(0, 0, 10, 10)], 2, {}], G.offsetLoops); add('offsetLoops', [[rect(0, 0, 10, 10), rect(2, 2, 8, 8)], 0.5, {}], G.offsetLoops); add('offsetLoops', [[circle(0, 0, 4, 90)], 1.5, { tol: 0.002 }], G.offsetLoops);
add('offsetLoops', [[rect(0, 0, 10, 10), rect(10, 0, 20, 10)], 1, {}], G.offsetLoops);
// freePlace
const bl = [{ s: 2, before: 1, after: 1 }, { s: 6, before: 0.5, after: 2 }];
for (const w of [0, 2, 2.5, 3, 6, 7, 9.5, 12, -3, 25]) { add('freePlace', [w, 10, bl], G.freePlace); add('freePlace', [w, 10, []], G.freePlace); }
add('freePlace', [1, 10, [{ s: 0, before: 6, after: 6 }]], G.freePlace); add('freePlace', [1, 10, [{ s: 0, before: 5, after: 5 }, { s: 5, before: 5, after: 5 }]], G.freePlace);
console.log(JSON.stringify(cases));
