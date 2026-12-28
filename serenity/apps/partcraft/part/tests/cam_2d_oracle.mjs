// The Node oracle for cam-2d.js (PartCraft 0.17.0): loopsOf (lines, arcs, circles, splines, text outlines, single-line
// strokes, forks, open ends), openChains, placeLoop, sheetOf, scanRows, zigzag, beyond, clipLoops, idRank. idRank and
// openChains are private, so a copy of the source is made under the OS temp directory with the imports made absolute and
// those two exported; the JS under test is unchanged. Writes tests/data/cam_2d_oracle.json, read by tests/cam_2d_oracle.rs.
//   node tests/cam_2d_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_2d_oracle.json
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node cam_2d_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const langDir = new URL('../lang/', import.meta.url);
const I18N = await import(new URL('i18n.js', appDir).href);
const json05 = JSON.parse(readFileSync(new URL('en.json', langDir), 'utf8'));
const json014 = JSON.parse(readFileSync(new URL('0.14.0/en.json', langDir), 'utf8'));
I18N.init({ locale: 'en', strings: { ...json014, ...json05 } });
let src = readFileSync(new URL('cam-2d.js', appDir), 'utf8');
src = src.replace(/from '\.\/([^']+)'/g, (m, f) => `from '${new URL(f, appDir).href}'`);
src += '\nexport { idRank };\n';
const dir = mkdtempSync(join(tmpdir(), 'c2-'));
const file = join(dir, 'cam-2d-copy.mjs');
writeFileSync(file, src);
const C = await import('file://' + file);
const O = await import(new URL('cam-offset.js', appDir).href);

const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? '$undef' : typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? '$NaN' : x > 0 ? '$Inf' : '$-Inf') : x)) ?? 'null');
const cases = [];
const run = (fn, input, f) => { let out; try { out = { ok: f() }; } catch (e) { out = { error: e.constructor.name }; } cases.push({ fn, input: enc(input), out: enc(out) }); };
const sum = (a) => a.reduce((s, x) => s + x, 0);

// ---- sketches
let pid = 0;
const sketch = (spec) => {
  const ents = []; let n = 0;
  const P = (x, y) => { const id = 'p' + (++n); ents.push({ id, type: 'point', x, y }); return id; };
  for (const s of spec) {
    if (s.t === 'line') ents.push({ id: s.id || 'l' + (++n), type: 'line', p1: P(...s.a), p2: P(...s.b), ...(s.construction ? { construction: true } : {}) });
    else if (s.t === 'circle') ents.push({ id: s.id || 'c' + (++n), type: 'circle', c: P(...s.c), r: s.r });
    else if (s.t === 'arc') ents.push({ id: s.id || 'a' + (++n), type: 'arc', c: P(...s.c), s: P(...s.s), e: P(...s.e) });
    else if (s.t === 'spline') ents.push({ id: s.id || 's' + (++n), type: 'spline', kind: 'fit', pts: s.pts.map((q) => P(...q)), closed: !!s.closed });
    else if (s.t === 'poly') for (let i = 0; i < s.pts.length; i++) { const a = s.pts[i], b = s.pts[(i + 1) % s.pts.length]; if (i + 1 < s.pts.length || s.close) ents.push({ id: (s.id || 'y') + (++n), type: 'line', p1: P(...a), p2: P(...b) }); }
  }
  // share end points of consecutive entities by coordinates: ends within join are one node anyway
  return { seq: n + 1, entities: ents, constraints: [] };
};
const rectS = (x0, y0, x1, y1, id = 'r') => ({ t: 'poly', id, close: true, pts: [[x0, y0], [x1, y0], [x1, y1], [x0, y1]] });
const sketches = {
  rect: [rectS(0, 0, 40, 30)],
  rectCw: [{ t: 'poly', id: 'w', close: true, pts: [[0, 0], [0, 30], [40, 30], [40, 0]] }],
  nested: [rectS(0, 0, 100, 80, 'a'), rectS(10, 10, 90, 70, 'b'), rectS(20, 20, 40, 40, 'c'), { t: 'circle', id: 'k1', c: [60, 40], r: 8 }, rectS(200, 0, 230, 20, 'd')],
  circleHole: [{ t: 'circle', id: 'out', c: [0, 0], r: 20 }, { t: 'circle', id: 'inn', c: [0, 0], r: 8 }, { t: 'circle', id: 'tiny', c: [0, 0], r: 1e-9 }],
  arcShape: [{ t: 'line', id: 'l1', a: [0, 0], b: [20, 0] }, { t: 'arc', id: 'a1', c: [20, 5], s: [20, 0], e: [20, 10] }, { t: 'line', id: 'l2', a: [20, 10], b: [0, 10] }, { t: 'line', id: 'l3', a: [0, 10], b: [0, 0] }],
  arcFlip: [{ t: 'line', id: 'l1', a: [0, 0], b: [20, 0] }, { t: 'arc', id: 'a1', c: [20, 5], s: [20, 10], e: [20, 0] }, { t: 'line', id: 'l2', a: [20, 10], b: [0, 10] }, { t: 'line', id: 'l3', a: [0, 10], b: [0, 0] }],
  open: [{ t: 'line', id: 'o1', a: [0, 0], b: [10, 0] }, { t: 'line', id: 'o2', a: [10, 0], b: [10, 10] }, { t: 'line', id: 'o3', a: [30, 30], b: [40, 30] }],
  dangle: [rectS(0, 0, 20, 20, 'q'), { t: 'line', id: 'dg', a: [20, 20], b: [30, 30] }, { t: 'line', id: 'dg2', a: [50, 50], b: [60, 60] }],
  fork: [rectS(0, 0, 20, 20, 'q'), { t: 'line', id: 'f1', a: [10, 0], b: [10, 10] }, { t: 'line', id: 'f2', a: [10, 10], b: [10, 20] }, { t: 'line', id: 'f3', a: [10, 10], b: [0, 10] }],
  construction: [rectS(0, 0, 20, 20, 'q'), { t: 'line', id: 'cl', a: [0, 0], b: [20, 20], construction: true }, { t: 'circle', id: 'cc', c: [5, 5], r: 2 }],
  spline: [{ t: 'spline', id: 'sp', pts: [[0, 0], [10, 5], [20, 0], [10, -8]], closed: true }, { t: 'spline', id: 'sp2', pts: [[30, 0], [40, 5], [50, 0]] }],
  zero: [{ t: 'line', id: 'z', a: [0, 0], b: [0, 0] }, { t: 'circle', id: 'zc', c: [0, 0], r: 0 }, { t: 'arc', id: 'za', c: [0, 0], s: [1e-9, 0], e: [0, 1e-9] }],
  two: [rectS(0, 0, 10, 10, 'a'), rectS(10, 0, 20, 10, 'b'), { t: 'line', id: 'mid', a: [10, 0], b: [10, 10] }],
  numIds: [{ t: 'poly', id: '', close: true, pts: [[0, 0], [5, 0], [5, 5], [0, 5]] }, rectS(20, 20, 30, 30, 'item10_')],
};
for (const [k, spec] of Object.entries(sketches)) sketches[k] = sketch(spec);
// texts: baked outlines, a single-line stroke text, a text along a curve
const text1 = { id: 't1', text: 'I', font: 'sans', size: 10, x: 50, y: 50, angle: 30, align: 'left', loops: [[0, 0, 10, 0, 10, 10, 0, 10], [3, 3, 3, 7, 7, 7, 7, 3]] };
const text2 = { id: 't2', text: 'L', font: 'single', size: 10, x: 5, y: 5, angle: 90, align: 'left', loops: [], strokes: [[0, 0, 0, 10, 6, 10], [1, 1, 3, 3]] };
const text3 = { id: 't3', text: 'P', font: 'sans', size: 10, x: 0, y: 0, path: true, placed: [[0, 0, 5, 0, 5, 5, 0, 5]], loops: [] };
const text4 = { id: 't4', text: 'Q', font: 'single', size: 10, x: 0, y: 0, path: true, placed: [[0, 0, 5, 0, 5, 5]], strokes: [] };
sketches.text = { ...sketch([rectS(0, 0, 8, 8)]), texts: [text1] };
sketches.strokes = { ...sketch([]), texts: [text2, text4] };
sketches.textPath = { ...sketch([]), texts: [text3] };
sketches.mixed = { ...sketch([rectS(0, 0, 8, 8), { t: 'line', id: 'ol', a: [20, 20], b: [30, 20] }]), texts: [text1, text2] };
sketches.empty = { seq: 1, entities: [], constraints: [] };
const summ = (r) => ({ open: r.open, branched: r.branched, loops: r.loops.map((l) => ({ ...l, prims: { n: l.prims.length, len: O.loopLength(l.prims), first: l.prims[0], last: l.prims[l.prims.length - 1] } })), chains: r.chains.map((c) => ({ ...c, prims: { n: c.prims.length, len: O.loopLength(c.prims), first: c.prims[0], last: c.prims[c.prims.length - 1] } })) });
run('sketches', {}, () => sketches);
for (const name of Object.keys(sketches)) for (const tol of [undefined, 0.5]) run('loopsOf', { name, tol }, () => summ(tol === undefined ? C.loopsOf(sketches[name]) : C.loopsOf(sketches[name], tol)));
for (const name of ['rect', 'nested', 'arcShape', 'open']) run('loopsOfFull', { name }, () => C.loopsOf(sketches[name]));
for (const id of [1, 'a7', 'item12', 'x', '', 'a1b22', 5, 0, -3, null, undefined, '007', 12.5]) run('idRank', { id }, () => C.idRank(id));
// ---- placeLoop
const sq = O.circle([3, 4], 2, true, 0.5), pl = [O.line([0, 0], [4, 0]), O.arc([4, 2], 2, -Math.PI / 2, Math.PI, [4, 0], [4, 4]), O.line([4, 4], [0, 0])];
for (const map of [{ o: [0, 0], u: [1, 0], v: [0, 1] }, { o: [5, -2], u: [0, 1], v: [-1, 0] }, { o: [1, 1], u: [1, 0], v: [0, -1] }, { o: [0, 0], u: [-1, 0], v: [0, 1] }, { o: [2, 3], u: [0.6, 0.8], v: [-0.8, 0.6] }, { o: [0, 0], u: [0, 1], v: [1, 0] }]) { run('placeLoop', { map, prims: pl }, () => C.placeLoop(pl, map)); run('placeLoop', { map, prims: [sq] }, () => C.placeLoop([sq], map)); }
// ---- sheetOf
const fr = (o, x, y, n) => ({ o, x, y, n });
const sks = (list) => list.map(([k, f], i) => ({ id: 's' + i, sketch: sketches[k], frame: f }));
const XY = fr([0, 0, 0], [1, 0, 0], [0, 1, 0], [0, 0, 1]);
for (const list of [[['rect', XY]], [['rect', XY], ['circleHole', fr([100, 0, 5], [1, 0, 0], [0, 1, 0], [0, 0, 1])]], [['rect', XY], ['rect', fr([0, 0, 10], [1, 0, 0], [0, 0, 1], [0, -1, 0])]], [['rect', fr([0, 0, 3], [0, 1, 0], [-1, 0, 0], [0, 0, 1])], ['nested', XY]], [['open', XY]], [['open', XY], ['rect', fr([50, 50, 0], [1, 0, 0], [0, 1, 0], [0, 0, -1])]], [['empty', XY]], [], [['strokes', XY]], [['mixed', XY]], [['dangle', XY], ['zero', XY]], [['text', fr([1, 2, 3], [1, 0, 0], [0, -1, 0], [0, 0, -1])]]])
  run('sheetOf', { list: list.map((x) => x[0]) }, () => C.sheetOf(sks(list)));
run('sheetOf', { name: 'none' }, () => C.sheetOf(undefined));
// ---- scanRows / zigzag
const R = (...ls) => O.orientRegion(ls);
const regions = { rect: R(O.line([0, 0], [40, 0]) && [O.line([0, 0], [40, 0]), O.line([40, 0], [40, 30]), O.line([40, 30], [0, 30]), O.line([0, 30], [0, 0])]), hole: R([O.line([0, 0], [40, 0]), O.line([40, 0], [40, 30]), O.line([40, 30], [0, 30]), O.line([0, 30], [0, 0])], [O.line([10, 10], [30, 10]), O.line([30, 10], [30, 20]), O.line([30, 20], [10, 20]), O.line([10, 20], [10, 10])]), disc: R([O.circle([0, 0], 15, true, 0)]), disc2: R([O.circle([0, 0], 15, true, 0)], [O.circle([0, 0], 5, false, 0)]), lsh: R([O.line([0, 0], [20, 0]), O.line([20, 0], [20, 8]), O.line([20, 8], [8, 8]), O.line([8, 8], [8, 20]), O.line([8, 20], [0, 20]), O.line([0, 20], [0, 0])]), round: R([O.line([4, 0], [16, 0]), O.arc([16, 4], 4, -Math.PI / 2, Math.PI / 2), O.line([20, 4], [20, 16]), O.arc([16, 16], 4, 0, Math.PI / 2), O.line([16, 20], [4, 20]), O.arc([4, 16], 4, Math.PI / 2, Math.PI / 2), O.line([0, 16], [0, 4]), O.arc([4, 4], 4, Math.PI, Math.PI / 2)]), empty: [] };
run('regions', {}, () => regions);
const link = (T) => (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]) < T;
for (const [name, reg] of Object.entries(regions)) for (const [step, deg] of [[3, 0], [2.5, 90], [4, 45], [1.7, 30], [100, 0], [0.4, -20], [5, 180]]) {
  run('scanRows', { name, step, deg }, () => C.scanRows(reg, step, deg));
  if (step < 5) for (const T of [8, 1e9, 0]) run('zigzag', { name, step, deg, T }, () => C.zigzag(C.scanRows(reg, step, deg), link(T)));
}
// ---- beyond / clipLoops
const passes = [R([O.line([2, 2], [38, 2]), O.line([38, 2], [38, 28]), O.line([38, 28], [2, 28]), O.line([2, 28], [2, 2])])[0]];
const cores = { none: [], rect: R([O.line([6, 6], [34, 6]), O.line([34, 6], [34, 24]), O.line([34, 24], [6, 24]), O.line([6, 24], [6, 6])]), small: R([O.circle([20, 15], 6, true, 0)]), big: R([O.line([-5, -5], [60, -5]), O.line([60, -5], [60, 50]), O.line([60, 50], [-5, 50]), O.line([-5, 50], [-5, -5])]) };
for (const [cn, core] of Object.entries(cores)) for (const reach of [0, 1.5, 4, 12]) for (const keepKind of ['none', 'right', 'low']) {
  const keep = keepKind === 'none' ? null : keepKind === 'right' ? (m) => m[0] > 15 : (m) => m[1] < 20;
  run('beyond', { cn, reach, keepKind }, () => C.beyond(passes, core, reach, keep));
}
run('beyond', { cn: 'circlePass' }, () => C.beyond([[O.circle([20, 15], 12, true, 0)]], cores.rect, 2));
const cutters = [O.line([20, -5], [20, 40]), O.line([-5, 15], [50, 15]), O.circle([20, 15], 8, true, 0)];
for (const closed of [true, false]) for (const wk of ['all', 'none', 'left', 'upper']) {
  const wanted = wk === 'all' ? () => true : wk === 'none' ? () => false : wk === 'left' ? (m) => m[0] < 20 : (m) => m[1] > 15;
  run('clipLoops', { closed, wk }, () => C.clipLoops(closed ? passes : [passes[0].slice(0, 3)], cutters, wanted, closed));
  run('clipLoops', { closed, wk, mode: 'open' }, () => C.clipLoops([[O.line([0, 15], [40, 15])]], cutters.slice(0, 1), wanted, closed));
}
run('clipLoops', { closed: true, wk: 'empty' }, () => C.clipLoops([], cutters, () => true));
run('clipLoops', { closed: true, wk: 'emptyLoop' }, () => C.clipLoops([[]], cutters, () => true));
run('clipLoops', { closed: true, wk: 'nocutters' }, () => C.clipLoops(passes, [], () => true));
writeFileSync(outArg, JSON.stringify(cases));
console.log(cases.length, 'cases');
