// APP=<0.17.0 app folder> node --import ./loader.mjs rail_corridor_oracle.mjs > ../data/corridor_rail_oracle.json   (loader: see ../oracle_js_w5_v1/README.md)
// corridor.js 0.17: corridorPatch with A.rail.on (a TRACK; mid sections keep no shape): sections with sec.track, the ballast top and the daylight from the cess edge, the lines
// (SLP_L, BSH_R, BTOE_L, CESS_R ...), info.rail (plan, rail, units, quantities, at(sta)). Surface, curved alignment with a vertical curve.
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const C = await imp('corridor.js'), AL = await imp('alignment.js'), PR = await imp('profile.js'), T = await imp('tin.js'), RL = await imp('rail.js');
const pis = [{ x: 0, y: 0, r: 0 }, { x: 200, y: 0, r: 0 }, { x: 400, y: 120, r: 300 }, { x: 600, y: 120, r: 0 }];
const pvis = [{ sta: 0, z: 103, L: 0 }, { sta: 300, z: 106, L: 60 }, { sta: 640, z: 102, L: 0 }];
const pts = [];
for (let x = -100; x <= 800; x += 25) for (let y = -150; y <= 300; y += 25) pts.push({ x, y, z: 100 + 4 * Math.sin(x / 90) + 3 * Math.cos(y / 70) });
const surface = T.buildSurface({ points: pts, breaklines: [] }).surface;
const al = AL.buildAlignment({ pis, start: 0 }), pr = PR.buildProfile(pvis);
const scen = {};
for (const units of ['m', 'ft']) {
  const d = RL.railDefaults(units);
  scen[units + '_single'] = { units, rail: { ...d, on: true, speed: 120, minSpeed: 60, id: 'r1', name: 'Track 1' } };
  scen[units + '_double'] = { units, rail: { ...d, on: true, tracks: 2, speed: 160, id: 'r2', name: 'Two' } };
  scen[units + '_off'] = { units, rail: { ...d, on: false }, step: 40 };
}
const out = [];
for (const [k, s] of Object.entries(scen)) {
  const asm = { ...C.defaultAssembly(s.units), step: s.step || 25, rail: s.rail };
  const r = C.corridorPatch(surface, al, pr, asm, { units: s.units });
  const N = (r.info.sections || []).length;   // the whole track (with its shape) only at the first, middle and last section: the oracle stays small
  const sec = (r.info.sections || []).map((q, i) => ({ sta: q.sta, L: q.det ? q.det.L : q.L, R: q.det ? q.det.R : q.R, track: q.track ? (i === 0 || i === N >> 1 || i === N - 1 ? q.track : { ...q.track, shape: undefined }) : null, slopes: q.slopes || null }));
  const rail = r.info.rail ? { plan: r.info.rail.plan, rail: r.info.rail.rail, units: r.info.rail.units, quantities: r.info.rail.quantities, at: [0, 37.5, 250, 333.3, 777].map((s0) => r.info.rail.at(s0)) } : null;
  out.push({ k, units: s.units, rail: s.rail, step: s.step || 25, r: { problems: r.problems, region: r.region && r.region.length, breaklines: r.breaklines.length, points: r.points.length, sections: sec, rail,
    lines: Object.entries(r.info.lines).map(([n, v]) => ({ k: n, n: v.length, sx: v.reduce((a, q) => a + q.x, 0), sy: v.reduce((a, q) => a + q.y, 0), sz: v.reduce((a, q) => a + q.z, 0) })) } });
}
console.log(JSON.stringify({ pis, pvis, pts, cases: out }));
