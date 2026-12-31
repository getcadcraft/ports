// Node oracle for fillet-section.js, edge-run.js and wall-rule.js (PartCraft 0.17.0).
// Run: node tests/oracle_js/fillet_edge_wall_oracle.mjs <partcraft-0.17.0>/app > tests/data/fillet_edge_wall_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const imp = (f) => import(pathToFileURL(path.join(appDir, f)).href);
const FS = await imp('fillet-section.js');
const ER = await imp('edge-run.js');
const WR = await imp('wall-rule.js');
const J = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? String(v) : v)));

// ---- fillet-section
const feats = [{}, { section: 'conic' }, { section: 'conic', rho: 0.3 }, { section: 'conic', rho: 9 }, { section: 'conic', rho: -1 }, { section: 'tangent', weight: 1.7 },
  { section: 'tangent', weight: 0 }, { section: 'tangent', weight: 50 }, { section: 'curvature' }, { section: 'circular' }, { section: 'nope' }, { section: 3 }, { rho: '0.4' }, { weight: null }, { rho: NaN }, { weight: Infinity }, { section: 'tangent', weight: 0.2 }, { section: 'conic', rho: 0.95 }, { section: 'conic', rho: 0.05 }];
const sections = feats.map((f) => ({ f: J(f), section: FS.sectionOf(f), rho: FS.rhoOf(f), weight: FS.weightOf(f) }));
const turns = [0, 1e-7, 1e-6, 0.01, 0.5, 1, Math.PI / 2, 100 * Math.PI / 180, 100 * Math.PI / 180 + 1e-8, 2, 2.5, 3, Math.PI - 1e-3];
const handles = [];
for (const t of turns) for (const w of [undefined, 0.2, 1, 1.5, 3]) handles.push({ turn: t, weight: w ?? null, h: FS.tangentHandle(t, w) });
const pts = [
  [[0, 0], [10, 0], [10, 10]], [[0, 0, 0], [10, 0, 0], [10, 10, 0]], [[0, 0, 0], [5, 0, 0], [10, 0, 0]], [[0, 0], [10, 0], [0, 0]],
  [[0, 0, 0], [10, 0, 0], [15, 10, 0]], [[1, 2, 3], [4, 8, 3], [9, 2, 7]], [[0, 0], [10, 0], [18, 3]], [[0, 0], [10, 0], [10, 0]],
];
const turnList = pts.map(([a, x, b]) => ({ a, x, b, turn: FS.turnAt(a, x, b) }));
const curves = [];
for (const [a, x, b] of pts) for (const [sec, rho] of [['circular', 0.5], ['conic', 0.5], ['conic', 0.2], ['curvature', 0.5], ['tangent', 1], ['tangent', 2.5], ['tangent', 0.3]]) {
  for (const count of [1, 2, 4, 8]) curves.push({ a, x, b, section: sec, rho, count, pts: FS.sectionPoints(a, x, b, sec, rho, count), curve: FS.sectionCurve(a, x, b, sec, rho) });
}
// ---- edge-run builds
const P = (name, o, n) => ({ name, type: 'plane', o, n });
const C = (name) => ({ name, type: 'cylinder' });
const L = (a, b, faces, key) => ({ type: 'line', a, b, faces, key });
const ARC = (a, b, at, c, n, faces, key) => ({ type: 'circle', a, b, at, circ: { c, n }, faces, key });
const s = Math.SQRT1_2;
const builds = {
  split: { faces: [P('top', [0, 0, 0], [0, 0, 1]), P('side', [0, 0, 0], [-1, 0, 0]), P('side2', [0, 0, 0], [-1, 0, 0]), P('other', [0, 0, 0], [0, 1, 0])],
    edges: [L([0, 0, 0], [0, 0, 5], ['top', 'side'], 'k0'), L([0, 0, 5], [0, 0, 10], ['top', 'side'], 'k1'), L([0, 0, 12], [0, 0, 20], ['top', 'side'], 'k2'),
      L([0, 0, 10], [0, 0, 12], ['top', 'other'], 'k3'), L([0, 0, 20], [0, 0, 30], ['side', 'top'], 'k4'), L([0, 0, 30], [0, 0, 40], ['top', 'side2'], 'k5'), L([3, 0, 0], [3, 0, 9], ['top', 'side'], 'k6'),
      L([0, 0, 40], [0, 0, 41], ['top', 'top'], 'k7'), L([0, 0, 50], [0, 0, 50], ['top', 'side'], 'k8')] },
  stadium: { faces: [P('top', [0, 0, 0], [0, 0, 1]), P('s1', [0, 0, 0], [0, -1, 0]), P('s2', [0, 10, 0], [0, 1, 0]), C('cr'), C('cl')],
    edges: [L([0, 0, 0], [10, 0, 0], ['top', 's1'], 'e0'), ARC([10, 0, 0], [10, 10, 0], [10 + 5, 5, 0], [10, 5, 0], [0, 0, 1], ['top', 'cr'], 'e1'),
      L([10, 10, 0], [0, 10, 0], ['top', 's2'], 'e2'), ARC([0, 10, 0], [0, 0, 0], [-5, 5, 0], [0, 5, 0], [0, 0, 1], ['top', 'cl'], 'e3')] },
  lineArc: { faces: [P('top', [0, 0, 0], [0, 0, 1]), P('s1', [0, 0, 0], [0, -1, 0]), C('cr')],
    edges: [L([0, 0, 0], [10, 0, 0], ['top', 's1'], 'e0'), ARC([10, 0, 0], [15, 5, 0], [10 + 5 * s, 5 - 5 * s, 0], [10, 5, 0], [0, 0, 1], ['top', 'cr'], 'e1'),
      L([15, 5, 0], [15, 20, 0], ['top', 's1'], 'e2')] },
  swapped: { faces: [P('top', [0, 0, 0], [0, 0, 1]), P('top2', [0, 0, 0.00001], [0, 0, 1]), P('a', [0, 0, 0], [1, 0, 0]), P('b', [0, 0, 0], [0, 1, 0])],
    edges: [L([0, 0, 0], [5, 0, 0], ['a', 'top'], 'q0'), L([5, 0, 0], [9, 0, 0], ['top2', 'b'], 'q1'), L([9, 0, 0], [12, 0, 0], ['b', 'top'], 'q2'), L([12, 0, 0], [15, 0, 0], ['top', 'a'], 'q3')] },
  nocirc: { faces: [P('top', [0, 0, 0], [0, 0, 1])], edges: [{ type: 'circle', a: [0, 0, 0], b: [1, 0, 0], at: [0.5, 0.5, 0], faces: ['top', 'top2'], key: 'x' }, L([1, 0, 0], [2, 0, 0], ['top', 'top2'], 'y'), { type: 'spline', a: [2, 0, 0], b: [3, 0, 0], faces: ['top', 'top2'], key: 'z' }] },
};
const runs = [];
for (const [name, b] of Object.entries(builds)) {
  b.edges.forEach((_, ei) => {
    const excl = [];
    runs.push({ build: name, ei, run: ER.edgeRun(b, ei).map((r) => [r.i, r.swapped]), runsOn: ER.runsOn(b, ei), excl });
    if (b.edges.length > 3) { const ex = [(ei + 1) % b.edges.length]; runs.push({ build: name, ei, run: ER.edgeRun(b, ei, (i) => !ex.includes(i)).map((r) => [r.i, r.swapped]), runsOn: null, excl: ex }); }
  });
}
runs.push({ build: 'split', ei: 99, run: ER.edgeRun(builds.split, 99).map((r) => [r.i, r.swapped]), runsOn: ER.runsOn(builds.split, 99), excl: [] });
runs.push({ build: 'split', ei: -1, run: ER.edgeRun(builds.split, -1).map((r) => [r.i, r.swapped]), runsOn: ER.runsOn(builds.split, -1), excl: [] });
// ---- wall-rule
const raws = [null, undefined, 3, 'x', [], {}, { wall: 2 }, { wall: 0 }, { wall: 1e6 }, { draft: 0 }, { draft: 31 }, { draft: 30 }, { clearance: 0.2, ribShare: 1.5 }, { clearance: 101 }, { ribShare: 0 }, { ribShare: 10 }, { wall: '2' }, { wall: 2, junk: 1, draft: 5, clearance: 0.3, ribShare: 2 }, { wall: NaN }];
const reads = raws.map((r) => ({ raw: J(r), out: J(WR.readWallRule(r)) }));
const rules = [{ wall: 2 }, { draft: 3 }, { clearance: 0.25 }, { wall: 2.2, ribShare: 0.7 }, { wall: 2, draft: 4, clearance: 0.3, ribShare: 1.3 }, { wall: 1.1, ribShare: 1.1 }, {}, null];
const steps = [{ type: 'shell', t: 3 }, { type: 'draft', angle: 2 }, { type: 'draft', angle: 2, angle2: 4 }, { type: 'lipgroove', gap: 0.1 }, { type: 'hardware', kind: 'standoff' }, { type: 'hardware', kind: 'standoff', ribDraft: 2 },
  { type: 'hardware', kind: 'hinge' }, { type: 'hardware', kind: 'spline' }, { type: 'hardware', kind: 'screw' }, { type: 'extrude' }, { type: 'shell', t: 3, followWall: true }];
const values = [], starts = [];
for (const r of rules) for (const f of steps) {
  const part = { features: [], ...(r ? { wallRule: r } : {}) };
  values.push({ rule: J(r), f: J(f), v: J(WR.ruleValues(part, f)) });
  for (const given of [{}, { t: 1, angle: 5, followWall: false }]) { const g = J(f); const ret = WR.startFromRule(part, g, given); starts.push({ rule: J(r), f: J(f), given, ret, g: J(g) }); }
}
const applies = [];
for (const r of rules) {
  const part = { wallRule: r, features: steps.map((f, i) => ({ id: 'f' + i, ...J(f), followWall: i % 3 !== 1 ? true : undefined })) };
  const before = J(part);
  const ch = WR.applyWallRule(part);
  applies.push({ before, changed: ch, after: J(part) });
}
const sets = [];
{ const part = { features: [] }; const run = (k, v) => { const e = WR.setRuleValue(part, k, v); sets.push({ k, v: J(v), err: e, wallRule: J(part.wallRule ?? null) }); };
  run('wall', 2); run('draft', 5); run('draft', 40); run('wall', 0); run('nope', 1); run('wall', ''); run('draft', null); run('draft', undefined); run('clearance', 0.5); run('ribShare', 11); run('ribShare', 2); run('clearance', '0.5'); run('clearance', null); run('ribShare', null); run('wall', 1e-6); run('wall', 1e5); run('wall', 1e5 + 1); run('draft', -0); run('draft', NaN); run('draft', 30); }
const typedIn = ['5', ' 5 ', '+5', '-5.5', '.5', '5.', '5.5.5', '', ' ', 'abc', '1e3', '0x10', '-.5', '+.', '.', '1 2', '\t3\n', '00012', '١٢', '1_0'];
const typedOut = typedIn.map((s) => ({ s, v: J(WR.typed(s)) }));
const fol = rules.map((r) => { const part = { wallRule: r, features: steps.map((f, i) => ({ id: 'f' + i, ...J(f), followWall: i % 2 === 0 ? true : undefined })) }; return { n: WR.followers(part).length, share: WR.ribShare(part) }; });
console.log(JSON.stringify({ sections, handles: J(handles), turnList: J(turnList), curves: J(curves), builds, runs, reads, rules: J(rules), steps: J(steps), values, starts, applies, sets, typedOut, fol: J(fol) }));
