// Node oracle for part.js (0.17.0) readPart on the header keys of a part file: readInfo (created, description, workedSeconds), kernel,
// meshOk, combView, designKind, mirrored, imported (history-imported.js readImported), openReport (open-report.js readReportObject),
// pmi (part-pmi.js cleanPmi), ownForms, an extrude's plateCheck, followWall, picture, wallRule, and a configuration row's `texts`.
// Run: node tests/oracle_js/read_header17_oracle.mjs <partcraft-0.17.0>/app > tests/data/read_header17_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const P = await import(pathToFileURL(path.join(appDir, 'part.js')).href);
const J = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? String(v) : v === undefined ? null : v)));
const sketch = (id, pts) => {
  const e = [];
  pts.forEach(([x, y], i) => e.push({ id: 'p' + i, type: 'point', x, y }));
  pts.slice(1).forEach((_, i) => e.push({ id: 'l' + (i + 1), type: 'line', p1: 'p' + i, p2: 'p' + (i + 1) }));
  return { id, type: 'sketch', name: id, plane: { kind: 'base', name: 'front' }, sketch: { seq: 99, entities: e, constraints: [] } };
};
const SK = () => sketch('f1', [[0, 0], [100, 0], [100, 50], [0, 50], [0, 0]]);
const EX = (extra = {}) => ({ id: 'f2', type: 'extrude', name: 'E', sketch: 'f1', op: 'add', end: 'blind', depth: 5, reverse: false, ...extra });
const partOf = (extra = {}, features = [SK(), EX()]) => ({ format: 'partcraft', version: 2, name: 'R', units: 'mm', resolution: 32, seq: 100, rollback: null, ...extra, features });
const cases = [];
const run = (name, part) => {
  const raw = J(part);
  try { cases.push({ name, raw, ok: J(P.readPart(JSON.stringify(raw))) }); } catch (e) { cases.push({ name, raw, err: String(e.message) }); }
};
const H = (name, extra) => run(name, partOf(extra));
// readInfo
H('info', { created: '2026-01-02T03:04:05Z', description: 'a\r\nb\u0001c\n\n', workedSeconds: 125.7 });
H('info created offset', { created: '2026-01-02T03:04:05.123+02:00' });
H('info created bad', { created: '2026-13-02T03:04:05Z', description: 5, workedSeconds: -4 });
H('info description long', { description: 'x'.repeat(2500) });
// kernel, meshOk, designKind, mirrored, combView
H('kernel exact', { kernel: 'exact', meshOk: true });
H('kernel mesh', { kernel: 'mesh', meshOk: false });
H('kernel bad', { kernel: 'voxel', meshOk: 'yes', designKind: 'both' });
H('designKind other', { designKind: 'assembly', mirrored: true });
H('mirrored string', { mirrored: 'true' });
H('combView', { combView: { len: 9, dens: 3 } });
H('combView array', { combView: [] });
// imported
const IMP = (extra = {}) => ({ from: 'sldprt', steps: [{ name: 'Sketch1', type: 'Sketch', dims: ['D1 = 3'], sketch: 0 }, { name: 'Boss', type: 'Extrude', dims: [], sketch: null }], sketches: [{ name: 'Sketch1', plane: { kind: 'base', name: 'top' }, sketch: SK().sketch }], ...extra });
H('imported ok', { imported: IMP() });
H('imported fixed plane', { imported: IMP({ sketches: [{ name: 'S', plane: { kind: 'fixed', o: [1, 2, 3], n: [0, 0, 2] }, sketch: SK().sketch }] }) });
H('imported zero normal', { imported: IMP({ sketches: [{ name: 'S', plane: { kind: 'fixed', o: [1, 2, 3], n: [0, 0, 0] }, sketch: SK().sketch }] }) });
H('imported bad plane name', { imported: IMP({ sketches: [{ name: 'S', plane: { kind: 'base', name: 'back' }, sketch: SK().sketch }] }) });
H('imported plane name toString', { imported: IMP({ sketches: [{ name: 'S', plane: { kind: 'base', name: 'toString' }, sketch: SK().sketch }] }) });
H('imported bad sketch', { imported: IMP({ sketches: [{ name: 'S', plane: { kind: 'base', name: 'front' }, sketch: { entities: 3 } }, { name: 'T', plane: { kind: 'base', name: 'right' }, sketch: SK().sketch }], steps: [{ name: 'a', type: 'b', dims: [], sketch: 0 }, { name: 'c', type: 'd', dims: [], sketch: 1 }] }) });
H('imported wrong from', { imported: IMP({ from: 'step' }) });
H('imported steps not array', { imported: IMP({ steps: {} }) });
H('imported no steps', { imported: IMP({ steps: [] }) });
H('imported steps junk', { imported: IMP({ steps: [null, 3, 'x', { name: 'a\u0001b'.repeat(80), type: 7, dims: 'no', sketch: '0' }, { name: 'k', type: 't', dims: Array.from({ length: 210 }, (_, i) => 'D' + i + ' = ' + 'z'.repeat(i % 3 ? 5 : 200)), sketch: 9 }, [1, 2]] }) });
H('imported null', { imported: null });
H('imported empty object', { imported: {} });
// openReport
const REP = (extra = {}) => ({ format: 'STL', version: '', name: 'a.stl', size: 1234, unit: 'mm', level: 'names', tested: 'good', counts: { bodies: 1, faces: 12, bad: 'x', inf: 1e999 }, items: [{ level: 'warning', code: 'check.open', text: 'two <b>open</b>   edges\n', where: { x: 1, y: '2', z: null } }, { level: 'bogus', code: 'c', text: 5 }], check: { closed: 1, open: 0, openEdges: '3', flipped: 2, box: [1, 2, 3] }, ...extra });
H('openReport ok', { openReport: REP() });
H('openReport level bad', { openReport: REP({ level: 'x' }) });
H('openReport tested bad', { openReport: REP({ tested: 'x' }) });
H('openReport size bad', { openReport: REP({ size: -1, unit: '', format: null, name: 'n'.repeat(300) }) });
H('openReport box bad', { openReport: REP({ check: { box: [1, 2], none: true } }) });
H('openReport check none', { openReport: REP({ check: { none: true } }) });
H('openReport items many', { openReport: REP({ items: Array.from({ length: 520 }, (_, i) => ({ level: 'note', code: 'c' + i, text: 't' + i })) }) });
H('openReport item null', { openReport: REP({ items: [null] }) });
H('openReport item number', { openReport: REP({ items: [5, 'x', { level: 'error' }] }) });
H('openReport items not array', { openReport: REP({ items: 'abc' }) });
H('openReport counts array', { openReport: REP({ counts: [3, 'x', 5] }) });
H('openReport counts string', { openReport: REP({ counts: 'abc' }) });
H('openReport array', { openReport: [] });
H('openReport string', { openReport: 'x' });
H('openReport where array', { openReport: REP({ items: [{ level: 'note', where: [1, 2] }, { level: 'note', where: [7] }] }) });
// pmi
const PMI = (extra = {}) => ({ source: '.sldprt', drawn: [{ name: 'D1\u0001x', meaning: 1, strokes: [[0, 0, 0, 1, 1, 1], [0, 0, 0], [0, 0, 0, 1, 1, 1e8], [0, 0, 0, 1, 1, 1, 2]] }, null, { strokes: 'x' }, { name: 'e', strokes: [[1, 2, 3, 4, 5, 6]] }], left: [{ code: 'nofit', n: 2 }, { code: 'zzz', n: 1 }, { code: 'gtol', n: 0 }, { code: 'datum', n: 1.5 }, null], list: ['a\u0001b', 5, 'x'.repeat(100)], hidden: true, all: true, ...extra });
H('pmi ok', { pmi: PMI() });
H('pmi source only', { pmi: { source: 'x'.repeat(40) } });
H('pmi empty', { pmi: { drawn: [], left: [], list: [] } });
H('pmi source number', { pmi: { source: 12345 } });
H('pmi flags not true', { pmi: PMI({ hidden: 1, all: 'yes' }) });
H('pmi array', { pmi: [] });
H('pmi null', { pmi: null });
H('pmi drawn not array', { pmi: PMI({ drawn: 5, left: [{ code: 'unread', n: 3 }] }) });
{   // the point cap: the arrays are built by the test from `lens` (triples), only the lengths kept are saved
  const lens = [40000, 30000, 2];
  const raw = J(partOf({ pmi: { source: 's', drawn: [{ name: 'a', strokes: lens.map((n) => Array.from({ length: 3 * n }, () => 1)) }] } }));
  const r = P.readPart(JSON.stringify(raw));
  cases.push({ name: 'pmi point cap', lens, kept: r.pmi.drawn.map((d) => d.strokes.map((s) => s.length)) });
}
// ownForms: a damaged list refuses the file
H('ownForms empty', { ownForms: [] });
H('ownForms not array', { ownForms: 'x' });
H('ownForms bad form', { ownForms: [{ name: 5 }] });
H('ownForms null', { ownForms: null });
// plateCheck, followWall, picture
run('plateCheck', partOf({}, [SK(), EX({ plateCheck: { max: 1.5, mean: 0.2, volumeDiff: NaN, noise: 'x', extra: 1 } })]));
run('plateCheck array', partOf({}, [SK(), EX({ plateCheck: [] })]));
run('plateCheck string', partOf({}, [SK(), EX({ plateCheck: 'x' })]));
run('plateCheck on a sketch ignored', partOf({}, [{ ...SK(), plateCheck: { max: 1 } }, EX()]));
run('picture ok', partOf({}, [SK(), EX({ picture: 'logo_1' })]));
run('picture bad', partOf({}, [SK(), EX({ picture: '1logo' })]));
run('picture long', partOf({}, [SK(), EX({ picture: 'a'.repeat(41) })]));
run('picture on a sketch', partOf({}, [{ ...SK(), picture: 'logo' }, EX()]));
const shell = (extra = {}) => ({ id: 'f3', type: 'shell', name: 'Sh', faces: [{ name: 'f2.flat:1' }], t: 2, outward: false, ...extra });
run('followWall shell', partOf({}, [SK(), EX(), shell({ followWall: true })]));
run('followWall false', partOf({}, [SK(), EX(), shell({ followWall: false })]));
run('followWall extrude ignored', partOf({}, [SK(), EX({ followWall: true })]));
for (const [n, w] of [['ok', { wall: 2, draft: 3, clearance: 0.2, ribShare: 1.5 }], ['some bad', { wall: -1, draft: 31, clearance: 5 }], ['none good', { wall: 0 }], ['array', []], ['string', 'x'], ['null', null], ['junk keys', { wall: 2, other: 1 }]]) H('wallRule ' + n, { wallRule: w });
// configuration row texts
const vars = [{ name: 'w', expr: '10' }, { name: 'label', kind: 'word', text: 'hello' }, { name: 'size', kind: 'choice', choices: ['S', 'M', 'L'], text: 'M' }];
const CFG = (rows) => ({ params: { vars, links: [] }, configs: { rows, active: null } });
H('texts ok', CFG([{ name: 'A', values: { w: 5 }, texts: { label: 'hi', size: 'L' } }]));
H('texts empty object', CFG([{ name: 'A', values: { w: 5 }, texts: {} }]));
H('texts not object', CFG([{ name: 'A', values: { w: 5 }, texts: 'x' }]));
H('texts array', CFG([{ name: 'A', values: {}, texts: [] }]));
H('texts null', CFG([{ name: 'A', values: {}, texts: null }]));
H('texts unknown name', CFG([{ name: 'A', values: {}, texts: { nope: 'x' } }]));
H('texts on a number var', CFG([{ name: 'A', values: {}, texts: { w: 'x' } }]));
H('texts choice not listed', CFG([{ name: 'A', values: {}, texts: { size: 'XL' } }]));
H('texts value not text', CFG([{ name: 'A', values: {}, texts: { label: 5 } }]));
H('texts word too long', CFG([{ name: 'A', values: {}, texts: { label: 'x'.repeat(201) } }]));
H('texts word controls', CFG([{ name: 'A', values: {}, texts: { label: 'a\u0001b' } }]));
H('texts two rows', CFG([{ name: 'A', values: { w: 1 }, texts: { label: 'one' } }, { name: 'B', values: { w: 2 }, texts: { size: 'S' } }]));
console.log(JSON.stringify({ cases }));
