// MC_APP=<modelcraft-0.17.0>/app node o_pf2_real.mjs <out.json> <manifold-3d>/manifold.js <data/pictureframe_two_real_oracle.json: its option sets, boxes and widths are the inputs>
// picture-frame-two.js (0.17.0) with the real booleans: layoutSolid over each option set of the data file (one frame, side by side, the hinged pair with its
// shells, every refusal), and for the hinged pairs standRange, standAt at 0/30/90/100/150/180 degrees, openedRight at 0/45/90/180 and massOf of each shell; standAt,
// standRange and massOf on five pairs of boxes; the constants and middleWidth. print-solid.js booleanTris on manifold-3d 3.5.4 (cut = subtract, join = union).
// Triangles are summed up (counts, signed volume, area, distinct corners at 1e-6, box). An undefined value is written "@undef", infinity "@inf".
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = path.resolve(process.env.MC_APP || './app');
const M = await (await import(pathToFileURL(path.resolve(process.argv[3])).href)).default();
M.setup();
const PS = await import(path.join(APP, 'print-solid.js'));
const PF = await import(path.join(APP, 'picture-frame-solid.js'));
const P2 = await import(path.join(APP, 'picture-frame-two.js'));
const input = JSON.parse(fs.readFileSync(process.argv[4], 'utf8'));
const cut = (keep, cutters) => PS.booleanTris(M, [keep], [cutters], 'subtract');
const join = (list) => PS.booleanTris(M, list, [], 'union');
const digest = (t) => {
  let vol = 0, area = 0; const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity], seen = new Map();
  for (const [a, b, c] of t) {
    vol += (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6;
    const u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]], v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    area += Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) / 2;
    for (const p of [a, b, c]) { for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], p[k]); hi[k] = Math.max(hi[k], p[k]); } seen.set(p.map((x) => Math.round(x * 1e6)).join(','), p); }
  }
  const us = [0, 1, 2].map((k) => [...seen.values()].reduce((s, p) => s + p[k], 0));
  return { tris: t.length, vol, area, uv: seen.size, us, lo, hi };
};
const rect = (x0, y0, x1, y1) => [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
const box = (x0, y0, z0, x1, y1, z1) => PF.prism(rect(x0, y0, x1, y1), z0, z1);
const results = [];
for (const row of input.results) {
  const o = row.o;
  let r;
  try { r = P2.layoutSolid({ ...o, cut, join }); } catch (e) { results.push({ o, err: { code: e.code, why: e.why ?? null, message: e.message } }); continue; }
  const ok = { stats: r.stats, spots: r.spots, tris: digest(r.tris), geom: r.rings.geom, shells: r.shells ? { a: digest(r.shells.a), b: digest(r.shells.b) } : null, stand: r.stand, hinge: r.hinge ?? null };
  if (r.shells) {
    ok.at = [0, 30, 90, 100, 150, 180].map((w) => ({ w, r: P2.standAt(r.shells.a, r.shells.b, r.hinge.axisZ, w) }));
    ok.opened = [0, 45, 90, 180].map((w) => ({ w, r: digest(P2.openedRight(r, w)) }));
    ok.mass = { a: P2.massOf(r.shells.a), b: P2.massOf(r.shells.b) };
  }
  results.push({ o, ok });
}
const stands = input.stands.map((s) => {
  const a = box(...s.pa), b = box(...s.pb);
  return { pa: s.pa, pb: s.pb, az: s.az, mass: { a: P2.massOf(a), b: P2.massOf(b) }, range: P2.standRange(a, b, s.az), at: [0, 20, 60, 100, 140, 180].map((w) => ({ w, r: P2.standAt(a, b, s.az, w) })) };
});
const consts = { LAYOUTS: P2.LAYOUTS, HINGE: P2.HINGE, STAND_TIP: P2.STAND_TIP, widths: input.consts.widths.map(([o]) => [o, P2.middleWidth(o)]) };
fs.writeFileSync(process.argv[2], JSON.stringify({ results, stands, consts }, (k, v) => (v === undefined ? '@undef' : typeof v === 'number' && !isFinite(v) ? (v > 0 ? '@inf' : v < 0 ? '@-inf' : '@nan') : v)));
