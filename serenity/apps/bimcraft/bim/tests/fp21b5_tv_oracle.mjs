// Node oracle for type-values.js (BimCraft 0.17.0): cleaning hostile input, the formulas worked out, with/without a value, the property set on the
// base model (tests/data/fp21b3_base.ifc) and the reader.
//   node tests/fp21b5_tv_oracle.mjs tests/data <scratch dir> <bimcraft-0.17.0 release folder> > tests/data/fp21b5_tv_oracle.json
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, modWith, scenario, thrown } from './fp21b3_lib.mjs';
const OUT = process.argv[2], SCR = process.argv[3], B = await boot(process.argv[4]);
const text = fs.readFileSync(path.join(OUT, 'fp21b3_base.ifc'), 'utf8');
const TV = await modWith(B, SCR, 'type-values.js', ['cleanValues', 'firstProblem'], true);
const WM = await B.imp('model-walls.js');
const out = { pure: {}, ops: [] };
const mapJ = (m) => TV.listTypeValues(m);
const raws = [
  null, undefined, 5, 'nope', '[]', '{"types":[]}', [], { types: [{ kind: 'door', key: 'D1', values: [{ name: 'Clear area', expr: 'width * height', unit: 'm' }] }] },
  [{ kind: 'door', key: ' D1 ', values: [{ name: 'a', expr: 'width*height', unit: 'cm' }, { name: 'A', expr: 'width', unit: 'zz' }, { name: 'b.c', expr: '1' }, { name: 'width', expr: '1' }, { name: 'Wid th', expr: '1' }, { name: 'x', expr: '' }, { name: 'y', expr: 'z'.repeat(501) }, { name: '  t\u0001ab  ', expr: ' 2 * 3 ' }] },
    { kind: 'chair', key: 'x', values: [{ name: 'a', expr: '1' }] }, { kind: 'wall', key: '', values: [{ name: 'a', expr: '1' }] }, { kind: 'wall', key: 'W', values: [] }, { kind: 'wall', key: 'W', values: [{ name: 'vol', expr: 'length * height * thickness', unit: 'ft' }] }, null, 4, 'str'],
  JSON.stringify({ format: 'cadcraft-typevalues', version: 1, types: [{ kind: 'window', key: 'F', values: [{ name: 'u', expr: 'width / height' }, { name: 'big', expr: '1' }] }] }),
  { types: [{ kind: 'window', key: 'F', values: Array.from({ length: 12 }, (_, i) => ({ name: 'n' + i, expr: String(i + 1) })) }] },
  { types: Array.from({ length: 502 }, (_, i) => ({ kind: 'door', key: 'k' + i, values: [{ name: 'a', expr: '1' }] })) },
];
out.pure.raws = raws;
out.pure.clean = raws.map((r) => { const m = TV.cleanTypeValues(r); return { n: m.size, list: mapJ(m).slice(0, 5), last: mapJ(m).at(-1) ?? null }; });
out.pure.names = ['', ' ', 'Clear area', 'a.b', 'a[1]', 'q"', '{x}', 'Width', 'sill', 'Load Bearing', 'load_bearing', 'x'.repeat(80), 'x'.repeat(81), 'In-ch', 'M', 'tag', 'ab\u0001c', 'Ünï'].map((n) => [n, clean(TV.valueNameProblem(n))]);
out.pure.same = [['A', ' a '], ['a b', 'A  B'], ['a', 'b'], ['x\u0001y', 'x y']].map(([a, b]) => [a, b, TV.sameValueName(a, b)]);
const V = (name, expr, unit = 'm') => ({ name, expr, unit });
const sets = {
  door: [[V('Clear area', 'width * height'), V('Perimeter', '2 * (width + height)'), V('Half', 'Clear area / 2'), V('Bad', 'width + 1'), V('Loop', 'Loop2 + 1'), V('Zero', 'width / 0'), V('Cmp', 'width > 800'), V('Pick', 'if(width > 800, 1, 2)'), V('Unknown', 'nothing + 1'), V('Txt', '"a"')]],
  wall: [[V('Vol', 'length * height * thickness'), V('Area', 'length * height'), V('Ratio', 'thickness / height'), V('M', 'max(length, height)')]],
  window: [[V('Glass', '(width - 100) * (height - 100)'), V('Sill m', 'sill / 1000'), V('Count', '2')]],
};
const dimsets = { door: [{ width: 900, height: 2100, sill: 0 }, { width: 1000.5, height: 2000 }, {}, null], wall: [{ length: 5000, height: 2700, thickness: 200 }, { length: NaN, height: 3000, thickness: 150 }], window: [{ width: 1200, height: 1500, sill: 900 }] };
out.pure.work = [];
for (const kind of ['door', 'wall', 'window']) for (const vals of sets[kind]) for (const d of dimsets[kind]) out.pure.work.push({ kind, vals, d, r: clean(TV.workOut(kind, vals, d)) });
out.pure.work.push({ kind: 'chair', vals: sets.door[0], d: {}, r: clean(TV.workOut('chair', sets.door[0], {})) });
out.pure.work.push({ kind: 'door', vals: [], d: {}, r: clean(TV.workOut('door', [], {})) });
out.pure.problem = [['door', sets.door[0]], ['door', [V('a', 'width * height')]], ['wall', sets.wall[0]], ['window', sets.window[0]], ['window', [V('a', 'width * width * width * width')]], ['door', [V('a', 'sill + width * 1')]]].map(([k, v]) => [k, v, clean(TV.valuesProblem(k, v))]);
const wv = (kind, vals, v) => { const r = TV.withValue(kind, vals, v); return clean(r); };
out.pure.with = [
  wv('door', [], V('Clear', 'width * height')), wv('door', [V('Clear', 'width * height')], V(' clear ', 'width', 'ft')), wv('door', [], V('', '1')), wv('door', [], V('width', '1')), wv('door', [], V('a', '')),
  wv('door', [], V('a', 'z'.repeat(501))), wv('door', [], V('a', 'width + 1')), wv('door', Array.from({ length: 8 }, (_, i) => V('n' + i, '1')), V('extra', '1')), wv('door', Array.from({ length: 8 }, (_, i) => V('n' + i, '1')), V('n3', '2')),
  wv('door', [], V('a', 'width', 'bogus')), wv('wall', [], V('a', 'length * 2', 'cm')),
];
const wo = (kind, vals, name) => clean(TV.withoutValue(kind, vals, name));
out.pure.without = [wo('door', [V('a', 'width'), V('b', 'a * 2')], 'a'), wo('door', [V('a', 'width'), V('b', 'a * 2')], 'b'), wo('door', [V('a', 'width')], ' A '), wo('door', [V('a', 'width')], 'zz')];
const tm = TV.cleanTypeValues([{ kind: 'door', key: 'D', values: [V('Area', 'width * height'), V('Wd', 'width'), V('Num', '3')] }, { kind: 'window', key: 'F', values: [V('Area', 'width * height'), V('Wd', 'width * height')] }, { kind: 'wall', key: 'W', values: [V('Wd', 'length'), V('Bad', 'length + 1')] }]);
out.pure.types = clean([...TV.typeValueTypes(tm)]);
// on the base model
const ed0 = await B.load(text), w0 = new B.ModelWriter(B.WebIFC, ed0.api, ed0.mid);
const walls = WM.readWalls(w0);
out.walls = walls.map((x) => ({ id: x.id, typeKey: x.typeKey, len: x.len, height: x.height, t: x.t }));
const wk = walls[0].typeKey;
const run = (w, s) => {
  switch (s.fn) {
    case 'save': { const r = TV.saveTypeValues(s.kind, s.key, s.values)(w); return { id: r.id }; }
    case 'read': return { list: mapJ(TV.readTypeValues(w)) };
    case 'reader': { const rd = TV.typeValueReader(w); return { got: s.q.map(([i, n]) => { const x = rd(walls[i].id, n); return x ? { value: x.value, type: x.type, from: x.from, name: x.name, own: x.own, calc: x.calc } : null; }) }; }
    default: throw new Error(s.fn);
  }
};
const sc = async (name, steps) => out.ops.push(await scenario(B, name, text, steps, run));
const wvals = [V('Vol', 'length * height * thickness'), V('Len', 'length / 1000', 'm'), V('T', 'thickness', 'cm')];
await sc('save+read', [{ fn: 'read' }, { fn: 'save', kind: 'wall', key: wk, values: wvals }, { fn: 'read' }, { fn: 'save', kind: 'door', key: 'D1', values: sets.door[0].slice(0, 2) }, { fn: 'read' }, { fn: 'save', kind: 'wall', key: wk, values: [] }, { fn: 'read' }]);
await sc('reader', [{ fn: 'save', kind: 'wall', key: wk, values: wvals }, { fn: 'reader', q: [[0, 'Vol'], [0, ' len '], [1, 'T'], [0, 'nothing'], [2, 'Vol'], [3, 'vol']] }]);
await sc('reader.none', [{ fn: 'reader', q: [[0, 'Vol']] }]);
out.wk = wk;
process.stdout.write(JSON.stringify(out));
