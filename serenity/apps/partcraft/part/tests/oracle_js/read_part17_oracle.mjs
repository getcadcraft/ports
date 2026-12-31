// Node oracle for part.js (0.17.0) readPart on the 0.17 steps the Rust reader gained: Generated (generated.js readGenerated) and
// Structural member (weldment.js readMember, own-section.js cleanOwn), a configuration row's `off`, an extrude's normal / points
// direction.
//   node tests/oracle_js/read_part17_oracle.mjs <partcraft-0.17.0>/app > tests/data/read_part17_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const P = await import(url('part.js'));
const MI = await import(url('meshimport.js'));
const J = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? String(v) : v === undefined ? null : v)));

const sketch = (id, pts) => {
  const e = [];
  pts.forEach(([x, y], i) => e.push({ id: 'p' + i, type: 'point', x, y }));
  pts.slice(1).forEach((_, i) => e.push({ id: 'l' + (i + 1), type: 'line', p1: 'p' + i, p2: 'p' + (i + 1) }));
  return { id, type: 'sketch', name: id, plane: { kind: 'base', name: 'front' }, sketch: { seq: 99, entities: e, constraints: [] } };
};
const partOf = (features, extra = {}) => ({ format: 'partcraft', version: 2, name: 'R', units: 'mm', resolution: 32, seq: 100, rollback: null, ...extra, features });
const tri = MI.encodeMesh({ positions: [0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1], indices: [0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3] });
const gen = (extra = {}) => ({ id: 'f2', type: 'generated', name: 'G', script: { lang: 'craft', text: '% @generator A test\n% @input w mm 10 "Width"' }, inputs: { w: 12, on: true, label: 'x\u0001y' }, op: 'add', up: 'z', gen: { id: 'manifold', hash: '0123456789abcdef' }, mesh: null, ran: '', sheet: null, ...extra });
const member = (extra = {}) => ({ id: 'f2', type: 'member', name: 'M', segs: [{ sketch: 'f1', line: 'l1' }, { sketch: 'f1', line: 'l2' }], section: 'HSS2X2X1/4', rotate: 0, anchor: 'c', corner: 'miter', caps: { t: 6 }, gussets: null, ...extra });
const cases = [];
const run = (name, part, errFeature = null) => {
  const raw = J(part);
  try { cases.push({ name, raw, ok: J(P.readPart(JSON.stringify(raw))) }); } catch (e) { cases.push({ name, raw, err: String(e.message), errName: errFeature }); }
};
const S1 = () => sketch('f1', [[0, 0], [100, 0], [100, 50]]);
run('generated, plain', partOf([gen()]));
run('generated with a mesh, sheet, problems, log', partOf([gen({ mesh: tri, ran: '0123456789abcdef', report: { vertices: 4, triangles: 4, welded: 0, degenerate: 0, duplicates: 0, gapsClosed: 0, holesFilled: 0, holesLeft: 0, openEdges: 0, nonManifold: 0, flipped: 0, shells: 1, closed: true },
  sheet: [{ name: 'inlet_diameter', value: 28, unit: 'mm', ref: 'continuity' }, { name: 'bad name!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!!', value: 1 }, { name: 'ok', value: 'text' }, { name: 'x', value: null }],
  problems: [{ code: 'mfg.overhang', severity: 'warning', vars: { area: 15.5, process: 'FDM' }, req: { op: '<=', value: 45, unit: 'deg' }, found: { value: 50, unit: 'deg' }, at: [[1, 2, 3], [1, 2]] }, { code: 'X', severity: 'error' }], log: 'ran fine' })]));
run('generated, cut, y up', partOf([gen({ op: 'cut', up: 'y', gen: null })]));
run('generated, no script', partOf([gen({ script: null })]), 'G');
run('generated, language not known', partOf([gen({ script: { lang: 'ruby', text: '' } })]), 'G');
run('generated, input name bad', partOf([gen({ inputs: { '1x': 3 } })]), 'G');
run('generated, input value bad', partOf([gen({ inputs: { x: [1] } })]), 'G');
run('generated, operation bad', partOf([gen({ op: 'new' })]), 'G');
run('generated, generator hash bad', partOf([gen({ gen: { id: 'm', hash: 'zz' } })]), 'G');
run('generated, ran bad', partOf([gen({ ran: 'abc' })]), 'G');
run('generated, mesh bad', partOf([gen({ mesh: { nv: 3, nt: 1, v: 'x', i: 'y' } })]), 'G');
run('member', partOf([S1(), member()]));
run('member with its own profile', partOf([S1(), member({ section: 'MINE', own: { name: 'MINE', loops: [[[0, 0], [10, 0], [10, 10], [0, 10]]] } })]));
run('member with a bad own profile', partOf([S1(), member({ section: 'MINE', own: { name: 'MINE', loops: [[[0, 0], [10, 0]]] } })]), 'M');
run('member, section unknown', partOf([S1(), member({ section: 'NOPE' })]), 'M');
run('member, sketch missing', partOf([member()]), 'M');
run('configs row turns features off', partOf([S1(), { id: 'f2', type: 'extrude', name: 'E', sketch: 'f1', op: 'add', end: 'blind', depth: 5, reverse: false }],
  { params: { vars: [{ name: 'w', expr: '10' }] }, configs: { rows: [{ name: 'A', values: { w: 3 }, off: ['f2', 'zz', 7] }, { name: 'B', values: { w: 4 }, off: ['zz'] }, { name: 'C', values: { w: 5 } }], active: 'A' } }));
run('extrude along a face normal and through two points', partOf([S1(), { id: 'f2', type: 'extrude', name: 'E', sketch: 'f1', op: 'add', end: 'blind', depth: 5, reverse: false, dir: { kind: 'normal', face: { name: 'f1.flat:1' } } },
  { id: 'f3', type: 'extrude', name: 'E3', sketch: 'f1', op: 'add', end: 'blind', depth: 5, reverse: false, dir: { kind: 'points', a: { kind: 'fixed', p: [0, 0, 0] }, b: { kind: 'vertex', p: [1, 0, 0], edge: { faces: ['f1.flat:1', 'f1.flat:3'] } } } }]));

// every 0.17 step the reader gained, as addFeature makes it (its starting values), after a sketch
for (const type of ['split', 'separate', 'offsetbody', 'removebody', 'envelope', 'cells', 'web', 'panels', 'slidepocket', 'boundaryfill', 'weld', 'boxlid', 'cellgrid']) {
  const part = P.newPart('T');
  part.features.push(S1()); part.seq = 50;
  let f = null;
  try { f = P.addFeature(part, type, {}); } catch (e) { cases.push({ name: 'starting values of ' + type, raw: null, skip: String(e.message) }); continue; }
  run('starting values of ' + type, partOf(part.features), f.name);
}
console.log(JSON.stringify({ cases }));
