// node --import ./loader.mjs lg2_oracle.mjs > landscape_grade_items_oracle.json   (APP = the 0.17.0 app folder; default ./app)
// landscape/grade.js gradeItems: the grading objects, then paving, planted areas with a level and freeform objects that cut, in the
// stack's order (stack.js orderItems), each item's patch on a surface.
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = resolve(process.env.APP || './app');
const imp = (f) => import(pathToFileURL(resolve(APP, f)).href);
const G = await imp('landscape/grade.js'), HS = await imp('landscape/hardscape.js'), PL = await imp('landscape/planted.js'), ST = await imp('landscape/stack.js'), T = await imp('tin.js');
const plane = (x, y) => 100 + 0.03 * x + 0.02 * y + 0.8 * Math.sin(x / 11) * Math.cos(y / 9);
const pts = [];
for (let x = -20; x <= 220; x += 10) for (let y = -20; y <= 180; y += 10) pts.push({ x, y, z: plane(x, y) });
const surface = T.buildSurface({ points: pts, breaklines: [] }).surface;
const sq = (x0, y0, x1, y1) => [{ x: x0, y: y0 }, { x: x1, y: y0 }, { x: x1, y: y1 }, { x: x0, y: y1 }];
const cube = (s) => { const p = []; for (const z of [0, s]) for (const [x, y] of [[0, 0], [s, 0], [s, s], [0, s]]) p.push(x, y, z); return p; };
const rawGrading = [
  { id: 'l1', kind: 'platform', name: 'Pad', pts: sq(20, 20, 50, 45), z: 101, cut: 3, fill: 3 },
  { id: 'l2', kind: 'berm', name: 'Berm', pts: sq(70, 20, 95, 40), height: 3, cut: 3, fill: 2 },
  { id: 'l3', kind: 'swale', name: 'Swale', pts: [{ x: 100, y: 100 }, { x: 140, y: 110 }, { x: 180, y: 105 }], depth: 1, bottom: 2, side: 3 },
  { id: 'l4', kind: 'area', name: 'Free', pts: sq(20, 100, 60, 140), spots: [{ id: 's1', x: 40, y: 120, z: 103 }], contours: [] },
  { id: 'l5', kind: 'platform', name: 'Slope', pts: sq(150, 20, 190, 50), z: null, fall: { pct: 2, dir: 90 }, cut: 3, fill: 3 },
  { id: 'l6', kind: 'platform', name: 'Off', pts: sq(500, 500, 520, 520), z: 101, cut: 3, fill: 3 },
];
const grading = G.cleanGrading(rawGrading, 'ft');
const hardscape = HS.cleanHardscape([{ id: 'l20', kind: 'paving', name: 'Plaza', pts: sq(110, 40, 140, 70), grade: true, z: 102 }, { id: 'l21', kind: 'paving', name: 'NoGrade', pts: sq(110, 80, 120, 90) }], 'ft');
const areas = PL.cleanAreas([{ id: 'l30', kind: 'lawn', name: 'Lawn', pts: sq(160, 120, 200, 160), level: 104.5 }, { id: 'l31', kind: 'bed', name: 'Bed', pts: sq(10, 150, 30, 170) }], 'ft');
const freeform = [
  { id: 'l40', name: 'Rock', base: 'cut', baseZ: 101.5, cut: 3, fill: 3, at: { x: 120, y: 140, rot: 30 }, mesh: { positions: cube(6000), indices: [] } },
  { id: 'l41', name: 'Rock2', base: 'cut', baseZ: null, cut: 2, fill: 2, at: { x: 80, y: 60, rot: 0 }, mesh: { positions: cube(4000), indices: [] } },
  { id: 'l42', name: 'Follows', base: 'follow', cut: 3, fill: 3, at: { x: 60, y: 160, rot: 0 }, mesh: { positions: cube(3000), indices: [] } },
];
const sm = (v) => ({ n: v.length, sx: v.reduce((a, p) => a + p.x, 0), sy: v.reduce((a, p) => a + p.y, 0), sz: v.reduce((a, p) => a + (p.z ?? 0), 0) });
const sum = (p) => ({ problems: p.problems.length, region: p.region ? sm(p.region) : null, points: sm(p.points || []), breaklines: (p.breaklines || []).map((b) => ({ name: b.name, ...sm(b.pts) })), info: p.info ? { kind: p.info.kind ?? null, z: p.info.z ?? null, z0: p.info.z0 ?? null, poly: p.info.poly ? p.info.poly.length : null } : null });
const out = [];
for (const stack of [undefined, ['l40', 'l20', 'l1'], ['l30', 'zz', 'l3', 'l3', 'l41'], 'str', ['L1', 'l2']]) {
  for (const units of ['ft', 'm']) {
    const ls = { grading, hardscape, areas, freeform, ...(stack === undefined ? {} : { stack }) };
    const lsOut = { stack: stack === undefined ? '$undefined' : stack };
    const items = G.gradeItems(ls, units);
    out.push({ units, stack: lsOut.stack, items: items.map((i) => ({ id: i.id, kind: i.kind, name: i.name, patch: sum(i.patch(surface)) })) });
  }
}
out.push({ units: 'ft', ls: null, items: G.gradeItems(null, 'ft').map((i) => i.id) });
out.push({ units: 'ft', ls: {}, items: G.gradeItems({}, 'ft').map((i) => i.id) });
console.log(JSON.stringify({ pts, ls: { grading, hardscape, areas, freeform }, cases: out }));
