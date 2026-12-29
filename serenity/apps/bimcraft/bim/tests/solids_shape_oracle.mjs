// The Node oracle for solids-shape.js (BimCraft 0.17.0): outlineRing, outlineProblem, offsetRing, maxTaper, extrudeMesh, meshVolume, ringArea, axisSide,
// turnVolume and circleOutline on rectangles, an L, concave and arc outlines. Writes tests/data/solids_shape_oracle.json.
//   node tests/solids_shape_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, quiet } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const S = await B.imp('solids-shape.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const tryit = (fn) => { try { return { ok: clean(quiet(fn)) }; } catch (e) { return { threw: String(e.message) }; } };
const outlines = {
  rect: [[0, 0], [1000, 0], [1000, 600], [0, 600]],
  rectCw: [[0, 0], [0, 600], [1000, 600], [1000, 0]],
  ell: [[0, 0], [2000, 0], [2000, 500], [500, 500], [500, 2000], [0, 2000]],
  tri: [[0, 0], [1200, 0], [600, 900]],
  arc: [[0, 0, 0.5], [1000, 0], [1000, 400], [0, 400]],
  arcNeg: [[0, 0], [1000, 0, -0.4], [1000, 600], [0, 600]],
  circle: S.circleOutline([100, 50], 300),
  straightRun: [[0, 0], [500, 0], [1000, 0], [1000, 600], [0, 600]],
  tiny: [[0, 0], [5, 0], [5, 5], [0, 5]],
  bow: [[0, 0], [1000, 600], [1000, 0], [0, 600]],
  line2: [[0, 0], [100, 0]],
  line2arc: [[0, 0, 1], [100, 0]],
  nan: [[0, NaN], [100, 0], [100, 100]],
  star: [[0, 0], [400, 100], [500, 500], [100, 400], [-200, 600], [-100, 100]],
};
const cases = { ring: [], problem: [], offset: [], taper: [], extrude: [], axis: [], turn: [], misc: [] };
for (const [k, o] of Object.entries(outlines)) {
  const ring = tryit(() => S.outlineRing(o));
  cases.ring.push({ k, outline: o, out: ring });
  cases.problem.push({ k, out: tryit(() => S.outlineProblem(o)) });
  if (!ring.ok || ring.ok.length < 3) continue;
  const r = ring.ok;
  for (const d of [0, 10, -10, 100, 250, 400, -300]) cases.offset.push({ k, d, out: tryit(() => S.offsetRing(r, d)) });
  for (const reach of [0, 100, 500, 2000]) cases.taper.push({ k, reach, out: tryit(() => S.maxTaper(r, reach)) });
  for (const [d1, d2, t] of [[300, 0, 0], [0, 300, 0], [300, 200, 0], [300, 0, 10], [300, 200, 10], [200, 200, -5], [0.005, 0.005, 0], [100, 0, 60], [400, 0, 80]]) {
    const m = tryit(() => S.extrudeMesh(r, d1, d2, t));
    cases.extrude.push({ k, d1, d2, taper: t, out: m, vol: m.ok ? tryit(() => S.meshVolume(m.ok)) : null });
  }
  cases.misc.push({ k, area: S.ringArea(r) });
  for (const axis of [[-100, -100, 1500, -100], [0, 0, 0, 1000], [500, 0, 500, 600], [0, 300, 1000, 300], [0, 0, 0.1, 0.1], [1000, 600, 0, 0], null]) {
    cases.axis.push({ k, axis, side: S.axisSide(r, axis) });
    if (axis && Math.hypot(axis[2] - axis[0], axis[3] - axis[1]) > 0.5) for (const angle of [90, 360]) cases.turn.push({ k, axis, angle, out: tryit(() => S.turnVolume(r, axis, angle)) });
  }
}
cases.misc.push({ k: 'circleOutline', out: S.circleOutline([1, 2], 3) }, { k: 'MAX_TAPER', out: S.MAX_TAPER });
const file = path.join(out, 'solids_shape_oracle.json');
fs.writeFileSync(file, JSON.stringify({ outlines, cases }));
console.log('bytes', fs.statSync(file).size, Object.entries(cases).map(([k, v]) => k + ':' + v.length + '/' + v.filter((c) => c.out?.threw).length).join(' '));
