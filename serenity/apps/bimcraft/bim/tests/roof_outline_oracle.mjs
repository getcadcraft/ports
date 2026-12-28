// The Node oracle for roof-outline.js (MW.1654, BimCraft 0.17.0): roofOutline, wallsOutline, edgeWallsFor, cornerMap, lineMap, reshape,
// backToWalls. Writes <out-dir>/roof_outline_oracle.json.
//   node tests/roof_outline_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const REL = path.resolve(process.argv[3]);
const imp = (f) => import(pathToFileURL(path.join(REL, 'app', f)).href);
const RO = await imp('roof-outline.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const clean = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v === undefined ? null : v))));
const tryit = (fn) => { try { return { ok: clean(fn()) }; } catch (e) { return { threw: String(e.message) }; } };
const rect = [[0, 0], [10000, 0], [10000, 6000], [0, 6000]];
const L = [[0, 0], [10000, 0], [10000, 3000], [5000, 3000], [5000, 6000], [0, 6000]];
const moved = [[0, 0], [10000, 0], [10500, 6000], [0, 6000]];
const added = [[0, 0], [10000, 0], [10000, 6000], [5000, 7500], [0, 6000]];
const removed = [[0, 0], [10000, 0], [10000, 6000]];
const shifted = [[0, 0], [10000, 0], [10000, 6000], [0, 6000]].map(([x, y]) => [x + 3, y - 2]);
const cw = rect.slice().reverse();
const outlines = { rect, L, moved, added, removed, shifted, cw, tiny: [[0, 0], [0.5, 0], [0.5, 0.5]], rect2: [[100, 100], [9900, 100], [9900, 5900], [100, 5900]], split: [[0, 0], [5000, 0], [10000, 0], [10000, 6000], [0, 6000]] };
const walls = [{ guid: 'wS', a: [0, 0], b: [10000, 0], t: 200 }, { guid: 'wE', a: [10000, 0], b: [10000, 6000], t: 200 }, { guid: 'wN', a: [10000, 6000], b: [0, 6000], t: 200 }, { guid: 'wW', a: [0, 6000], b: [0, 0], t: 200 }];
const roofs = [
  { seed: [5000, 3000], edges: '', gables: [] }, { seed: [5000, 3000], edges: 'wS=g;wN=g', gables: [] }, { seed: [5000, 3000], edges: '', gables: [0, 2] }, { seed: [5000, 3000], edges: 'wS=p:30:450;wE=n;wW=p::600', gables: [1] },
  { seed: [5000, 3000], points: rect, edges: '@0=g;@2=p:25;@3=n:100', gables: [] }, { seed: [5000, 3000], points: L, edges: '@0=g;@1=g:200;@5=p:40.12345:333.3333', gables: [1, 2] }, { seed: [5000, 3000], points: rect, edges: '', gables: [0, 2] },
  { seed: [5000, 3000], points: rect, edges: '@0=g', gables: [], gutters: { edges: [0, 1, 3], outlets: [{ edge: 0, t: 0.25 }, { edge: 3, t: 0.9 }, { edge: 9, t: 0.5 }, { edge: 1, t: 0.123456 }], drop: 100 }, glazing: { edges: [1, 2], kind: 'x' } },
  { seed: [5000, 3000], points: rect, edges: '@1=n', gables: [], gutters: { edges: 'all', outlets: [{ edge: 2, t: 0.5 }] }, glazing: { edges: [] } }, { seed: [5000, 3000], points: rect, edges: '@1=n', gutters: { outlets: [{ edge: 0, t: 0 }, { edge: -1, t: 1 }] }, glazing: { edges: 'all' } },
  { seed: [1, 1], points: [[0, 0], [1, 1]], edges: 'wS=g', gables: [] }, { seed: [20000, 20000], edges: 'x=y;;=;a=;b=q;c=p:abc:xyz;d=g:1:2', gables: [] }, { seed: [5000, 3000], points: L, edges: '@0=g;@4=p:20', gables: [], gutters: { edges: [0, 1, 2, 3, 4, 5], outlets: [{ edge: 4, t: 0.5 }, { edge: 0, t: 0.5 }] }, glazing: { edges: [4, 5] } },
];
const outs = [{ poly: rect, holes: [], area: 6e7, perimeter: 32000 }, { poly: L, holes: [], area: 4.5e7, perimeter: 32000 }, { poly: [[0, 0], [20000, 0], [20000, 12000], [0, 12000]], holes: [rect.map(([x, y]) => [x + 2000, y + 2000])], area: 1.8e8, perimeter: 64000 }];
const roofOutline = roofs.map((r) => ({ r, out: tryit(() => RO.roofOutline(r, { outlines: outs })) }));
const wallsOutline = roofs.map((r) => ({ r, out: tryit(() => RO.wallsOutline(r, { outlines: outs })) }));
const edgeWallsFor = roofs.map((r) => ({ r, out: tryit(() => RO.edgeWallsFor(r, walls)) }));
const maps = [];
for (const [pk, p] of Object.entries(outlines)) for (const [nk, n] of Object.entries(outlines)) {
  maps.push({ prev: pk, next: nk, corner: tryit(() => RO.cornerMap(p, n)), line: tryit(() => RO.lineMap(p, n)) });
}
const reshapes = [], backs = [];
for (const [ri, r] of roofs.entries()) for (const [pk, p] of Object.entries(outlines)) for (const [nk, n] of Object.entries(outlines)) {
  if ((ri + pk.length + nk.length) % 3) continue;
  const map = n.length === p.length ? RO.cornerMap(p, n) : (ri % 2 ? RO.lineMap(p, n) : RO.cornerMap(p, n));
  reshapes.push({ r: ri, prev: pk, next: nk, map: clean(map), out: tryit(() => RO.reshape(r, walls, p, n, map)) });
}
for (const [ri, r] of roofs.entries()) for (const [ok, o] of Object.entries(outs)) backs.push({ r: ri, outline: o, out: tryit(() => RO.backToWalls(r, walls, o)) });
for (const [ri, r] of roofs.entries()) for (const nk of ['moved', 'rect2', 'shifted', 'split', 'L']) backs.push({ r: ri, outline: { poly: outlines[nk], holes: [], area: 0, perimeter: 0 }, out: tryit(() => RO.backToWalls(r, walls, { poly: outlines[nk] })) });
fs.writeFileSync(path.join(out, 'roof_outline_oracle.json'), JSON.stringify({ outlines, walls, roofs, outs, roofOutline, wallsOutline, edgeWallsFor, maps, reshapes, backs }));
console.log('bytes', fs.statSync(path.join(out, 'roof_outline_oracle.json')).size, 'reshapes', reshapes.length, 'ok', reshapes.filter((x) => x.out.ok).length, 'backs', backs.length, 'ok', backs.filter((x) => x.out.ok).length);
