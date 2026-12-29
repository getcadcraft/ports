// The Node oracle for sheet-order.js, sun-shadows-study.js, phase-scene.js, plan-turn.js and viewport-types.js
// (BimCraft 0.17.0): runs the JavaScript on chosen (and hostile) inputs and writes tests/data/fp19f_a_oracle.json.
//   node tests/fp19f_a_oracle.mjs <out-file> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const SO = await imp('sheet-order.js'), SS = await imp('sun-shadows-study.js'), PS = await imp('phase-scene.js'), PT = await imp('plan-turn.js'), VT = await imp('viewport-types.js');
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const cases = [];
const add = (fn, args, f) => { let out; try { out = clean(f(...clean(args))); } catch (e) { out = { $throws: true }; } cases.push({ fn, args: clean(args), out }); };

// ---- sheet-order
const sheets = [{ id: 's1', number: 'A-10' }, { id: 's2', number: 'A-2' }, { id: 's3', number: 'S-1' }, { id: 's4', number: 'FP-101' }, { id: 's5', number: '12' }, { id: 's6', number: 'xyz-3' }, { id: 's7', number: 'G-0' }, { id: 's8' }, { id: 's9', number: ' c-4' }, { id: 's10', number: 'É-1' }];
for (const s of [undefined, null, {}, { by: 'number' }, { by: 'discipline' }, { by: 'discipline', list: 'S, A' }, { by: 'discipline', list: ['p', 'FP', 'a'] }, { by: 'bogus', list: 5 }, { by: 'number', list: 'gg,hhhhh,i1,é,A,a' }, { by: 'discipline', list: Array.from({ length: 60 }, (_, i) => String.fromCharCode(97 + (i % 26)) + (i > 25 ? 'b' : '')) }]) {
  add('cleanSheetOrder', [s], SO.cleanSheetOrder);
  add('sheetOrder', [sheets, s], SO.sheetOrder);
}
for (const t of [undefined, '', 'g c  s', 'G;C>S,x1,toolong,ab', ['a', ' b ', 3, null, 'c'], 42, 'é,ü,ß']) add('parseDisciplines', [t], SO.parseDisciplines);

// ---- sun-shadows-study
for (const a of [[100, 50], [0, 5], [1, 1], [2000, 1000, 900], [800, 600, 1000], [1.5, 1.5], [NaN, 3]]) add('gifSize', a, SS.gifSize);
for (const a of [['2026-06-21', 480, 1020, 60], ['2026-06-21', 0, 1439, 1], ['2026-06-21', 0, 3000, 0.4], ['2026-6-21', 0, 100, 10], ['2026-06-21', 600, 500, 10], ['2026-06-21', -50, 60, 20], ['2026-06-21', 10.4, 100, 30.5], ['2026-06-21', 0, 100, 'x']]) add('dayFrames', a, SS.dayFrames);
add('yearFrames', [2026, 720], SS.yearFrames); add('yearFrames', ['2030', 5], SS.yearFrames);
for (const t of ['2026-06-21|480', '2026-06-21|480|0|0|1000|2000', '2026-06-21|480|0|0|0|2000', '2026-06-21|1440', '2026-06-21|', '2026-06-21', 'x|5', '2026-06-21|5.5', '2026-06-21|-1', '', null, undefined, '2026-06-21|480|1|2|3|4|5', '2026-06-21|480|1|2|3', '2026-06-21| 30 |1|2|3|4', '2026-06-21|0x10']) add('sunFrame', [t], SS.sunFrame);
add('sunFrameText', [{ date: '2026-06-21', minutes: 480 }, null], SS.sunFrameText); add('sunFrameText', [{ date: '2026-06-21', minutes: 480 }, { x0: 0.4, y0: 1.5, x1: 100.5, y1: -200.5 }], SS.sunFrameText);
for (const [i, m] of [[0, 480], [9, 1439], [10, 0], [99, 65]]) add('frameName', [i, { date: '2026-06-21', minutes: m }], SS.frameName);
for (const a of [[1, 100, 50], [2, 100, 50], [7, 400, 300], [12, 297, 210], [0, 10, 10], [5, 0, 10]]) add('sheetGrid', a, SS.sheetGrid);

// ---- phase-scene
for (const m of ['all', 'result', 'demo', 'existing', 'bogus', '__proto__', null, undefined, 5]) add('cleanPhaseView', [m], PS.cleanPhaseView);
for (const m of ['all', 'result', 'demo', 'existing', 'zz']) for (const ph of ['new', 'existing', 'demolish', undefined, 'other']) for (const pale of [false, true]) add('phaseLook', [m, ph ?? null, pale], (a, b, c) => PS.phaseLook(a, b ?? undefined, c));
const scene = { turn: 0, wallEdges: [[[0, 0], [1, 0], [1, 1]]], walls: [{ phase: 'new', poly: [[0, 0], [1, 0], [1, 1]], pen: 2, layers: [1] }, { phase: 'demolish', pieces: [[[2, 2], [3, 2], [3, 3]], []], guid: 'w2' }, { phase: 'existing', poly: [[5, 5], [6, 5], [6, 6]] }, { poly: [[7, 7], [8, 7], [8, 8]] }],
  symbols: [{ guid: 'd1', phase: 'demolish', lines: [] }, { guid: 'd2', phase: 'existing' }, { name: 'mark' }, { guid: 'd3', phase: 'new' }, { guid: 'd4' }] };
for (const m of ['all', 'result', 'demo', 'existing', 'nope']) for (const pale of [false, true]) { add('phaseSceneOf', [scene, m, pale], (s, mm, p) => PS.phaseSceneOf(s, mm, { pale: p })); }
add('phaseSceneOf', [{ walls: [{ poly: [[0, 0]] }], symbols: [] }, 'result', false], (s, m, p) => PS.phaseSceneOf(s, m, { pale: p }));
add('phaseSceneOf', [null, 'result', false], (s, m, p) => PS.phaseSceneOf(s, m, { pale: p }));
const view = { lines: [[0, 0, 1, 1, 'a'], [1, 1, 2, 2, 'b'], [2, 2, 3, 3, 'c'], [3, 3, 4, 4], [4, 4, 5, 5, 7]], cuts: [{ key: 'a', loops: [[1]] }, { key: 'b', loops: [] }, { key: 'c', loops: [[2]] }, { key: 7, loops: [] }], faces: [{ key: 'a' }, { key: 'b' }, { key: 'c' }], fadedLines: [[9, 9, 9, 9, 'z']] };
const table = { a: 'new', b: 'demolish', c: 'existing', 7: 'demolish' };
for (const m of ['all', 'result', 'demo', 'existing']) for (const pale of [false, true]) add('phaseProjection', [view, table, m, pale], (v, t, mm, p) => PS.phaseProjection(v, (k) => t[k], mm, { pale: p }));
add('phaseProjection', [{ other: 1 }, table, 'demo', false], (v, t, mm, p) => PS.phaseProjection(v, (k) => t[k], mm, { pale: p }));

// ---- plan-turn
const degs = [0, 90, -90, 180, -180, 360, 450, 45, -135.5, 179.9999999999, -179.9999999999, 1e-12, 540.0000000001, NaN, Infinity, '30', null, 720.3];
for (const d of degs) { add('normDeg', [d], PT.normDeg); add('upright', [d], PT.upright); add('northOfAngle', [d], PT.northOfAngle); }
const pts = [[1, 0], [0, 1], [3, -4], [-2.5, 7.25], [0, 0]];
for (const d of degs.slice(0, 12)) for (const p of pts) { add('turnPt', [p, d], PT.turnPt); add('unturnPt', [p, d], PT.unturnPt); }
for (const r of [0, 10, -45, 90, 100]) for (const T of [0, 30, 90, 200]) for (const al of [false, true]) add('textRot', [r, T, al], PT.textRot);
for (const n of [[0, 1], [1, 0], [1, 1], [-1, 0], [0, 0], [3, -4], [1e-12, 0]]) { add('northTurn', [n], PT.northTurn); add('northAngle', [n], PT.northAngle); add('northArrow', [n], PT.northArrow); }
add('northTurn', [null], PT.northTurn); add('northAngle', [null], PT.northAngle);
for (const [a, b] of [[[0, 0], [1, 0]], [[0, 0], [0, 1]], [[0, 0], [-1, -1]], [[1, 1], [1, 1]], [[0, 0], [1, -3]], [[0, 0], [-5, 0.1]]]) add('squareTurn', [a, b], PT.squareTurn);
for (const [v, n] of [[{ turnBy: 'north' }, [0, 1]], [{ turnBy: 'north' }, [1, 0]], [{ turnBy: 'north' }, null], [{ turnBy: 'angle', turnDeg: 400 }, null], [{ turnBy: 'wall', turnDeg: '12' }, null], [{ turnBy: '', turnDeg: 12 }, null], [{ turnBy: 'zz', turnDeg: 12 }, null], [{}, null], [null, null], [{ turnBy: 'angle' }, null], [{ turnBy: 'angle', turnDeg: 'x' }, null]]) { add('viewTurn', [v, n], PT.viewTurn); add('cleanTurn', [v], PT.cleanTurn); }
for (const c of [[0, 0, 100, 50], [10, 20, 30, 80], [-5, -5, 5, 5]]) for (const T of [0, 90, 33, -120]) { add('viewCrop', [c, T], PT.viewCrop); add('storedCrop', [c, T], PT.storedCrop); }
for (const T of [0, 30, 90]) { add('pageRect', [[1, 2], [5, -3], T], PT.pageRect); add('rectCorners', [[0, 0, 4, 2], T], PT.rectCorners); add('pageStep', [[3, 4], T], PT.pageStep); }
for (const T of [0, 30, 90, -45]) { add('turnMatrix', [[1, 0, 0, 1, 10, 20], T], PT.turnMatrix); add('turnedSize', [10, 4, T], PT.turnedSize); }
const sc = {
  turn: 30, north: [0, 1], walls: [{ poly: [[0, 0], [10, 0], [10, 5]], pieces: [[[0, 0], [1, 0], [1, 1]]], layers: [{ polys: [[[0, 0], [2, 0], [2, 2]]], hatch: [0, 0, 1, 1, 5] }], boundaries: [{ paths: [[[1, 1], [2, 2]]], kind: 'x' }], guid: 'w' }],
  through: [{ pieces: [[[0, 0], [3, 0], [3, 3]]] }], wallEdges: [[[0, 0], [4, 0], [4, 4]]],
  cut: [{ segs: [0, 0, 5, 5, 1, 1, 2, 2], loops: [[0, 0, 1, 0, 1, 1]], pts: [[1, 2]] }], below: [{ segs: [1, 2, 3, 4] }], above: [{ segs: [] }],
  symbols: [{ lines: [[0, 0, 1, 1]], thin: [[1, 1, 2, 2]], dashed: [[3, 3, 4, 4]], solid: [[[0, 0], [1, 0], [1, 1]]], fill: [[[2, 2], [3, 2], [3, 3]]], poly: [[0, 0], [1, 0], [1, 1]], box: [0, 0, 2, 1], arcs: [{ c: [1, 1], r: 2, a0: 0, a1: 1.5 }], texts: [{ p: [1, 2], rot: 10, s: 'x' }, { p: [3, 4], s: 'y' }] }, { box: [1, 1, 3, 5] }, { lines: [] }],
  rooms: [{ poly: [[0, 0], [5, 0], [5, 5]], at: [2, 2] }, { name: 'r' }], dims: [{ a: [0, 0], b: [10, 0], witnesses: [[0, 0], [0, 5]] }, { a: [1, 1], b: [2, 2] }],
  annos: [{ prims: [{ t: 'poly', pts: [[0, 0], [1, 1]] }, { t: 'arc', c: [0, 0], r: 1, a0: 0, a1: 3 }, { t: 'sym', at: [3, 3], rot: 0.5 }, { t: 'text', at: [1, 1] }], pick: [[0, 0, 1, 1]] }],
  grids: [{ a: [0, 0], b: [10, 0], name: 'A' }], heads: [{ at: [0, 0], dir: [0, 1] }],
  drafting: [{ lines: [[[0, 0], [1, 1]]], rings: [[[0, 0], [1, 0], [1, 1]]], segs: [0, 0, 1, 1], arc: { c: [1, 1], r: 3, a0: 0, a1: 1 }, spline: { ctrl: [[0, 0], [1, 1]], fit: [[2, 2]] }, placed: { origin: [1, 2], angle: 0.5 }, place: { origin: [0, 0], angle: 10, families: [{ x: 1, y: 2, angle: 5 }] }, plain: { origin: [1, 1], angle: 0, families: [] } }],
  underlay: { segs: [0, 0, 1, 1] }, trace: { segs: [2, 2, 3, 3], other: 1 }, labels: [{ p: [1, 1], rot: 20 }, { p: [2, 2] }], cloud: { xy: [1, 2, 3, 4], k: 1 }, fills: [{ poly: [[0, 0], [1, 0], [1, 1]], holes: [[[0, 0], [0.5, 0], [0.5, 0.5]]] }], sunShadow: { pieces: [[[0, 0], [1, 0], [1, 1]]], holes: [] },
};
for (const T of [30, 90, -90, 180, 0, undefined]) add('turnScene', [{ ...sc, turn: T }], PT.turnScene);
add('turnScene', [{ walls: [{ poly: [[1, 2]] }], turn: 45 }], PT.turnScene);
for (const T of [0, 30, 90]) add('uprightScene', [{ symbols: [{ texts: [{ rot: 0, p: [0, 0] }, { rot: 20, p: [1, 1] }, { rot: 0, along: true, p: [1, 1] }] }, { texts: [] }, { name: 'x' }], labels: [{ rot: 100, p: [0, 0] }] }, T], PT.uprightScene);
const items = [{ t: 'line', pts: [[0, 0], [10, 0]], w: 0.2 }, { t: 'fill', polys: [[[0, 0], [1, 0], [1, 1]]] }, { t: 'clip', rect: [0, 0, 10, 5] }, { t: 'clip', rect: [0, 0, 10, 5], poly: [[0, 0], [10, 0], [5, 5]] }, { t: 'image', m: [1, 0, 0, 1, 5, 5], src: 'x' }, { t: 'text', s: 'hi', x: 3, y: 4, rot: 0, size: 10, align: 'left' }, { t: 'text', s: 'hi', x: 3, y: 4, rot: 0, size: 10, align: 'right' }, { t: 'text', s: 'hi', x: 3, y: 4, rot: 1, size: 8 }, { t: 'other', a: 1 }];
for (const T of [0, 90, 30, 180, -100, 360]) add('turnSheetItems', [items, [5, 5], T], PT.turnSheetItems);

// ---- viewport-types
for (const t of [{ name: 'Mine' }, { name: '  x '.repeat(30) }, { name: '' }, { name: 'Framed' }, { name: ' no-title ' }, { name: 'a', title: false, line: false, scale: false, frame: true }, { name: 'a', title: 0, frame: 1 }, null, undefined, {}, { name: 5 }]) add('cleanType', [t], VT.cleanType);
const own = [{ name: 'Mine', title: true, line: false, scale: false, frame: false }];
for (const n of ['', 'Mine', 'framed', 'title-only', 'zzz', undefined]) add('typeOf', [own, n ?? ''], (o, nn) => VT.typeOf(o, nn));
add('typeOf', [null, 'framed'], VT.typeOf);
for (const c of [[0, 0, 10, 10], [10, 10, 0, 0], [0.04, 0, 10.06, 3], [0, 0, 0.5, 10], ['0', 0, 5, 5], [0, 0, 5], null, [0, 0, NaN, 5], [0, 0, 5, 5, 6], [1e9, 0, -1e9, 7]]) add('cleanCrop', [c], VT.cleanCrop);
add('cleanCrop', [[0, 0, null, 5]], VT.cleanCrop);
for (const [full, crop] of [[{ x0: 0, y0: 0, x1: 100, y1: 100 }, [10, 10, 50, 50]], [{ x0: 0, y0: 0, x1: 100, y1: 100 }, [-10, -10, 200, 200]], [{ x0: 0, y0: 0, x1: 100, y1: 100 }, [200, 200, 300, 300]], [{ x0: 0, y0: 0, x1: 100, y1: 100 }, null], [null, [0, 0, 5, 5]]]) add('cropBounds', [full, crop], VT.cropBounds);
const full = { x0: 0, y0: 0, x1: 200, y1: 100 };
for (const handle of ['n', 's', 'e', 'w', 'ne', 'sw', 'nw', 'se', '']) for (const [turn, point] of [[0, [30, 20]], [0, [-500, 900]], [90, [10, -10]], [33, [50, 50]]]) add('dragCrop', [{ bb: { x0: 20, y0: 10, x1: 120, y1: 80 }, full, ratio: 50, turn, at: [100, 100], handle, point, min: 5 }], VT.dragCrop);
add('dragCrop', [{ bb: full, full, ratio: 10, turn: 0, at: [0, 0], handle: 'e', point: [1e6, 0] }], VT.dragCrop);
for (const turn of [0, 90, 45]) add('uncrop', [{ bb: { x0: 20, y0: 10, x1: 120, y1: 80 }, full, ratio: 50, turn, at: [100, 100] }], VT.uncrop);

fs.mkdirSync(path.dirname(path.resolve(process.argv[2])), { recursive: true });
fs.writeFileSync(process.argv[2], JSON.stringify({ source: 'bimcraft-0.17.0 app/{sheet-order,sun-shadows-study,phase-scene,plan-turn,viewport-types}.js', cases }));
console.log(cases.length, 'cases');
