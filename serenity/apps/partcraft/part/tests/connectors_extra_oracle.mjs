// Node oracle for connectors.js (0.17.0): toWorld, align, cleanConnectors, resolveConnectors.
//   node tests/connectors_extra_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/connectors_extra_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const C = await import(url('connectors.js'));
const cases = [];
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : v }; } catch (e) { return { err: String(e && e.message) }; } };
const K = (op, args, fn) => { const a = JSON.parse(JSON.stringify(args ?? null, (k, v) => (v === undefined ? '@undef' : v))); cases.push({ op, args: a, out: run(fn) }); };
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const clone = (x) => JSON.parse(JSON.stringify(x));

const fr = (o, x, y, z) => ({ o, x, y, z });
const frames = [fr([1, 2, 3], [1, 0, 0], [0, 1, 0], [0, 0, 1]), fr([0, 0, 5], [0, 0, 1], [0, 1, 0], [-1, 0, 0]), fr([4, -2, 1], [0.6, 0.8, 0], [-0.8, 0.6, 0], [0, 0, 1]), fr([0, 0, 0], [0, 1, 0], [0, 0, 1], [1, 0, 0])];
const T = [{ R: [[1, 0, 0], [0, 1, 0], [0, 0, 1]], t: [0, 0, 0] }, { R: [[0, -1, 0], [1, 0, 0], [0, 0, 1]], t: [5, 6, 7] }, { R: [[0.36, 0.48, -0.8], [-0.8, 0.6, 0], [0.48, 0.64, 0.6]], t: [-1, 2, -3] }];
for (const f of frames) for (let k = 0; k < T.length; k++) K('toWorld', { f, T: T[k] }, () => J(C.toWorld(f, T[k])));
for (const fa of frames) for (const fb of frames) for (const opposed of [true, false]) K('align', { fa, fb, opposed }, () => J(C.align(fa, fb, opposed)));
for (const fa of frames) K('align.default', { fa, fb: frames[1] }, () => J(C.align(fa, frames[1])));

const place = { kind: 'face', o: [0, 0, 1], n: [0, 0, 1] };
const ref = { at: 'face', on: { name: 'f1.end', at: [5, 5, 10] } };
const raws = [
  undefined, null, 'x', {}, [], [null, 5, 'a', []],
  [{ id: 'c1', place }], [{ id: 'c1', place }, { id: 'c1', place }, { id: 'c2', place }], [{ id: 'x1', place }, { id: 'c1234567890', place }, { id: 'c', place }, { id: 'c0', place }, { id: 'c123456789', place }],
  [{ id: 'c1' }], [{ id: 'c1', place: null }], [{ id: 5, place }],
  [{ id: 'c1', name: '  A\u0001B\n', place, flip: true, turn: 30, offset: 2.5, kind: 'revolute', hidden: true, lost: true }],
  [{ id: 'c1', name: 'x'.repeat(120), place, flip: 1, turn: 0, offset: 0, kind: 'bogus', hidden: 'y', lost: 1 }],
  [{ id: 'c1', name: 5, place, turn: 40000, offset: 1e8 }], [{ id: 'c1', name: null, place, turn: NaN, offset: Infinity }], [{ id: 'c1', name: '', place }],
  [{ id: 'c1', place, ref }], [{ id: 'c1', place, ref: { at: 'round', on: { name: 'f2.hole', at: [7, 5, 5] }, face: 'f1.end' } }], [{ id: 'c1', place, ref: { at: 'edge', on: { faces: ['f1.end', 'f1.side:s'], at: [5, 0, 10] }, face: 'x'.repeat(401) } }],
  [{ id: 'c1', place, ref: { at: 'bogus', on: {} } }], [{ id: 'c1', place, ref: { at: 'vertex', on: null } }], [{ id: 'c1', place, ref: null }], [{ id: 'c1', place, ref: { at: 'face', on: { name: 5 } } }],
  [{ id: 'c1', place: { kind: 'face', o: [0, 0, 1], n: [0, 0, 0] } }], [{ id: 'c1', place: { kind: 'face', o: [0, 0], n: [0, 0, 1] } }], [{ id: 'c1', place: { kind: 'face', o: [0, 0, 1e8], n: [0, 0, 1] } }],
  [{ id: 'c1', place: { kind: 'axis', o: [0, 0, 1], d: [1, 0, 0], extra: 1 } }], [{ id: 'c1', place: { kind: 'axis', o: [0, 0, 1], d: [0, 0, 0] } }],
  [{ id: 'c1', place: { kind: 'vertex', p: [1, 2, 3] } }], [{ id: 'c1', place: { kind: 'vertex', p: [1, 2, 3], z: [0, 1, 0] } }], [{ id: 'c1', place: { kind: 'vertex', p: [1, 2, 3], z: [0, 0, 0] } }], [{ id: 'c1', place: { kind: 'vertex', p: [1, 2] } }],
  [{ id: 'c1', place: { kind: 'edge', a: [0, 0, 0], b: [1, 0, 0] } }], [{ id: 'c1', place: { kind: 'edge', a: [0, 0, 0], b: [0, 0, 0] } }], [{ id: 'c1', place: { kind: 'edge', a: [0, 0, 0], b: [0, 0, 0], n: [0, 1, 0] } }], [{ id: 'c1', place: { kind: 'edge', a: [0, 0, 0], b: [1, 0, 0], n: [0, 0, 0] } }], [{ id: 'c1', place: { kind: 'edge', a: [0, 0, 0] } }],
  [{ id: 'c1', place: { kind: 'typed', origin: [1, 2, 3], angles: [10, 20] } }], [{ id: 'c1', place: { kind: 'typed', origin: [1, 2, 3] } }], [{ id: 'c1', place: { kind: 'typed', origin: [1, 2, 3], angles: [1e9, 'x'] } }], [{ id: 'c1', place: { kind: 'typed', origin: [1, 2, 3], angles: 5 } }], [{ id: 'c1', place: { kind: 'typed', origin: 'x' } }], [{ id: 'c1', place: { kind: 'other' } }],
  Array.from({ length: 520 }, (_, k) => ({ id: 'c' + (k + 1), place })),
];
raws.forEach((raw, i) => K('cleanConnectors', { i, raw: raw === undefined ? '@undef' : (raw && raw.length > 100 ? { count: raw.length } : raw) }, () => J(C.cleanConnectors(raw))));

const face = (name, at, n, o) => ({ name, type: 'plane', at, n, area: 100, ...(o || {}) });
const regen = (shift = 0) => ({
  exact: true, faces: [face('f1.end', [5, 5, 10 + shift], [0, 0, 1]), face('f1.start', [5, 5, 0], [0, 0, -1]), face('f1.side:s', [5, 0, 5], [0, -1, 0]), { name: 'f2.hole', type: 'cylinder', at: [7, 5, 5], axis: { o: [5, 5, 0], d: [0, 0, 1] }, r: 2, area: 12 }],
  edges: [{ type: 'line', faces: ['f1.end', 'f1.side:s'], at: [5, 0, 10 + shift], a: [0, 0, 10 + shift], b: [10, 0, 10 + shift], len: 10 }, { type: 'circle', faces: ['f1.end', 'f2.hole'], at: [7, 5, 10 + shift], a: [7, 5, 10 + shift], b: [7, 5, 10 + shift], len: 12, circ: { c: [5, 5, 10 + shift], n: [0, 0, 1], r: 2 } }, { type: 'line', faces: ['f1.start', 'f1.side:s'], at: [5, 0, 0], a: [0, 0, 0], b: [10, 0, 0], len: 10 }],
  vertices: [], stats: { bbox: { min: [0, 0, 0], max: [10, 10, 10] } },
});
const mkPart = () => ({ connectors: [
  { id: 'c1', name: 'A', place, ref },
  { id: 'c2', name: 'B', place: { kind: 'axis', o: [5, 5, 5], d: [0, 0, 1] }, ref: { at: 'round', on: { name: 'f2.hole', at: [7, 5, 5] } } },
  { id: 'c3', name: 'C', place: { kind: 'edge', a: [0, 0, 10], b: [10, 0, 10] }, ref: { at: 'edge', on: { faces: ['f1.end', 'f1.side:s'], at: [5, 0, 10] }, face: 'f1.end' } },
  { id: 'c4', name: 'D', place: { kind: 'axis', o: [5, 5, 10], d: [0, 0, 1] }, ref: { at: 'edge', on: { faces: ['f1.end', 'f2.hole'], at: [7, 5, 10] } } },
  { id: 'c5', name: 'E', place, ref: { at: 'face', on: { name: 'gone', at: [1, 1, 1] } } },
  { id: 'c6', name: 'F', place },
  { id: 'c7', name: 'G', place, lost: true, ref },
] });
for (const [name, rg] of [['same', regen(0)], ['moved', regen(3)], ['nofaces', { faces: [], edges: [] }], ['null', null], ['undef', undefined], ['empty', {}]]) {
  K('resolveConnectors', { name, regen: rg === undefined ? '@undef' : rg, part: mkPart() }, () => { const part = mkPart(); const n = C.resolveConnectors(part, rg); const again = C.resolveConnectors(part, rg); return J({ n, again, part }); });
}
K('resolveConnectors.none', {}, () => [C.resolveConnectors({}, regen(0)), C.resolveConnectors({ connectors: [] }, regen(0))]);
process.stdout.write(JSON.stringify(cases));
