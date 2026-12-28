// The Node oracle for wall-stack.js (the rules) and the file-writing parts of wall-stack-model.js (BimCraft 0.17.0): cleanStackType, stepOffsets,
// stepBands, stepFor, offsetLine, crossing, joinStacks, stepsMeet, the stack types and marks in the file, markStacksIn, saveStackTypeIn,
// deleteStackTypeIn, unstackIn, retypeStackIn, wholeStackGuids. Writes tests/data/wall_stack_oracle.json.
//   node tests/wall_stack_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, quiet } from './wall_e_common.mjs';
const B = await boot(process.argv[3]);
const { imp, load, ModelWriter, fixtures } = B;
const { adoptFixture, GUID } = fixtures;
const S = await imp('wall-stack.js'), M = await imp('wall-stack-model.js'), MW = await imp('model-walls.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const tryit = (fn) => { try { return { ok: clean(quiet(fn)) }; } catch (e) { return { threw: String(e.message) }; } };
let seed = 11; const rnd = () => { seed = (seed * 1664525 + 1013904223) >>> 0; return seed / 4294967296; };
const pick = (xs) => xs[Math.floor(rnd() * xs.length)];
const cases = { clean: [], offsets: [], bands: [], stepFor: [], offsetLine: [], crossing: [], join: [], meet: [] };
// cleanStackType
const st = (id, name, steps, align) => ({ id, name, ...(align === undefined ? {} : { align }), steps });
const step = (typeKey, height) => ({ typeKey, height });
const inputs = [
  st('a', 'Basement', [step('ext-2x6', 1200), step('ext-2x4', null)], 'exterior'), st('a', '  Two   words\t here ', [step(' k ', '1200'), step('m', '')]), st('a', 'x'.repeat(80), [step('k', 10), step('m', 1e6)], 'interior'),
  st('', 'n', [step('k', 10), step('m', null)]), st('a', '', [step('k', 10), step('m', null)]), st('a', 'n', [step('k', 10)]), st('a', 'n', Array.from({ length: 13 }, () => step('k', 100))), st('a', 'n', Array.from({ length: 12 }, (_, i) => step('k', i < 11 ? 100 : null))),
  st('a', 'n', [step('k', null), step('m', null)]), st('a', 'n', [step('k', 9.99), step('m', null)]), st('a', 'n', [step('k', 1e6 + 1), step('m', null)]), st('a', 'n', [step('k', 'abc'), step('m', null)]), st('a', 'n', [step('', 100), step('m', null)]),
  st('a', 'n', [step('k', 100), step('m', 500)]), st('a', 'n', [step('k', 100), null]), st('a', 'n', [null, step('m', 1)]), st('a', 'n', [step('k', 100), { typeKey: 5, height: [] }]), st(7, 'n', [step('k', 100), step('m', null)], 'sideways'), st('a', 'n', [step('k', 100), step('m', null)], 'center'),
  st('a', 12345, [step('k', 100), step('m', null)]), st('a', null, [step('k', 100), step('m', null)]), st(' id ', 'n\u00a0\u00a0n\u2003m', [step('k', 100), step('m', null)]), st('a', 'n', 'notarray'), null, 5, [], { id: 'a' }, st('a', 'n', [step('k', 100), step('m', null)], 'interior'),
  st('a', 'n', [step('k', true), step('m', null)]), st('a', 'n', [step('k', [50]), step('m', null)]), st('a', 'n', [step('k', ' 120 '), step('m', null)]),
];
for (const i of inputs) cases.clean.push({ input: i, out: tryit(() => S.cleanStackType(i)) });
for (const al of ['center', 'exterior', 'interior', 'x']) for (const ext of ['left', 'right', undefined]) for (const th of [[200, 100, 300], [200], [], [150.5, 150.5, 99.9], [200, NaN]]) cases.offsets.push({ align: al, ext: ext ?? null, thick: th.map((x) => (Number.isNaN(x) ? '$NaN' : x)), out: tryit(() => S.stepOffsets(al, th, ext)) });
for (const hs of [[1200, null], [1200, 800, null], [null, null], [5, null], [3000, 10], [3000, 9.5], [100, 100, 100], [], [1200, 1300, null]]) for (const [offset, total] of [[0, 0], [0, 2700], [100, 2700], [0, 1250], [0, 1200], [500, 1209.99], [0, 1209.9999999]]) cases.bands.push({ heights: hs, offset, total, out: tryit(() => S.stepBands(hs.map((height) => ({ height })), { offset, total })) });
for (const hs of [[1200, 800, 700], [1200], [], [10, 10]]) for (const [sill, h] of [[0, 900], [1100, 900], [1199.6, 1], [1200.4, 100], [-0.5, 100], [-0.6, 100], [2000, 700], [0, 2700], [0, 2701], [1800, 900], [3000, 1], [1199.5, 0.5], [0.2, 1200.3]]) cases.stepFor.push({ heights: hs, sill, height: h, out: tryit(() => S.stepFor(hs, sill, h)) });
for (const [a, b] of [[[0, 0], [5000, 0]], [[0, 0], [0, 3000]], [[100, 100], [4000, 2500]], [[0, 0], [0, 0]], [[1, 1], [1, 1.0001]]]) for (const bulge of [0, 0.2, -0.3, undefined, NaN]) for (const off of [0, 50, -75, NaN, undefined]) cases.offsetLine.push({ a, b, bulge: bulge === undefined ? null : Number.isNaN(bulge) ? '$NaN' : bulge, off: off === undefined ? null : Number.isNaN(off) ? '$NaN' : off, out: tryit(() => S.offsetLine(a, b, bulge, off)) });
const L = (a, b) => ({ a, b });
for (const [p, q] of [[L([0, 0], [10, 0]), L([5, -5], [5, 5])], [L([0, 0], [10, 0]), L([0, 1], [10, 1])], [L([0, 0], [10, 10]), L([0, 10], [10, 0])], [L([0, 0], [0, 0]), L([0, 1], [1, 1])], [L([0, 0], [1e-6, 0]), L([0, 0], [0, 1e-6])], [L([1, 1], [4, 5]), L([2, 9], [8, 3])]]) cases.crossing.push({ p, q, out: tryit(() => S.crossing(p, q)) });
// joinStacks: random layouts of straight and curved stacks
const mkStack = (storey, a, b, bulge, t, n, step) => {
  const base = { a, b, t, bulge };
  const thick = Array.from({ length: n }, (_, k) => t - k * 20);
  const offs = S.stepOffsets('exterior', thick);
  const lines = offs.map((o) => S.offsetLine(a, b, bulge, o));
  return { storey, base, lines, thick };
};
const dump = (stacks) => stacks.map((s) => ({ storey: s.storey, base: s.base, lines: s.lines, thick: s.thick }));
const layouts = [
  [[0, [0, 0], [5000, 0], 0], [0, [5000, 0], [5000, 4000], 0]],
  [[0, [0, 0], [5000, 0], 0], [0, [5000, 0], [5000, 4000], 0], [0, [5000, 0], [8000, 0], 0]],
  [[0, [0, 0], [5000, 0], 0], [0, [2500, 0], [2500, 4000], 0]],
  [[0, [0, 0], [5000, 0], 0], [0, [2500, 100], [2500, 4000], 0]],
  [[0, [0, 0], [5000, 0], 0], [0, [2500, 150], [2500, 4000], 0]],
  [[0, [0, 0], [5000, 0], 0], [1, [5000, 0], [5000, 4000], 0]],
  [[0, [0, 0], [5000, 0], 0.3], [0, [5000, 0], [5000, 4000], 0]],
  [[0, [0, 0], [5000, 0], 0], [0, [5000, 0.5], [5000, 4000], 0], [0, [0, 0.4], [0, 4000], 0]],
  [[0, [0, 0], [5000, 0], 0], [0, [0, 0], [5000, 0], 0]],
  [[0, [0, 0], [5000, 0], 0], [0, [5000, 0], [10000, 0], 0]],
  [[0, [0, 0], [5000, 0], 0], [0, [0, 0], [0, 4000], 0], [0, [0, 0], [-3000, -1000], 0]],
  [[null, [0, 0], [5000, 0], 0], [null, [5000, 0], [5000, 4000], 0]],
];
for (const lay of layouts) for (const n of [2, 3]) for (const tol of [1, 200]) {
  const stacks = lay.map(([s, a, b, bu], i) => mkStack(s, a, b, bu, 200 + 10 * (i % 3), n));
  const input = dump(stacks);
  cases.join.push({ stacks: input, tol, out: tryit(() => dump(S.joinStacks(stacks, tol))) });
}
for (const a of [undefined, 0, 1, 2, 3]) for (const b of [undefined, 0, 1, 2, 3]) cases.meet.push({ a: a ?? null, b: b ?? null, out: S.stepsMeet({ joinOff: { step: a } }, { joinOff: { step: b } }) });

// the file
const A = await imp('wall-adopt.js');
const G = (n) => GUID(n === 99 ? 99 : n + 20);   // the tops fixture's walls 21, 22, 23 (adopted below) and 24
const base = await (async () => {
  const ed = await load(adoptFixture({ tops: true })), w = new ModelWriter(B.WebIFC, ed.api, ed.mid);
  quiet(() => w.run((w) => A.adoptWallsIn(w, [GUID(21), GUID(22), GUID(23)], { allowNone: true })));
  return new TextDecoder().decode(ed.save());
})();
const stk = async (mut) => { const ed = await load(base), w = new ModelWriter(B.WebIFC, ed.api, ed.mid); quiet(() => w.run((w) => mut(w))); return new TextDecoder().decode(ed.save()); };
const idOf = (w, n) => w.byGuid(G(n));
const T1 = st('T1', 'Basement', [step('ext-2x6', 1200), step('ext-2x4', null)], 'exterior'), T2 = st('T2', 'Garage', [step('ext-2x4', 900), step('ext-2x6', 900), step('ext-2x4', null)], 'center');
const texts = { base };
texts.typed = await stk((w) => M.writeStackTypes(w, [T1, T2]));
texts.stacked = await stk((w) => { M.writeStackTypes(w, [T1, T2]); M.writeMark(w, idOf(w, 1), { id: 'S1', type: 'T1', k: 0, n: 2 }); M.writeMark(w, idOf(w, 2), { id: 'S1', type: 'T1', k: 1, n: 2 }); M.writeMark(w, idOf(w, 3), { id: 'S2', type: 'T2', k: 0, n: 3 }); });
texts.whole3 = await stk((w) => { M.writeStackTypes(w, [T1, T2]); for (const [n, k] of [[1, 0], [2, 1], [3, 2]]) M.writeMark(w, idOf(w, n), { id: 'S3', type: 'T2', k, n: 3 }); });
texts.dupK = await stk((w) => { M.writeStackTypes(w, [T1, T2]); for (const n of [1, 2]) M.writeMark(w, idOf(w, n), { id: 'S4', type: 'T1', k: 0, n: 2 }); });
texts.mixedType = await stk((w) => { M.writeStackTypes(w, [T1, T2]); M.writeMark(w, idOf(w, 1), { id: 'S5', type: 'T1', k: 0, n: 2 }); M.writeMark(w, idOf(w, 2), { id: 'S5', type: 'T2', k: 1, n: 2 }); });
texts.junk = await stk((w) => { const pid = w.ids?.('IFCPROJECT')?.[0] ?? B.ids?.(w); w.upsertPset(w.api.GetLineIDsWithType(w.mid, 103090709).get(0), 'CadCraft_WallStackTypes', [['Types', 'IFCTEXT', JSON.stringify({ version: 1, types: [T1, T1, { id: 'bad' }, T2, null, 5, { ...T2, id: 'T3', name: ' Third ' }] })]]); });
texts.junk2 = await stk((w) => { w.upsertPset(w.api.GetLineIDsWithType(w.mid, 103090709).get(0), 'CadCraft_WallStackTypes', [['Types', 'IFCTEXT', '{not json']]); });
const ops = [], reads = [];
const R = async (name, text, fn, meta = {}) => ops.push(await B.runOp(name, texts[text], fn, { text, ...meta }));
for (const t of ['base', 'typed', 'stacked', 'junk', 'junk2']) reads.push(await B.readOp('readStackTypes-' + t, texts[t], (w) => M.readStackTypes(w), { text: t }));
await R('writeStackTypes-1', 'base', (w) => M.writeStackTypes(w, [T1]), { types: [T1] });
await R('writeStackTypes-2', 'typed', (w) => M.writeStackTypes(w, [T2, T1]), { types: [T2, T1] });
await R('writeStackTypes-none', 'typed', (w) => M.writeStackTypes(w, []), { types: [] });
const many = Array.from({ length: 101 }, (_, i) => st('i' + i, 'n' + i, [step('ext-2x4', 100), step('ext-2x6', null)], 'center'));
await R('writeStackTypes-many', 'base', (w) => M.writeStackTypes(w, many.slice(0, 101)), { types: many });
await R('writeStackTypes-100', 'base', (w) => M.writeStackTypes(w, many.slice(0, 100)), { types: many.slice(0, 100) });
await R('addStackTypes-new', 'typed', (w) => M.addStackTypes(w, [st('N', 'New one', [step('old', 100), step('ext-2x4', null)]), T1]), { raw: [st('N', 'New one', [step('old', 100), step('ext-2x4', null)]), T1], map: {} });
await R('addStackTypes-mapped', 'typed', (w) => M.addStackTypes(w, [st('N', 'New one', [step('old', 100), step('ext-2x4', null)]), { id: 'bad' }], new Map([['old', 'ext-2x6']])), { raw: [st('N', 'New one', [step('old', 100), step('ext-2x4', null)]), { id: 'bad' }], map: { old: 'ext-2x6' } });
await R('addStackTypes-same', 'typed', (w) => M.addStackTypes(w, [T1, T2]), { raw: [T1, T2], map: {} });
await R('addStackTypes-empty', 'typed', (w) => M.addStackTypes(w, []), { raw: [], map: {} });
await R('addStackTypes-from-none', 'base', (w) => M.addStackTypes(w, [T1]), { raw: [T1], map: {} });
await R('writeMark', 'typed', (w) => M.writeMark(w, idOf(w, 1), { id: 'X', type: 'T1', k: 1, n: 2 }), { guid: G(1) });
await R('writeMark-twice', 'typed', (w) => { M.writeMark(w, idOf(w, 1), { id: 'X', type: 'T1', k: 1, n: 2 }); M.writeMark(w, idOf(w, 1), { id: 'Y', type: 'T2', k: 0, n: 3 }); }, { guid: G(1) });
for (const [t, gs, ty] of [['typed', [1, 2], 'T1'], ['typed', [1, 2, 99], 'T2'], ['typed', [3], 'nope'], ['base', [1], 'T1'], ['stacked', [1], 'T2']]) await R(`markStacksIn-${t}-${gs.join('.')}-${ty}`, t, (w) => M.markStacksIn(w, gs.map((n) => G(n)), ty), { guids: gs.map((n) => G(n)), typeId: ty });
const saves = [
  ['new', 'typed', st('N1', 'Cellar', [step('ext-2x4', 800), step('ext-2x6', null)])], ['replace', 'typed', { ...T1, name: 'Basement renamed' }], ['same-name-other-id', 'typed', st('N2', 'basement', [step('ext-2x4', 800), step('ext-2x6', null)])], ['own-name', 'typed', { ...T1, align: 'interior' }],
  ['bad', 'typed', st('N3', '', [step('ext-2x4', 800), step('ext-2x6', null)])], ['walltype', 'typed', st('N4', 'Mystery', [step('no-such-type', 800), step('ext-2x6', null)])], ['no-project-types', 'base', st('N5', 'First', [step('ext-2x4', 800), step('ext-2x6', null)])],
  ['at-mm', 'typed', st('N6', 'Odd', [step('ext-2x4@250', 800), step('ext-2x6', null)])], ['junk', 'junk', st('N7', 'After junk', [step('ext-2x4', 800), step('ext-2x6', null)])],
];
for (const [n, t, input] of saves) await R('saveStackTypeIn-' + n, t, (w) => M.saveStackTypeIn(w, input), { input });
for (const [t, id] of [['stacked', 'T1'], ['stacked', 'T2'], ['typed', 'T1'], ['typed', 'nope'], ['junk', 'T2'], ['whole3', 'T2'], ['dupK', 'T1']]) await R(`deleteStackTypeIn-${t}-${id}`, t, (w) => M.deleteStackTypeIn(w, id), { id });
for (const [t, gs] of [['stacked', [1]], ['stacked', [2]], ['stacked', [1, 2]], ['stacked', [3]], ['stacked', [4]], ['whole3', [2]], ['whole3', [3, 99]], ['typed', [1]], ['dupK', [1]]]) await R(`unstackIn-${t}-${gs.join('.')}`, t, (w) => { const r = M.unstackIn(w, gs.map((n) => G(n))); return { storeys: [...r.storeys], ids: r.ids }; }, { guids: gs.map((n) => G(n)) });
for (const [t, gs, ty] of [['stacked', [1], 'T2'], ['whole3', [1, 3], 'T1'], ['stacked', [1], 'nope'], ['stacked', [4], 'T1'], ['stacked', [3], 'T1'], ['typed', [1], 'T1']]) await R(`retypeStackIn-${t}-${gs.join('.')}-${ty}`, t, (w) => M.retypeStackIn(w, gs.map((n) => G(n)), ty), { guids: gs.map((n) => G(n)), typeId: ty });
const wholes = [];
for (const t of ['base', 'stacked', 'whole3', 'dupK', 'mixedType']) for (const gs of [[1], [2], [3], [1, 3], [4], [], [1, 2, 3], [99, 2]]) wholes.push(await B.readOp('whole-' + t, texts[t], (w) => M.wholeStackGuids(MW.readWalls(w), gs.map((n) => G(n))), { text: t, guids: gs.map((n) => G(n)) }));
fs.writeFileSync(path.join(out, 'wall_stack_oracle.json'), JSON.stringify({ texts, cases, ops, reads, wholes }));
console.log('bytes', fs.statSync(path.join(out, 'wall_stack_oracle.json')).size, Object.entries(cases).map(([k, v]) => k + ':' + v.length + '/' + v.filter((c) => c.out?.threw).length).join(' '));
console.log('ops', ops.length, 'threw', ops.filter((o) => o.threw).length, JSON.stringify([...new Set(ops.filter((o) => o.threw).map((o) => o.threw))]));
console.log('clean ok', cases.clean.filter((c) => c.out.ok).length, 'reads', JSON.stringify(reads.map((r) => (r.result ?? []).length)), 'wholes', JSON.stringify(wholes.map((r) => r.result?.length)));
