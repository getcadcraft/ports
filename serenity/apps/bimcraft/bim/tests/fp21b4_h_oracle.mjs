// Node oracle for hexToRgb / packPoints / rgQuantities (res-terrain-regions.js) and uppermost (res-terrain-ifc.js), BimCraft 0.17.0.
// These four are not exported, so their source text is cut out of the files and evaluated here. Writes data/fp21b4_h_oracle.json:
//   node tests/fp21b4_h_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
const OUT = process.argv[2], APP = path.join(path.resolve(process.argv[3]), 'app');
const lines = (f) => fs.readFileSync(path.join(APP, f), 'utf8').split('\n');
const cut = (f, start) => { const L = lines(f), i = L.findIndex((l) => l.startsWith(start)); if (i < 0) throw new Error('not found: ' + start); if (L[i].endsWith('{') === false) return L[i]; let j = i; while (L[j] !== '}') j++; return L.slice(i, j + 1).join('\n'); };
const round = (v, d = 6) => { const r = Math.round(v * 10 ** d) / 10 ** d; return Object.is(r, -0) ? 0 : r; };
const val = (v) => { if (v === null || v === undefined) return null; if (typeof v === 'object' && 'value' in v) return v.value; return v; };
const REGION_QTO = 'Qto_TerrainRegionQuantities';
const hexToRgb = new Function('return ' + cut('res-terrain-regions.js', 'const hexToRgb = ').replace(/^const hexToRgb = /, ''))();
const packPoints = new Function('round', 'return ' + cut('res-terrain-regions.js', 'const packPoints = ').replace(/^const packPoints = /, ''))(round);
const rgQuantities = new Function('REGION_QTO', 'val', 'return ' + cut('res-terrain-regions.js', 'export function rgQuantities').replace(/^export /, ''))(REGION_QTO, val);
const uppermost = new Function('return ' + cut('res-terrain-ifc.js', 'function uppermost').replace(/^/, ''))();
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
let seed = 99; const rnd = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };
const cases = [];
const add = (fn, args, f) => { let out; try { out = clean(f()); } catch (e) { out = { throws: String(e.message) }; } cases.push({ fn, args, out }); };
for (const h of ['#59a047', '59A047', '#FFFFFF', '#000000', '#12345', '#1234567', 'zzzzzz', '', null, undefined, '# 59a047', '##59a047', '#59a04g', '#ABCDEF', 'abcdef\n', 42, '#00ff0']) add('hexToRgb', [h === undefined ? null : h], () => hexToRgb(h));
const u = (mm) => mm / 1000, u2 = (mm) => mm / 25.4;
for (const [pts, unit] of [[[[0, 0], [1000, 0], [1000, 2000]], 1000], [[[1234.5678, -0.0004], [0.0005, 0.0015]], 1], [[[100, 200], [300, 400]], 25.4], [[], 1], [[[-0.0004, 12345678.9]], 1000], [[[1e-9, 2e21]], 1000], [[[1000.0005, 2000.0004]], 1000]]) add('packPoints', [pts, unit], () => packPoints({ u: (mm) => mm / unit }, pts));
const qlist = (items) => ({ defNamed: () => ({ line: { Quantities: items.map((_, i) => ({ value: i })) } }), api: { GetLine: (m, i) => items[i] }, mid: 0 });
const sq = [[0, 0], [4000, 0], [4000, 3000], [0, 3000]], tri3 = [[0, 0], [10, 0], [0, 10]];
for (const [items, pts, depth] of [[[], sq, 150], [[{ Name: { value: 'GrossArea' }, AreaValue: { value: 12 } }, { Name: { value: 'SurfaceArea' }, AreaValue: { value: 12.4 } }, { Name: { value: 'Volume' }, VolumeValue: { value: 1.8 } }], sq, 150], [[{ Name: { value: 'GrossArea' }, AreaValue: { value: 12 } }], sq, 100], [[{ Name: { value: 'Volume' }, VolumeValue: { value: 0 } }], sq, 100], [[{ Name: { value: 'Other' }, AreaValue: { value: 5 } }], tri3, 10], [[{ Name: 'GrossArea', AreaValue: '7' }], sq, 10], [[{ Name: { value: 'SurfaceArea' } }], sq.slice().reverse(), 200], [[], [], 5]]) add('rgQuantities', [items.map((p) => ({ Name: val(p.Name), v: Number(val(p.AreaValue ?? p.VolumeValue)) })), pts, depth], () => rgQuantities(qlist(items), { points: pts, depth }));
add('rgQuantities', [[], sq, 150], () => rgQuantities(null, { points: sq, depth: 150 }));
const P = (x, y, z) => ({ x, y, z });
const mk = (n, layers) => { const t = []; for (let l = 0; l < layers; l++) for (let i = 0; i < n; i++) for (let j = 0; j < n; j++) { const z0 = 1000 - l * 150 + 20 * Math.sin(i + j); const a = P(i * 500, j * 500, z0), b = P(i * 500 + 500, j * 500, z0 + 5), c = P(i * 500, j * 500 + 500, z0 - 5), d = P(i * 500 + 500, j * 500 + 500, z0); t.push([a, b, c, true], [b, d, c, true]); } return t; };
const closed = (n) => { const t = mk(n, 1); const under = t.map(([a, b, c]) => [P(a.x, a.y, -500), P(c.x, c.y, -500), P(b.x, b.y, -500), false]); const side = [[P(0, 0, 0), P(0, 0, 1000), P(500, 0, 0), false]]; return [...t, ...under, ...side]; };
const asArgs = (tris) => tris.map(([a, b, c, up]) => ({ p: [a, b, c], up }));
for (const tris of [mk(3, 1), mk(3, 2), mk(4, 3), closed(3), [], mk(2, 1).map(([a, b, c]) => [a, b, c, false]), mk(2, 1).map(([a, b, c], i) => [a, b, c, i % 2 === 0]), [[P(0, 0, 0), P(10, 0, 0), P(0, 10, 0), true], [P(0, 0, 5), P(10, 0, 5), P(0, 10, 5), true]], [[P(0, 0, 0), P(10, 0, 0), P(0, 10, 0), true], [P(0, 0, 0.3), P(10, 0, 0.3), P(0, 10, 0.3), true]], [[P(0, 0, 0), P(10, 0, 0), P(20, 0, 0), true], [P(0, 0, 3), P(10, 0, 3), P(0, 10, 3), true]]]) add('uppermost', [asArgs(tris)], () => uppermost(tris).map(([a, b, c, up]) => ({ p: [a, b, c], up })));
fs.writeFileSync(path.join(OUT, 'fp21b4_h_oracle.json'), JSON.stringify({ cases }));
console.log('cases', cases.length, 'bytes', fs.statSync(path.join(OUT, 'fp21b4_h_oracle.json')).size);
