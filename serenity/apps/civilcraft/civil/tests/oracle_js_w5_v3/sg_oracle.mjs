// APP=<0.17.0 app folder> node --import ../oracle_js_w4_v4/loader.mjs sg_oracle.mjs > ../data/site_scene_glue_oracle.json   (APP defaults to ./app; run from tests/oracle_js_w5_v3)
// site3d.js siteInput(project) and buildSite3D(input) on projects that hold what the glue composes: a railway built as a track, a road, ground PV
// arrays on the terrain (one over a pit's hole), open pits (one cut into the ground with a haul ramp, one cut without a ramp, one left out of the
// view), in m and ft, WITH ground and WITHOUT (the corridors then stand on a flat stand-in ground and no pit or array is drawn).
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const I = await imp('i18n.js'); I.init({ strings: JSON.parse(readFileSync(resolve(APP, 'lang/en.json'), 'utf8')) });
const PJ = await imp('project.js'), RL = await imp('rail.js'), S3 = await imp('site3d.js'), GS = await imp('geo-state.js'), PV = await imp('pit-view.js');
const sum = (a, f) => a.reduce((s, q) => s + f(q), 0);
const sumA = (a) => { let s = 0; for (let i = 0; i < a.length; i++) s += a[i]; return s; };
const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? '$' + (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const out = {};
for (const units of ['m', 'ft']) for (const withGround of [true, false]) {
  const K = units === 'm' ? 1 : 3.28084;
  const p = new PJ.Project();
  const s = p.state; s.units = units;
  const al = (id, name, pis, pv, extra = {}) => ({ id, name, pis, start: 0, pvis: pv, ...extra });
  const rail = { ...RL.railDefaults(units), on: true };
  s.alignments = [
    al('a1', 'Main line', [{ x: 0, y: 0 }, { x: 300 * K, y: 0 }, { x: 500 * K, y: 100 * K, r: 400 * K }, { x: 700 * K, y: 300 * K }], [{ sta: 0, z: 100 }, { sta: 760 * K, z: 104 }], { rail, design: { speed: units === 'm' ? 120 : 75, unit: units === 'm' ? 'km/h' : 'mph' }, corridor: { on: true } }),
    al('a2', 'Road', [{ x: 0, y: 200 * K }, { x: 400 * K, y: 200 * K }], [{ sta: 0, z: 100 }, { sta: 200 * K, z: 103.337 }, { sta: 400 * K, z: 101 }], { corridor: { on: true } }),
  ];
  const samples = Array.from({ length: 14 }, (_, i) => ({ x: 20 + ((i * 37) % 60), y: 15 + ((i * 53) % 70), z: 10 + ((i * 29) % 40), grade: 0.5 + ((i * 7) % 11) / 4 }));
  const pit = (id, o) => ({ id, name: id, nx: 10, ny: 9, nz: 6, size: [10, 10, 8], origin: [0, 0, 0], density: 2.6, price: 40, recovery: 0.9, processCost: 8, miningCost: 2, slope: 45, samples, ...o });
  const geo = GS.cleanGeo({ pits: [pit('pa', { origin: [600 * K, 450 * K, 40 * K], cut: 'yes', rampOn: 'yes', rampWidth: 6, slope: 45, size: [10 * K, 10 * K, 8 * K] }), pit('pb', { origin: [100 * K, 380 * K, 60 * K], size: [8 * K, 8 * K, 6 * K], cut: 'yes' }), pit('pc', { origin: [300 * K, 380 * K, 60 * K], size: [8 * K, 8 * K, 6 * K], show3d: 'no', cut: 'yes' })] }, units, (v, pre) => (v ? String(v) : pre + '0'));
  geo.pits.forEach((q, i) => { q.samples = q.samples.map((m) => ({ ...m, x: q.origin[0] + (m.x / 10) * q.size[0] * 0.8, y: q.origin[1] + (m.y / 10) * q.size[1] * 0.8, z: q.origin[2] + (m.z / 50) * q.size[2] * 5 })); });
  s.geo = geo;
  s.solar = { arrays: [{ id: 'sa1', name: 'Array', region: { kind: 'poly', pts: [{ x: 20 * K, y: 260 * K }, { x: 140 * K, y: 260 * K }, { x: 140 * K, y: 340 * K }, { x: 20 * K, y: 340 * K }] }, keep: [], ground: 'auto', site: { lat: 45, lon: -100 }, module: null, options: {} },
    { id: 'sa2', name: 'Elsewhere', region: { kind: 'poly', pts: [{ x: 2000 * K, y: 2000 * K }, { x: 2100 * K, y: 2000 * K }, { x: 2100 * K, y: 2100 * K }] }, keep: [], ground: 'auto', site: { lat: 45, lon: -100 }, module: null, options: {} }] };
  if (withGround) {
    const g = []; let n = 1;
    for (let x = -50; x <= 900; x += 25) for (let y = -50; y <= 650; y += 25) g.push({ n: String(n++), x: x * K, y: y * K, z: (96 + 0.015 * x + 0.01 * y + 2 * Math.sin(x / 70)) * K, d: 'G' });
    p.setPoints(g, 'ground');
  }
  p.h.reset(p.state);
  const input = S3.siteInput(p);
  const sc = S3.buildSite3D(input, {});
  const ps = PV.pitScene(p);
  const surf = (z) => (z ? { n: z.X.length, tris: z.tris.length / 3, sz: sumA(z.Z) } : null);
  out[`${units}_${withGround ? 'ground' : 'none'}`] = enc({
    state: { alignments: s.alignments, geo: s.geo, solar: s.solar },
    eg: surf(input.eg), fg: surf(input.fg), contoursEg: input.contours.eg.length, contourPts: sum(input.contours.eg, (c) => c.pts.length), contourZ: sum(input.contours.eg, (c) => c.z),
    pitCut: input.pitCut, pitNotes: input.pitNotes,
    pits: input.pits.map((q) => ({ id: q.id, name: q.name, road: q.road ? { n: q.road.pts.length, s: sum(q.road.pts, (t) => t[0] + t[1] + t[2]), width: q.road.width } : null, benches: q.benches.length, z: sum(q.benches, (b) => b.z), loops: sum(q.benches, (b) => b.loops.length), pts: sum(q.benches, (b) => sum(b.loops, (l) => sum(l, (t) => t[0] + t[1]))) })),
    solar: input.solar.map((q) => ({ id: q.id, name: q.name, count: q.plan.count, kwp: q.plan.kwp, tables: q.plan.tables.length, sx: sum(q.plan.tables, (t) => sum(t.corners, (c) => c[0] + c[1] + c[2])) })),
    tracks: input.tracks.map((t) => ({ id: t.id, name: t.name, n: t.sections.length, units: t.units, tr: sum(t.sections, (q) => q.track.z0 + q.track.E) })),
    corridors: input.corridors.length,
    scene: { meshes: sc.meshes.map((m) => ({ key: m.key, tris: m.indices.length / 3, pos: sumA(m.positions) })), lines: sc.lines.map((l) => ({ key: l.key, n: l.positions.length / 6 })), notes: sc.notes, counts: sc.counts },
    sceneGround: ps.ground ? { n: ps.ground.X.length } : null,
  });
}
console.log(JSON.stringify(out));
