// Oracle for audit.rs (audit.js: auditDoc, fixAudit, auditProblems, degenerate; CadCraft 0.17.0):
//   node tests/oracle_js/audit_oracle.mjs <0.17.0 app dir> > tests/data/audit_oracle.json
// A case is a drawing (loaded, then `mut` changes applied: NaN numbers, a repeated key (a load gives every object its own), a low next id), audited, repaired (all kinds, or some), audited again.
import path from 'node:path';
import fs from 'node:fs';
import os from 'node:os';
import { pathToFileURL } from 'node:url';
const APP = process.argv[2] || '../../apps-src/cadcraft-0.17.0/app';
const imp = (f) => import(pathToFileURL(path.resolve(APP, f)).href);
const { Doc } = await imp('doc.js');
// badNumber is not exported: a copy of audit.js with an export line, its imports pointing at the app folder
const base_url = pathToFileURL(path.resolve(APP)).href + '/';
const tmp = path.join(fs.mkdtempSync(path.join(os.tmpdir(), 'audit-')), 'audit-x.mjs');
fs.writeFileSync(tmp, fs.readFileSync(path.resolve(APP, 'audit.js'), 'utf8').replace(/from '\.\//g, "from '" + base_url) + '\nexport { badNumber };\n');
const A = await import(pathToFileURL(tmp).href);
const L = (id, layer, extra = {}) => ({ type: 'line', layer, x1: 0, y1: id, x2: 5, y2: id, ...extra });
const model = [
  L(1, '0'), L(2, '0', { x2: 0, y2: 2 }), { type: 'circle', layer: '0', cx: 0, cy: 0, r: 0 }, { type: 'circle', layer: '0', cx: 0, cy: 0, r: 4 }, { type: 'poly', layer: '0', pts: [{ x: 1, y: 1 }, { x: 1, y: 1 }] },
  { type: 'poly', layer: '0', pts: [{ x: 1, y: 1 }, { x: 2, y: 1 }] }, { type: 'text', layer: '0', x: 0, y: 0, h: 0, s: 'abc' }, { type: 'text', layer: '0', x: 0, y: 0, h: 2.5, s: '   ' }, { type: 'text', layer: '0', x: 0, y: 0, h: 2.5, s: 'ok', style: 'Ghost' },
  { type: 'insert', layer: '0', x: 0, y: 0, block: 'Missing' }, { type: 'insert', layer: '0', x: 0, y: 0, block: 'A', sx: 0 }, { type: 'insert', layer: '0', x: 0, y: 0, block: 'A' },
  L(13, 'NoSuchLayer'), L(14, '0', { x1: 1e16 }), L(15, '0', { lt: 'WeirdLT' }), L(16, '0', { lt: 'DASHED' }), L(17, '0'), L(18, '0'), L(19, '0', { handle: 'ab' }), L(20, '0', { handle: 'AB' }),
  { type: 'dim', layer: '0', kind: 'linear', p1: { x: 0, y: 0 }, loc: { x: 1, y: 1 } }, { type: 'dim', layer: '0', kind: 'linear', p1: { x: 0, y: 0 }, p2: { x: 0, y: 0 }, loc: { x: 1, y: 1 } }, { type: 'dim', layer: '0', kind: 'weird' },
  { type: 'dim', layer: '0', kind: 'linear', p1: { x: 0, y: 0 }, p2: { x: 5, y: 0 }, loc: { x: 1, y: 1 }, block: 'Nope', dimstyle: 'Ghost' }, { type: 'dim', layer: '0', kind: 'radius', c: { x: 0, y: 0 }, p1: { x: 3, y: 0 }, loc: { x: 1, y: 1 } },
  { type: 'hatch', layer: '0', loops: [[0, 0, 4, 0, 4, 4, 0, 4], [0, 0, 1], [0, 0, 1e16, 0, 1, 1]] }, { type: 'hatch', layer: '0' }, { type: 'hatch', layer: '0', loops: [[0, 0, 4, 0, 4, 4, 0, 4]] },
  { type: 'spline', layer: '0', fit: [{ x: 0, y: 0 }] }, { type: 'ellipse', layer: '0', cx: 0, cy: 0, mx: 3, my: 0, ratio: 0 }, { type: 'xline', layer: '0', x: 0, y: 0, dx: 0, dy: 0 }, { type: 'mleader', layer: '0', pts: [{ x: 0, y: 0 }] },
  { type: 'tolerance', layer: '0', x: 0, y: 0, s: '' }, { type: 'arc', layer: '0', cx: 0, cy: 0, r: -2, a0: 0, a1: 1 }, { type: 'text', layer: '0', x: 0, y: 0, h: 2.5, s: 'rot', rot: 0 }, L(33, '0', { lw: 25 }),
];
const blocks = [
  { name: 'A', base: { x: 0, y: 0 }, entities: [{ type: 'insert', layer: '0', x: 0, y: 0, block: 'B' }, L(1, '0'), L(2, 'Gone', { x2: 0, y2: 2 })] },
  { name: 'B', base: { x: 0, y: 0 }, entities: [{ type: 'insert', layer: '0', x: 0, y: 0, block: 'A' }, { type: 'insert', layer: '0', x: 0, y: 0, block: 'Missing2' }, L(3, '0', { lt: 'Nah' })] },
  { name: 'D', base: { x: 0, y: 0 }, entities: [{ type: 'insert', layer: '0', x: 0, y: 0, block: 'D' }] },
  { name: 'E', base: { x: 0, y: 0 }, entities: [{ type: 'circle', layer: '0', cx: 0, cy: 0, r: 0 }, { type: 'text', layer: '0', x: 0, y: 0, h: 2, s: 'x', style: 'ghost' }] },
];
const base = () => ({ layers: [{ name: '0', color: 7 }, { name: 'Odd', color: 1, linetype: 'WEIRD' }, { name: 'Fine', color: 2, linetype: 'DASHED' }], entities: model, blocks, layouts: [{ name: 'Sheet1', entities: [L(1, '0', { x2: 0, y2: 1 }), L(2, 'SheetGhost'), { type: 'text', layer: '0', x: 0, y: 0, h: 0, s: 'z' }] }] });
const small = () => ({ layers: [{ name: '0', color: 7 }], entities: [L(1, '0'), L(2, '0', { key: 'a' }), L(3, '0', { key: 'a' })] });
const cases = [
  { name: 'everything', doc: base(), mut: [{ id: 1, set: { y2: 'NaN' } }, { id: 4, set: { cx: 'Inf' } }, { id: 6, set: { rot: 'NaN' } }, { id: 8, set: { wf: 'NaN', h: 3 } }, { id: 17, set: { key: 'k1' } }, { id: 18, set: { key: 'k1' } }], nextId: 5, kinds: null },
  { name: 'only layer and linetype', doc: base(), mut: [{ id: 1, set: { y2: 'NaN' } }], nextId: null, kinds: ['layer', 'linetype'] },
  { name: 'cycles', doc: base(), mut: [], nextId: null, kinds: ['cycle', 'block'] },
  { name: 'keys and next id', doc: small(), mut: [{ id: 2, set: { key: 'a' } }, { id: 3, set: { key: 'a' } }], nextId: 2, kinds: null },
  { name: 'clean', doc: { layers: [{ name: '0', color: 7 }], entities: [L(1, '0')] }, mut: [], nextId: null, kinds: null },
];
const fromMark = (v) => (v === 'NaN' ? NaN : v === 'Inf' ? Infinity : v);
const cvt = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'function' ? '$newkey' : typeof x === 'number' && Number.isNaN(x) ? '$NaN' : x === Infinity ? '$Inf' : x === -Infinity ? '$-Inf' : x)));
const fixf = (f) => cvt({ ...f, patch: f.patch ? Object.fromEntries(Object.keys(f.patch).map((k) => [k, f.patch[k] === undefined ? '$undef' : f.patch[k]])) : undefined });
const dump = (doc) => ({
  model: [...doc.model.values()].map((e) => cvt(e)), layouts: doc.layouts.map((l) => ({ name: l.name, ents: [...l.entities.values()].map((e) => cvt(e)) })),
  blocks: [...doc.blocks.values()].map((b) => ({ name: b.name, ents: b.entities.map((e) => cvt(e)) })), layers: [...doc.layers.values()].map((l) => cvt(l)),
});
// a key the drawing did not have (the loader's place keys, a repaired repeat's new random one) is left out: the port gives keys later
const mask = (d, orig) => JSON.parse(JSON.stringify(d, (k, x) => (k === 'key' && typeof x === 'string' && !orig.has(x) ? undefined : x)));
const out = [];
for (const c of cases) {
  const doc = new Doc(); doc.load(c.doc);
  for (const m of c.mut) { const e = doc.model.get(m.id); for (const [k, v] of Object.entries(m.set)) e[k] = fromMark(v); }
  if (c.nextId) doc.nextId = c.nextId;
  const orig = new Set(c.mut.map((m) => m.set.key).filter(Boolean));
  const r = A.auditDoc(doc);
  const probs = A.auditProblems(doc, { t: (k, v) => k + (v?.n !== undefined ? ':' + v.n : '') });
  const skipProbs = A.auditProblems(doc, { t: (k, v) => k + (v?.n !== undefined ? ':' + v.n : ''), skip: (e) => e?.type === 'line' });
  const depth = doc.undoStack?.length ?? null;
  const fx = A.fixAudit(doc, { label: 'AUDIT', kinds: c.kinds });
  const after = A.auditDoc(doc);
  out.push({ name: c.name, doc: c.doc, mut: c.mut, nextId: c.nextId, kinds: c.kinds, report: { findings: r.findings.map(fixf), counts: r.counts, total: r.total, checked: r.checked }, problems: cvt(probs), skipProblems: cvt(skipProbs),
    fix: cvt(fx), undoAdded: (doc.undoStack?.length ?? 0) - depth, after: mask(dump(doc), orig), afterCounts: after.counts, afterTotal: after.total });
}
const D = ['line', 'circle', 'arc', 'poly', 'ellipse', 'text', 'insert', 'spline', 'mleader', 'tolerance', 'xline', 'ray', 'point'];
const deg = [{ type: 'line', x1: 0, y1: 0, x2: 0, y2: 0 }, { type: 'line', x1: 0, y1: 0, x2: 1e-10, y2: 0 }, { type: 'line', x1: 0, y1: 0, x2: 1, y2: 0 }, { type: 'line', x1: '1', y1: 0, x2: 1, y2: 0 }, { type: 'line' },
  { type: 'circle', r: 0 }, { type: 'circle', r: '2' }, { type: 'circle' }, { type: 'arc', r: 1e-12 }, { type: 'poly', pts: [] }, { type: 'poly', pts: [{ x: 0, y: 0 }] }, { type: 'poly', pts: [{ x: 0, y: 0 }, { x: 0, y: 0 }, { x: 0, y: 1 }] }, { type: 'poly', pts: [{ x: 0, y: 0 }, null] },
  { type: 'ellipse', mx: 0, my: 0, ratio: 1 }, { type: 'ellipse', mx: 1, my: 0, ratio: 0 }, { type: 'ellipse', mx: 1, my: 0, ratio: 0.5 }, { type: 'text', h: 0, s: 'a' }, { type: 'text', h: 1, s: ' ' }, { type: 'text', h: 1, s: 5 }, { type: 'text', h: '2', s: 'a' }, { type: 'text', h: 1, s: 'a' },
  { type: 'insert', sx: 0 }, { type: 'insert', sy: 0, sx: 1 }, { type: 'insert', sx: '0' }, { type: 'insert' }, { type: 'spline', fit: [1, 2] }, { type: 'spline', fit: [], ctrl: [1, 2, 3] }, { type: 'spline' }, { type: 'mleader', pts: [1] }, { type: 'mleader', pts: [1, 2] },
  { type: 'tolerance', s: '' }, { type: 'tolerance', s: 'x' }, { type: 'xline', dx: 0, dy: 0 }, { type: 'ray', dx: 1, dy: 0 }, { type: 'point' }];
const nb = [{ v: { a: 1, b: [1, 2, { c: 1e16 }] } }, { v: { s: 'x', acis: 1e30, data: [1e30] } }, { v: { id: 1e30, x: 2 } }, { v: { a: { b: { c: { d: { e: { f: { g: { h: 1e30 } } } } } } } } }, { v: { x: [[1e15], [1e15 + 1]] } }, { v: { x: -1e15 } }, { v: [1, NaN] }];
const bn = nb.map((c) => ({ v: cvt(c.v), r: A.badNumber ? A.badNumber(c.v, '', 0, true) : null }));
console.log(JSON.stringify({ cases: out, degenerate: deg.map((e) => ({ e, r: A.degenerate(e) })), D, badNumber: bn }));
