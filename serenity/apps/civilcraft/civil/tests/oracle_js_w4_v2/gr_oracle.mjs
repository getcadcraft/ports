// node --import ./loader.mjs gr_oracle.mjs > geo_run_pit_link_oracle.json   (APP = the 0.17.0 app folder; default ./app)
// geo-run.js runPit / pitLoops / runLink / runCover on saved items, in feet and metres, over a surface.
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const R = await imp('geo-run.js'), T = await imp('tin.js');
const hill = (x, y) => 100 + 0.02 * x + 0.01 * y + 25 * Math.exp(-(((x - 500) / 150) ** 2 + ((y - 300) / 150) ** 2)) + 3 * Math.sin(x / 40);
const pts = [];
for (let x = 0; x <= 1000; x += 50) for (let y = 0; y <= 600; y += 50) pts.push({ x, y, z: hill(x, y) });
const surface = T.buildSurface({ points: pts, breaklines: [] }).surface;
const samples = [];
for (let i = 0; i < 14; i++) samples.push({ x: 20 + ((i * 37) % 60), y: 15 + ((i * 53) % 70), z: 10 + ((i * 29) % 40), grade: 0.5 + ((i * 7) % 11) / 4 });
const pit = (o) => ({ id: 'p1', name: 'Pit', nx: 10, ny: 9, nz: 6, size: [10, 10, 8], origin: [0, 0, 0], density: 2.6, samples, price: 40, recovery: 0.9, processCost: 8, miningCost: 2, slope: 45, rampOn: 'no', rampWidth: 0, rampGrade: 0.1, phases: 0, oreCapacity: 0, moveCapacity: 0, discount: 0.1, ...o });
const link = (o) => ({ a: { x: 100, y: 100, h: 30 }, b: { x: 900, y: 500, h: 20 }, f: 6, k: 1.3333333333333333, clutter: 5, pt: 30, gt: 35, gr: 35, sensitivity: -85, terrain: 'average', towerWidth: 0, towerSolidity: 0.3, antennaArea: 1, wind: 40, towerWeight: 50, footing: 4, towerLegs: 4, legCapacity: 300, loadFactor: 1.5, legE: 200, legI: 500, legLength: 3, legK: 1, ...o });
const cover = (o) => ({ tx: { x: 500, y: 300, h: 30 }, f: 2, pt: 30, gt: 10, gr: 0, sensitivity: -90, rxH: 2, range: 400, step: 40, k: 1.3333333333333333, clutter: 3, ...o });
const norm = (v) => JSON.parse(JSON.stringify(v, (k, x) => (ArrayBuffer.isView(x) ? Array.from(x) : x)));
const pits = [], links = [], covers = [];
const pitSpecs = [pit({}), pit({ rampOn: 'yes', rampWidth: 6, phases: 3 }), pit({ phases: 4, oreCapacity: 20000, moveCapacity: 60000, discount: 0.08 }), pit({ rampWidth: 8, rampGrade: 0.08, slope: 50 }), pit({ phases: 1, moveCapacity: 30000 }), pit({ samples: [] }), pit({ price: 0.01 })];
for (const units of ['m', 'ft']) for (const p of pitSpecs) {
  let r, err = null;
  try { r = R.runPit(p, units); } catch (e) { err = String(e.message || e); }
  pits.push({ units, item: p, out: err ? null : norm({ ...r }), err, loops: err ? null : norm(R.pitLoops(r)) });
}
for (const units of ['m', 'ft']) for (const l of [link({}), link({ towerWidth: 1.2 }), link({ towerWidth: 1.2, legCapacity: 5, legI: 5, towerWeight: 400 }), link({ a: { x: 100, y: 100, h: 3 }, b: { x: 900, y: 500, h: 3 }, clutter: 15 }), link({ terrain: 'water', f: 11 }), link({ a: { x: 5000, y: 5000, h: 10 } })])
  for (const gnd of [surface, null]) links.push({ units, item: l, ground: gnd ? true : false, out: norm(R.runLink(l, units, gnd)) });
for (const units of ['m', 'ft']) for (const c of [cover({}), cover({ range: 60, step: 10 }), cover({ tx: { x: 9000, y: 9000, h: 10 } }), cover({ range: 4000, step: 10 }), cover({ clutter: 0, f: 5, sensitivity: -70 })])
  for (const gnd of [surface, null]) covers.push({ units, item: c, ground: gnd ? true : false, out: norm(R.runCover(c, units, gnd)) });
console.log(JSON.stringify({ pts, pits, links, covers }));
