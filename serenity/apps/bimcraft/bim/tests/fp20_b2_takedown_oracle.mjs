// Node oracle for load-takedown-read.js (BimCraft 0.17.0): readTakedownSettings, setUseLoad, setWeight, setRoomUse, setRoomsUse,
// planFrameLoads, putOnFrame, writePut. Writes <out-dir>/fp20_b2_takedown_oracle.json.
//   node tests/fp20_b2_takedown_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, quiet, R, apply, END } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const T = await B.imp('load-takedown-read.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const base = B.fixtures.adoptFixture();
const oh = Number(/#(\d+)=IFCOWNERHISTORY/.exec(base)[1]);
const q = (s) => "'" + String(s).replace(/\\/g, '\\\\').replace(/'/g, "''") + "'";
let n = 700; const L = [];
const E = (s) => { L.push(`#${++n}=${s};`); return n; };
const guid = (k) => '0TakedownTst' + String(k).padStart(10, '0');
const space = (k, name) => E(`IFCSPACE('${guid(k)}',#${oh},${q(name)},$,$,$,$,$,.ELEMENT.,.INTERNAL.,$)`);
space(1, 'Room A'); space(2, 'Room B'); space(3, 'Room C');
const project = Number(/#(\d+)=IFCPROJECT\(/.exec(base)[1]);
const pset = (name, props) => { const ps = props.map(([k, v]) => E(`IFCPROPERTYSINGLEVALUE(${q(k)},$,IFCTEXT(${q(v)}),$)`)); const s = E(`IFCPROPERTYSET('${guid(50 + n)}',#${oh},${q(name)},$,(${ps.map((i) => '#' + i).join(',')}))`); return s; };
const withSettings = (props) => { const s = pset('CadCraft_Takedown', props); const r = E(`IFCRELDEFINESBYPROPERTIES('${guid(900 + n)}',#${oh},$,$,(#${project}),#${s})`); return r; };
const addTo = (text, lines) => text.replace('ENDSEC;\nEND-ISO', () => lines.join('\n') + '\nENDSEC;\nEND-ISO');
const mkText = (fn) => { const keep = L.length; const before = n; fn(); const lines = L.splice(keep); const t = addTo(base, [...L, ...lines]); n = before; return t; };
// the three rooms are in every text; the settings differ
const spaces = [...L]; L.length = 0; n = 700;
const texts = {};
const build = (name, fn) => { L.length = 0; n = 700; space(1, 'Room A'); space(2, 'Room B'); space(3, 'Room C'); if (fn) fn(); texts[name] = addTo(base, L.slice()); };
build('plain');
build('settings', () => withSettings([['Live', '{"office":2.5,"10":3,"2":"4","bad":-1,"big":1001,"":5," tab\\tkey ":7,"nan":"x","t":true,"nul":null,"arr":[3],"zero":0,"1000":1000,"office":9}'], ['Weights', '{"w1":1.5,"w2":"2e1"}'], ['Put', '[{"case":"D","load":{"type":"udl"}},{"x":1}]']]));
build('arrays', () => withSettings([['Live', '[1,2,"3"]'], ['Weights', '"str"'], ['Put', '{"a":1}']]));
build('garbage', () => withSettings([['Live', 'not json'], ['Weights', ''], ['Put', 'null']]));
const gA = guid(1), gB = guid(2), gC = guid(3);
// every element gets its number first (MW.492: the JS op wrapper numbers on its first change; the Rust writer has no numbering)
const NUM = await B.imp('element-numbers.js');
for (const name of Object.keys(texts)) { const ed = await B.load(texts[name]); const w = new B.ModelWriter(B.WebIFC, ed.api, ed.mid); quiet(() => w.run((x) => NUM.ensureNumbers(x))); texts[name] = new TextDecoder().decode(quiet(() => ed.save())); }
const reads = [];
for (const [name, t] of Object.entries(texts)) { const ed = await B.load(t); let r, th = null; try { r = clean(quiet(() => T.readTakedownSettings(new B.ModelWriter(B.WebIFC, ed.api, ed.mid)))); } catch (e) { th = String(e.message); } reads.push({ name, text: name, result: r ?? null, threw: th }); }
const ops = [];
const run = async (name, text, fn, meta = {}) => {
  const ed = await B.load(texts[text]), before = B.snap(ed.api, ed.mid), top = ed.api.GetMaxExpressID(ed.mid);
  let result = null, threw = null;
  try { const r = quiet(() => fn(ed)); result = { id: r.id, ids: r.ids, journal: { created: r.journal.created, before: [...(r.journal.before?.keys?.() ?? [])] } }; } catch (e) { threw = String(e.key ?? e.message); }
  const after = B.snap(ed.api, ed.mid), changed = {}, deleted = [];
  for (const [id, j] of after) if (before.get(id) !== j) changed[id] = id > top ? JSON.parse(j.replace(/"GlobalId":\{[^}]*\}/, '"GlobalId":"<guid>"')) : JSON.parse(j);
  for (const id of before.keys()) if (!after.has(id)) deleted.push(id);
  ops.push({ name, text, ...meta, result: clean(result), threw, changed, deleted: deleted.sort((a, b) => a - b) });
};
for (const t of ['plain', 'settings', 'arrays', 'garbage']) {
  for (const [use, v] of [['Office', 2.4], [' Lobby\n', 5], ['Office', null], ['office', 1001], ['x'.repeat(80), 3], ['Hall', NaN], ['Hall', Infinity], ['Store', 0], ['10', 4], ['2', 1], ['', 3], ['Tab\tbed', 2]]) await run(`setUseLoad-${t}-${JSON.stringify(use)}-${v}`, t, (ed) => T.setUseLoad(use, v)(ed), { kind: 'use', use, value: v });
  for (const [g, v] of [[gA, 3.5], ['W-1', null], ['w1', 7], ['w2', null], ['w9', -1]]) await run(`setWeight-${t}-${g}-${v}`, t, (ed) => T.setWeight(g, v)(ed), { kind: 'weight', guid: g, value: v });
  for (const [g, u] of [[gA, 'Office'], [gB, '  Corridor\u0001 '], ['nope', 'x'], [gC, 'y'.repeat(100)], [gA, '']]) await run(`setRoomUse-${t}-${g}-${u.length}`, t, (ed) => T.setRoomUse(g, u)(ed), { kind: 'room', guid: g, use: u });
  for (const [gs, u] of [[[gA, gB, gC], 'Bedroom'], [[gA], 'x'], [[], 'x'], [[gA, 'nope'], 'x'], [[gB, gB], 'Dup']]) await run(`setRoomsUse-${t}-${gs.join('_')}`, t, (ed) => T.setRoomsUse(gs, u)(ed), { kind: 'rooms', guids: gs, use: u });
}
const analysis = JSON.stringify({ cases: [{ id: 'D', name: 'Dead', kind: 'dead', selfWeight: 1, loads: [] }], combos: [] });
for (const t of ['plain', 'settings']) for (const [a, p] of [[analysis, [{ case: 'D', load: { type: 'udl', member: 'b1', dir: 'Z', w: -2.5 } }]], ['{}', []], [analysis, [{ case: 'L', load: { type: 'point', member: 'c1', dir: 'Z', P: -10, a: 3000 } }]]]) await run(`writePut-${t}-${a.length}-${p.length}`, t, (ed) => T.writePut(a, p)(ed), { kind: 'put', analysis: a, put: p });
// planFrameLoads
const supports = [{ id: 'b1', kind: 'beam', self: 1.2 }, { id: 'c1', kind: 'column', self: 0.5 }, { id: 'c2', kind: 'column', self: 0 }, { id: 'w1', kind: 'wall', self: 4 }, { id: 'b2', kind: 'beam' }, { id: 'c3', kind: 'column', self: 2 }, { id: 'b3', kind: 'beam', self: 0 }];
const results = new Map([['b1', { dead: 10.5, live: 4.2 }], ['c1', { dead: 12, live: 0.3 }], ['c2', { dead: 0.4, live: 0.4 }], ['w1', { dead: 100, live: 50 }], ['b2', { dead: 3.0004, live: 0 }], ['c3', { dead: 1, live: 8.123456789 }]]);
const lengths = new Map([['b1', 6000], ['c1', 3000], ['c2', 3000], ['w1', 4000], ['b2', 0], ['c3', 2800], ['b3', 5000]]);
const plans = [];
for (const fromTop of [[], ['c1'], ['c3', 'c2']]) { const r = T.planFrameLoads({ supports: results }, { input: { supports } }, lengths, new Set(fromTop)); plans.push({ fromTop, result: clean(r) }); }
const planned = clean(plans[1].result.loads);
const puts = [];
const names = { dead: 'Dead', live: 'Live' };
const an0 = { cases: [{ id: 'D', name: 'Dead', kind: 'dead', selfWeight: 1, loads: [{ type: 'udl', member: 'old', dir: 'Z', w: -1 }, { type: 'udl', member: 'keep', dir: 'Z', w: -3 }] }], x: 1 };
const an1 = { cases: [{ id: 'D', name: 'Dead', kind: 'dead', selfWeight: 1, loads: [] }, { id: 'LL', name: 'Live', kind: 'live', selfWeight: 0, loads: [{ type: 'point', member: 'c1', dir: 'Z', P: -9, a: 3000 }] }] };
for (const [an, prev] of [[an0, []], [an0, [{ case: 'D', load: { type: 'udl', member: 'old', dir: 'Z', w: -1 } }]], [an0, [{ case: 'Z', load: {} }]], [an1, [{ case: 'LL', load: { type: 'point', member: 'c1', dir: 'Z', P: -9, a: 3000 } }]], [{ cases: [] }, undefined], [an1, null]]) {
  let r, th = null; try { r = clean(T.putOnFrame(an, planned, prev, names)); } catch (e) { th = String(e.message); }
  puts.push({ analysis: an, previous: prev ?? null, result: r ?? null, threw: th });
}
{ let th = null; try { T.putOnFrame({ nocases: 1 }, planned, [], names); } catch (e) { th = String(e.message); } puts.push({ analysis: { nocases: 1 }, previous: [], result: null, threw: th }); }
const kpa = [[200, 2400], [0, 500], [150.5, 7850], [-3, 1]].map(([a, b]) => [a, b, 0]);
fs.writeFileSync(path.join(out, 'fp20_b2_takedown_oracle.json'), JSON.stringify({ texts, reads, ops, supports, results: [...results], lengths: [...lengths], plans, puts, planned, ids: { gA, gB, gC } }));
console.log('bytes', fs.statSync(path.join(out, 'fp20_b2_takedown_oracle.json')).size, 'ops', ops.length, 'threw', ops.filter((o) => o.threw).length, JSON.stringify([...new Set(ops.filter((o) => o.threw).map((o) => o.threw))]), JSON.stringify(reads.map((r) => [r.name, JSON.stringify(r.result).slice(0, 200), r.threw])));
