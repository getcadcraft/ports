// Oracle for bomzones.rs (bomzones/bomzones.js, CadCraft 0.17.0):
//   node bomzones_oracle.mjs <0.17.0 app dir> > data/bomzones_oracle.json
import path from 'node:path';
const APP = process.argv[2];
const B = await import(path.join(APP, 'bomzones/bomzones.js'));
const fix = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x === undefined ? null : x)));
const names = ['Door', 'door', 'Window 10', 'Window 2', 'window 02', 'Table é', 'Table e', '', 'A_b', 'A-b', 'A b', 'Ünder', 'x'.repeat(30), 'Chair', 'Chair '];
const layers = ['0', 'A-WALL', 'a-wall', 'Furn', 'Furn'];
const items = [];
let s = 12345;
const rnd = () => (s = (s * 1103515245 + 12345) % 2147483648) / 2147483648;
for (let i = 0; i < 26; i++) {
  const block = rnd() < 0.7;
  const attrs = {};
  if (block && rnd() < 0.6) attrs.TAG = ['a', 'b', '10', '9', ''][i % 5];
  if (block && rnd() < 0.4) attrs.COST = String(Math.floor(rnd() * 5));
  if (block && i % 17 == 0) attrs['12'] = 'num';
  if (block && i % 19 == 0) attrs.__proto__x = 'p';
  items.push({ id: i + 1, kind: block ? 'block' : 'object', name: block ? names[Math.floor(rnd() * names.length)] : '', layer: layers[Math.floor(rnd() * layers.length)], x: Math.floor(rnd() * 100) / 4, y: Math.floor(rnd() * 100) / 4, attrs, length: rnd() < 0.3 ? Math.round(rnd() * 1e4) / 7 : null, area: rnd() < 0.2 ? rnd() * 100 : null });
}
items.push({ id: 100, kind: 'block', name: 'Edge', layer: '0', x: 5, y: 5, attrs: {}, length: NaN, area: Infinity });
items.push({ id: 101, kind: 'object', name: '', layer: '0', x: 10, y: 10, attrs: {}, length: 1e21, area: -0 });
const zones = [null, [{ x: 0, y: 0 }, { x: 12.5, y: 0 }, { x: 12.5, y: 12.5 }, { x: 0, y: 12.5 }], [{ x: 0, y: 0 }, { x: 5, y: 5 }], [{ x: 0, y: 0 }, { x: 25, y: 0 }, { x: 5, y: 5 }, { x: 0, y: 25 }], [], [{ x: 5, y: 5 }, { x: 5, y: 5 }, { x: 5, y: 5 }]];
const out = { items: fix(items), zones: fix(zones), pin: [], clean: [], build: [], renum: [], sync: [], diff: [], layout: [], csv: [], pack: [], hash: [], collect: [] };
for (const z of zones) {
  out.collect.push({ ids: B.collect(items, z).map((i) => i.id) });
  for (const p of [{ x: 5, y: 5 }, { x: 12.5, y: 6 }, { x: 0, y: 0 }, { x: 30, y: 30 }, { x: NaN, y: 1 }, { x: 6.25, y: 0 }, { x: 1e-10, y: 0 }]) out.pin.push({ p: fix(p), z: fix(z), r: B.pointInZone(p, z) });
}
const raws = [null, [], 'x', {}, { id: '' }, { id: 'a b' }, { id: 'ok' }, { id: 'ok', zone: 5 }, { id: 'ok', zone: 'z-1', title: 't'.repeat(300) + '\n\u0001x', showTitle: 0, totals: 'yes', frozen: 1, blocks: false, objects: true, h: -1, group: 'attr:TAG', sort: { key: 'attr:COST', dir: -1 } },
  { id: 'ok', group: 'attr:', sort: { key: 'zzz', dir: 5 }, h: 'x', next: 3, nums: { a: 4, b: 0, c: 1.5, 'A': 2, '7': 9, ['long'.repeat(5)]: 3 }, remarks: { a: '  ', b: 'hi', '3': 7, c: null } },
  { id: 'ok', next: 2, nums: { a: 4, b: 1e8 }, columns: [{ key: 'qty', on: false, label: 'Q' }, { key: 'qty' }, { key: 'attr:X', label: 'x'.repeat(200) }, { key: 'attr:' }, { key: 'bogus' }, null, { key: 'name', on: 0 }] },
  { id: 'ok', columns: Array.from({ length: 150 }, (_, i) => ({ key: 'attr:T' + i })) },
  { id: 'ok', h: 1e9, next: 'x', zone: 'a'.repeat(41), group: 'layer' }];
for (const r of raws) out.clean.push({ raw: fix(r), r: fix(B.cleanTable(r)) });
out.default = fix([B.defaultTable(), B.defaultTable({ id: 'q', totals: true, group: 'name' }), B.defaultTable({ id: '!' })]);
const lab = { labels: { title: 'BOM', objects: 'Objs {layer}', varies: '*' }, fmtLength: (v) => v.toFixed(1) + ' m', fmtArea: (v) => v.toFixed(0) + ' m2', attrLabel: (t) => t.toLowerCase() };
const labels = [{}, lab];
const variants = [{}, { totals: true }, { group: 'name' }, { group: 'layer', totals: true }, { group: 'attr:TAG' }, { objects: true }, { blocks: false, objects: true, totals: true }, { sort: { key: 'name', dir: -1 } }, { sort: { key: 'qty', dir: -1 } }, { sort: { key: 'length', dir: 1 } }, { sort: { key: 'attr:TAG', dir: 1 }, group: 'detail' }, { showTitle: false }, { title: 'Mine' },
  { columns: [{ key: 'item', on: true }, { key: 'length', on: true }, { key: 'area', on: true }, { key: 'layer', on: true }, { key: 'attr:TAG', on: true, label: 'Tag' }, { key: 'attr:COST', on: true }, { key: 'remarks', on: true }], totals: true, remarks: { x: 'y' } }, { columns: [{ key: 'length', on: true }, { key: 'area', on: true }], totals: true }, { columns: [], totals: true }];
for (const z of zones.slice(0, 2)) for (const [vi, v] of variants.entries()) for (const li of [0, 1]) {
  if (li && ![0, 1, 4, 13].includes(vi)) continue;
  if (z && vi > 3 && vi != 13) continue;
  const t = B.defaultTable({ id: 'b', ...v });
  const its = B.collect(items, z);
  const opts = li ? { labels: lab.labels, fmtLength: lab.fmtLength, fmtArea: lab.fmtArea, attrLabel: lab.attrLabel } : {};
  const t2 = B.syncColumns(t, its);
  const res = B.buildTable(t2, its, opts);
  // renumber with the table's own nums, then rebuild with a stale table
  const rows = B.groupRows(its, t2);
  const rn = B.renumber(rows, { ...t2, nums: res.nums });
  const stale = { ...t2, nums: { ...res.nums, dead: 77 }, next: res.next };
  const res2 = B.buildTable(stale, its.slice(0, 20), opts);
  const lay = li ? [B.layoutTable(res, { h: 1, measure: (str, h) => str.length * h * 0.5 + 1 }), B.layoutTable(res2, { h: 3 })] : [B.layoutTable(res, { h: 2.5 })];
  out.build.push({ z: zones.indexOf(z), v: fix(v), li, res: fix(res), res2: fix(res2), rn: fix(rn), lay: fix(lay), csv: [B.toCsv(res)], diff: fix(B.diffTables(res, res2)), diff0: fix([B.diffTables(null, res), B.diffTables(res, res), B.diffTables(res, null)]) });
}
for (const t of [B.defaultTable(), B.defaultTable({ remarks: { a: 'r'.repeat(250) }, nums: Object.fromEntries(Array.from({ length: 700 }, (_, i) => ['k' + i.toString(36), i + 1])) }), B.defaultTable({ title: 'é\u2603日本' }), B.defaultTable({ remarks: Object.fromEntries(Array.from({ length: 400 }, (_, i) => ['r' + i, 'text' + i])) })]) {
  const p = B.packTable(t);
  out.pack.push({ table: fix(t), packed: p, un: p ? fix(B.unpack(p)) : null });
}
const strs = [null, [], ['x'], ['BOM1:2:{"b":', 'BOM1:1:{"a":1,', 'BOM1:3:2}'], ['BOM1:1:[1]'], ['BOM1:1:{bad'], ['BOM1:12345:{}'], ['BOM1:1:{"a":"\\u00e9"}'], ['BOM1::{}'], ['BOM1:1:{}\n']];
for (const x of strs) out.pack.push({ strings: x, un: fix(B.unpack(x)) });
out.pack.push({ obj: { a: 'é\u2603' }, packed: B.pack({ a: 'é\u2603' }), toolong: B.pack({ a: 'x'.repeat(13000) }) });
for (const k of ['', 'a', 'B\u0001Door', 'é', 'O\u00010', 'x'.repeat(500)]) out.hash.push({ k, h: B.hashKey(k) });
console.log(JSON.stringify(out));
