// Node oracle for export-record-lines.js (0.17.0): cleanLine, cleanRecord, trimDesigns, cleanDesigns.
//   node tests/oracle_js/export_record_lines.mjs <partcraft-0.17.0>/app > tests/data/export_record_lines_oracle.json
import { pathToFileURL } from "node:url";
import path from "node:path";
const appDir = path.resolve(process.argv[2] || ".");
const imp = (f) => import(pathToFileURL(path.join(appDir, f)).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === "number" && !Number.isFinite(x) ? (Number.isNaN(x) ? "NaN" : x > 0 ? "Inf" : "-Inf") : x === undefined ? null : x)));
const tryit = (f) => { try { return { r: jn(f()) }; } catch (e) { return { threw: String(e.message) }; } };
const E = await imp('export-record-lines.js');
const H = (c) => c.repeat(64), now = '2026-03-04T10:20:30.000Z';
const lines = [null, undefined, 0, 'x', [], {}, { kind: 'stl' }, { kind: 'stl', name: 'a.stl' }, { kind: 'stl', name: 'a.stl', at: now }, { kind: 'zip', name: 'a.stl', at: now }, { kind: 'step', name: 'a\u0001b\u001fc', at: '2026-03-04' }, { kind: '3mf', name: 'x'.repeat(250), at: now, bytes: 12, sha256: H('a'), partPrint: H('b') },
  { kind: 'obj', name: 'n', at: now, bytes: -1, sha256: H('A'), partPrint: 'abc' }, { kind: 'glb', name: 'n', at: now, bytes: 1.5, sha256: H('a') + '\n' }, { kind: 'glb', name: 'n', at: now, bytes: 9007199254740991 }, { kind: 'glb', name: 'n', at: now, bytes: 9007199254740992 }, { kind: 'glb', name: 'n', at: now, bytes: '5' },
  { kind: 'stl', name: 'n', at: 'not a date' }, { kind: 'stl', name: 'n', at: 'x'.repeat(41) }, { kind: 'stl', name: 'n', at: '2026-13-45' }, { kind: 'stl', name: 'n', at: '2026-03-04T10:20:30+02:00' }, { kind: 'stl', name: 'n', at: '2026-03-04T10:20Z' }, { kind: 'stl', name: 'n', at: '2026' }, { kind: 'stl', name: 'n', at: '2026-03' }, { kind: 'stl', name: 5, at: now }, { kind: 'stl', name: '', at: now }, { kind: 'stl', name: '\u0001', at: now }, { kind: 'stl', name: 'n', at: 5 }, { kind: 'stl', name: 'n', at: now, bytes: 0 }];
const out = { lines: lines.map((l) => ({ l: jn(l ?? null), undef: l === undefined, r: jn(E.cleanLine(l)) })), records: [], designs: [], trim: [], consts: { kinds: E.RECORD_KINDS, max: E.MAX_LINES, one: E.MAX_DESIGN_BYTES, all: E.MAX_DESIGNS_BYTES } };
const good = (i, k = 'a') => ({ kind: 'stl', name: 'f' + i + '.stl', at: new Date(Date.UTC(2026, 0, 1 + (i % 28), 0, i % 60)).toISOString(), bytes: i, sha256: H('c'), partPrint: k === null ? '' : k.repeat(64) });
const recs = [null, undefined, 'x', {}, [], [null, 1, 'x'], lines, [good(1), good(2, 'b'), null, good(3, 'c')], Array.from({ length: 250 }, (_, i) => good(i, 'abcdef'[i % 6])), Array.from({ length: 205 }, (_, i) => (i % 2 ? { kind: 'bad' } : good(i, 'abcdef'[i % 6])))];
for (const r of recs) out.records.push({ r: jn(r ?? null), undef: r === undefined, got: jn(E.cleanRecord(r)), n: E.cleanRecord(r).length });
const rec = [good(1, 'a'), good(2, 'b'), good(3, 'c'), good(4, 'd'), good(5, 'a'), good(6, ''.padEnd(1, '0'))];
const bigText = 'x'.repeat(E.MAX_DESIGN_BYTES + 1), okText = 'y'.repeat(100);
const designSets = [
  [undefined, rec], [null, rec], [[], rec], ['x', rec], [{}, rec], [{ ['a'.repeat(64)]: { text: okText, bytes: 5, at: now } }, rec], [{ ['a'.repeat(64)]: { text: okText, bytes: 500, at: 'bad' } }, rec],
  [{ ['a'.repeat(64)]: { text: bigText, bytes: 5, at: now }, ['b'.repeat(64)]: { text: bigText + 'z', bytes: 3e6 } }, rec], [{ ['a'.repeat(64)]: { too: 'large', bytes: 7, at: now }, ['b'.repeat(64)]: { too: 'dropped' }, ['c'.repeat(64)]: { too: 'other', bytes: 1 }, ['d'.repeat(64)]: { bytes: 1 } }, rec],
  [{ ['a'.repeat(64)]: [], ['b'.repeat(64)]: 5, ['c'.repeat(64)]: null, ['d'.repeat(64)]: 'x', ['0'.repeat(64)]: { text: okText } }, rec], [{ ['a'.repeat(64)]: { text: okText } }, null], [{ ['a'.repeat(64)]: { text: okText } }, []], [{ ['a'.repeat(64)]: { text: '', too: 'dropped', bytes: 3 } }, rec], [{ ['a'.repeat(64)]: { text: okText, bytes: 3.5 }, ['b'.repeat(64)]: { text: okText, bytes: -1 } }, rec],
];
// designs whose total is over the limit: the oldest lose their text
const heavy = {}, heavyRec = [];
for (let i = 0; i < 12; i++) { const k = 'abcdef0123456789'[i % 16].repeat(64); heavy[k] = { text: 'z'.repeat(1900000), bytes: 1900000, at: new Date(Date.UTC(2026, 0, 12 - i)).toISOString() }; heavyRec.push({ kind: 'stl', name: 'h' + i, at: now, partPrint: k }); }
designSets.push([heavy, heavyRec]);
for (const [v, r] of designSets) { const got = E.cleanDesigns(v, r); out.designs.push({ n: Object.keys(v && typeof v === 'object' ? v : {}).length, v: summarise(v), r: jn(r ?? null), undefOne: v === undefined, got: summarise(got), keys: Object.keys(got) }); }
function summarise(m) { if (!m || typeof m !== 'object' || Array.isArray(m)) return jn(m ?? null); return Object.fromEntries(Object.entries(m).map(([k, e]) => [k, e && typeof e === 'object' && !Array.isArray(e) ? { ...e, text: typeof e.text === 'string' ? { len: e.text.length, head: e.text.slice(0, 3) } : e.text } : e])); }
// trimDesigns on its own
for (const [name, map] of [['empty', {}], ['small', { a: { text: 'x', bytes: 10, at: now } }], ['mixed dates', { a: { text: 'x', bytes: 1.2e7, at: '2026-01-02T00:00:00Z' }, b: { text: 'x', bytes: 1.2e7, at: '2026-01-01T00:00:00Z' }, c: { text: 'x', bytes: 1e6, at: '2026-01-03T00:00:00Z' } }], ['no at', { a: { text: 'x', bytes: 1.2e7 }, b: { text: 'x', bytes: 1.2e7, at: 'bad' } }], ['no bytes', { a: { text: 'x', at: now }, b: { text: 'x', bytes: 5, at: now } }], ['no text', { a: { bytes: 3e7, at: now, too: 'large' } }], ['equal dates', { a: { text: 'x', bytes: 1.1e7, at: now }, b: { text: 'x', bytes: 1.1e7, at: now }, c: { text: 'x', bytes: 1.1e7, at: now } }]]) {
  const m = JSON.parse(JSON.stringify(map)); E.trimDesigns(m); out.trim.push({ name, map, got: jn(m), keys: Object.keys(m) });
}
console.log(JSON.stringify(out));
