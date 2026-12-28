// The Node oracle for cut-priority.js (BimCraft 0.17.0): the readers and the three write ops, on a file with walls and wall types.
// Writes <out-dir>/cut_priority_oracle.json.
//   node tests/cut_priority_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, quiet, R, apply, END } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const CP = await B.imp('cut-priority.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const base = B.fixtures.adoptFixture();
const idOf = (text, name) => Number(new RegExp('#(\\d+)=IFCWALL\\(\'[^\']*\',#\\d+,\'' + name + '\'').exec(text)[1]);
const oh = Number(/#(\d+)=IFCOWNERHISTORY/.exec(base)[1]);
const [wA, wB, wC] = ['W-A', 'W-B', 'W-C'].map((n) => idOf(base, n));
const typed = apply(base, [R(END, `#900=IFCWALLTYPE('0CutPriType00000000001',#${oh},'T1',$,$,$,$,$,$,.STANDARD.);\n#901=IFCWALLTYPE('0CutPriType00000000002',#${oh},'T2',$,$,$,$,$,$,.STANDARD.);\n#902=IFCRELDEFINESBYTYPE('0CutPriRel000000000001',#${oh},$,$,(#${wA},#${wB}),#900);\n#903=IFCRELDEFINESBYTYPE('0CutPriRel000000000002',#${oh},$,$,(#${wC}),#901);\n` + END)]);
const texts = { plain: base, typed };
const ops = [], reads = [];
const mk = async (name, from, steps) => { const ed = await B.load(texts[from]); for (const s of steps) quiet(() => s(ed)); texts[name] = new TextDecoder().decode(ed.save()); };
await mk('own', 'typed', [CP.setCutPriorityOp([wA, wB], 700), CP.setCutPriorityOp([wC], 15)]);
await mk('full', 'own', [CP.setTypePriorityOp(900, 320), CP.setCategoryOp({ wall: 650, roof: 999, column: 0 })]);
await mk('typesonly', 'typed', [CP.setTypePriorityOp(901, 40)]);
const asList = (m) => [...m.entries()];
for (const t of Object.keys(texts)) {
  reads.push(await B.readOp('readCategoryTable-' + t, texts[t], (w) => CP.readCategoryTable(w), { text: t }));
  reads.push(await B.readOp('readOwnPriorities-' + t, texts[t], (w) => asList(CP.readOwnPriorities(w)), { text: t }));
  reads.push(await B.readOp('typeOfMap-' + t, texts[t], (w) => asList(CP.typeOfMap(w)), { text: t }));
  for (const kb of [0, 100000]) reads.push(await B.readOp('readCutPriorities-' + t + '-' + kb, texts[t], (w) => CP.readCutPriorities(w, kb), { text: t, keyBase: kb }));
  for (const tid of [900, 901, wA]) reads.push(await B.readOp('readTypePriority-' + t + '-' + tid, texts[t], (w) => CP.readTypePriority(w, tid), { text: t, tid }));
}
// an editor change (`op(fn)(ed)` makes its own writer and journal): what it returned, threw and changed
const run = async (name, text, fn, meta) => {
  const ed = await B.load(texts[text]), before = B.snap(ed.api, ed.mid), top = ed.api.GetMaxExpressID(ed.mid);
  let result = null, threw = null;
  try { const r = quiet(() => fn(ed)); result = { id: r.id, ids: r.ids, journal: { created: r.journal.created, before: [...(r.journal.before?.keys?.() ?? [])] } }; } catch (e) { threw = String(e.message); }
  const after = B.snap(ed.api, ed.mid), changed = {}, deleted = [];
  for (const [id, j] of after) if (before.get(id) !== j) changed[id] = id > top ? JSON.parse(j.replace(/"GlobalId":\{[^}]*\}/, '"GlobalId":"<guid>"')) : JSON.parse(j);
  for (const id of before.keys()) if (!after.has(id)) deleted.push(id);
  return { name, text, ...meta, result: clean(result), threw, changed, deleted: deleted.sort((a, b) => a - b) };
};
for (const [t, list, n] of [['typed', [wA, wB], 700], ['typed', [wA], null], ['typed', [wC, wC, wA], 0], ['typed', [wA], 1000], ['typed', [wA], -1], ['typed', [wA], 12.5], ['typed', [wA], 999.4], ['own', [wA, wB, wC], 5], ['own', [wA], null], ['own', [], 5], ['own', [wB, wA], 300], ['typed', [wA], 0.4], ['typed', [wA], 999.6], ['typed', [], null]]) {
  const nn = n === undefined ? null : n;
  try { ops.push({ kind: 'own', ...(await run(`setCutPriority-${t}-${list.join('_')}-${n}`, t, (ed) => CP.setCutPriorityOp(list, n)(ed), { list, n: nn })) }); } catch (e) { ops.push({ kind: 'own', name: 'x', threw: String(e.message), list, n: nn, text: t, changed: {}, deleted: [] }); }
}
for (const [t, tid, n] of [['typed', 900, 300], ['typed', 900, null], ['typed', 901, 1000], ['typed', 901, 0], ['full', 900, 100], ['full', 900, null], ['own', 900, 50], ['typed', 900, 12.5], ['typed', 900, -2]]) {
  try { ops.push({ kind: 'type', ...(await run(`setTypePriority-${t}-${tid}-${n}`, t, (ed) => CP.setTypePriorityOp(tid, n)(ed), { tid, n })) }); } catch (e) { ops.push({ kind: 'type', name: 'x', threw: String(e.message), tid, n, text: t, changed: {}, deleted: [] }); }
}
for (const [t, table] of [['typed', { wall: 650, roof: 999, column: 0 }], ['typed', null], ['typed', { wall: 5000, beam: -1, floor: 12.5, finish: 0.4, other: 999.4 }], ['full', { wall: 100 }], ['full', {}], ['plain', { structuralFloor: 321 }]]) {
  ops.push({ kind: 'cat', ...(await run(`setCategory-${t}-${JSON.stringify(table)}`, t, (ed) => CP.setCategoryOp(table)(ed), { table })) });
}
fs.writeFileSync(path.join(out, 'cut_priority_oracle.json'), JSON.stringify({ texts, reads, ops, ids: { wA, wB, wC } }));
console.log('bytes', fs.statSync(path.join(out, 'cut_priority_oracle.json')).size, 'ops', ops.length, 'threw', ops.filter((o) => o.threw).length, JSON.stringify([...new Set(ops.filter((o) => o.threw).map((o) => o.threw))]));
console.log(JSON.stringify(reads.filter((r) => /full-0|own-0/.test(r.name)).map((r) => [r.name, JSON.stringify(r.result ?? r.threw).slice(0, 150)])));
