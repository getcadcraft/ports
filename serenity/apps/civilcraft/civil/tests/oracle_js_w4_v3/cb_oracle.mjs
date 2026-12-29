// APP=<0.17.0 app folder> node --import ./loader.mjs cb_oracle.mjs > ../data/site3d_corridor_body_oracle.json   (APP defaults to ./app)
// site3d-corridor-body.js corridorBodyMesh (+ isGravel) over site3d.js meshBuilder and over site3d-clip.js clipBuilder.
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const S = await imp('site3d.js'), CL = await imp('site3d-clip.js'), CB = await imp('site3d-corridor-body.js'), LS = await imp('site3d-landscape.js');
const C = { asphalt: '#55595e', shoulder: '#8b8e90', concrete: '#c4c0b6', strip: '#7f9b5c', walk: '#d0cbbf', 'cb:cut': '#112233' };
// long arrays are summarised: count, sum, a weighted sum (order sensitive) and the first and last 12 values
const sum = (a) => { a = Array.from(a); let s = 0, w = 0; a.forEach((v, i) => { s += v; w += v * ((i % 13) + 1); }); return { n: a.length, sum: s, wsum: w, first: a.slice(0, 12), last: a.slice(-12) }; };
const dump = (B) => { const r = B.done(); return { positions: sum(r.positions), normals: sum(r.normals), colors: sum(r.colors), indices: sum(r.indices), owners: r.owners, triOwner: sum(r.triOwner) }; };
const det = (x, y0, sgn, z, extra = {}) => [{ x, y: y0, z }, { x, y: y0 + sgn * 3.5, z: z - 0.05, code: 'EOP', layers: extra.layers }, { x, y: y0 + sgn * 5, z: z - 0.1, code: 'SH' }, { x, y: y0 + sgn * 5, z: z - 0.4, code: 'CURB' }, { x, y: y0 + sgn * 9, z: z - 1.2, code: 'DL' }];
const layers = [{ t: 0.05, course: 'surface' }, { t: 0.1, course: 'binder' }, { t: 0.3, course: 'base', material: 'Crushed gravel' }, { t: 0.2, course: 'nonsense' }, { t: 0 }];
const comp = (key, kind, o0, z0, extra = {}) => ({ key, kind, poly: [{ o: o0, z: z0 }, { o: o0 + 1.5, z: z0 }, { o: o0 + 1.5, z: z0 - 0.4 }, { o: o0, z: z0 - 0.4 }], ...extra });
const secs = [];
for (let i = 0; i < 5; i++) {
  const x = i * 10, z = 100 + i * 0.3;
  const s = { sta: x, det: { L: det(x, 0, 1, z, { layers: i < 3 ? layers : undefined }), R: det(x, 0, -1, z) } };
  if (i === 1) s.det.R[1].open = true;
  if (i === 2) s.det.R[1].open = true;
  if (i === 1 || i === 2) s.comps = { L: [comp('c1', 'curb', 3.5, z - 0.05), comp('c2', 'wall', 5, z - 0.1, { material: 'Gravel' }), comp('c3', 'special', 1, z)], R: [] };
  if (i === 2) s.compsBefore = { L: [comp('c1', 'curb', 3.6, z - 0.05), comp('c2', 'wall', 5.2, z - 0.1, { material: 'Gravel' }), comp('c3', 'special', 1, z + 0.1)] };
  if (i === 3) s.compsBefore = { L: [], R: [] };
  secs.push(s);
}
secs[3].det.L[2].z = null;   // a point without a level: that stretch is skipped
secs[4].det.L[4].z = 101.5;
const fallback = [];
for (let i = 0; i < 3; i++) fallback.push({ L: [{ x: i * 5, y: 20, z: 50 }, { x: i * 5, y: 23, z: 50.1 }, { x: i * 5, y: 25, z: 50.2 }, { x: i * 5, y: 29, z: 49 }], R: [{ x: i * 5, y: 20, z: 50 }, { x: i * 5, y: 17, z: 50.1 }, { x: i * 5, y: 15, z: 50.2 }, { x: i * 5, y: 11, z: 51 }], tie: i === 2 });
const tied = [0, 1, 2, 3].map((i) => ({ det: { L: det(i * 6, 40, 1, 70), R: det(i * 6, 40, -1, 70) }, tie: i >= 2 }));
const corners = [{ fan: [[{ x: 1, y: 1, z: 100 }, { x: 5, y: 1, z: 100.2 }, { x: 3, y: 4, z: 100.1 }], [{ x: 5, y: 1, z: 100.2 }, { x: 7, y: 4, z: 100.3 }, { x: 3, y: 4, z: 100.1 }]] }];
const corridors = [{ id: 'c1', name: 'Main', sections: secs, cornerFill: corners }, { id: 'c2', name: 'Fallback', sections: fallback }, { id: 'c3', name: 'Tied', sections: tied }, { id: 'c4', name: 'One', sections: [secs[0]] }];
const O = { x: 3, y: -2, z: 90 }, exag = 2;
const L = (x, y, z) => [x - O.x, y - O.y, (z - O.z) * exag];
const ground = (x, y) => (x > 33 ? null : 98 + 0.02 * x + 0.05 * y);
const compColors = { special: '#ff8800' };
const cases = [];
for (const [name, k, withGround, clip] of [['plain', 1, false, null], ['ground', 0.3048, true, null], ['clipped', 0.3048, true, [[[-2, -8], [30, -8], [30, 8], [-2, 8]]]]]) {
  const B = S.meshBuilder();
  const T = clip ? CL.clipBuilder(B, clip) : B;
  const n = CB.corridorBodyMesh(T, corridors, L, C, { k, compColor: (p) => compColors[p.kind], groundAt: withGround ? ground : null });
  cases.push({ name, k, withGround, clip, n, out: dump(B) });
}
const grav = [[{ material: 'Gravel' }], [{ name: 'AGGREGATE base' }], [{ material: 'Topsoil' }], [{}], [{ name: 0, material: 'crushed' }], [{ material: 'x', name: 'Aggregate' }]].map(([p]) => [p, CB.isGravel(p)]);
console.log(JSON.stringify({ origin: O, exag, corridors, ground: { z0: 98, sx: 0.02, sy: 0.05, xmax: 33 }, compColors, palette: C, cases, gravel: grav }));
