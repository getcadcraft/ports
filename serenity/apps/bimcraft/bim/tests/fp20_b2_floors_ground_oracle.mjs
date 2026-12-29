// Node oracle for model-floors.js (BimCraft 0.17.0): groundSamples, groundUnder, edgeBands, gapUnderCorner.
// Writes <out-dir>/fp20_b2_floors_ground_oracle.json.
//   node tests/fp20_b2_floors_ground_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, quiet } from './wall_e_common.mjs';
const out = process.argv[2], B = await boot(process.argv[4]);
const MF = await B.imp('model-floors.js');
const sq = (x, y, w, h) => [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
const POLYS = [sq(0, 0, 3000, 2000), sq(0, 0, 30000, 30000), sq(-5000, -5000, 1000, 1000), sq(0, 0, 60000, 100), [[0, 0], [8000, 0], [8000, 3000], [3000, 3000], [3000, 9000], [0, 9000]], [[0, 0], [4000, 0], [0, 4000]], [[0, 0], [1000, 0], [2000, 0]], [[0, 0], [100, 0]], [[5, 5]], [], sq(0, 0, 1, 1), sq(0.3, 0.3, 700.7, 400.1), [[0, 0], [10000, 0], [10000, 10000], [0, 10000], [5000, 5000]], sq(0, 0, 25000, 14000), [[0, 0], [20000, 0], [20000, 400], [0, 400]]];
// ground lookups the Rust test builds by the same formulas
const GROUNDS = { plane: (x, y) => 0.001 * x + 0.0005 * y + 120, flat: () => 250, hole: (x, y) => (x > 2500 ? null : 0.002 * x), nan: (x, y) => (y > 1000 ? NaN : 7 + y / 100), none: () => null, hill: (x, y) => 500 - Math.hypot(x - 2000, y - 1500) / 10, centre_out: (x, y) => (Math.hypot(x - 1500, y - 1000) < 400 ? null : 100 + x / 50) };
const rec = { samples: [], under: [], bands: [], gap: [] };
for (const p of POLYS) { let r, th = null; try { r = clean(quiet(() => MF.groundSamples(p))); } catch (e) { th = String(e.message); } rec.samples.push({ points: p, result: r, threw: th }); }
for (const p of POLYS.filter((x) => x.length >= 3)) for (const [gn, g] of Object.entries(GROUNDS)) for (const m of ['high', 'low', 'mid', 'other', undefined]) { let r, th = null; try { r = clean(quiet(() => MF.groundUnder(p, m, g))); } catch (e) { th = String(e.message); } rec.under.push({ points: p, ground: gn, measure: m ?? null, result: r, threw: th }); }
for (const fa of [null, undefined, { hostTop: 0, hostBottom: 0 }, { hostTop: 200, hostBottom: -100 }, { hostTop: 100, hostBottom: -300 }, { hostTop: 100.4, hostBottom: 0.2 }, { hostTop: 100.6, hostBottom: -0.6 }, { hostTop: NaN, hostBottom: 50 }])
  for (const [offset, thickness] of [[0, 150], [100, 150], [-50, 100], [0, 0], [300, 20.5]]) rec.bands.push({ fa: clean(fa) ?? null, undef: fa === undefined, offset, thickness, result: clean(MF.edgeBands({ fa, offset, thickness })) });
// gapUnderCorner has a ground only where tin.js is loaded: here none, so its answer is null whatever the floor
{
  const ed = await B.load(B.fixtures.adoptFixture()), w = new B.ModelWriter(B.WebIFC, ed.api, ed.mid);
  for (const f of [{ storey: undefined, points: POLYS[0], offset: 0, thickness: 150, id: 1 }, { storey: 5, points: POLYS[0], offset: 0, thickness: 150, id: 1 }]) rec.gap.push({ result: clean(quiet(() => MF.gapUnderCorner(w, f))) });
}
rec.grounds = Object.fromEntries(Object.entries(GROUNDS).map(([k, g]) => [k, g.toString()]));
fs.writeFileSync(path.join(out, 'fp20_b2_floors_ground_oracle.json'), JSON.stringify(rec));
console.log('bytes', fs.statSync(path.join(out, 'fp20_b2_floors_ground_oracle.json')).size, rec.samples.map((s) => s.result?.length ?? s.threw).join(','), 'gap', JSON.stringify(rec.gap));
