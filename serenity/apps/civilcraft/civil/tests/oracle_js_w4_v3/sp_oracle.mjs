// APP=<0.17.0 app folder> node --import ./loader.mjs sp_oracle.mjs > ../data/site3d_solar_pit_oracle.json   (APP defaults to ./app)
// site3d-solar.js solarMesh and site3d-pit.js pitMesh / pitLines over site3d.js meshBuilder.
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const S = await imp('site3d.js'), SO = await imp('site3d-solar.js'), PT = await imp('site3d-pit.js');
const dump = (B) => { const r = B.done(); return { positions: Array.from(r.positions), normals: Array.from(r.normals), colors: Array.from(r.colors), indices: Array.from(r.indices), owners: r.owners, triOwner: Array.from(r.triOwner) }; };
const O = { x: 5, y: -3, z: 20 }, exag = 2;
const L = (x, y, z) => [x - O.x, y - O.y, (z - O.z) * exag];
const table = (x, y, z, tilt) => ({ corners: [[x, y, z], [x + 4, y, z], [x + 4, y + 2, z + tilt], [x, y + 2, z + tilt]] });
const solarList = [
  { id: 'a1', name: 'North array', plan: { tables: [table(0, 0, 21, 0.5), table(6, 0, 21.2, 0.5), table(12, 0, 19.9, 0.5), table(0, 5, 22, -0.4), { corners: [[1, 1, 1], [1, 1, 1], [1, 1, 1], [1, 1, 1]] }] } },
  { id: 'a2', name: 'South array', plan: { tables: [table(30, 30, 25, 0.8)] } },
];
const ground = (x, y) => (x > 25 ? null : 20 + 0.01 * x + 0.02 * y);
const cases = [];
for (const g of [null, ground]) { const B = S.meshBuilder(); const n = SO.solarMesh(B, solarList, L, g); cases.push({ ground: !!g, n, out: dump(B) }); }
const big = [{ id: 'big', name: 'Big', plan: { tables: Array.from({ length: 6100 }, (_, i) => table((i % 100) * 5, Math.floor(i / 100) * 3, 21, 0.3)) } }];
const bigB = S.meshBuilder(); const nBig = SO.solarMesh(bigB, big, L, null);
const pits = [
  { id: 'p1', name: 'Pit one', road: { pts: [[0, 0, 30], [10, 0, 28], [10, 10, 26], [0, 12, 24]], width: 6 }, benches: [{ z: 30, loops: [[[0, 0], [20, 0], [20, 20], [0, 20]], [[5, 5], [15, 5], [15, 15]]] }, { z: 24, loops: [[[2, 2], [8, 2], [8, 8]]] }] },
  { id: 'p2', name: 'No road', road: null, benches: [{ z: 10, loops: [[[0, 0], [1, 0], [1, 1]]] }] },
  { id: 'p3', name: 'Short road', road: { pts: [[0, 0, 1]], width: 3 }, benches: [] },
  { id: 'p4', name: 'No width', road: { pts: [[0, 0, 1], [1, 1, 1]], width: 0 } },
  { id: 'p5', name: 'Width undefined', road: { pts: [[0, 0, 1], [3, 1, 1], [3, 1, 2]] } },
  { id: 'p6', name: 'Narrow', road: { pts: [[0, 0, 5], [4, 0, 5], [8, 3, 6]], width: 2.5 } },
];
const pb = S.meshBuilder(); const nPit = PT.pitMesh(pb, pits, L);
console.log(JSON.stringify({ origin: O, exag, solarList, ground: { z0: 20, sx: 0.01, sy: 0.02, xmax: 25 }, solar: cases, big: { n: nBig, tris: bigB.done().indices.length / 3, owners: bigB.done().owners }, pits, pit: { n: nPit, out: dump(pb) }, lines: Array.from(PT.pitLines(pits, L)) }));
