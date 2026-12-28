// The Node oracle for the inch, pipe and taper thread tables and holeThread (threads.js, design-features.js), the tapping helpers
// of cam-tap.js (threadOfOp, holeOfFace, threadKey) and threadForRound of cam-bore.js (PartCraft 0.17.0), run unchanged.
//   node tests/threads_inch_a3_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/threads_inch_a3_oracle.json
import { start } from './cam_a2_lib.mjs';
const L = await start(import.meta, process.argv);
const TH = await L.imp('threads.js'), DF = await L.imp('design-features.js'), TAP = await L.copy('cam-tap.js', 'holeOfFace'), BORE = await L.imp('cam-bore.js');
const { run } = L;

const sizes = [];
for (const form of TH.INCH_FORMS) for (const k of Object.keys(TH.THREAD_TABLES[form])) sizes.push(k);
sizes.push(...Object.keys(DF.ISO_COARSE), 'M7', 'M1.6', '', 'toString', '__proto__', 'constructor', 'hasOwnProperty', 'R 3/4 ', 'r 1/2', '1/4-20 unc', '1/4-20.0 UNC', 'G 1/2', 'Rc 1/2', 'Rp 1/2', '1/2-14 NPT', '3/4-14 NPT', 'M6×0.75');
for (const s of sizes) run('holeThread', { size: s }, () => DF.holeThread(s));
for (const s of [undefined, null, 5, {}, ['M6'], true]) run('holeThread', { size: s === undefined ? '$undef' : s, odd: true }, () => DF.holeThread(s));
for (const s of sizes) run('inchFormOf', { size: s }, () => TH.inchFormOf(s));
for (const form of TH.INCH_FORMS) for (const k of Object.keys(TH.THREAD_TABLES[form])) for (const ext of [undefined, true, false]) run('threadDims', { form, size: k, external: ext === undefined ? '$undef' : ext }, () => TH.threadDims(form, k, ext));
for (const form of ['r', 'rc', 'npt', 'g', 'iso', 'unc']) for (const k of ['1/2', 'R 1/2', 'Rc 1/2', '1/2-14 NPT', 'R 6', 'Rc 1/16', '1/16-27 NPT', 'M6', 'nothing']) run('gaugeLength', { form, size: k }, () => TH.gaugeLength(form, k));
for (const form of TH.INCH_FORMS) { const t = TH.THREAD_TABLES[form]; run('table', { form }, () => Object.entries(t)); }

// threadOfOp / threadKey / holeOfFace
const feats = [
  { id: 'h1', type: 'hole', kind: 'tapped', size: 'M6', threadDepth: 8 }, { id: 'h2', type: 'hole', kind: 'tapped', size: 'M6' },
  { id: 'h3', type: 'hole', kind: 'tapped', size: '1/4-20 UNC' }, { id: 'h4', type: 'hole', kind: 'simple', size: 'M6' },
  { id: 'h5', type: 'hole', kind: 'tapped', size: 'M8', suppressed: true }, { id: 'h6', type: 'hole', kind: 'tapped', size: 'Rp 1/2', threadDepth: 12 },
  { id: 'h7', type: 'hole', kind: 'tapped', size: 'R 1/2' }, { id: 'h8', type: 'hole', kind: 'tapped', size: 'Rc 1/4' }, { id: 'h9', type: 'hole', kind: 'tapped', size: '1/2-14 NPT', threadDepth: 15 },
  { id: 'h10', type: 'hole', kind: 'tapped', size: 'M10', threadDepth: 8 }, { id: 'h11', type: 'hole', kind: 'tapped' }, { id: 'a.b', type: 'hole', kind: 'tapped', size: 'M4' },
];
const op = (faces, params = {}) => ({ type: 'drill', params: { cycle: 'tap', ...params }, geo: { faces: faces.map((name) => ({ name })) } });
const opCases = [
  op(['h1.wall:p1']), op(['h2.wall']), op(['h1.wall:p1', 'h2.wall:p1']), op(['h1.wall:p1', 'h10.wall:p2']), op(['h1.wall', 'h4.wall']), op(['h4.wall:x']), op(['x.top']), op(['h3.wall', 'h3.wall:q']),
  op(['copy.h6.wall:z']), op(['h6.wall']), op(['h7.wall']), op(['h8.wall']), op(['h9.wall']), op(['h11.wall']), op(['a.b.wall']), op(['h1.wallx']), op(['.wall']), op(['h1.wall.wall:1']), op([null]), op([]),
  op([], { diaMin: 4, diaMax: 6 }), op([], { diaMin: 5 }), op([], { diaMax: 5.2 }), op([], { diameter: 5 }), op([], { diameter: 6.8 }), op([], { diaMin: 4.9, diaMax: 5.05 }), op([], { diaMin: 0, diaMax: 0 }), op([], {}),
  op([], { diaMin: 4, diaMax: 20 }), op([], { diaMin: 8, diaMax: 9 }), op([], { diameter: 13.6 }),
];
opCases.forEach((o, i) => run('threadOfOp', { i, op: o }, () => TAP.threadOfOp(feats, o)));
run('threadOfOp', { i: 'nofeat', op: opCases[0] }, () => TAP.threadOfOp(undefined, opCases[0]));
run('threadOfOp', { i: 'noparams', op: { geo: { faces: [] } } }, () => TAP.threadOfOp(feats, { geo: { faces: [] } }));
run('threadOfOp', { i: 'nogeo', op: { params: { diaMin: 1, diaMax: 30 } } }, () => TAP.threadOfOp(feats, { params: { diaMin: 1, diaMax: 30 } }));
for (const o of [...opCases, { type: 'drill', params: { cycle: 'peck' }, geo: { faces: [] } }, { type: 'pocket', params: { cycle: 'tap' }, geo: { faces: [] } }, null, undefined, op(['a "q" b', 'é\n'], { diaMin: 1.5, diameter: 0.1 })]) run('threadKey', { op: o === undefined ? '$undef' : o }, () => TAP.threadKey(o));
for (const n of ['h1.wall:p1', 'h1.wall', 'a/h1.wall', 'x|h2.wall:', 'copy.h1.wall:9', 'h1.wallet', '.wall', 'wall', 'h4.wall', 'q.wall:h1.wall', 'h1:wall', 'h1.wall:', '', null, undefined, 5]) run('holeOfFace', { name: n === undefined ? '$undef' : n }, () => { const r = TAP.holeOfFace(feats, n); return r ? r.id : null; });

// threadForRound
const made = new Map([
  ['t1', { list: [{ o: [10, 10, 12], d: [0, 0, -1], depth: 8, major: 8, pitch: 1.25, external: false, hand: 'left' }] }],
  ['t2', { list: [{ o: [30, 10, 12], d: [0, 0, -1], depth: 20, major: 10, pitch: 1.5, external: true }] }],
  ['h1', { list: [{ o: [50, 10, 12], d: [0, 0, -1], depth: 30 }] }],
  ['h3', { list: [{ o: [70, 10, 12], d: [0, 0, -1], depth: 5 }] }],
  ['h6', { list: [{ o: [90, 10, 12], d: [0, 0, -1], depth: 5 }] }],
  ['h7', { list: [{ o: [110, 10, 12], d: [0, 0, -1], depth: 5 }] }],
  ['h9', { list: [{ o: [130, 10, 12], d: [0, 0, -1], depth: 25 }, { o: [130.01, 10.01, 12], d: [0, 0, -1], depth: 25 }] }],
  ['gone', { list: [{ o: [150, 10, 12], d: [0, 0, -1], depth: 9 }] }],
  ['skew', { list: [{ o: [170, 10, 12], d: [0.1, 0, -1], depth: 9, major: 5, pitch: 0.8, external: false }] }],
  ['empty', {}],
]);
const toM = (p) => [p[0] + 1, p[1] - 2, p[2] - 12];
const infos = [
  { c: [11, 8], r: 4, top: 0, bottom: -12, hole: true }, { c: [11, 8], r: 4, top: 0, bottom: -12, hole: false }, { c: [31, 8], r: 5, top: 0, bottom: -12, hole: false }, { c: [31, 8], r: 5, top: 0, bottom: -12, hole: true },
  { c: [51, 8], r: 3, top: 0, bottom: -12, hole: true }, { c: [51, 8], r: 3, top: 0, bottom: -12, hole: false }, { c: [71, 8], top: 0, bottom: -12, hole: true }, { c: [91, 8], top: 0, bottom: -12, hole: true }, { c: [111, 8], top: 0, bottom: -12, hole: true },
  { c: [131, 8], top: 0, bottom: -12, hole: true }, { c: [151, 8], top: 0, bottom: -12, hole: true }, { c: [171, 8], top: 0, bottom: -12, hole: true }, { c: [11, 8], top: -20, bottom: -30, hole: true }, { c: [11, 8], top: 5, bottom: -4, hole: true }, { c: [11, 8], top: -9, bottom: -12, hole: true },
  { c: [11.01, 8.01], top: 0, bottom: -12, hole: true }, { c: [11.05, 8], top: 0, bottom: -12, hole: true }, { c: [500, 8], top: 0, bottom: -12, hole: true },
];
infos.forEach((info, i) => run('threadForRound', { i, info }, () => BORE.threadForRound(info, made, feats.concat([{ id: 'h1', type: 'hole', kind: 'tapped', size: 'M6' }].slice(0, 0)), toM)));
run('threadForRound', { i: 'nomade', info: infos[0] }, () => BORE.threadForRound(infos[0], undefined, feats, toM));
run('threadForRound', { i: 'nofeat', info: infos[4] }, () => BORE.threadForRound(infos[4], made, undefined, toM));
// the table of a made map as arrays for the Rust test
L.cases.push({ fn: '$made', input: [...made.entries()], out: { ok: feats } });
L.finish();
