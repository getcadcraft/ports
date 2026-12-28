// The Node oracle for cam-finished.js (PartCraft 0.17.0): inLoop, usableView, finishedParts, pinHoles, mergeHoles and the
// private onLoop, unionOfTwo (the module is copied to the OS temp directory with them exported; the JS under test is
// unchanged). Writes tests/data/cam_finished_oracle.json, read by tests/cam_finished_oracle.rs.
//   node tests/cam_finished_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_finished_oracle.json
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node cam_finished_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
let src = readFileSync(new URL('cam-finished.js', appDir), 'utf8') + '\nexport { onLoop, unionOfTwo };\n';
const dir = mkdtempSync(join(tmpdir(), 'cf-'));
const file = join(dir, 'cam-finished-copy.mjs');
writeFileSync(file, src);
const F = await import('file://' + file);
const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? '$undef' : typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? '$NaN' : x > 0 ? '$Inf' : '$-Inf') : x)) ?? 'null');
const cases = [];
const run = (fn, input, f) => { let out; try { out = { ok: f() }; } catch (e) { out = { error: e.constructor.name }; } cases.push({ fn, input: enc(input), out: enc(out) }); };
let seed = 4242;
const rnd = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };
const rect = (x0, y0, x1, y1) => [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
const disc = (cx, cy, r, n = 24, ph = 0.1) => Array.from({ length: n }, (_, i) => [cx + r * Math.cos((2 * Math.PI * i) / n + ph), cy + r * Math.sin((2 * Math.PI * i) / n + ph)]);
const star = (cx, cy, r1, r2, n = 7) => Array.from({ length: n * 2 }, (_, i) => { const r = i % 2 ? r2 : r1, a = (Math.PI * i) / n; return [cx + r * Math.cos(a), cy + r * Math.sin(a)]; });
const shapes = { r1: rect(0, 0, 10, 10), r2: rect(5, 5, 15, 15), r3: rect(20, 0, 30, 10), r4: rect(2, 2, 8, 8), r5: rect(5, -3, 15, 4), d1: disc(5, 5, 6), d2: disc(10, 5, 5), d3: disc(40, 40, 3), s1: star(0, 0, 9, 4), s2: star(3, 2, 8, 3, 5), cw: rect(0, 0, 10, 10).reverse(), cwB: rect(5, 5, 15, 15).reverse(), u: [[0, 0], [12, 0], [12, 12], [8, 12], [8, 4], [4, 4], [4, 12], [0, 12]], bar: rect(-2, 6, 14, 8) };
run('shapes', {}, () => shapes);
const names = Object.keys(shapes);
for (const a of names) for (const b of names) if (a !== b) { run('unionOfTwo', { a, b }, () => F.unionOfTwo(shapes[a], shapes[b])); }
for (const a of names) for (const q of [[5, 5], [0, 0], [10.5, 3], [-1, -1], [7, 7], [25, 5], [40, 40], [3, 2]]) run('inLoop', { a, q }, () => F.inLoop(shapes[a], q));
for (const list of [['r1', 'r2'], ['r1', 'r4'], ['r4', 'r1'], ['r1', 'r3'], ['r1', 'r2', 'r3'], ['d1', 'd2', 'r5'], ['r1', 'r2', 'r5', 'bar'], ['s1', 's2', 'd1'], ['u', 'bar'], ['cw', 'cwB'], ['r1', 'd3', 'r3'], [], ['r1'], ['d1', 'd2', 'r4', 'r1']]) run('mergeHoles', { list }, () => F.mergeHoles(list.map((n) => shapes[n])));
run('mergeHoles', { list: 'many' }, () => F.mergeHoles(Array.from({ length: 12 }, (_, i) => disc(i * 4, 0, 3, 16, 0.2))));
// ---- pinHoles
for (const [pins, dia, n] of [[[[0, 0], [10, 5]], 4, undefined], [[[1, 2]], 6, 12], [[[1, 2]], 6, 40], [[[0, 0]], 3, 33.9], [[], 3, 32], [undefined, 3], [[[0, 0]], 0, 32], [[[5, 5]], 2, -5], [[[5, 5]], 2, NaN]]) run('pinHoles', { pins, dia, n }, () => (n === undefined ? F.pinHoles(pins, dia) : F.pinHoles(pins, dia, n)));
// ---- views
const views = {
  grow: { grow: true, inside: false, z: 5, tabTop: -2, tabW: 3, tabH: 2, R: 3, outline: [rect(0, 0, 50, 40)], channel: [rect(-3, -3, 53, 43)] },
  in1: { grow: false, inside: true, z: 5, tabTop: -2, tabW: 3, tabH: 2, R: 3, outline: [rect(10, 10, 20, 20)], channel: [rect(8, 8, 22, 22)] },
  in2: { grow: false, inside: true, z: 5, tabTop: -3, tabW: 4, tabH: 1, R: 2, outline: [rect(30, 10, 40, 20), rect(60, 60, 70, 70)], channel: [rect(28, 8, 42, 22)], tri: true },
  noChan: { grow: false, inside: true, z: 5, tabTop: -2, tabW: 3, tabH: 2, R: 3, outline: [rect(1, 1, 2, 2)], channel: [] },
  none: { grow: false, inside: false, channel: [rect(0, 0, 1, 1)] },
  noArr: { grow: true, channel: 5 },
};
run('views', {}, () => views);
for (const [n, c] of Object.entries(views)) run('usableView', { n }, () => F.usableView(c));
for (const c of [null, undefined, 0]) run('usableView', { n: String(c) }, () => F.usableView(c));
const tabView = (cv, pts, shares, extra = []) => ({ i: 0, cv, w: 3, L: 100, pts, tabs: [...shares.map((s) => ({ s, why: null })), ...extra] });
const loopPts = rect(0, 0, 50, 40);
const paths = {
  basic: [{ info: { cutView: [views.grow], tabView: [tabView(0, loopPts, [0.1, 0.5, 0.9, 1.3, -0.2], [{ s: 0.3, why: 'corner' }])] } }, { info: { cutView: [views.in1, views.in2], tabView: [tabView(1, rect(10, 10, 20, 20), [0.25]), tabView(-1, rect(30, 10, 40, 20), [0.75, 0.0]), tabView(7, loopPts, [0.2])] } }],
  twoGrow: [{ info: { cutView: [views.grow, { ...views.grow, outline: [rect(60, 0, 90, 40)], channel: [rect(57, -3, 93, 43)], z: 7 }] } }, { info: { cutView: [views.in1, views.in2, views.noChan, views.none, views.noArr] } }],
  empty: [], noinfo: [{}, { info: {} }, { info: { cutView: [], tabView: [tabView(0, loopPts, [0.5])] } }],
};
run('paths', {}, () => paths);
for (const [pn, ps] of Object.entries(paths)) for (const sheet of [false, true]) for (const stock of [{ min: [0, 0, -10], max: [1, 1, 5] }, { min: [0, 0, 1], max: [1, 1, 5] }]) run('finishedParts', { pn, sheet, z: stock.min[2] }, () => F.finishedParts(ps, stock, sheet));
run('finishedParts', { pn: 'undef' }, () => F.finishedParts(undefined, { min: [0, 0, 0], max: [1, 1, 1] }));
for (const s of [0, 0.25, 0.5, 0.999, 1, 1.5, -0.25, -1.75]) for (const n of ['r1', 'u', 'd1']) run('onLoop', { n, s }, () => F.onLoop({ pts: shapes[n] }, s));
writeFileSync(outArg, JSON.stringify(cases));
console.log(cases.length, 'cases');
