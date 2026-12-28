// Oracle for readSheet of sheetmetal.js 0.17 (every sheet type, the 0.17 additions with good and bad files).
//   node tests/asm_sheet_reader_oracle.mjs <app dir> tests/data/sheet_reader_oracle.json
import { setup } from './fp19b/common.mjs';
const S = await setup(process.argv);
const { run, imp } = S;
const SH = await imp('sheetmetal.js');
const D = await imp('design-features.js');
const ids = new Set(['sk1', 'sk2', 'p1', 'e1', 'f1', 'f2', 'f3']);
const types = new Map([['sk1', 'sketch'], ['sk2', 'sketch'], ['p1', 'point'], ['e1', 'extrude'], ['f1', 'sheetbase'], ['f2', 'sheetflange'], ['f3', 'sheetloft']]);
const NAME_RE = /^f\d{1,16}\.[a-z]+(:[A-Za-z0-9_:-]{1,40})?([@~]f\d{1,16}(#(\d{1,4}|m))?){0,24}$/;
const goodName = (n) => typeof n === 'string' && n.length <= 400 && NAME_RE.test(n);
const nameFeatures = (name) => {
  const set = new Set();
  const m = /^(f\d+)\./.exec(name || '');
  if (m) set.add(m[1]);
  for (const k of String(name || '').matchAll(/[@~](f\d+)/g)) set.add(k[1]);
  return [...set];
};
const dc = { ids, types, goodName, nameFeatures, readPlane() {}, readDir() {} };
const R = D.makeReaders(dc);
const edge = { faces: ['f1.end', 'f1.start'], at: [0, 0, 0] };
const base = { type: 'sheetform', sketch: 'sk1', face: null, shape: 'dimple', diameter: 8, depth: 1.5, top: 4, length: 20, width: 4, height: 3, angle: 0, flip: false };
const punch = { v: [0, 0, 0, 10, 0, 0, 10, 10, 0, 0, 10, 0, 0, 0, 5, 10, 0, 5, 10, 10, 5, 0, 10, 5], i: [0, 1, 2, 0, 2, 3, 4, 6, 5, 4, 7, 6], g: [0, 0, 1, 1], rest: 0, through: [], from: null };
const loft = { type: 'sheetloft', a: 'sk1', b: 'sk2', tol: 0.5, output: 'bends', reverse: false, flipB: true, t: 2, r: 2, k: 0.44, reliefWidth: 2 };
const roll = { type: 'sheetroll', sketch: 'sk1', axis: { kind: 'world', axis: 'z' }, edge: null, angle: 180, reverse: false, flip: true, gap: 1, radius: 20, offsets: [0, 0], relief: 'rect', reliefWidth: 2, unroll: 'middle', unrollR: 20, unrollL: 30 };
const rule = { name: 'Rule A', material: 'Mild steel', relief: 'rect', reliefWidth: 2 };
const gusset = { type: 'sheetgusset', bend: 'f2.1', style: 'triangle', width: 5, reach: 10, count: 2, from: 3, spacing: 'even', flip: true };
const cases = [
  // the types read as before
  { type: 'sheetbase', sketch: 'sk1', t: 2, r: 2, k: 0.44, depth: 50, reverse: true, table: { kind: 'k', rows: [[2, 2, 90, 0.44]] }, bendOrder: ['b1', 'b1', '', 'x'] },
  { type: 'sheetbase', sketch: 'sk2', t: 2, r: 2, k: 0.44, depth: 50 },
  { type: 'sheetbase', sketch: 'sk1', t: 2, r: 2, k: 0.44, depth: 50, rule },
  { type: 'sheetbase', sketch: 'sk1', t: 2, r: 2, k: 0.44, depth: 50, rule: { name: '', material: 'x' } },
  { type: 'sheetbase', sketch: 'sk1', t: 2, r: 2, k: 0.44, depth: 50, rule: { name: 'N\u0000x', material: 3, relief: 'zzz', reliefWidth: 1 } },
  { type: 'sheetbase', sketch: 'sk1', t: 2, r: 2, k: 0.44, depth: 50, table: { kind: 'zz' } },
  { type: 'sheetflange', edge, angle: 90, length: 20, flip: false, offsets: [0, 0], relief: 'rect', reliefWidth: 2, profile: 'sk1', unfold: 'k', ownK: 0.3 },
  { type: 'sheetflange', edge, angle: 90, length: 20, flip: false, offsets: [0, 0], relief: 'rect', reliefWidth: 2, unfold: 'allowance', ownBa: 3.2, upTo: { kind: 'sketch', sketch: 'sk1', entity: 'p1' }, upOffset: 1 },
  { type: 'sheetflange', edge, angle: 90, length: 20, offsets: [0, 0], relief: 'rect', reliefWidth: 2, segments: [{ start: 0, width: 10, length: 5, angle: 90 }] },
  { type: 'sheetflange', edge, angle: 90, length: 20, offsets: [0, 0], relief: 'slit', reliefWidth: 2 },
  { type: 'sheetflange', edge, angle: 90, length: 20, offsets: [0, 0], relief: 'rect', reliefWidth: 2, unfold: 'k', ownK: 0.7 },
  { type: 'sheetcontour', edge, sketch: 'sk1', flip: true, offsets: [1, 2] },
  { type: 'sheetcontour', edge, sketch: 'sk2', flip: false, offsets: [1, 2, 3] },
  { type: 'sheetmiter', edges: [edge, { faces: ['f1.end', 'f1.start'] }], angle: 90, length: 20, flip: true, gap: 0.5 },
  { type: 'sheethem', edge, hem: 'teardrop', length: 10, gap: 1, r: 1, angle: 210, flip: false, offsets: [0.5, 0.5] },
  { type: 'sheethem', edge, hem: 'closed', length: 10, gap: 1, r: 1, angle: 180, offsets: [0, 0] },
  { type: 'sheetjog', sketch: 'sk1', offset: 10, angle: 90, r: null, flip: false, swap: true },
  { type: 'sheetjog', sketch: 'sk1', offset: 10, angle: 90, r: 2.5 },
  { type: 'sheetbend', sketch: 'sk1', angle: 90, r: null, flip: true, swap: false },
  { type: 'sheetbend', sketch: 'sk1', angle: 171, r: 2 },
  { type: 'sheetcorner', flanges: ['f1', 'f2'], corner: 'miter', gap: 0.2 },
  { type: 'sheetcorner', flanges: ['f1', 'nope'], corner: 'miter', gap: 0.2 },
  { type: 'sheetrip', edge: null, sketch: 'sk1', gap: null },
  { type: 'sheetrip', edge, sketch: 'sk1', gap: 101 },
  { type: 'sheetjoin', edges: [edge], r: null },
  { type: 'sheetjoin', edges: [edge, edge, edge], r: 2 },
  { type: 'sheetseam', edges: [edge], seam: 'second', gap: 0.2, relief: 'round', size: 4 },
  { type: 'sheetseam', edges: [edge], seam: 'x', gap: 0.2, relief: 'none', size: 4 },
  // a bend as a row of small bends
  { type: 'sheetbend', sketch: 'sk1', angle: 90, r: null, bump: { radius: 3, count: 5 } },
  { type: 'sheetbend', sketch: 'sk1', angle: 90, r: null, bump: { radius: 3, step: 2.5 } },
  { type: 'sheetbend', sketch: 'sk1', angle: 90, r: null, bump: { radius: 3, step: 2.5, count: 4 } },
  { type: 'sheetbend', sketch: 'sk1', angle: 90, r: null, bump: { radius: 3 } },
  { type: 'sheetbend', sketch: 'sk1', angle: 90, r: null, bump: { radius: 3, count: 2.5 } },
  { type: 'sheetbend', sketch: 'sk1', angle: 90, r: null, bump: { radius: 3, count: 61 } },
  { type: 'sheetbend', sketch: 'sk1', angle: 90, r: null, bump: { radius: 0.1, count: 3 } },
  { type: 'sheetbend', sketch: 'sk1', angle: 90, r: null, bump: 'x' },
  { type: 'sheetbend', sketch: 'sk1', angle: 90, r: null, bump: null },
  { type: 'sheetbend', sketch: 'sk1', angle: 90, r: null, bump: { radius: 3, step: null } },
  // convert, with a round shell
  { type: 'sheetconvert', face: { name: 'f1.end', at: [0, 0, 0] }, r: 2, k: 0.44, table: { kind: 'allowance', rows: [[2, 2, 90, 3]] }, bendOrder: ['z'], bendR: 3.5, bends: [{ at: edge, r: 2.5 }] },
  { type: 'sheetconvert', face: null, r: 2, k: 0.44, bends: [{ at: { name: 'f1.end' }, r: 2.5 }] },
  { type: 'sheetconvert', face: null, r: 2, k: 0.44, bendR: 1001 },
  { type: 'sheetconvert', face: null, r: 2, k: 0.44, round: true, rip: [1, 2, 3], gap: 0.5, rule },
  { type: 'sheetconvert', face: null, r: 2, k: 0.44, round: 1, rip: [1, 2], gap: 0 },
  { type: 'sheetconvert', face: null, r: 2, k: 0.44, round: false, rip: [1, 2, null], gap: 200 },
  { type: 'sheetconvert', face: null, r: 2, k: 0.44, rip: ['1', 2, 3], gap: 3 },
  // formed shapes
  base,
  { ...base, shape: 'knockout', diameter: 20, tabs: 3, tabWidth: 2, offset: 0.5 },
  { ...base, shape: 'own', outline: null, form: 'o', loops: [[[0, 0], [5, 0], [5, 5]]], lean: 30, open: true },
  { ...base, shape: 'own', outline: null, form: 'o', loops: [[[0, 0], [5, 0]]], lean: 30, open: true },
  { ...base, shape: 'own', outline: 'e1', form: 'o', loops: [[[0, 0], [5, 0], [5, 5]]], lean: 30, open: true },
  { ...base, shape: 'nope' },
  { ...base, shape: 'body', punch, form: 'Body' },
  { ...base, shape: 'body', punch: null, form: 'Body' },
  { ...base, shape: 'body', punch: { ...punch, rest: 99 }, form: 'Body' },
  { ...base, place: 'bend', sketch: null, bend: 'f2.1', from: 5, across: 1, count: 3, spacing: 'even' },
  { ...base, place: 'bend', sketch: 'sk1', bend: 'f2.1', from: 5, across: 1, count: 3, spacing: 4 },
  { ...base, place: 'bend', sketch: 'nope', bend: 'f2.1', from: 5, across: 1, count: 3, spacing: 4 },
  { ...base, place: 'bend', sketch: null, bend: 'f2.1', from: 5, across: 1, count: 0, spacing: 'even' },
  { ...base, place: 'bend', sketch: null, bend: 'f2 1', from: 5, across: 1, count: 1, spacing: 'even' },
  { ...base, place: 'bend', sketch: null, bend: null, from: 5e5, across: 1, count: 1, spacing: 'even' },
  { ...base, place: 'bend', sketch: null, bend: 'f2.1', from: 5, across: 1, count: 201, spacing: 'even' },
  { ...base, place: 'bend', sketch: null, bend: 'f2.1', from: 5, across: 1, count: 1, spacing: 0.01 },
  { ...base, shape: 'body', place: 'bend', sketch: null, bend: 'f2.1', from: 5, across: 1, count: 1, spacing: 'even', punch, form: 'B' },
  // loft
  loft,
  { ...loft, output: 'formed', reverse: true, table: { kind: 'k', rows: [[2, 2, 90, 0.44]] }, bendOrder: ['q'], rule, seam: { at: 0.25, gap: 0.5 }, startA: 0.1, startB: 0.9 },
  { ...loft, a: 'nope' },
  { ...loft, b: 'p1' },
  { ...loft, output: 'x' },
  { ...loft, tol: 0.001 },
  { ...loft, tol: 101 },
  { ...loft, seam: { at: 2, gap: 0.5 } },
  { ...loft, seam: { at: 0.5, gap: 0 } },
  { ...loft, seam: 'x' },
  { ...loft, startA: 2 },
  { ...loft, startB: -0.1 },
  { ...loft, startA: null, startB: null, seam: null },
  { ...loft, reliefWidth: 0 },
  { ...loft, table: 5 },
  // roll
  roll,
  { ...roll, t: 2, r: 2, k: 0.44, rule, bendOrder: ['a', 'b'], table: { kind: 'k', rows: [[2, 2, 90, 0.44]] } },
  { ...roll, t: 2, r: 2 },
  { ...roll, t: null, r: 2, k: 0.44 },
  { ...roll, sketch: null },
  { ...roll, sketch: 'p1' },
  { ...roll, edge },
  { ...roll, edge: { faces: ['bad'] } },
  { ...roll, axis: null },
  { ...roll, axis: { kind: 'edge', edge } },
  { ...roll, axis: { kind: 'edge', edge: { faces: [] } } },
  { ...roll, axis: { kind: 'world', axis: 'w' } },
  { ...roll, axis: { kind: 'line', sketch: 'sk1', entity: 'e7' } },
  { ...roll, axis: { kind: 'line', sketch: 'zz', entity: 'e7' } },
  { ...roll, axis: { kind: 'line', sketch: 'sk1', entity: 5 } },
  { ...roll, axis: { kind: 'ref', feature: 'f2' } },
  { ...roll, axis: { kind: 'axis', feature: 'zz' } },
  { ...roll, axis: { kind: 'plane', feature: 'f2' } },
  { ...roll, axis: 'x' },
  { ...roll, angle: 361 },
  { ...roll, gap: -1 },
  { ...roll, radius: 0 },
  { ...roll, unrollR: 'x' },
  { ...roll, unrollL: 0 },
  { ...roll, unroll: 'nope' },
  { ...roll, relief: 'slit' },
  { ...roll, offsets: [1] },
  { ...roll, offsets: [0, -1] },
  { ...roll, unroll: 'length', relief: 'none', reverse: true },
  // gusset
  gusset,
  { ...gusset, bend: null, spacing: 3 },
  { ...gusset, style: 'x' },
  { ...gusset, count: 0 },
  { ...gusset, width: 0 },
  { ...gusset, bend: 'f2' },
  // flat cut and projected cut
  { type: 'sheetflatcut', sketch: 'sk1', piece: 'f1.p1' },
  { type: 'sheetflatcut', sketch: null, piece: null },
  { type: 'sheetflatcut' },
  { type: 'sheetflatcut', sketch: 5, piece: 'x' },
  { type: 'sheetflatcut', sketch: 'zzz', piece: 'x'.repeat(80) },
  { type: 'sheetflatcut', sketch: 'sk1', piece: 'x'.repeat(81) },
  { type: 'sheetflatcut', sketch: 'sk1', piece: 7 },
  { type: 'sheetprojcut', sketch: 'sk1', through: 'first', flip: true, tol: 0.1 },
  { type: 'sheetprojcut' },
  { type: 'sheetprojcut', sketch: null, through: null, flip: 0 },
  { type: 'sheetprojcut', sketch: 'sk1', through: 'some' },
  { type: 'sheetprojcut', sketch: 'sk1', tol: 0 },
  { type: 'sheetprojcut', sketch: 'sk1', tol: 1 },
  { type: 'sheetprojcut', sketch: 'sk1', tol: 1.5 },
  { type: 'sheetprojcut', sketch: 'sk1', tol: null },
  { type: 'sheetprojcut', sketch: 'sk1', tol: '0.1' },
  { type: 'sheetprojcut', sketch: 7 },
  { type: 'sheetprojcut', sketch: 'x', flip: 'yes' },
  { type: 'sheetnope' },
];
for (const f of cases) {
  run('readSheet', f, () => {
    const g = { name: 'F' };
    try { return { ok: SH.readSheet(f, g, dc, R), g }; } catch (e) { return { error: e.message, g }; }
  });
}
S.save();
