// Node oracle for outlines.js (0.17.0): deps, uses, outlineHalf, outlinesProblem and readOutlines.
//   node tests/oracle_js/outlines.mjs <partcraft-0.17.0>/app > tests/data/outlines_oracle.json
import { pathToFileURL } from "node:url";
import path from "node:path";
const appDir = path.resolve(process.argv[2] || ".");
const imp = (f) => import(pathToFileURL(path.join(appDir, f)).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === "number" && !Number.isFinite(x) ? (Number.isNaN(x) ? "NaN" : x > 0 ? "Inf" : "-Inf") : ArrayBuffer.isView(x) ? Array.from(x) : x === undefined ? null : x)));
const tryit = (f) => { try { return { r: jn(f()) }; } catch (e) { return { threw: String(e.message) }; } };
const O = await imp('outlines.js');
const out = { consts: { min: O.OUTLINE_MIN, max: O.OUTLINE_MAX, ops: O.OUTLINE_OPS, base: O.OUTLINES_BASE }, deps: [], uses: [], half: [], problem: [], read: [] };
for (const f of [{ type: 'outlines', sketches: ['a', 'b'] }, { type: 'outlines', sketches: ['a', 1, null, 'c'] }, { type: 'outlines', sketches: 'a' }, { type: 'outlines' }, { type: 'extrude', sketches: ['a'] }, { type: 'outlines', sketches: [] }, { type: 'outlines', sketches: [['x'], {}, 'z'] }]) out.deps.push({ f, r: tryit(() => O.outlinesDeps(f)) });
for (const part of [{ features: [] }, { features: [{ type: 'extrude' }] }, { features: [{ type: 'extrude' }, { type: 'outlines' }] }]) out.uses.push({ part, r: tryit(() => O.usesOutlines(part)) });
const X = { o: [0, 0, 0], n: [1, 0, 0] }, Y = { o: [0, 0, 0], n: [0, 1, 0] }, Z = { o: [0, 0, 0], n: [0, 0, 1] };
const D = { o: [1, 2, 3], n: [Math.SQRT1_2, Math.SQRT1_2, 0] };
const cube = [[0, 0, 0], [10, 0, 0], [10, 10, 0], [0, 10, 0], [0, 0, 10], [10, 10, 10]];
const cases = [[[X, Y], [cube, cube]], [[X, Y, Z], [cube, cube, cube]], [[X, D], [cube, [[5, 5, 5], [20, 1, 3]]]], [[X, Y, D], [cube.slice(0, 3), cube.slice(2), [[-4, 3, 9]]]], [[], []], [[X], [[]]], [[X, Y], [[], []]], [[X, { o: [0, 0, 0], n: [1, 1e-7, 0] }], [cube, cube]], [[D, D], [cube, cube]], [[X, Y], [[[1, 2, 3]], [[NaN, 0, 0]]]], [[{ o: [3, 4, 5], n: [0, 0, 1] }, { o: [-3, 0, 2], n: [0, 0.6, 0.8] }], [[[7, 7, 7], [-2, 1, 0]], [[0, 0, 0], [9, 9, 9], [3, -8, 4]]]]];
for (const [frames, pts] of cases) out.half.push({ frames, pts: jn(pts), r: tryit(() => O.outlineHalf(frames, pts)) });
const sk = (id, name, n, closed = true) => ({ id, name, frame: { o: [0, 0, 0], n }, closed });
const sets = [[], [sk('a', 'A', [1, 0, 0])], [sk('a', 'A', [1, 0, 0]), sk('b', 'B', [0, 1, 0])], [sk('a', 'A', [1, 0, 0]), sk('b', 'B', [0, 1, 0], false)], [sk('a', 'A', [1, 0, 0]), sk('a', 'A2', [0, 1, 0])], [sk('a', 'A', [1, 0, 0]), sk('b', 'B', [-1, 0, 0])], [sk('a', 'A', [1, 0, 0]), sk('b', 'B', [1, 1e-8, 0])], [sk('a', 'A', [1, 0, 0]), sk('b', 'B', [0, 1, 0]), sk('c', 'C', [0, 0, 1])], [sk('a', 'A', [1, 0, 0]), sk('b', 'B', [0, 1, 0]), sk('c', 'C', [0, 1, 0])], [sk('a', 'A', [1, 0, 0]), sk('b', 'B', [0, 1, 0]), sk('c', 'C', [0, 0, 1]), sk('d', 'D', [1, 1, 1])], [sk('a', 'A', [1, 0, 0], false), sk('a', 'A', [1, 0, 0], false)], [sk('a', 'A', [1, 0, 0]), sk('b', 'B', [0, 1, 0]), sk('a', 'C', [0, 0, 1])]];
for (const s of sets) out.problem.push({ s, r: tryit(() => O.outlinesProblem(s)) });
const ctx = { ids: ['a', 'b', 'c', 'p'], types: [['a', 'sketch'], ['b', 'sketch'], ['c', 'sketch'], ['p', 'plane']] };
const c = { ids: new Set(ctx.ids), types: new Map(ctx.types) };
const reads = [{ sketches: ['a', 'b'], op: 'add' }, { sketches: [], op: 'cut' }, { sketches: ['a', 'b', 'c'], op: 'intersect' }, { sketches: ['a', 'b', 'c', 'a'], op: 'add' }, { sketches: ['a', 'p'], op: 'add' }, { sketches: ['a', 'zz'], op: 'add' }, { sketches: ['a', 1], op: 'add' }, { sketches: 'ab', op: 'add' }, { sketches: ['a'], op: 'weird' }, { sketches: ['a'] }, {}, { sketches: ['a', 'b'], op: 'new', extra: 1 }];
for (const f of reads) { const g = { id: 'f1', type: 'outlines', name: 'Out 1' }; out.read.push({ f, ctx, r: tryit(() => { O.readOutlines(f, g, c); return g; }) }); }
console.log(JSON.stringify(out));
