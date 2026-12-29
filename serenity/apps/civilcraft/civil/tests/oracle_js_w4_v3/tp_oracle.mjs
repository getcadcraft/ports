// APP=<0.17.0 app folder> node --import ./loader.mjs tp_oracle.mjs > ../data/site3d_templates_oracle.json   (APP defaults to ./app)
// site3d-templates.js drapeOf, templateMesh and layerColor: terrain templates (topsoil, gravel, others) on a ground, over site3d.js meshBuilder.
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const S = await imp('site3d.js'), T = await imp('tin.js'), TP = await imp('site3d-templates.js');
let seed = 11; const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
const pts = [];
for (let i = 0; i <= 12; i++) for (let j = 0; j <= 12; j++) pts.push({ x: 500 + i * 10 + rnd() * 2, y: 700 + j * 10 + rnd() * 2, z: 20 + 2 * Math.sin(i / 2.5) + 1.5 * Math.cos(j / 3) });
const surf = T.buildSurface({ points: pts, breaklines: [] }).surface;
const raw = (s) => ({ X: Array.from(s.X), Y: Array.from(s.Y), Z: Array.from(s.Z), tris: Array.from(s.tris), ox: s.ox, oy: s.oy });
const layers = [{ top: 0.15, bottom: 0, kind: 'topsoil' }, { top: 0, bottom: -0.3, material: 'Crushed gravel' }, { top: -0.3, bottom: -0.5 }, { top: -0.5, bottom: -0.9, kind: 'x', name: 'Aggregate' }];
const O = { x: 495, y: 695, z: 15 }, exag = 2;
const L = (x, y, z) => [x - O.x, y - O.y, (z - O.z) * exag];
const skipBox = [545, 745, 560, 760];
const skip = (x, y) => x >= skipBox[0] && x <= skipBox[2] && y >= skipBox[1] && y <= skipBox[3];
const rect = (x0, y0, x1, y1) => [{ x: x0, y: y0 }, { x: x1, y: y0 }, { x: x1, y: y1 }, { x: x0, y: y1 }];
const list = [
  { name: 'A', shape: rect(520, 720, 580, 780), holes: [], layers, owner: { kind: 'pad', id: 'p1', name: 'Pad 1' } },
  { name: 'B clockwise, off the edge', shape: rect(560, 760, 640, 840).reverse(), holes: [], layers: layers.slice(0, 2), owner: { kind: 'terrain-template', id: 'tt2', name: 'B' } },
  { name: 'C holes and skip', shape: rect(510, 710, 600, 800), holes: [rect(530, 730, 540, 740)], skipBox, layers, owner: { kind: 'terrain-template', id: 'tt3', name: 'C' } },
  { name: 'D outside', shape: rect(900, 900, 950, 950), holes: [], layers, owner: { kind: 'x', id: 'x' } },
  { name: 'E tiny', shape: rect(600, 700, 601, 701), holes: [], layers: [{ top: 0.2, bottom: 0 }], owner: { kind: 'feature', id: 'f1', name: 'F' } },
];
const sum = (a) => { a = Array.from(a); let s = 0, w = 0; a.forEach((v, i) => { s += v; w += v * ((i % 13) + 1); }); return { n: a.length, sum: s, wsum: w, first: a.slice(0, 12), last: a.slice(-12) }; };
const dump = (B) => { const r = B.done(); return { positions: sum(r.positions), normals: sum(r.normals), colors: sum(r.colors), indices: sum(r.indices), owners: r.owners, triOwner: sum(r.triOwner) }; };
const drapes = list.map((t) => { const d = TP.drapeOf(surf, t.shape, { holes: t.holes, skip: t.skipBox ? skip : null }); return d && { pts: sum(d.pts.flatMap((p) => [p.x, p.y, p.z])), tris: sum(d.tris), ring: d.ring.map((r) => sum(r.flatMap((p) => [p.x, p.y, p.z]))) }; });
const small = TP.drapeOf(surf, rect(510, 710, 600, 800), { maxPts: 10 });
const B = S.meshBuilder(), labels = [];
const n = TP.templateMesh(B, list.map((t) => ({ ...t, surf, skip: t.skipBox ? skip : null })), L, (...a) => labels.push(a));
const B2 = S.meshBuilder();
const n2 = TP.templateMesh(B2, list.map((t) => ({ ...t, surf, skip: t.skipBox ? skip : null })), L);
console.log(JSON.stringify({ surf: raw(surf), origin: O, exag, list, skipBox, drapes, small: small && { pts: sum(small.pts.flatMap((p) => [p.x, p.y, p.z])), tris: sum(small.tris), ring: small.ring.length }, n, mesh: dump(B), labels, n2, mesh2: dump(B2), colors: [[layers[0], 0], [layers[1], 1], [layers[2], 2], [layers[3], 3], [undefined, 4], [{}, 7]].map(([l, i]) => TP.layerColor(l, i)) }));
