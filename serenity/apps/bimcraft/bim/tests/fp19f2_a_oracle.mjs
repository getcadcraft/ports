// The Node oracle for ifc-4d.js, family-recipe.js and cost5d.js (BimCraft 0.17.0): runs the JavaScript on chosen (and
// hostile) inputs and writes tests/data/fp19f2_a_oracle.json.
//   node tests/fp19f2_a_oracle.mjs <out-file> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const D4 = await imp('ifc-4d.js'), FR = await imp('family-recipe.js'), C5 = await imp('cost5d.js'), SR = await imp('schedule-resources.js');
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const cases = [];
const REG = new Map(), FIX = {};
class Rep { constructor(ch, n) { this.ch = ch; this.n = n; } }
const TXT = {};
const argOut = (a) => { if (a instanceof Rep) return { $rep: [a.ch, a.n] }; if (a !== null && typeof a === 'object' && REG.has(a)) return { $fx: REG.get(a) }; if (typeof a === 'string' && a.length > 300) { const k = 't' + Object.keys(TXT).length; const hit = Object.entries(TXT).find(([, v]) => v === a); if (hit) return { $txt: hit[0] }; TXT[k] = a; return { $txt: k }; } return clean(a); };
const reg = (name, obj) => { REG.set(obj, name); FIX[name] = obj; return obj; };
const add = (fn, args, f) => { let out; try { out = clean(f(...args.map((a) => (a instanceof Rep ? a.ch.repeat(a.n) : a === undefined ? undefined : JSON.parse(JSON.stringify(a)))))); } catch (e) { out = { $throws: true }; } cases.push({ fn, args: args.map(argOut), out }); };
const pairs = (m) => [...m.entries()];

// ---------------------------------------------------------------- ifc-4d
for (const s of ['2026-11-02', '2024-02-29', '2023-02-29', '2026-02-30', ' 2026-01-05 ', '1969-12-31', '1970-01-01', '9999-12-31', '0050-01-01', '0099-12-31', '0100-03-01', '2026-1-5', '2026/01/05', '', 'x', '2026-13-01', '2026-00-10', '2026-04-31', '2100-02-29', '2000-02-29', '1900-02-29', '2026-11-02T00:00', null, 20260101]) add('parseDay', [s], D4.parseDay);
for (const d of [0, 1, -1, 20000, 20759, 2932896, -719528, -719529, 100000000, 100000001, 1e9, 0.5, -0.5, 18262.9]) add('dayText', [d], D4.dayText);
add('dayText', [null], D4.dayText);
const CSVS = ['', 'a,b,c\n1,2,3', 'a,b\r\n"x,1","y""z"\r\n\r\n\r\n3,4', 'a;b;c\n1;2;3', 'a;b,c,d\n1', '\uFEFFTask,Start\nx,y', 'a,"multi\nline",c\nq,w,e', 'a,b\n,\n  ,  \nz,', '"unterminated,1\n2', 'a,b\r\rc,d', 'x'];
for (const t of CSVS) add('csvRows', [t], D4.csvRows);
add('csvRowsBig', [20100], (n) => { const t = 'a,b\n' + Array.from({ length: n }, (_, i) => i + ',x').join('\n'); const r = D4.csvRows(t); return { n: r.length, last: r[r.length - 1], first: r[0] }; });
const TASKS_CSV = [
  'Task,Start,Finish,Field,Value\nLevel 1 walls,2026-11-02,2026-11-20,Storey,Level 1\nLevel 1 walls,2026-11-02,2026-11-20,Class,IfcSlab\nRoof,2026-11-21,2026-12-04,Class,IfcRoof\n',
  'Task,Start,Finish,Field,Value,Stage,Package\nA,2026-01-05,2026-01-09,Storey,L1,Shell,Walls\nB,2026-01-12,2026-01-16,Storey,L2,Shell,Walls\nC,2026-02-02,2026-02-06,Storey,L3,Fit-out,Joinery\nD,2026-01-01,2026-01-01,Name,x,,Ext\nE,2026-03-01,2026-03-02,Name,y,Fit-out,\n',
  'Task;Start;Finish;Field;Value\nOne;2026-05-01;2026-05-05;Class;IfcWall\nOne;2026-05-02;2026-05-05;Class;IfcSlab\nTwo;2026-05-09;2026-05-01;Class;IfcWall\nThree;05/01/2026;2026-05-05;Class;IfcWall\n;2026-05-01;2026-05-05;a;b\nFour;2026-05-01;2026-05-05;Class;\nFive;2026-05-01;2026-05-05;;x\n',
  'Task,Start,Finish,Field,Value,Stage,Package,Resources\nA,2026-01-05,2026-01-09,Storey,L1,S1,P1,Carpenters:2|Crane\nA,2026-01-05,2026-01-09,Name,x,S2,,\nB,2026-01-05,2026-01-09,Storey,L2,S1,P1,"Crane: 3;Crane:2;bad:x;:4"\nC,2026-01-05,2026-01-09,Storey,L2,,P2,Welders:0\n',
  'Task,Start\nA,2026-01-05', '', 'Task,Start,Finish,Field,Value', 'name,start date,end date,property,value\nx,2026-06-01,2026-06-02,tag,t1\n', 'Task,Start,Finish,Field,Value\nzz,2026-06-01,2026-06-02,tag,t1\nAA,2026-06-01,2026-06-02,tag,t1\nb,2026-06-01,2026-06-02,tag,t1\n',
];
for (const t of TASKS_CSV) add('parseTasks', [t], D4.parseTasks);
for (const c of ['Carpenters:2|Crane:1', 'Carpenters', ' a : 2 ; b ', 'a:0', 'a:1000001', 'a:1000000', ':3', 'a:', 'a:b', 'a:1:2', 'a|a:2|A:3', '', null, undefined, 'x'.repeat(100) + ':2', 'a b : 07', ';;|', '  :  ']) add('parseNeeds', [c], SR.parseNeeds);
add('needsText', [[{ name: 'a', n: 2 }, { name: 'b', n: 1 }]], SR.needsText); add('needsText', [null], SR.needsText);
const IX = { keyBase: 1000, fields: [{ id: 'f1', group: 'Pset_Wall', label: 'FireRating' }, { id: 'f2', group: '', label: 'Plain' }, { id: 'Name', group: '', label: 'Name' }, { id: 'f3', group: 'Qto', label: 'Net Volume' }],
  values: { storey: [[1, 'Level 1'], [2, 'level 1 '], [3, 'Level 2']], cls: [[1, 'IFCWALL'], [4, 'IfcSlab'], [5, 'IFCROOF']], name: [[1, 'W1'], [2, 'W2'], [9, 'x']], f1: [[1, '2h'], [2, 2], [3, '2H']], tag: [[7, 't1'], [8, 'T1']], guid: [[2, 'abc']], f3: [[1, 5], [2, '5']] } };
const mkIx = (x) => ({ keyBase: x.keyBase, fields: x.fields, values: (fid) => (x.values[fid] || []) });
for (const n of ['Class', ' cls ', 'STOREY', 'Name', 'GlobalId', 'guid', 'Object Type', 'objtype', 'Long name', 'LONGNAME', 'Predefined Type', 'predefined', 'f1', 'F1', 'Pset_Wall.FireRating', 'pset_wall.firerating', 'Plain', '.Plain', 'Qto.Net Volume', 'nothing', '', 'Material', 'Tag', 'Type']) add('fieldId', [IX, n], (x, nm) => D4.fieldId(mkIx(x), nm));
const parsedTasks = (t) => D4.parseTasks(t).tasks;
const TS = [
  [{ name: 'T1', start: 10, finish: 14, stage: 'S', package: 'P', rows: [{ field: 'Storey', value: 'level 1', line: 2 }, { field: 'Class', value: 'IfcSlab', line: 3 }] }, { name: 'T2', start: 12, finish: 20, stage: '', package: '', rows: [{ field: 'Pset_Wall.FireRating', value: '2H', line: 4 }, { field: 'Nope', value: 'x', line: 5 }, { field: 'Class', value: 'IfcPipe', line: 6 }] }],
  [{ name: 'T3', start: 1, finish: 2, stage: '', package: '', rows: [{ field: 'tag', value: 'T1', line: 2 }, { field: 'f3', value: '5', line: 3 }, { field: 'globalid', value: 'ABC', line: 4 }] }, { name: 'empty', start: 3, finish: 3, stage: '', package: '', rows: [] }],
];
for (const ts of TS) add('matchTasks', [IX, ts], (x, t) => D4.matchTasks(mkIx(x), t));
const MATCHED = [
  { name: 'A', start: 10, finish: 14, stage: 'S1', package: 'P1', keys: [1, 2, 3] }, { name: 'B', start: 12, finish: 20, stage: 'S1', package: 'P2', keys: [3, 4] },
  { name: 'C', start: 30, finish: 31, stage: '', package: 'P1', keys: [5, 1] }, { name: 'D', start: 5, finish: 9, stage: 'S2', package: '', keys: [] }, { name: 'E', start: 40, finish: 40, stage: '', package: '', keys: [6] },
];
for (const d of [0, 5, 9, 10, 11, 14, 15, 19, 20, 21, 29, 30, 31, 32, 40, 41, 100]) add('statusAt', [MATCHED, d], (m, day) => pairs(D4.statusAt(m, day)));
add('statusAt', [[], 5], (m, d) => pairs(D4.statusAt(m, d)));
add('span', [MATCHED], D4.span); add('span', [[]], D4.span); add('span', [[MATCHED[4]]], D4.span);
for (const [st, from] of [[['Level 1', 'Level 2'], 20000], [[], 20000], [['=bad', 'a,b', '"q"', '-x', 'ok;'], 20100], [[1, 2, 3], 0], [['@x'], 19000]]) add('templateCsv', [st, from], D4.templateCsv);
const GT = [...MATCHED, { name: 'F', start: 2, finish: 3, stage: 'S2', package: 'P9', keys: [7] }, { name: 'G', start: 2, finish: 8, stage: '', package: 'P1', keys: [1] }];
add('groupsOf', [GT], D4.groupsOf); add('groupsOf', [[]], D4.groupsOf); add('groupsOf', [MATCHED], D4.groupsOf);
for (const k of ['', null, 's:S1', 's:S2', 's:nothing', 'p:S1\u0000P1', 'p:S1\u0000P2', 'p:\u0000P1', 'p:S2\u0000P9', 'x:q', 'p:S1', 's:']) add('inGroup', [GT, k], (t, key) => D4.inGroup(t, key).map((x) => x.name));
add('groupKeys', [GT], D4.groupKeys); add('groupKeys', [[]], D4.groupKeys);
for (const d of [0, 2, 3, 9, 10, 14, 15, 40, 41, 500]) add('groupState', [GT, d], D4.groupState);
const MARKS = [[1, { state: 'done', on: 11 }], [2, { state: 'started', on: 11 }], [3, { state: 'notstarted', on: 5 }], [4, { state: 'bogus', on: 5 }], [5, { state: 'done', on: 50 }], [9, { state: 'done', on: 3 }], [6, null]];
for (const d of [0, 3, 5, 11, 12, 50, 100]) add('recordedAt', [MARKS, d], (m, day) => pairs(D4.recordedAt(new Map(m), day)));
add('recordedAt', [[], 5], (m, day) => pairs(D4.recordedAt(new Map(m), day)));
const cmp = (marks, tasks, day, vols) => { const planned = D4.statusAt(tasks, day), rec = D4.recordedAt(new Map(marks), day); const r = D4.compare(planned, rec, tasks, day, { volumes: vols ? new Map(vols) : null }); return r; };
const VOLS = [[1, 2.5], [2, 1], [3, 4], [4, 0], [5, 'x'], [9, 6], [7, 1]];
for (const d of [0, 11, 15, 21, 32, 41]) { add('compare', [MARKS, MATCHED, d, null], cmp); add('compare', [MARKS, MATCHED, d, VOLS], cmp); }
add('compare', [[], MATCHED, 15, null], cmp); add('compare', [MARKS, [], 15, VOLS], cmp);
add('baselineOf', [MATCHED, 15], D4.baselineOf);
const BL = D4.baselineOf(MATCHED.map((t) => ({ ...t, start: t.start - 2, finish: t.finish + 3 })), 15);
for (const t of MATCHED) add('shiftOf', [t, BL], D4.shiftOf);
add('shiftOf', [{ name: 'zz', start: 1, finish: 2 }, BL], D4.shiftOf); add('shiftOf', [MATCHED[0], null], D4.shiftOf);
for (const d of [0, 15, 32]) add('siteCsv', [MATCHED, BL, MARKS, d], (t, b, m, day) => { const r = cmp(m, t, day, null).rows; return D4.siteCsv(t, b, r); });
add('siteCsv', [[{ name: '=cmd', start: 1, finish: 2, keys: [1] }, { name: 'a,b', start: 3, finish: 4, keys: [] }], null, [], 5], (t, b, m, day) => { const r = cmp(m, t, day, null).rows; return D4.siteCsv(t, b, r); });
add('siteCsv', [MATCHED, null, null, 5], (t, b, m, day) => D4.siteCsv(t, b, null));

// ---------------------------------------------------------------- family-recipe
for (const s of ['', 'Hello World', 'Éclair  Water', ' a-b_c ', 'ÄÖÜ ß', 'x'.repeat(5), null, undefined, 12, 'ﬁne', 'Ⅻ', '１２３']) add('fold', [s], FR.fold);
const RECS = [
  { format: 'cadcraft-family-recipe', lines: [{ row: { article: 'C25', text: 'Concrete' }, amount: 2, per: 'each' }, { row: { article: '', text: 'Rebar' }, amount: '1,5', per: 'quantity' }] },
  { lines: [] }, { lines: [{ row: { article: '', text: '' }, amount: 1, per: 'each' }] }, { lines: [{ row: { article: 'a' }, amount: -1, per: 'each' }] }, { lines: [{ row: { article: 'a' }, amount: 1, per: 'none' }] },
  { lines: [{ row: { article: 'a' }, amount: ' ', per: 'each' }] }, { lines: [{ row: { article: 'a' }, amount: 1e10, per: 'each' }] }, { lines: [{ row: { article: 'a' }, amount: '2', per: 'each' }, { row: { text: 't' }, amount: 'x', per: 'each' }] },
  null, 5, [], { lines: 'x' }, { lines: Array.from({ length: 41 }, () => ({ row: { article: 'a' }, amount: 1, per: 'each' })) }, { lines: Array.from({ length: 40 }, (_, i) => ({ row: { article: 'a' + i }, amount: i, per: 'quantity' })) },
  { lines: [{ row: { article: 'x\u0001y\u202Ez  q', text: 'T'.repeat(300) }, amount: 3, per: 'each' }] }, { lines: [{ amount: 1, per: 'each' }] }, { lines: [{ row: { article: 'ok' }, amount: null, per: 'each' }] }, { lines: [{ row: { article: 'ok' }, amount: true, per: 'each' }] },
];
for (const r of RECS) add('cleanRecipe', [r], FR.cleanRecipe);
const PROWS = [
  { id: 'c25', match: ['concrete'], unit: 'm3', mat: 100, lab: 20, waste: 0.1, chapter: '03 Concrete', name: 'Concrete C25' },
  { id: 'rebar', match: ['rebar', 'reinforcing'], unit: 'kg', density: 7850, mat: 1.2, lab: 0.3, waste: 0.05 },
  { id: 'paint', match: ['paint'], unit: 'm2', mat: 4, lab: 6, waste: 0 }, { id: 'door', match: ['door'], unit: 'item', mat: 250, lab: 80 }, { id: 'pipe', match: ['pipe'], classes: ['IFCPIPESEGMENT'], unit: 'lf', mat: 3, lab: 2, waste: 0.02 },
  { id: 'brick', match: ['brick'], unit: 'cy', mat: 80, lab: 40, waste: 0.07, chapter: '04.20 Masonry' }, { id: 'steel', match: ['steel'], classes: ['IFCBEAM', 'IFCCOLUMN'], unit: 'kg', density: 7850, mat: 2, lab: 1, waste: 0.03, chapter: '05.10 Structural Steel' },
  { id: 'timber', match: ['timber', 'wood'], unit: 'sf', mat: 1, lab: 1, waste: 0.1, chapter: 'Carpentry' }, { id: 'glass', match: ['glass'], unit: 'cf', mat: 9, lab: 0, waste: 0.2, chapter: '08.80 Glazing' },
];
const ROWS = PROWS.map((r) => C5.cleanPriceRow(r).row); reg('ROWS', ROWS); reg('PROWS', PROWS);
const RFOLD = [{ article: 'C25', text: '' }, { article: 'c-25', text: '' }, { article: '', text: 'concrete c25' }, { article: '', text: 'Rebar' }, { article: 'zz', text: 'Paint' }, { article: 'zz', text: 'nothing' }, { article: '', text: '' }, null, { article: 'REBAR' }, { text: 'Door' }, { article: 'door', text: 'x' }];
for (const r of RFOLD) add('findRow', [ROWS, r], (rows, ref) => FR.findRow(rows, ref));
add('findRow', [[], { article: 'a' }], FR.findRow);
const RC = [RECS[0], { lines: [{ row: { article: 'zzz' }, amount: 1, per: 'each' }] }, RECS[1], null, { lines: [{ row: { article: 'c25' }, amount: 1, per: 'each' }, { row: { article: 'paint' }, amount: 1, per: 'each' }] }];
for (const r of RC) { add('recipeStatus', [r, ROWS], (rec, rows) => FR.recipeStatus(rec ? FR.cleanRecipe(rec).recipe : null, rows)); add('recipeStatus', [r, []], (rec, rows) => FR.recipeStatus(rec ? FR.cleanRecipe(rec).recipe : null, rows)); }
const ITEMS = [
  { id: 1, guid: 'g1', name: 'Wall A', cls: 'IFCWALL', storey: 'L1', parts: [{ material: 'Concrete C25', volume: 12.5, area: 40, length: 10, count: 1 }, { material: 'Paint', volume: 0.01, area: 40, count: 1 }] },
  { id: 2, guid: 'g2', name: 'Beam', cls: 'IFCBEAM', storey: 'L1', parts: [{ material: 'Steel S355', volume: 0.5, length: 6, count: 1 }] },
  { id: 3, guid: 'g3', name: 'Column', cls: 'IFCCOLUMN', storey: 'L2', parts: [{ material: 'Steel', mass: 900, count: 1 }, { material: 'Concrete', volume: 1, count: 1 }] },
  { id: 4, guid: 'g4', name: 'Door 1', cls: 'IFCDOOR', storey: '', parts: [{ material: 'Door leaf', count: 1 }] }, { id: 5, guid: 'g5', name: 'Unknown thing', cls: 'IFCBUILDINGELEMENTPROXY', parts: [{ material: 'Unobtainium', volume: 1 }] },
  { id: 6, guid: 'g6', name: 'No volume', cls: 'IFCWALL', parts: [{ material: 'Brick' }] }, { id: 7, guid: 'g7', name: 'Pipe', cls: 'IFCPIPESEGMENT', parts: [{ material: 'Pipe', length: 30, count: 1 }] },
  { id: 8, guid: 'g8', name: 'Wall pipe', cls: 'IFCWALL', parts: [{ material: 'Pipe', length: 3 }] }, { id: 9, guid: 'g9', name: 'Brick wall', cls: 'IFCWALLSTANDARDCASE', parts: [{ material: 'Brick', volume: 20 }] },
  { id: 10, guid: 'g10', name: 'Recipe item', cls: 'IFCFURNISHINGELEMENT', storey: 'L3', parts: [{ material: 'Concrete', volume: 2, area: 4, count: 1 }, { material: 'Rebar', mass: 100 }], recipe: RECS[0] },
  { id: 11, guid: 'g11', name: 'Recipe miss', cls: 'IFCFURNISHINGELEMENT', parts: [{ material: 'x' }], recipe: { lines: [{ row: { article: 'zzz', text: 'Nope' }, amount: 1, per: 'each' }, { row: { article: 'paint' }, amount: 1, per: 'quantity' }, { row: { article: 'door' }, amount: 3, per: 'quantity' }, { row: { article: 'rebar' }, amount: 2, per: 'quantity' }] } },
  { id: 12, guid: 'g12', name: 'Timber frame', cls: 'IFCMEMBER', parts: [{ material: 'Timber', area: 10 }, { material: 'Glass', volume: 0.3 }] },
  { id: 13, guid: 'g13', name: 'Empty parts', cls: 'IFCWALL', parts: [] }, { id: 14, guid: 'g14', name: 'No parts key', cls: 'IFCWALL' }, { id: 15, guid: 'g15', name: 'Concrete slab', cls: 'IFCSLAB', parts: [{ volume: 3 }] },
];
reg('ITEMS', ITEMS);
const mkItems = (items) => items.map((it) => ({ ...it, ...(it.recipe ? { recipe: FR.cleanRecipe(it.recipe).recipe } : {}) }));
const encRes = (r) => ({ ...r, byId: pairs(r.byId) });
for (const it of ITEMS) add('priceElement', [it, ROWS], (item, rows) => { const x = mkItems([item])[0]; return x.recipe ? FR.priceElement(x, rows, C5.UNITS) : null; });

// ---------------------------------------------------------------- cost5d: the price table
const RAW = [
  ...PROWS, null, 5, 'x', [], {}, { id: 'A B', match: ['x'], unit: 'm', mat: 1 }, { id: 'ok1', match: [], unit: 'm', mat: 1 }, { id: 'ok2', match: 'a|b|c', classes: 'ifcwall|IfcSlab', unit: 'M2', mat: '2.5', lab: ' 1 ', waste: '0.1' },
  { id: 'bad-class', match: ['x'], classes: ['wall'], unit: 'm', mat: 1 }, { id: 'u', match: ['x'], unit: 'ft', mat: 1 }, { id: 'neg', match: ['x'], unit: 'm', mat: -1 }, { id: 'big', match: ['x'], unit: 'm', mat: 2e9 },
  { id: 'wst', match: ['x'], unit: 'm', mat: 1, waste: 5.1 }, { id: 'kg0', match: ['x'], unit: 'kg', mat: 1 }, { id: 'kgbig', match: ['x'], unit: 'kg', mat: 1, density: 30001 }, { id: 'kg1', match: ['x'], unit: 'kg', mat: 1, density: '2400' },
  { id: 'free', match: ['x'], unit: 'm', mat: 0, lab: 0 }, { id: 'nan', match: ['x'], unit: 'm', mat: 'abc' }, { id: 'ctl', match: ['Éx\u0001'], unit: 'item', lab: 5, source: ' \u0001 src\u202E  here ', note: 'n'.repeat(400), name: 'Nm\n\tx', chapter: ' 03 . 20  ' },
  { id: 'MixedCase', match: ['a'.repeat(100)], unit: 'item', lab: 1 }, { id: '-start', match: ['x'], unit: 'm', mat: 1 }, { id: 'x'.repeat(65), match: ['x'], unit: 'm', mat: 1 }, { id: 'x'.repeat(64), match: ['x'], unit: 'm', mat: 1 },
  { id: 'num', match: [5, null, true, ['a']], unit: 'm', mat: 1 }, { id: 'cls', match: ['x'], classes: [null, 'IfcWall'], unit: 'm', mat: 1 }, { id: 'many', match: Array.from({ length: 21 }, (_, i) => 'k' + i), unit: 'm', mat: 1 }, { id: 'many20', match: Array.from({ length: 20 }, (_, i) => 'k' + i), unit: 'm', mat: 1 },
  { id: 'mat-e', match: ['x'], unit: 'm', mat: '1e3', lab: '0x10' }, { id: 'dens-null', match: ['x'], unit: 'm3', mat: 1, density: null }, { id: 'den', match: ['x'], unit: 'm3', mat: 1, density: 7850 },
];
for (const r of RAW) add('cleanPriceRow', [r], C5.cleanPriceRow);
for (const c of ['usd', 'EUR', 'eu', 'EURO', ' gbp ', '', null, undefined, 123, 'U$D', 'éur']) add('cleanCurrency', [c], C5.cleanCurrency);
add('priceJson', [RAW, ''], C5.priceJson); add('priceJson', [PROWS, 'eur'], C5.priceJson); add('priceJson', [[], 'x'], C5.priceJson); add('priceJson', [null, 'usd'], C5.priceJson);
const pj = C5.priceJson(PROWS, 'GBP');
for (const s of [pj, JSON.stringify(PROWS), JSON.stringify({ format: 'cadcraft-price-table', version: 1, rows: [...PROWS, PROWS[0], { id: 'bad' }] }), JSON.stringify({ format: 'cadcraft-price-table', version: 2, rows: [] }), JSON.stringify({ format: 'x' }), '{', '', 'null', '5', '"s"', '\uFEFF' + pj, JSON.stringify({ format: 'cadcraft-price-table', version: 1, rows: 5 }), JSON.stringify({ format: 'cadcraft-price-table', version: 1, currency: 'jpy', rows: [PROWS[0]] }), JSON.stringify([PROWS[0], null, PROWS[0], { id: 'Z', match: ['q'], unit: 'zz' }])]) add('readPriceJson', [s], C5.readPriceJson);
add('readPriceJson', [new Rep('x', 2000001)], (s) => C5.readPriceJson(s));
add('priceCsv', [ROWS], C5.priceCsv); add('priceCsv', [[]], C5.priceCsv);
const evil = [{ ...PROWS[0], id: 'e1', source: '=HYPERLINK("x")', note: '+1,2', name: '@cmd', chapter: '-x' }].map((r) => C5.cleanPriceRow(r).row);
add('priceCsv', [evil], C5.priceCsv);
const csv0 = C5.priceCsv(ROWS);
for (const s of [csv0, C5.priceCsv(evil), '', 'id,match\n1,2', 'id,match,unit,mat\nx1,a|b,m,5\nx1,c,m,6\nx2,c,zz,6\n', 'ID , Match , UNIT ,MAT,LAB,density\r\nr1,"a,b",kg,1,2,7000\r\n\r\nr2,x,kg,1,2,\r\n', '\uFEFFid,match,unit,mat\nq,w,m,1\n']) add('readPriceCsv', [s], C5.readPriceCsv);
add('readPriceCsv', [new Rep('x', 2000001)], (s) => C5.readPriceCsv(s));
const TK = { format: 'takeoffcraft-project', items: { a: { name: 'Stud wall', type: 'linear', mat: 52000, lab: 30000, waste: 500 }, b: { name: 'Stud wall', type: 'area', mat: 10000, lab: 0 }, c: { type: 'count', mat: 0, lab: 0 }, d: { name: 'Fix', type: 'fixed', lab: 25000 }, e: { name: 'Odd', type: 'volume', mat: 1 }, f: null, g: { name: '', type: 'area', mat: 5000, waste: 'x' }, 3: { name: 'Num key', type: 'count', mat: 1 }, h: { name: 'Stud wall', type: 'count', mat: 1 } } };
for (const j of [TK, TK.items, JSON.stringify(TK), 'not json', null, 5, [], { items: [] }, { items: { x: 5 } }, { items: null, a: { name: 'z', type: 'area', mat: 10000 } }, 'null', '[]']) add('fromTakeoff', [j], C5.fromTakeoff);

// ---------------------------------------------------------------- pricing the model
add('priceItems', [ITEMS, ROWS], (items, rows) => encRes(C5.priceItems(mkItems(items), rows)));
add('priceItems', [ITEMS, []], (items, rows) => encRes(C5.priceItems(mkItems(items), rows)));
add('priceItems', [[], ROWS], (items, rows) => encRes(C5.priceItems(mkItems(items), rows)));
add('priceItems', [ITEMS.slice(0, 5), ROWS.slice(2)], (items, rows) => encRes(C5.priceItems(mkItems(items), rows)));
for (const t of ['', '03.20 Masonry', '03 Concrete', 'Masonry', '03', '03-20-10 Deep', '03.20.10.40 too deep', 'A1 x', '  05.10   Steel   Work ', 'abcdefghijklm Title', 'ab-cd', '1.2', 'x y z', 'ABC', null, 12, '3 ', 'A.B.C.D']) add('chapterParts', [t], C5.chapterParts);
for (const [s, c] of [['uniclass', 'Ss_25_10'], ['uniclass', 'Ss'], ['uniclass', 'Ss_25_10_30'], ['uniclass', ''], ['omniclass', '23-13 11 00'], ['omniclass', '23-13'], ['omniclass', '23-13 11'], ['omniclass', '23-1'], ['omniclass', '23-13 11 00 00'], ['uniformat', 'B2010'], ['uniformat', 'B20'], ['uniformat', 'B2'], ['uniformat', 'b2010'], ['uniformat', 'B2010.10'], ['other', 'X'], ['uniclass', null], ['uniformat', ' B2010 ']]) add('codeParents', [s, c], C5.codeParents);

const TIMES = [{ id: 'crane', name: 'Tower crane', rate: 500, per: 'day', tasks: ['A', 'B'] }, { id: 'site', name: 'Site hut', rate: 1200, per: 'month', stage: 'S1' }, { name: 'Supervisor', rate: 300, per: 'workday', package: 'P1' }, { id: 'week', name: 'Scaffold', rate: 800.5, per: 'week' }, { id: 'miss', name: 'Missing', rate: 10, per: 'day', tasks: ['A', 'ZZ'] }, { id: 'none', name: 'No tasks', rate: 10, per: 'day', tasks: ['ZZ'] }];
for (const r of [...TIMES, null, 5, {}, { name: 'x', rate: 0, per: 'day' }, { name: 'x', rate: 1, per: 'year' }, { name: '', rate: 1, per: 'day' }, { id: 'Bad Id', name: 'x', rate: 1, per: 'day' }, { name: 'Éx  y', rate: '5', per: ' DAY ', tasks: ['a', 'a', '', ' b '], stage: 'ignored' }, { name: 'x', rate: 1e10, per: 'day' }, { name: 'q', rate: 1, per: 'day', stage: ' St ', package: ' Pk ' }, { name: 'q', rate: 1, per: 'day', tasks: 'x' }, { name: 'q', rate: 1, per: 'day', tasks: [] , stage: 'S'}]) add('cleanTimeLine', [r], C5.cleanTimeLine);
for (const l of TIMES) add('timeSpan', [C5.cleanTimeLine(l).row, MATCHED], C5.timeSpan);
add('timeSpan', [{ id: 'a', kind: 'time', name: 'a', rate: 1, per: 'day' }, MATCHED], C5.timeSpan); add('timeSpan', [{ id: 'a', kind: 'time', name: 'a', rate: 1, per: 'day', tasks: ['A'] }, []], C5.timeSpan);
const dur = (s, f, p) => C5.duration(s, f, p);
for (const [s, f] of [[0, 0], [0, 6], [3, 3], [18993, 19023], [19000, 19365], [19000, 19366], [19790, 19800], [20000, 19999], [0, 39999], [0, 40000], [-5, 5], [19419, 19420], [19417, 19450]]) for (const p of ['day', 'week', 'workday', 'month', 'other']) add('duration', [s, f, p], dur);
const shareC = (t, w) => C5.priceTime ? null : null;
add('priceTime', [TIMES, MATCHED], C5.priceTime); add('priceTime', [[], MATCHED], C5.priceTime); add('priceTime', [TIMES, []], C5.priceTime); add('priceTime', [null, MATCHED], C5.priceTime);
add('priceTime', [[{ id: 'm', name: 'Month', rate: 1000, per: 'month', tasks: ['L'] }, { id: 'w', name: 'Work', rate: 1, per: 'workday', tasks: ['L'] }, { id: 'a', name: 'Huge', rate: 1e9, per: 'day', tasks: ['L'] }, { id: 'z', name: 'Long', rate: 5, per: 'day', tasks: ['L2'] }], [{ name: 'L', start: 19400, finish: 19470 }, { name: 'L2', start: 0, finish: 45000 }]], C5.priceTime);
const FX = [{ id: 'f1', name: 'Lump', amount: 100, guids: ['g1', 'g2', 'g3'] }, { id: 'f2', name: 'Loose', amount: 55.55, guids: ['nope'] }, { id: 'f3', name: 'Neg', amount: -5, guids: ['g1'] }, { id: 'f4', name: 'One', amount: 10.01, guids: ['g4', 'g4'] }, { id: 'f5', name: 'NaN', amount: 'x', guids: ['g1'] }, { id: 'f6', name: 'None', amount: 3, guids: [] }, { id: 'f7', name: 'Odd', amount: 0.07, guids: ['g1', 'g2', 'g3'] }];
add('priceFixed', [ITEMS, FX], (i, f) => encRes(C5.priceFixed(mkItems(i), f))); add('priceFixed', [ITEMS, []], (i, f) => encRes(C5.priceFixed(mkItems(i), f)));
const BYKEY = [[1001, 100.5], [1002, 20], [1003, 7.77], [1004, 0], [1005, 33.33], [1099, 5], [1006, NaN]];
add('taskCosts', [MATCHED, BYKEY], (m, k) => C5.taskCosts(m, new Map(k))); add('taskCosts', [[], BYKEY], (m, k) => C5.taskCosts(m, new Map(k))); add('taskCosts', [MATCHED, []], (m, k) => C5.taskCosts(m, new Map(k)));
const MK2 = [{ name: 'A', start: 1, finish: 3, keys: [1, 2] }, { name: 'B', start: 2, finish: 4, keys: [2, 3] }, { name: 'C', start: 5, finish: 5, keys: [3] }];
add('taskCosts', [MK2, [[1, 10.01], [2, 20.03], [3, 0.07]]], (m, k) => C5.taskCosts(m, new Map(k)));
for (const [D, p] of [[0, 'even'], [1, 'even'], [2, 'front'], [3, 'back'], [4, 'bell'], [7, 'bell'], [10, 'front'], [31, 'back'], [5, 'weird'], [-3, 'even'], [12, 'bell']]) for (const c of [0, 1, 100, 999, 12345, 1000001]) add('spread', [{ start: 100, finish: 100 + D - 1, cents: c }, p], C5.spread);
add('spread', [{ start: 1, finish: 2, cents: 5, days: [{ day: 9, cents: 5 }] }, 'even'], C5.spread);
const CT = (m) => C5.taskCosts(m, new Map(BYKEY)).tasks;
for (const per of ['day', 'week', 'month', 'x']) for (const p of ['even', 'front', 'back', 'bell']) add('cashFlow', [MATCHED, BYKEY, p, per], (m, k, pr, pe) => C5.cashFlow(C5.taskCosts(m, new Map(k)).tasks, { profile: pr, per: pe }));
add('cashFlow', [[], [], 'even', 'day'], (m, k, pr, pe) => C5.cashFlow([], { profile: pr, per: pe }));
add('cashFlow', [[{ name: 'N', start: 19000, finish: 19100, cents: 123457 }, { name: 'M', start: 19050, finish: 19050, cents: 1 }], null, 'even', 'month'], (t, k, p, pe) => C5.cashFlow(t, { profile: p, per: pe }));
add('cashFlow', [[{ name: 'N', start: 19000, finish: 19100, cents: 123457 }], null, 'bell', 'week'], (t, k, p, pe) => C5.cashFlow(t, { profile: p, per: pe }));
add('byGroup', [GT, BYKEY], (m, k) => C5.byGroup(C5.taskCosts(m.map((t) => ({ ...t, keys: t.keys.map((x) => x + 1000) })), new Map(k)).tasks));
add('byGroup', [[], []], (m) => C5.byGroup(m));
const TC2 = [{ name: 'A', start: 10, finish: 14, cents: 10000 }, { name: 'B', start: 12, finish: 20, cents: 25001 }, { name: 'C', start: 30, finish: 30, cents: 333 }];
for (const d of [0, 9, 10, 12, 14, 15, 20, 21, 30, 31]) for (const prog of [null, { A: 0.5, B: 1, C: 2, Z: 1 }, { A: 'x', B: -1, C: '0.25' }, {}]) add('valueAt', [TC2, d, 'even', prog], (t, day, p, pr) => C5.valueAt(t, day, { profile: p, progress: pr }));
add('valueAt', [TC2, 13, 'bell', { A: 0.3 }], (t, day, p, pr) => C5.valueAt(t, day, { profile: p, progress: pr }));
add('valueAt', [[], 13, 'even', {}], (t, day, p, pr) => C5.valueAt(t, day, { profile: p, progress: pr }));
// the whole of it
const MATCHED_KEYED = MATCHED.map((t, i) => ({ ...t, keys: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12].filter((k) => (k + i) % 3 === 0).map((k) => 1000 + k) })); reg('MATCHED_KEYED', MATCHED_KEYED);
const calc = (items, rows, matched, o) => { const r = C5.calcCost5d(mkItems(items), rows, matched, o); return { ...r, byId: pairs(r.byId) }; };
const CALCS = [
  [ITEMS, ROWS, MATCHED_KEYED, { keyBase: 1000, profile: 'even', per: 'week' }], [ITEMS, ROWS, MATCHED_KEYED, { keyBase: 1000, profile: 'bell', per: 'month', time: TIMES }], [ITEMS, ROWS, MATCHED_KEYED, { keyBase: 1000, profile: 'front', per: 'day', time: TIMES }],
  [ITEMS, [], MATCHED_KEYED, { keyBase: 1000, profile: 'back', per: 'week', fixed: FX }], [ITEMS, ROWS, [], { keyBase: 1000 }], [[], ROWS, MATCHED_KEYED, { keyBase: 1000, time: TIMES }], [ITEMS, ROWS, MATCHED_KEYED, { keyBase: 0, time: TIMES, fixed: FX }], [ITEMS.slice(0, 4), ROWS, MATCHED_KEYED, {}],
];
for (const c of CALCS) add('calcCost5d', c, calc);
const RES1 = C5.calcCost5d(mkItems(ITEMS), ROWS, MATCHED_KEYED, { keyBase: 1000, profile: 'bell', per: 'month', time: TIMES });
const encEst = (e) => ({ ...e });
add('estimate', [ITEMS, ROWS, MATCHED_KEYED, { keyBase: 1000, per: 'month', time: TIMES }], (i, r, m, o) => encEst(C5.estimate(C5.calcCost5d(mkItems(i), r, m, o), r)));
add('estimate', [ITEMS, ROWS.map((r) => ({ ...r, chapter: '' })), MATCHED_KEYED, { keyBase: 1000 }], (i, r, m, o) => encEst(C5.estimate(C5.calcCost5d(mkItems(i), r, m, o), r)));
add('estimate', [[], ROWS, [], {}], (i, r, m, o) => encEst(C5.estimate(C5.calcCost5d(mkItems(i), r, m, o), r)));
add('estimate', [ITEMS.slice(0, 3), ROWS, MATCHED_KEYED, { keyBase: 1000 }], (i, r, m, o) => encEst(C5.estimate(C5.calcCost5d(mkItems(i), r, m, o), r)));
const CODES = [[1, { code: 'Ss_25_10', title: 'Walls' }], [2, { code: 'Ss_25_10', title: '' }], [3, { code: 'Ss_30', title: 'Roofs' }], [4, { code: 'Ss_25_20' }], [6, { code: 'B2010', title: 'Exterior walls' }], [7, { code: '23-13 11 00', title: 'Pipes' }], [8, { code: '23-13 11 00' }], [9, { code: '' }], [10, { code: 'B20' }]];
const parentsOf = (code) => [...C5.codeParents('uniclass', code), ...C5.codeParents('uniformat', code), ...C5.codeParents('omniclass', code)];
add('estimateByCode', [ITEMS, ROWS, MATCHED_KEYED, { keyBase: 1000, per: 'month', time: TIMES }, CODES], (i, r, m, o, codes) => C5.estimateByCode(C5.calcCost5d(mkItems(i), r, m, o), new Map(codes), { parentsOf, rows: r }));
add('estimateByCode', [ITEMS, ROWS, MATCHED_KEYED, { keyBase: 1000 }, []], (i, r, m, o, codes) => C5.estimateByCode(C5.calcCost5d(mkItems(i), r, m, o), new Map(codes), { parentsOf, rows: r }));
add('estimateByCodeNoParents', [ITEMS, ROWS, MATCHED_KEYED, { keyBase: 1000 }, CODES], (i, r, m, o, codes) => C5.estimateByCode(C5.calcCost5d(mkItems(i), r, m, o), new Map(codes), { rows: r }));
add('priceCodes', [ITEMS, ROWS, MATCHED_KEYED, { keyBase: 1000 }, CODES], (i, r, m, o, codes) => { const res = C5.calcCost5d(mkItems(i), r, m, o); const a = new Map(codes), b = new Map(codes.map(([k, v]) => [k, { code: k % 2 ? 'X' : v.code }])); return pairs(C5.priceCodes(res, ['a', 'b', 'c'], (s) => (s === 'a' ? a : s === 'b' ? b : null), '~~')); });
const WORDS = [{}, { head: ['c', 'a', 't', 'u', 'q', 'w', 'b', 'p', 'cost', 'share'], none: 'None', sub: 'Sub', total: 'Tot', byRecipe: 'recipe' }, { extraHead: ['Uniclass', 'Omni'], extra: true }];
for (const w of WORDS) for (const withTime of [true, false]) {
  const mk = (i, r, m, o, wd) => { const L = { ...wd }; if (wd.extra) L.extra = (it) => [it.id.toUpperCase(), String(it.cents)]; const e = C5.estimate(C5.calcCost5d(mkItems(i), r, m, o), r); return C5.estimateRows(e, L); };
  add('estimateRows', [ITEMS, ROWS, MATCHED_KEYED, { keyBase: 1000, per: 'month', ...(withTime ? { time: TIMES } : {}) }, w], mk);
  add('estimateCsv', [ITEMS, ROWS, MATCHED_KEYED, { keyBase: 1000, per: 'month', ...(withTime ? { time: TIMES } : {}) }, w], (i, r, m, o, wd) => { const L = { ...wd }; if (wd.extra) L.extra = (it) => [it.id.toUpperCase(), String(it.cents)]; return C5.estimateCsv(C5.estimate(C5.calcCost5d(mkItems(i), r, m, o), r), L); });
}
add('estimateRows', [[], ROWS, [], {}, {}], (i, r, m, o, wd) => C5.estimateRows(C5.estimate(C5.calcCost5d(mkItems(i), r, m, o), r), wd));
for (const cur of ['', 'usd', 'eur', 'x']) for (const c of CALCS.slice(0, 4)) add('costCsv', [...c, cur], (i, r, m, o, cu) => C5.costCsv(C5.calcCost5d(mkItems(i), r, m, o), cu));
add('costCsv', [[], ROWS, [], {}, 'usd'], (i, r, m, o, cu) => C5.costCsv(C5.calcCost5d(mkItems(i), r, m, o), cu));
add('costCsv', [ITEMS, ROWS, [{ name: '=evil,"x"', start: 19000, finish: 19004, stage: 'a,b', package: '@p', keys: [1001, 1002] }], { keyBase: 1000, time: [{ name: '+t', rate: 1, per: 'day' }] }, 'usd'], (i, r, m, o, cu) => C5.costCsv(C5.calcCost5d(mkItems(i), r, m, o), cu));
for (const c of CALCS.slice(0, 2)) add('costTotal', [...c], (i, r, m, o) => { const res = C5.calcCost5d(mkItems(i), r, m, o); return { cost: res.grand, scheduled: res.scheduled, unscheduled: res.unscheduled, unpriced: res.unpriced.length }; });

// ---------------------------------------------------------------- versions
const SPLIT = cases.length;
const mkVer = (i, r, m, o, vo) => { const res = C5.calcCost5d(mkItems(i), r, m, o); return C5.makeVersion(res, { rows: r, time: o.time || [], profile: o.profile || 'even', per: o.per || 'week', ...vo }); };
const SMALL = ITEMS.slice(0, 4);
const VARGS = [
  [ITEMS.slice(0, 5), ROWS, MATCHED_KEYED, { keyBase: 1000, per: 'month', time: TIMES }, { id: 'v1', name: 'First', date: '2026-01-15', currency: 'eur' }],
  [SMALL, ROWS, MATCHED_KEYED, { keyBase: 1000, per: 'week', profile: 'bell' }, { name: 'Auto id', date: '2026-02-01' }], [SMALL, ROWS, MATCHED_KEYED, { keyBase: 1000 }, { name: '' }], [SMALL, ROWS, MATCHED_KEYED, { keyBase: 1000 }, { id: 'Bad Id', name: 'x' }],
  [SMALL, [], MATCHED_KEYED, { keyBase: 1000, fixed: FX }, { id: 'fx', name: 'Fixed v' }], [[], ROWS, [], {}, { id: 'empty', name: 'Empty' }], [SMALL, ROWS, MATCHED_KEYED, { keyBase: 1000, per: 'day' }, { id: 'v-day', name: 'N'.repeat(100), date: 'nodate', currency: 'usd' }],
  [SMALL, ROWS, MATCHED_KEYED, { keyBase: 1000 }, { name: 'ünï ✓', date: '2027-06-30', currency: 'GBP' }],
];
for (const a of VARGS) add('makeVersion', a, mkVer);
const VERS = VARGS.map((a) => mkVer(...a)).filter((r) => r.version).map((r) => r.version); VERS.forEach((v, i) => reg('VER' + i, v));
const RAWV = VERS[1];
const tweak = (f) => { const v = JSON.parse(JSON.stringify(RAWV)); v.rows = v.rows.slice(0, 2); v.time = v.time.slice(0, 1); f(v); return v; };
const BADV = [null, 5, [], {}, tweak((v) => { v.id = 'A B'; }), tweak((v) => { v.name = ' '; }), tweak((v) => { v.tasks = 'x'; }), tweak((v) => { delete v.totals; }), tweak((v) => { v.totals = 5; }), tweak((v) => { v.tasks[0].finish = v.tasks[0].start - 1; }), tweak((v) => { v.tasks[0].name = ''; }), tweak((v) => { v.points[0].cum = 'x'; }),
  tweak((v) => { v.months[0].month = '2026-1'; }), tweak((v) => { v.lines[0].key = ''; }), tweak((v) => { v.lines[0].cents = NaN; }), tweak((v) => { v.totals.grand = Infinity; }), tweak((v) => { v.tasks = Array.from({ length: 2001 }, () => v.tasks[0]); }), tweak((v) => { v.time = 5; }), tweak((v) => { delete v.time; delete v.rows; }),
  tweak((v) => { v.rows.push({ id: 'junk' }); v.date = '2026-1-1'; v.profile = 'zig'; v.per = 'year'; v.currency = 'xx'; }), tweak((v) => { v.points.reverse(); }), tweak((v) => { v.lines[0].qty = '1.23456789'; v.lines[1].qty = 'abc'; v.lines[0].time = 1; }), tweak((v) => { v.tasks[0].start = 1.5; }), tweak((v) => { v.tasks[0].cents = 1e15; }), tweak((v) => { v.tasks[0].start = null; }), tweak((v) => { v.name = 'a\u0001b\u007fc'; }), tweak((v) => { v.lines.push({ key: 'k', name: 'n', cents: 1, rate: 'r'.repeat(100) }); })];
for (const v of [...VERS, ...BADV]) add('cleanVersion', [v], C5.cleanVersion);
const lst = [VERS[1], VERS[2], VERS[4], VERS[5]].filter(Boolean);
const txt = C5.versionsJson(lst, VERS[1]?.id);
for (const s of [txt, '', '{', 'null', JSON.stringify({ list: [] }), JSON.stringify({ list: [VERS[0], VERS[0], { id: 'x' }], baseline: VERS[0].id }), JSON.stringify({ list: lst, baseline: 'nope' }), JSON.stringify({ list: Array.from({ length: 25 }, (_, i) => ({ ...VERS[5], id: 'v' + i })), baseline: 'v3' }), JSON.stringify({ list: 5 })]) add('readVersions', [s], C5.readVersions);
add('versionsJson', [lst, VERS[1]?.id], C5.versionsJson); add('versionsJson', [[], 'x'], C5.versionsJson); add('versionsJson', [[VERS[0], VERS[0]], ''], C5.versionsJson); add('versionsJson', [[VERS[0], { id: 'x' }], ''], C5.versionsJson);
add('versionsJson', [Array.from({ length: 21 }, (_, i) => ({ ...VERS[5], id: 'v' + i })), 'v1'], C5.versionsJson);
for (const d of [-5, 0, 18000, 19000, 19010, 19050, 19100, 19400, 25000, 19004.5]) for (const v of VERS.slice(0, 3)) add('versionCumAt', [v, d], C5.versionCumAt);
const CO = { keyBase: 1000, per: 'month', time: TIMES };
const CUR = () => C5.calcCost5d(mkItems(ITEMS), ROWS, MATCHED_KEYED, CO);
for (const v of VERS.slice(0, 3)) add('referenceCurve', [v, ITEMS, ROWS, MATCHED_KEYED, CO], (ver) => C5.referenceCurve(CUR().flow.points, ver));
for (const v of VERS) for (const sh of ['', 'USD', 'eur', 'gbp', 'x']) add('monthsVsVersion', [v, sh, ITEMS, ROWS, MATCHED_KEYED, CO], (ver, s) => { const r = C5.monthsVsVersion(CUR(), ver, s); return r; });
for (const v of VERS.slice(0, 2)) add('costCsvVs', [v, 'eur', ITEMS, ROWS, MATCHED_KEYED, CO], (ver, s) => C5.costCsv(CUR(), s, C5.monthsVsVersion(CUR(), ver, s)));
add('costCsvVs', [VERS[0], 'usd', ITEMS, ROWS, MATCHED_KEYED, CO], (ver, s) => C5.costCsv(CUR(), s, C5.monthsVsVersion(CUR(), ver, s)));
add('costCsvVs', [VERS[4], 'usd', ITEMS, ROWS, MATCHED_KEYED, CO], (ver, s) => C5.costCsv(CUR(), s, C5.monthsVsVersion(CUR(), ver, s)));
const mutated = (f) => { const v = JSON.parse(JSON.stringify(VERS[0])); f(v); return C5.cleanVersion(v); };
const V2 = [mutated((v) => { v.id = 'v2'; v.tasks[0].start += 3; v.tasks.push({ name: 'New', start: 1, finish: 2, cents: 5 }); v.tasks.shift(); }), mutated((v) => { v.id = 'v3'; v.lines[0].cents += 100; v.lines[0].rate = '9|9|9'; v.lines[1].qty += 2; v.lines.pop(); v.lines.push({ key: 'extra', name: 'Extra', qty: 1, unit: 'm', cents: 700, rate: 'x', time: true }); v.totals.grand += 1234; v.months[0].cost += 50; v.months.push({ month: '2031-01', model: 1, time: 0, cost: 1, cum: 2 }); }), mutated((v) => { v.id = 'v4'; v.currency = 'usd'; })];
V2.forEach((v, i) => reg('VERM' + i, v));
for (const a of VERS.slice(0, 2)) for (const b of [VERS[0], ...V2]) add('compareVersions', [a, b], C5.compareVersions);
for (const a of [VERS[0]]) for (const b of V2) add('compareCsv', [a, b, 'A,1', '=B'], (x, y, f, t) => C5.compareCsv(C5.compareVersions(x, y), { from: f, to: t }));
add('compareCsv', [VERS[0], VERS[0], 'a', 'b'], (x, y, f, t) => C5.compareCsv(C5.compareVersions(x, y), { from: f, to: t }));

// ---------------------------------------------------------------- kept in the file
const PS = [null, {}, { Table: pj, Currency: 'eur', TimeLines: JSON.stringify(TIMES), Versions: txt, Profile: 'bell' }, { Table: 'junk', TimeLines: 'junk', Versions: 'junk', Profile: 'zig', Currency: 'q' }, { TimeLines: '[]' }, { TimeLines: '{"a":1}', Currency: ' usd ' }, { TimeLines: null, Table: JSON.stringify(PROWS) }, { Table: '', Currency: '' }];
const mkW = (p, withProj = true) => ({ api: { GetTypeCodeFromName: () => 1, GetLineIDsWithType: () => ({ size: () => (withProj ? 1 : 0), get: () => 42 }) }, mid: 0, readPset: () => p });
for (const p of PS) add('readCostSettings', [p], (pp) => C5.readCostSettings(mkW(pp)));
add('readCostSettingsNoProject', [{ Table: pj }], (pp) => C5.readCostSettings(mkW(pp, false)));
// setCostSettings runs inside an op (a model write): its checks are repeated here on a recording writer

import fsx from 'node:fs';
const setRows = (o) => { const rec = {}; const op = null; try {
    const { rows, profile, currency, time, versions, baseline } = o;
    const cleanT = time === undefined ? undefined : time.map((r) => { const c = C5.cleanTimeLine(r); if (!c.row) throw Object.assign(new Error('cost5d.err.time.' + c.errors[0]), { key: 'cost5d.err.time.' + c.errors[0] }); return c.row; });
    if (cleanT && new Set(cleanT.map((r) => r.id)).size !== cleanT.length) throw Object.assign(new Error('cost5d.err.duplicate'), { key: 'cost5d.err.duplicate' });
    if (currency !== undefined && currency !== '' && !C5.cleanCurrency(currency)) throw Object.assign(new Error('cost5d.err.currency'), { key: 'cost5d.err.currency' });
    const clean = rows === undefined ? undefined : rows.map((r) => { const c = C5.cleanPriceRow(r); if (!c.row) throw Object.assign(new Error('cost5d.err.row.' + c.errors[0]), { key: 'cost5d.err.row.' + c.errors[0] }); return c.row; });
    if (clean && new Set(clean.map((r) => r.id)).size !== clean.length) throw Object.assign(new Error('cost5d.err.duplicate'), { key: 'cost5d.err.duplicate' });
    if (profile !== undefined && !C5.PROFILES.includes(profile)) throw Object.assign(new Error('cost5d.err.profile'), { key: 'cost5d.err.profile' });
    const out = [];
    if (clean) out.push(['Table', 'IFCTEXT', JSON.stringify({ format: C5.FORMAT, version: 1, rows: clean })]);
    if (cleanT) out.push(['TimeLines', 'IFCTEXT', JSON.stringify(cleanT)]);
    if (versions) out.push(['Versions', 'IFCTEXT', C5.versionsJson(versions, baseline)]);
    if (profile) out.push(['Profile', 'IFCLABEL', profile]);
    if (currency !== undefined && C5.cleanCurrency(currency)) out.push(['Currency', 'IFCLABEL', C5.cleanCurrency(currency)]);
    return { ok: out };
  } catch (e) { return { key: e.key || 'other' }; } };
for (const o of [{}, { rows: PROWS }, { rows: [PROWS[0], PROWS[0]] }, { rows: [{ id: 'x' }] }, { rows: [{ ...PROWS[0], mat: -1 }] }, { time: TIMES.slice(0, 4) }, { time: [TIMES[0], TIMES[0]] }, { time: [{ name: 'x', rate: 1, per: 'no' }] }, { currency: 'eur' }, { currency: '' }, { currency: 'euro' }, { profile: 'bell' }, { profile: 'zig' }, { profile: '' }, { versions: lst, baseline: VERS[1]?.id }, { versions: [{ id: 'q' }], baseline: '' }, { versions: [], baseline: 'x' }, { rows: PROWS, time: TIMES.slice(0, 2), currency: 'usd', profile: 'front', versions: [VERS[0]], baseline: VERS[0].id }]) add('setCostSettings', [o], setRows);

const docOf = (list) => { const used = JSON.stringify(list); const texts = {}; for (const [k, v] of Object.entries(TXT)) if (used.includes('"$txt":"' + k + '"')) texts[k] = v; const fixtures = {}; for (const [k, v] of Object.entries(FIX)) if (used.includes('"$fx":"' + k + '"')) fixtures[k] = v; return { generator: 'fp19f2_a_oracle.mjs', fixtures: clean(fixtures), texts, cases: list }; };
const outB = process.argv[2].replace('_a_', '_b_');
fs.writeFileSync(process.argv[2], JSON.stringify(docOf(cases.slice(0, SPLIT))));
fs.writeFileSync(outB, JSON.stringify(docOf(cases.slice(SPLIT))));
console.log('cases', cases.length, 'A', SPLIT, fs.statSync(process.argv[2]).size, 'B', fs.statSync(outB).size);
