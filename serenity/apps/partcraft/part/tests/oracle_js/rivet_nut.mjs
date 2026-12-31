// Node oracle for rivet-nut.js (0.17.0): the table helpers, measureHole on hand-built meshes, rivetReport, rivetProblem, rivetCheck.
//   node tests/oracle_js/rivet_nut.mjs <partcraft-0.17.0>/app > tests/data/rivet_nut_oracle.json
// The language function is a stub that returns the key and its fills, so the words are compared as key and fills.
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const R = await import(pathToFileURL(path.join(appDir, 'rivet-nut.js')).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const say = (k, v) => k + '|' + Object.entries(v || {}).map(([a, b]) => a + '=' + b).join(';');
const tryit = (fn) => { try { return { v: fn() }; } catch (e) { return { threw: e.constructor.name }; } };

// ---- meshes: boxes with outward counter-clockwise faces
function box(lo, hi, flip = false) {
  const [x0, y0, z0] = lo, [x1, y1, z1] = hi;
  const P = [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]];
  const T = [[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7], [0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7]];
  return { P, T: flip ? T.map(([a, b, c]) => [a, c, b]) : T };
}
const join = (...bs) => { const P = [], T = []; for (const b of bs) { const n = P.length; P.push(...b.P); T.push(...b.T.map((t) => t.map((i) => i + n))); } return { P, T }; };
const mesh = (b, f = (p) => p) => ({ positions: b.P.flatMap((p) => f(p)), indices: b.T.flat() });
const rot = (ax, ay) => (p) => { const [x, y, z] = p; const y1 = y * Math.cos(ax) - z * Math.sin(ax), z1 = y * Math.sin(ax) + z * Math.cos(ax); return [x * Math.cos(ay) + z1 * Math.sin(ay), y1, -x * Math.sin(ay) + z1 * Math.cos(ay)]; };
const meshes = {
  plate2: mesh(box([0, 0, 0], [40, 30, 2])),
  plate3: mesh(box([0, 0, 0], [40, 30, 3.25])),
  plate2flip: mesh(box([0, 0, 0], [40, 30, 2], true)),
  stack: mesh(join(box([0, 0, 0], [40, 30, 2]), box([0, 0, 5], [40, 30, 8]))),
  tilted: mesh(box([0, 0, 0], [40, 30, 2]), rot(0.3, 0.2)),
  ell: mesh(join(box([0, 0, 0], [40, 30, 2]), box([0, 0, 2], [40, 3, 20]))),
  thick: mesh(box([0, 0, 0], [40, 30, 12])),
  tube: mesh(join(box([0, 0, 0], [40, 5, 20]), box([0, 25, 0], [40, 30, 20]))),
  slab: mesh(box([-100, -100, 0], [100, 100, 1.5])),
  empty: { positions: [], indices: [] },
  nan: { positions: [NaN, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1], indices: [0, 1, 2, 1, 2, 3] },
  outOfRange: { positions: [0, 0, 0, 1, 0, 0, 0, 1, 0], indices: [0, 1, 2, 0, 1, 9] },
  partial: { positions: [0, 0, 0, 10, 0, 0, 0, 10, 0, 0, 0, 5], indices: [0, 1, 2, 1, 2] },
  degenerate: { positions: [0, 0, 0, 1, 1, 1, 2, 2, 2], indices: [0, 1, 2] },
  single: { positions: [-10, -10, 0, 10, -10, 0, 0, 10, 0], indices: [0, 1, 2] },
};
const dirs = [[0, 0, 1], [0, 0, -1], [1, 0, 0], [0.6, 0, 0.8], [0, 0, 0], [0.95, 0.31224989991991997, 0]];
const centres = [[20, 15, -1], [20, 15, 1], [5, 5, -3], [1, 29, -1], [20, 15, 6.5], [0.5, 0.5, -1], [50, 50, -1], [20, 15, 10]];
const measures = [];
for (const [name, m] of Object.entries(meshes)) for (const o of centres) for (const d of dirs) {
  const n = Math.hypot(...d) || 1;
  const din = d.map((v) => v / n);
  const r = tryit(() => R.measureHole(m, o, din));
  measures.push({ mesh: name, o, din: jn(din), want: jn(r) });
}
// ---- marks by hand, for the report
const mk = (wall, edge = null, exit = wall === null ? null : wall) => ({ wall, entry: wall === null ? null : 0, exit, edge });
const marksSets = [
  [], [mk(null)], [mk(2)], [mk(2), mk(2)], [mk(2), mk(2.5)], [mk(2), mk(3)], [mk(0.2)], [mk(7)], [mk(1.2), mk(1.2, 3)], [mk(3.0001)], [mk(2, 9)], [mk(2, 12.5), mk(2, 30)], [mk(0.5)], [mk(5.5)], [mk(5.6)], [mk(3.5, 5)],
  [mk(2), mk(null)], [mk(1, null, 1.5), mk(2)], [mk(2, 6.5)], [mk(2, 7.5)], [mk(2.00004), mk(2)], [mk(2.2), mk(1.9)],
];
const fs = [];
for (const screw of ['M3', 'M5', 'M10', 'M7', undefined]) for (const grip of [undefined, 0, 1, '1']) for (const through of [true, false]) fs.push({ type: 'hole', kind: 'rivetnut', screw, grip, through, depth: 20 });
const reports = [];
for (const f of fs) for (let i = 0; i < marksSets.length; i++) for (const depth of [20, 1.5]) {
  if (depth !== 20 && !(i % 3 === 0)) continue;
  reports.push({ f: jn(f), marks: i, depth, want: jn(tryit(() => R.rivetReport(f, marksSets[i], depth, say))) });
}
// ---- problems
const problems = [];
for (const screw of ['M3', 'M6', 'M10', 'M9', '', undefined, 5]) for (const extra of [{}, { far: 'cbore' }, { far: 'csink' }, { far: 'none' }, { taper: 2 }, { taper: 0 }, { printShape: 'hex' }, { printShape: 'round' }, { printShape: '' }, { grip: 1, through: false, depth: 12 },
  { grip: 1, through: false, depth: 13 }, { through: false, depth: 9.9 }, { through: false, depth: 10 }, { through: true, depth: 1 }, { through: false, depth: 7.3333 }, { through: false }, { through: false, depth: NaN }, { through: false, depth: 12.5, grip: 0 }]) {
  const f = { type: 'hole', kind: 'rivetnut', screw, ...extra };
  problems.push({ f: jn(f), want: jn(tryit(() => R.rivetProblem(f))) });
}
// ---- rivetCheck on meshes
const checks = [];
for (const [name, m] of Object.entries(meshes)) for (const screw of ['M4']) for (const grip of [undefined, 1]) for (const d of [[0, 0, 1], [0, 0, -1]]) for (const cs of [[[20, 15, -1]], [[20, 15, -1], [5, 5, -1]], [[20, 15, 1], [3, 3, 1], [50, 50, 1]]]) {
  const f = { screw, grip, through: true, depth: 20 };
  checks.push({ mesh: name, f: jn(f), din: d, centres: cs, want: jn(tryit(() => R.rivetCheck(f, m, cs, d, 20, say))) });
}
const noMesh = jn(tryit(() => R.rivetCheck({ screw: 'M4', through: true }, null, [[0, 0, 0]], [0, 0, 1], 5, say)));
// ---- the small helpers
const bodies = [];
for (const size of ['M3', 'M4', 'M5', 'M6', 'M8', 'M10', 'M2', undefined]) for (const grip of [undefined, 0, 1, 2]) bodies.push({ size: size ?? null, grip: grip ?? null, body: jn(tryit(() => R.rivetBody(size, grip))), d: jn(tryit(() => R.rivetBodyD(size))), nut: jn(R.rivetNut(size)) });
const gripTexts = [0.5, 2, 3, 3.5, 2.25, 1.0004, 0.05, 6, 2.3333333, 12.34567, 0, -1.5, 1e-10, 0.1 + 0.2, 4.4999999999].map((v) => ({ v, want: R.gripText(v) }));
const parts = [{ features: [] }, { features: [{ type: 'hole', kind: 'rivetnut' }] }, { features: [{ type: 'hole', kind: 'nut' }, { type: 'pocket', kind: 'rivetnut' }] }, { features: [{ type: 'extrude' }, { type: 'hole', kind: 'rivetnut' }] }].map((p) => ({ p, want: R.usesRivetNut(p) }));
process.stdout.write(JSON.stringify({ table: jn(R.RIVET_NUTS), sizes: R.RIVET_SIZES, extra: [R.LONG_EXTRA, R.BLIND_SPARE], meshes, marksSets: jn(marksSets), measures, reports, problems, checks, noMesh, bodies, gripTexts, parts }));
