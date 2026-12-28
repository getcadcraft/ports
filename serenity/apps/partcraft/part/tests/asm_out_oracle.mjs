// Node oracle for asm-out.js, asm-glue.js and asm-params-read.js (0.17.0) on chosen inputs (good and hostile).
//   node tests/asm_out_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/asm_out_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const O = await import(url('asm-out.js'));
const G = await import(url('asm-glue.js'));
const P = await import(url('asm-params-read.js'));
const cases = [];
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : v }; } catch (e) { return { err: String(e && e.message) }; } };
const C = (op, args, fn) => cases.push({ op, args, out: run(fn) });
const J = (x) => JSON.parse(JSON.stringify(x));

// outSet / jointOut
const inst = (id, o = {}) => ({ id, part: 'p1', name: id, ...o });
const asms = [
  { instances: [] }, { instances: [inst('i1'), inst('i2')] }, { instances: [inst('i1'), inst('i2', { out: true })] },
  { instances: [inst('i1'), inst('i2', { out: true }), inst('i3'), inst('i4'), inst('i5'), inst('i6')], patterns: [{ source: 'i2', copies: ['i3', 'i4'] }, { source: 'i1', copies: ['i5'] }, { copies: ['i6'] }], mirrors: [{ source: 'i2', copy: 'i5', copies: ['i6'] }, { source: 'i9', copy: 'i1' }], holeSets: [{ source: 'i2', copies: ['i7', 'i3'] }, { source: 'i3', copies: ['i8'] }] },
  { instances: [inst('i1', { out: 1 }), inst('i2', { out: 0 })], mirrors: [{ source: 'i1' }, { source: 'i1', copy: '' }], patterns: [{ source: 'i1' }], holeSets: [{ source: 'i1' }] },
  { instances: [inst('i1', { out: true })], patterns: [{ source: 'i1', copies: ['a', 'a', 'i1'] }] },
];
for (const asm of asms) {
  C('outSet', { asm }, () => [...O.outSet(asm)]);
  const out = O.outSet(asm);
  for (const j of [{ a: { inst: 'i1' }, b: { inst: 'i2' } }, { a: { inst: 'i2' }, b: { inst: 'i3' } }, { a: { inst: 'i3' }, b: { inst: 'i4' } }, { a: { inst: 'i7' }, b: { inst: 'i8' } }]) C('jointOut', { out: [...out], j }, () => O.jointOut(out, j));
}
// readTable
const ids = new Set(['i1', 'i2', 'i3']), jids = new Set(['j1', 'j2']);
const tables = [
  null, undefined, 5, 'x', {}, { cols: [], rows: [] }, { cols: [], rows: 'x' }, { cols: 'x', rows: [] },
  { cols: [{ id: 'c1', kind: 'joint', joint: 'j1', key: 'angle' }, { id: 'c2', kind: 'in', inst: 'i2' }, { id: 'c3', kind: 'cfg', inst: 'i3' }], rows: [{ id: 'r1', name: 'Open', cells: { c1: 45, c2: true, c3: 'big' } }, { id: 'r2', name: ' Shut ', cells: { c1: 0, c2: false, c3: 'x'.repeat(81) } }], use: 'r2' },
  { cols: [{ id: 'c1', kind: 'joint', joint: 'j9', key: 'angle' }, { id: 'c1', kind: 'in', inst: 'i9' }, { id: 'bad', kind: 'in', inst: 'i1' }, { id: 'c2', kind: 'joint', joint: 'j1', key: 'a b' }, { id: 'c3', kind: 'joint', joint: 'j1' }, { id: 'c4', kind: 'x' }, null, { id: 'c5', kind: 'in', inst: 'i1' }, { id: 'c5', kind: 'in', inst: 'i1' }, { id: 'c6', kind: 'joint', joint: 'j2', key: 'abcdefghijklm' }, { id: 'c7', kind: 'joint', joint: ['j1'], key: 'a' }], rows: [{ id: 'r1', name: 'a' }, { id: 'r1', name: 'b' }, { id: 'r2', name: 'A' }, { id: 'r3', name: '' }, { id: 'r4', name: 123 }, { id: 'r5', name: 'x\u0001y\u007fz', cells: { c5: 1e9, c3: 5, c1: NaN } }, { id: 'r6', name: 'ok', cells: { c5: 5e8, c3: 'q', c9: 1 } }], use: 'r9' },
  { cols: [], rows: [{ id: 'r1', name: 'Only' }], use: 'r1' }, { cols: [{ id: 'c1', kind: 'in', inst: 'i1' }], rows: [] }, { cols: [{ id: 'c1', kind: 'in', inst: 'zz' }], rows: [{ id: 'q1', name: 'bad id' }] },
  { cols: Array.from({ length: 5 }, (_, k) => ({ id: 'c' + (k + 1), kind: 'in', inst: 'i1' })), rows: Array.from({ length: 5 }, (_, k) => ({ id: 'r' + (k + 1), name: 'n' + k })), use: 5 },
];
for (const raw of tables) {
  C('readTable', { raw }, () => J(O.readTable(raw, ids, jids)));
  C('readTable.cap', { raw, maxRows: 2, maxCols: 2 }, () => J(O.readTable(raw, ids, jids, { maxRows: 2, maxCols: 2 })));
}
// exportCopies / asmExportView / findExportView
const base = () => ({ parts: { p1: { name: 'A' }, p2: { name: 'B' }, p3: { name: 'C' } }, instances: [inst('i1'), inst('i2', { part: 'p2', hidden: true }), inst('i3', { part: 'p3' }), inst('i4', { part: 'p2', hidden: true })], joints: [{ id: 'j1', a: { inst: 'i1' }, b: { inst: 'i2' } }, { id: 'j2', a: { inst: 'i2' }, b: { inst: 'i3' } }, { id: 'j3', a: { inst: 'i1' }, b: { inst: 'i4' } }],
  couplings: [{ id: 'k1', driver: 'j1', driven: 'j3', ratio: 2 }, { id: 'k2', driver: 'j1', driven: 'j2' }, { id: 'k3', n: 4, name: 'j9x' }, { id: 'k4', a: 'j10' }],
  savedViews: [{ id: 'v1', name: 'Front', hide: { bodies: ['i3'] } }, { id: 'v2', name: 'All', hide: { bodies: [] } }, { id: 'v3', name: 'Gone two', hide: { bodies: ['i1', 'i4'] } }] });
for (const ex of [undefined, 'v1', 'v2', 'v3', 'v9', null]) {
  for (const sel of [undefined, 'v1', 'v3', 'zz']) {
    const a = base(); if (sel !== undefined) a.exportSavedView = sel;
    C('exportCopies', { asm: a, id: ex === undefined ? '@undef' : ex }, () => J(ex === undefined ? O.exportCopies(a) : O.exportCopies(a, ex)));
    C('asmExportView', { asm: a, id: ex === undefined ? '@undef' : ex }, () => J(ex === undefined ? O.asmExportView(a) : O.asmExportView(a, ex)));
  }
}
{ const a = base(); delete a.joints; delete a.couplings; a.exportSavedView = 'v1'; C('exportCopies', { asm: a, id: '@undef' }, () => J(O.exportCopies(a))); }
for (const ref of ['v1', 'Front', ' front ', 'ALL', 'nope', 3, '', undefined]) {
  for (const doc of [base(), { savedViews: [] }, {}, null]) C('findExportView', { ref: ref === undefined ? '@undef' : ref, doc }, () => J(O.findExportView(doc, ref)));
}
// glue
const joints = [{}, { glued: true }, { glued: true, glue: 'PVA', glueNote: '24 h' }, { glue: 'x', glueNote: 'y' }];
const opts = [undefined, {}, { glued: true }, { glued: false }, { glued: true, glue: '  Epoxy\u0001\u0002 two part  ', glueNote: 'x'.repeat(250) }, { glued: true, glue: 'g'.repeat(70) }, { glued: true, glue: null, glueNote: 5 }, { glued: true, glue: undefined, glueNote: undefined }, { glue: 'only' }, { glued: true, glue: '\u0001', glueNote: ' ' }, { glued: true, glue: ['a', 'b'] }];
for (const j0 of joints) for (const o of opts) C('setGlue', { j: j0, o: o ? { ...o, '@undef': Object.keys(o).filter((k) => o[k] === undefined) } : null }, () => { const j = J(j0); return J(o === undefined ? G.setGlue(j) : G.setGlue(j, o)); });
for (const asm of [{ joints: [] }, { joints: [{ glued: true }] }, { joints: [{ glued: 1 }] }, { joints: [{ glued: false }, {}] }, {}]) C('usesGlue', { asm }, () => { try { return G.usesGlue(asm); } catch (e) { return 'threw'; } });
// asm-params-read
for (const keys of [P.JOINT_KEYS, P.PATTERN_KEYS]) for (const raw of [null, undefined, 5, 'x', [], {}, { offset: ' 2*a ' }, { offset: '', angle: 'b' }, { angle: 5 }, { count: 'n', spacing: 'x'.repeat(1001) }, { count: 'x'.repeat(1000) }, { ox: 'a', oy: ' ', offset: 'c', zzz: 'q' }, { spacing: ' 2 ' }, JSON.parse('{"__proto__":{"count":"x"}}'), Object.create({ count: 'inherited' })]) C('cleanExpr', { raw, keys }, () => J(P.cleanExpr(raw, keys)));
const link = [{}, { shared: null }, { shared: { vars: [] } }, { shared: { id: 'abc123', name: 'N', hash: 'h', readAt: 't', vars: [{ name: 'w', expr: '2*3', note: 'a note' }, { name: 'h', expr: 'w+1' }] } }, { shared: { id: 'ABC', vars: [{ name: 'w', expr: '1' }] } }, { shared: { vars: [{ name: 'w', expr: '1' }, { name: 'w', expr: '2' }] } }, { shared: { vars: [{ name: 'w', expr: '1+' }] } }, { shared: { vars: [{ name: 'w' }] } }, { shared: { vars: [{ name: 'sin', expr: '1' }] } }, { shared: { vars: [{ name: '1x', expr: '1' }] } }, { shared: { vars: [null] } }, { shared: { vars: 'x' } }, { shared: 5 }, { shared: [] }, { shared: { vars: [{ name: 'a', expr: '1', note: 'n'.repeat(300) }], name: 'x'.repeat(300), hash: 'h'.repeat(60), readAt: '2026\u0001' } },
  { follow: ['a', 'b', 'a', 5, 'c'.repeat(201)] }, { follow: [] }, { follow: 'x' }, { follow: Array.from({ length: 120 }, (_, k) => 'f' + k) }, { shared: { vars: [{ name: 'q', expr: '1' }] }, follow: ['z'] }, { shared: { vars: [{ name: 'q', expr: '1', note: '' }] } }, { shared: { vars: [{ name: 'q', expr: '1', note: 0 }] } }];
for (const raw of link) C('readAsmLink', { raw }, () => { const asm = {}; P.readAsmLink(raw, asm); return J(asm); });
for (const asm of [{}, { shared: {} }, { joints: [{}] }, { joints: [{ expr: { offset: 'a' } }] }, { patterns: [{ expr: {} }] }, { patterns: [{}], joints: [] }, { joints: [{ expr: null }] }]) C('usesAsmParams', { asm }, () => P.usesAsmParams(asm));
const holds = [null, ['j9.angle'], ['j1.offset', 'j1.angle']];
for (const asm of [{ joints: [] }, { joints: [{ id: 'j1' }] }, { joints: [{ id: 'j1', expr: { offset: 'a', angle: 'b' } }, { id: 'j2', expr: { ox: 'x' }, sub: 's1' }, { id: 'j3', expr: {} }, { id: 'j4', expr: { oy: 'y' } }] }]) for (const h of holds) {
  C('formulaHold', { asm, hold: h }, () => { const r = P.formulaHold(asm, h === null ? null : new Set(h)); return r === null ? null : [...r]; });
}
C('const', {}, () => ({ J: P.JOINT_KEYS, P: P.PATTERN_KEYS, G: [G.GLUE_MAX, G.GLUE_NOTE_MAX] }));
process.stdout.write(JSON.stringify(cases));
