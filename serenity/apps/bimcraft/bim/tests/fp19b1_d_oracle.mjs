// Node oracle for model-workplane.js (BimCraft 0.17.0) and the plane.js / curve.js maths it stands on.
//   node tests/fp19b1_d_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
// Writes data/fp19b1_d_oracle.json: { cases: [{fn,args,out}] } for the pure functions and { steps: [...] } for the model operations, run
// through the real `op` on a two-level building (saved as data/fp19b1_d_base.ifc); the state is read after every step.
import path from 'node:path'; import fs from 'node:fs';
import { session, clean, attempt } from './fp19f4_lib.mjs';
const REL = process.argv[3], OUT = process.argv[2];
const s = await session(REL, fs.readFileSync(path.join(OUT, 'fp19f4_ops_base.ifc'), 'utf8'));
const WP = await s.imp('model-workplane.js'), ML = await s.imp('model-levels.js'), PL = await s.imp('workplane/plane.js'), CU = await s.imp('workplane/curve.js');
const dec = (b) => new TextDecoder().decode(b);
// ---- pure
const cases = [];
const add = (fn, args, f) => { const r = attempt(() => f(...args)); cases.push({ fn, args: clean(args), out: r.out ?? null, throws: r.throws }); };
const pts = [[0, 0], [10, 0], [10, 10]];
const triples = [[[0, 0], [5, 5], [10, 0]], [[0, 0], [5, -5], [10, 0]], [[0, 0], [5, 0], [10, 0]], [[0, 0], [0, 0], [0, 0]], [[1, 1], [2, 3], [-4, 0.5]], [[100, 0], [0, 100], [-100, 0]], [[0, 0], [0.0000001, 0], [0.0000002, 0]], [[3, 4], [3, 4], [7, 1]]];
for (const t of triples) { add('arcThrough', t, CU.arcThrough); const a = CU.arcThrough(...t); if (a) { add('arcPoints', [a], CU.arcPoints); add('arcPoints', [a, 0.1], CU.arcPoints); add('arcPoints', [a, 1000], CU.arcPoints); } add('curveProblem', ['arc', t], CU.curveProblem); add('curvePoints', ['arc', t], CU.curvePoints); add('curveLength', ['arc', t], CU.curveLength); }
for (const [k, p, c] of [['line', [[0, 0], [3, 4]], false], ['line', [[0, 0]], false], ['polyline', pts, false], ['polyline', pts, true], ['polyline', [[0, 0], [0, 0]], true], ['polyline', [], false], ['arc', [[0, 0], [1, 1]], false]]) { add('curveProblem', [k, p], CU.curveProblem); add('curvePoints', [k, p, c], CU.curvePoints); add('curveLength', [k, p, c], CU.curveLength); }
const frames = [[[0, 0, 0], [0, 0, 1]], [[1, 2, 3], [0, 0, -1]], [[0, 0, 0], [1, 0, 0]], [[0, 0, 0], [0, 1, 0]], [[5, 5, 5], [1, 1, 1], [0, 0, 1]], [[0, 0, 0], [0, 0, 0]], [[0, 0, 0], [0.3, 0.4, 0.5], [1, 0, 0]], [[0, 0, 0], [0, 0, 1], [0, 1, 0]], [[0, 0, 0], [1, 0, 0], [1, 0, 0]], [[1e-9, 0, 0], [1e-13, 0, 1]], [[0, 0, 0], [-1, 0, 0]], [[0, 0, 0], [0, -1, 0]]];
for (const f of frames) { add('frame', f, PL.frame); const F = PL.frame(...f); if (F) { add('fromPlane', [F, 3, 4, 5], PL.fromPlane); add('toPlane', [F, [7, 8, 9]], PL.toPlane); } }
add('levelPlane', [2500], PL.levelPlane);
// ---- the model
let lv;
s.writer().run((w) => { lv = ML.readLevels(w)[0]; ML.addLevel(w, { name: 'Upper', elevation: 3000, height: 3000 }); ML.addLevel(w, { name: 'Attic', elevation: 6000, height: 2500 }); return null; });
fs.writeFileSync(path.join(OUT, 'fp19b1_d_base.ifc'), dec(s.ed.save()));
let L;
s.writer().run((w) => { L = ML.readLevels(w); return null; });
const G = (n) => L.find((l) => l.name === n)?.guid ?? L[0].guid;
const lvl0 = L[0].guid;
const state = () => {
  const o = {};
  s.writer().run((w) => {
    o.wp = clean(WP.readWorkPlane(w)); o.dwp = clean(WP.defaultWorkPlane(w));
    o.refs = clean(WP.readRefPlanes(w).map(({ id, ...r }) => r));
    const lines = WP.readModelLines(w); o.lines = clean(lines.map(({ id, ...r }) => r)); o.pts3 = clean(lines.map((l) => WP.linePoints3(l)));
    o.texts = clean(WP.readModelTexts(w).map(({ id, ...r }) => r));
    o.z = [-100, 0, 0.4, 2999.6, 3000, 3000.5, 5999, 6000, 9000].map((z) => { const id = WP.storeyForZ(w, z); return L.find((l) => l.id === id)?.name ?? id; });
    return null;
  });
  return o;
};
const steps = [];
const step = (fn, args, make) => { const r = attempt(() => make(...args)(s.ctx)); steps.push({ fn, args: clean(args), ...r, state: state() }); return r; };
const F0 = { o: [0, 0, 0], n: [0, 0, 1] }, FV = { o: [1000, 0, 0], n: [0, 1, 0], x: [1, 0, 0] }, FS = { o: [0, 0, 3000], n: [1, 1, 0] };
step('setWorkPlane', [{ kind: 'level', ref: lvl0, label: 'Ground', frame: F0 }], (a) => WP.setWorkPlane(a));
step('setWorkPlane', [{ kind: 'reference', ref: 'r', label: 'x'.repeat(300), frame: FS }], (a) => WP.setWorkPlane(a));
step('setWorkPlane', [{ kind: 'weird', frame: FV }], (a) => WP.setWorkPlane(a));
step('setWorkPlane', [{ kind: 'face', frame: { o: [0, 0, 0], n: [0, 0, 0] } }], (a) => WP.setWorkPlane(a));
step('setWorkPlane', [{ kind: 'face' }], (a) => WP.setWorkPlane(a));
step('addRefPlane', [{ storey: lvl0, frame: FV, length: 5000, height: 3000 }], (a) => WP.addRefPlane(a));
step('addRefPlane', [{ storey: G('Upper'), frame: FS, length: 4000, baseName: 'Plan' }], (a) => WP.addRefPlane(a));
step('addRefPlane', [{ storey: lvl0, name: 'Named', frame: F0, length: 2000, height: 0, base: 250 }], (a) => WP.addRefPlane(a));
step('addRefPlane', [{ storey: lvl0, name: 'Named', frame: F0, length: 2000 }], (a) => WP.addRefPlane(a));
step('addRefPlane', [{ storey: lvl0, frame: F0, length: 0.5 }], (a) => WP.addRefPlane(a));
step('addRefPlane', [{ storey: 'nope', frame: F0, length: 100 }], (a) => WP.addRefPlane(a));
step('addRefPlane', [{ frame: F0, length: 100 }], (a) => WP.addRefPlane(a));
step('addRefPlane', [{ storey: lvl0, frame: { o: [0, 0, 0], n: [0, 0, 0] }, length: 100 }], (a) => WP.addRefPlane(a));
let refs; s.writer().run((w) => { refs = WP.readRefPlanes(w); return null; });
const R1 = refs[0].guid, R2 = refs[1].guid;
step('setWorkPlane', [{ kind: 'reference', ref: R1, label: refs[0].name, frame: refs[0].frame }], (a) => WP.setWorkPlane(a));
step('changeRefPlane', [R1, { name: ' Renamed ', length: 6000 }], (g, c) => WP.changeRefPlane(g, c));
step('changeRefPlane', [R1, { frame: { o: [0, 500, 0], n: [1, 0, 0] }, height: 2000, base: -100 }], (g, c) => WP.changeRefPlane(g, c));
step('changeRefPlane', [R1, { name: 'Named' }], (g, c) => WP.changeRefPlane(g, c));
step('changeRefPlane', [R1, { name: '   ' }], (g, c) => WP.changeRefPlane(g, c));
step('changeRefPlane', [R1, { length: 0 }], (g, c) => WP.changeRefPlane(g, c));
step('changeRefPlane', [R1, { height: 0.9 }], (g, c) => WP.changeRefPlane(g, c));
step('changeRefPlane', [R1, { frame: { o: [0, 0, 0], n: [0, 0, 0] } }], (g, c) => WP.changeRefPlane(g, c));
step('changeRefPlane', ['nope', {}], (g, c) => WP.changeRefPlane(g, c));
step('addModelLine', [{ storey: lvl0, frame: F0, kind: 'line', pts: [[0, 0], [3000, 0]] }], (a) => WP.addModelLine(a));
step('addModelLine', [{ frame: FS, kind: 'polyline', pts: [[0, 0], [1000, 0], [1000, 1000], [0.2, 0.1], [0, 0]], closed: true }], (a) => WP.addModelLine(a));
step('addModelLine', [{ frame: { o: [0, 0, 3100], n: [0, 0, 1] }, kind: 'arc', pts: [[0, 0], [1000, 1000], [2000, 0]] }], (a) => WP.addModelLine(a));
step('addModelLine', [{ frame: FV, kind: 'arc', pts: [[0, 0], [1000, -1000], [2000, 0]] }], (a) => WP.addModelLine(a));
step('addModelLine', [{ frame: { o: [0, 0, 7000], n: [0, 0, 1] }, kind: 'bogus', pts: [[0, 0], [10, 0], [10, 10]], closed: true }], (a) => WP.addModelLine(a));
step('addModelLine', [{ frame: { o: [0, 0, -500], n: [0, 0, 1] }, kind: 'line', pts: [[0, 0], [1000, 1000]] }], (a) => WP.addModelLine(a));
step('addModelLine', [{ frame: F0, kind: 'arc', pts: [[0, 0], [1, 0], [2, 0]] }], (a) => WP.addModelLine(a));
step('addModelLine', [{ frame: F0, kind: 'line', pts: [[0, 0], [0.2, 0.2]] }], (a) => WP.addModelLine(a));
step('addModelLine', [{ frame: F0, kind: 'line', pts: [[0, 0], [0.8, 0.0]] }], (a) => WP.addModelLine(a));
step('addModelLine', [{ frame: F0, kind: 'line', pts: [[0, 0]] }], (a) => WP.addModelLine(a));
step('addModelLine', [{ frame: F0, kind: 'line', pts: [[0, 0], ['a', 1], [null, 2], [500, 500]] }], (a) => WP.addModelLine(a));
step('addModelLine', [{ storey: 'nope', frame: F0, kind: 'line', pts: [[0, 0], [100, 0]] }], (a) => WP.addModelLine(a));
step('addModelLine', [{ frame: { o: [0, 0, 0], n: [0, 0, 0] }, kind: 'line', pts: [[0, 0], [100, 0]] }], (a) => WP.addModelLine(a));
let lines; s.writer().run((w) => { lines = WP.readModelLines(w); return null; });
const M1 = lines[0].guid, M2 = lines[1].guid, M3 = lines[2].guid;
step('moveModelLines', [[M1, M3], 250, -100], (g, a, b) => WP.moveModelLines(g, a, b));
step('moveModelLines', [['nope'], 1, 1], (g, a, b) => WP.moveModelLines(g, a, b));
step('removeModelLines', [[M2]], (g) => WP.removeModelLines(g));
step('removeModelLines', [['nope']], (g) => WP.removeModelLines(g));
const sq = (x, y, k) => [[x, y], [x + k, y], [x + k, y + k], [x, y + k]];
const POLYS = [{ outer: sq(0, 0, 200), holes: [sq(50, 50, 100)] }, { outer: sq(300, 0, 150), holes: [] }];
step('addModelText', [{ frame: F0, at: [100, 200], text: 'Hi', polys: POLYS, width: 450 }], (a) => WP.addModelText(a));
step('addModelText', [{ storey: G('Upper'), frame: FV, at: [0, 3100], text: 'Line one\r\nLine two', font: 'Mono', height: 120, depth: 20, polys: POLYS }], (a) => WP.addModelText(a));
step('addModelText', [{ frame: { o: [0, 0, 6500], n: [0, 0, 1] }, text: 'Attic', polys: [{ outer: sq(0, 0, 100) }], depth: 0.1 }], (a) => WP.addModelText(a));
step('addModelText', [{ frame: F0, text: '   ', polys: POLYS }], (a) => WP.addModelText(a));
step('addModelText', [{ frame: F0, text: 'x', polys: [] }], (a) => WP.addModelText(a));
step('addModelText', [{ frame: F0, text: 'x', polys: [{ outer: [[0, 0], [1, 0]] }, { outer: [[0, 0], [1, 0], [2, 0]] }] }], (a) => WP.addModelText(a));
step('addModelText', [{ frame: F0, text: 'x', polys: POLYS, depth: 0.05 }], (a) => WP.addModelText(a));
step('addModelText', [{ frame: F0, text: 'x', polys: POLYS, depth: null }], (a) => WP.addModelText(a));
step('addModelText', [{ frame: { o: [0, 0, 0], n: [0, 0, 0] }, text: 'x', polys: POLYS }], (a) => WP.addModelText(a));
step('addModelText', [{ storey: 'nope', frame: F0, text: 'x', polys: POLYS }], (a) => WP.addModelText(a));
let texts; s.writer().run((w) => { texts = WP.readModelTexts(w); return null; });
const T1 = texts[0].guid, T2 = texts[1].guid;
step('changeModelText', [T1, { text: 'Hello', height: 500, polys: POLYS }], (g, c) => WP.changeModelText(g, c));
step('changeModelText', [T1, { at: [10, 20], depth: 80, frame: FV, polys: [{ outer: sq(0, 0, 300), holes: [sq(10, 10, 10)] }] }], (g, c) => WP.changeModelText(g, c));
step('changeModelText', [T1, { text: 'no polys' }], (g, c) => WP.changeModelText(g, c));
step('changeModelText', [T1, { depth: 0, polys: POLYS }], (g, c) => WP.changeModelText(g, c));
step('changeModelText', [T1, { polys: [] }], (g, c) => WP.changeModelText(g, c));
step('changeModelText', ['nope', { polys: POLYS }], (g, c) => WP.changeModelText(g, c));
step('removeModelTexts', [[T2]], (g) => WP.removeModelTexts(g));
step('removeRefPlanes', [[R2, 'nope']], (g) => WP.removeRefPlanes(g));
step('removeRefPlanes', [[]], (g) => WP.removeRefPlanes(g));
fs.writeFileSync(path.join(OUT, 'fp19b1_d_oracle.json'), JSON.stringify({ cases, steps }));
console.log('cases', cases.length, 'steps', steps.length, 'throws', steps.filter((x) => x.throws).map((x) => x.throws).join(' '));
