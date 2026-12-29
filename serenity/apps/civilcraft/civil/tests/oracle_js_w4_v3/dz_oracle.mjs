// APP=<0.17.0 app folder> node --import ./loader.mjs dz_oracle.mjs > ../data/site3d_design_oracle.json   (APP defaults to ./app)
// site3d-design.js designSplit: the proposed surface alone and the existing ground clipped, by whole triangles and along outlines.
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const T = await imp('tin.js'), D = await imp('site3d-design.js');
let seed = 7; const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
const pts = [];
for (let i = 0; i <= 14; i++) for (let j = 0; j <= 14; j++) pts.push({ x: 1000 + i * 10 + rnd() * 3, y: 2000 + j * 10 + rnd() * 3, z: 50 + 3 * Math.sin(i / 3) + 2 * Math.cos(j / 4) });
const eg = T.buildSurface({ points: pts, breaklines: [] }).surface;
const pad = [{ x: 1040, y: 2040 }, { x: 1085, y: 2045 }, { x: 1080, y: 2090 }, { x: 1035, y: 2085 }];
const inside = (x, y) => T.pointInPoly(x, y, pad);
// the proposed surface: the ground with a pad raised (3 m), a ditch lowered, a strip beyond the ground's edge
const fpts = pts.filter((p) => p.x < 1120).map((p) => ({ x: p.x, y: p.y, z: p.z + (inside(p.x, p.y) ? 3 : 0) + (p.y > 2100 && p.y < 2112 ? -1.2 : 0) }));
for (const p of pad) fpts.push({ x: p.x, y: p.y, z: eg.elevationAt(p.x, p.y, 1e-6) + 3 });
fpts.push({ x: 1160, y: 2060, z: 52 }, { x: 1165, y: 2090, z: 53 }, { x: 1162, y: 2030, z: 51 });
const fg = T.buildSurface({ points: fpts, breaklines: [{ name: 'pad', pts: [...pad, pad[0]].map((p) => ({ ...p, z: eg.elevationAt(p.x, p.y, 1e-6) + 3 })) }] }).surface;
const raw = (s) => s && { X: Array.from(s.X), Y: Array.from(s.Y), Z: Array.from(s.Z), tris: Array.from(s.tris), ox: s.ox, oy: s.oy };
const res = (r) => ({ ok: r.ok, why: r.why ?? null, proposed: raw(r.proposed), clipped: raw(r.clipped), nProposed: r.nProposed ?? null, nClipped: r.nClipped ?? null, nKept: r.nKept ?? null });
const ring2 = [{ x: 1100, y: 2100 }, { x: 1125, y: 2100 }, { x: 1112, y: 2125 }];
const cases = [
  { name: 'whole', args: {} },
  { name: 'tol', args: { tol: 2 } },
  { name: 'rings', args: { rings: [pad] } },
  { name: 'rings2', args: { rings: [pad, ring2, [{ x: 1, y: 1 }, { x: 2, y: 2 }]] } },
  { name: 'ringsSmall', args: { rings: [[{ x: 1, y: 1 }, { x: 2, y: 2 }]] } },
];
const out = cases.map((c) => ({ name: c.name, args: c.args, r: res(D.designSplit(eg, fg, c.args)) }));
out.push({ name: 'nosurface', args: {}, r: res(D.designSplit(eg, null)) }, { name: 'nosurface2', args: {}, r: res(D.designSplit(null, fg)) });
console.log(JSON.stringify({ eg: raw(eg), fg: raw(fg), cases: out }));
