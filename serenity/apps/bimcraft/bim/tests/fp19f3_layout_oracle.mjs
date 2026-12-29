// The Node oracle for mep-model.js mepLayout / layoutFit (BimCraft 0.17.0): the parts of pipe and duct runs with the 0.17 fittings table, the
// catalogue lengths, double tees (MW.1002), fixture fittings (MW.1162), taps (MW.1052) and the fallback of layoutFit.
//   node tests/fp19f3_layout_oracle.mjs <out-file> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
import { load, clean } from './fp19f3_lib.mjs';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const M = await load(APP, 'mep-model.js', { stubs: ['model-ops.js', 'model-write.js'], exports: ['layoutFit'] });
const SP = await import(pathToFileURL(path.join(APP, 'mep/pipe-specs.js')).href);
const PIPES = await import(pathToFileURL(path.join(APP, 'mep/pipes.js')).href);
const CLS = PIPES.DEFAULT_CLASS;
const mk = (guid, mat, size, points, x = {}) => ({ guid, kind: 'pipe', system: x.system || 'chw', mat, cls: mat.startsWith('spec:') ? '' : CLS[mat], size, shape: 'round', w: 0, h: 0, slope: 0, flex: false, points, junction: null, valves: [], ends: [false, false], catalogue: false, ...x });
const duct = (guid, w, h, points, x = {}) => ({ guid, kind: 'duct', system: 'supply', mat: '', cls: '', size: '', shape: x.shape || 'rect', w, h, slope: 0, flex: false, points, junction: null, valves: [], ends: [false, false], catalogue: false, ...x });
const specs = [
  { name: 'FitA', id: 'fit-a', sizes: [{ name: '1', od: 33.4, wall: 3.4, e90: 38, teeRun: 29, teeBranch: 29 }, { name: '2', od: 60.3, wall: 3.9, e90: 76, teeRun: 64, teeBranch: 64 }, { name: '3', od: 88.9, wall: 5.5, e90: 114, teeRun: 86, teeBranch: 86 }],
    pairs: [{ from: '2', to: '1', length: 76, run: 64, branch: 60 }, { from: '3', to: '2', length: 90, run: 80, branch: 76 }] },
  { name: 'PlainB', id: 'plain-b', sizes: [{ name: '1', od: 33.4, wall: 3.4 }, { name: '2', od: 60.3, wall: 3.9 }] },
  { name: 'BigC', id: 'big-c', sizes: [{ name: '1', od: 33.4, wall: 3.4, e90: 400, teeRun: 300, teeBranch: 300 }, { name: '2', od: 60.3, wall: 3.9, e90: 500, teeRun: 350, teeBranch: 350 }], pairs: [{ from: '2', to: '1', length: 500 }] },
];
SP.setModelSpecs(specs);
const toJs = (r) => ({ ...r, ends: r.ends.map((e) => (e ? { eq: 'EQ', port: 'p' } : null)) });
const num = (x) => x;
const proj = (p) => {
  const base = { kind: p.kind, ports: (p.ports || []).map((q) => ({ p: q.p, out: q.out, flow: q.flow })) };
  const secOf = (s) => (s ? { label: s.label, w: s.w, h: s.h } : null);
  if (p.kind === 'segment') return { ...base, a: p.a, b: p.b, d: p.d, wd: p.wd };
  if (p.kind === 'bend') return { ...base, p0: p.p0, p1: p.p1, center: p.center, n: p.n, th: p.th, T: p.T, R: p.R, d1: p.d1, d2: p.d2, wd: p.wd, fit: p.fit };
  if (p.kind === 'reducer') return { ...base, a: p.a, b: p.b, d: p.d, wd: p.wd, from: secOf(p.from), to: secOf(p.to), fit: p.fit };
  if (p.kind === 'valve') return { ...base, a: p.a, b: p.b, d: p.d, wd: p.wd, valve: p.valve.kind };
  return { ...base, form: p.form, angle: p.angle, at: p.at, d: p.d, bd: p.bd, m: p.m, mb: p.mb, wd: p.wd, branchGuid: p.branchGuid, branchSec: secOf(p.branchSec), a: p.a, b: p.b, face: p.face, ext: p.ext, down: p.down, fixWhy: p.fixWhy,
    double: p.double, bd2: p.bd2, at2: p.at2, mb2: p.mb2, run2: p.run2, branchSec2: secOf(p.branchSec2), angle2: p.angle2, fit: p.fit };
};
const cases = [];
const run = (name, runs) => {
  const js = runs.map(toJs);
  const L = M.layoutFit(js);
  const out = { error: L.error || null, detail: L.detail || null, runs: [...L.runs].map(([g, v]) => ({ guid: g, fixWhy: v.fixWhy ?? null, parts: (v.parts || []).map(proj) })), noFit: js.filter((r) => r.noFit).map((r) => r.guid) };
  cases.push({ name, runs, out: clean(out) });
};
const X = (v) => [v, 0, 0];
// 1. copper (no table, no catalogue): corner, tee, valve, a wye
run('copper', [
  mk('A', 'copper', '3/4', [[0, 0, 0], [2000, 0, 0], [2000, 1500, 0]], { system: 'cw', valves: [{ s: 1000, kind: 'gate' }] }),
  mk('B', 'copper', '1/2', [[800, 900, 0], [800, 0, 0]], { system: 'cw' }),
  mk('C', 'copper', '3/4', [[2000, 1500, 0], [2000, 2500, 0], [3000, 2500, 0]], { system: 'cw' }),
]);
// 2. steel at the catalogue's lengths and without
for (const cat of [true, false]) run('steel' + (cat ? '-catalogue' : ''), [
  mk('A', 'steel', '2', [[0, 0, 0], [3000, 0, 0], [3000, 2000, 0]], { catalogue: cat }),
  mk('B', 'steel', '1', [[1200, 1500, 0], [1200, 0, 0]], { catalogue: cat }),
  mk('C', 'steel', '2', [[1800, 900, 0], [1800, 0, 0]], { catalogue: cat }),
  mk('D', 'steel', '1', [[3000, 2000, 0], [3000, 3200, 0]], { catalogue: cat }),
  mk('E', 'steel', '1', [[3000, 3200, 0], [4200, 3200, 0], [4200, 4000, 0]], { catalogue: cat }),
  mk('F', 'steel', '1/2', [[2200, 800, 0], [2200, 0, 0]], { catalogue: cat }),
]);
// 3. a spec with a fittings table
run('spec-table', [
  mk('A', 'spec:fit-a', '2', [[0, 0, 0], [3000, 0, 0], [3000, 2000, 0]]),
  mk('B', 'spec:fit-a', '1', [[1200, 1500, 0], [1200, 0, 0]]),
  mk('C', 'spec:fit-a', '2', [[1800, 900, 0], [1800, 0, 0]]),
  mk('D', 'spec:fit-a', '1', [[3000, 2000, 0], [3000, 3200, 0]]),
  mk('E', 'spec:fit-a', '1', [[3000, 3200, 0], [4200, 3200, 0], [4200, 4000, 0]]),
  mk('F', 'spec:fit-a', '3', [[0, 0, 0], [0, -3000, 0]]),
  mk('G', 'spec:fit-a', '2', [[0, -3000, 0], [0, -4500, 0], [900, -4500, 0]]),
  mk('H', 'spec:fit-a', '3', [[-500, 500, 0], [-500, -500, 0]]),
]);
run('spec-plain', [
  mk('A', 'spec:plain-b', '2', [[0, 0, 0], [3000, 0, 0], [3000, 2000, 0]]),
  mk('B', 'spec:plain-b', '1', [[1200, 1500, 0], [1200, 0, 0]]),
  mk('D', 'spec:plain-b', '1', [[3000, 2000, 0], [3000, 3200, 0]]),
]);
// 4. a table whose lengths do not fit: the runs fall back to the run's own sizes
run('spec-fallback', [
  mk('A', 'spec:big-c', '2', [[0, 0, 0], [1000, 0, 0], [1000, 600, 0]]),
  mk('B', 'spec:big-c', '1', [[500, 700, 0], [500, 0, 0]]),
  mk('C', 'spec:big-c', '1', [[1000, 600, 0], [1000, 1000, 0]]),
]);
run('spec-fallback-ok', [
  mk('A', 'spec:big-c', '2', [[0, 0, 0], [4000, 0, 0], [4000, 2600, 0]]),
  mk('B', 'spec:big-c', '1', [[2000, 1500, 0], [2000, 0, 0]]),
]);
run('catalogue-fallback', [
  mk('A', 'steel', '2', [[0, 0, 0], [600, 0, 0], [600, 300, 0]], { catalogue: true }),
  mk('B', 'steel', '1', [[300, 500, 0], [300, 0, 0]], { catalogue: true }),
]);
// 5. double tees and fixture fittings on a vertical drain
const stack = (extra, a, b, host = {}) => [
  mk('H', 'pvc', '4', [[0, 0, 3000], [0, 0, 0]], { system: 'san', ...host }),
  mk('A', 'pvc', a, [[600, 0, 1500], [0, 0, 1500]], { system: 'san', ...extra[0] }),
  mk('B', 'pvc', b, [[-600, 0, 1500], [0, 0, 1500]], { system: 'san', ...extra[1] }),
];
run('double', stack([{}, {}], '2', '2'));
run('double-sizes', stack([{}, {}], '2', '3'));
run('double-fixture', stack([{ junction: 'fixture' }, { junction: 'fixture' }], '2', '3'));
run('double-fixture-2', stack([{ junction: 'fixture' }, { junction: 'fixture' }], '3', '3', { points: [[0, 0, 0], [0, 0, 3000]] }));
run('fixture-one', stack([{ junction: 'fixture' }, {}], '2', '2'));
run('fixture-vent', stack([{ junction: 'fixture', system: 'vent' }, { junction: 'fixture', system: 'vent' }], '2', '2', { system: 'vent' }));
run('fixture-cw', stack([{ junction: 'fixture' }, { junction: 'fixture' }], '2', '2', { system: 'cw' }));
run('fixture-flat', [
  mk('H', 'pvc', '4', [[0, 0, 0], [3000, 0, 0]], { system: 'san' }),
  mk('A', 'pvc', '2', [[1500, 600, 0], [1500, 0, 0]], { system: 'san', junction: 'fixture' }),
  mk('B', 'pvc', '2', [[1500, -600, 0], [1500, 0, 0]], { system: 'san', junction: 'fixture' }),
]);
run('same-side', [
  mk('H', 'pvc', '4', [[0, 0, 0], [3000, 0, 0]], { system: 'san' }),
  mk('A', 'pvc', '2', [[1500, 600, 0], [1500, 0, 0]], { system: 'san' }),
  mk('B', 'pvc', '2', [[1502, 800, 0], [1502, 0, 0]], { system: 'san' }),
]);
run('three', [
  mk('H', 'pvc', '4', [[0, 0, 0], [3000, 0, 0]], { system: 'san' }),
  mk('A', 'pvc', '2', [[1500, 600, 0], [1500, 0, 0]], { system: 'san' }),
  mk('B', 'pvc', '2', [[1502, -800, 0], [1502, 0, 0]], { system: 'san' }),
  mk('C', 'pvc', '2', [[1501, 0, 600], [1501, 0, 0]], { system: 'san' }),
]);
run('far-apart', [
  mk('H', 'pvc', '4', [[0, 0, 0], [3000, 0, 0]], { system: 'san' }),
  mk('A', 'pvc', '2', [[1500, 600, 0], [1500, 0, 0]], { system: 'san' }),
  mk('B', 'pvc', '2', [[1520, -800, 0], [1520, 0, 0]], { system: 'san' }),
]);
run('through', [
  mk('H', 'pvc', '4', [[0, 0, 0], [3000, 0, 0]], { system: 'san' }),
  mk('A', 'pvc', '4', [[1500, 800, 0], [1500, 0, 0]], { system: 'san' }),
  mk('B', 'pvc', '4', [[1500, -800, 0], [1500, 0, 0]], { system: 'san' }),
  mk('Z', 'pvc', '4', [[1500, 800, 0], [1500, 900, 0]], { system: 'san' }),
]);
// 6. a wye
run('wye', [
  mk('H', 'pvc', '4', [[0, 0, 0], [3000, 0, 0]], { system: 'san', slope: 0.02 }),
  mk('A', 'pvc', '2', [[800, 700, 0], [1500, 0, 0]], { system: 'san', junction: 'wye' }),
  mk('B', 'pvc', '2', [[2000, 900, 0], [2000, 0, 0]], { system: 'san', junction: 'wye' }),
]);
run('wye-pair', [
  mk('H', 'pvc', '4', [[0, 0, 0], [3000, 0, 0]], { system: 'san' }),
  mk('A', 'pvc', '2', [[800, 700, 0], [1500, 0, 0]], { system: 'san', junction: 'wye' }),
  mk('B', 'pvc', '2', [[2200, -700, 0], [1502, 0, 0]], { system: 'san', junction: 'wye' }),
]);
// 7. ducts: taps on the top, bottom and side of a rectangular duct, a round one, reducers
const dA = duct('A', 600, 300, [[0, 0, 0], [3000, 0, 0], [3000, 2000, 0]]);
run('duct-top', [dA, duct('T', 300, 200, [[1000, 0, 800], [1000, 0, 0]])]);
run('duct-bottom', [dA, duct('U', 300, 200, [[2000, 0, -800], [2000, 0, 0]])]);
run('duct-side', [dA, duct('S', 300, 200, [[1500, 800, 0], [1500, 0, 0]])]);
run('duct-tap-short', [dA, duct('T', 300, 200, [[1000, 0, 100], [1000, 0, 0]])]);
run('duct-reduce', [dA, duct('R', 400, 300, [[3000, 2000, 0], [3000, 3200, 0]]), duct('Q', 250, 250, [[3000, 3200, 0], [3000, 3600, 0]], { shape: 'round' })]);
run('duct-round', [
  duct('A', 400, 400, [[0, 0, 0], [3000, 0, 0]], { shape: 'round' }),
  duct('T', 250, 250, [[1000, 0, 800], [1000, 0, 0]], { shape: 'round' }),
  duct('S', 300, 300, [[2000, 800, 0], [2000, 0, 0]], { shape: 'round' }),
]);
// 8. a pipe end between two runs; ends fixed to equipment; valves; welds
run('fixed-end', [
  mk('A', 'copper', '3/4', [[0, 0, 0], [2000, 0, 0]], { system: 'cw', ends: [false, true] }),
  mk('B', 'copper', '3/4', [[2000, 0, 0], [2000, 1500, 0]], { system: 'cw' }),
]);
run('valves', [
  mk('A', 'steel', '2', [[0, 0, 0], [2000, 0, 0], [2000, 1500, 0]], { valves: [{ s: 500, kind: 'gate' }, { s: 2300, kind: 'check' }] }),
]);
// 9. refusals
run('points', [mk('A', 'copper', '3/4', [[0, 0, 0], [2000, 0, 0], [2000, 0.7, 0]], { system: 'cw' }), mk('B', 'copper', '3/4', [[0, 0, 0], [0, 0.2, 0]], { system: 'cw' })]);
run('back', [mk('A', 'copper', '3/4', [[0, 0, 0], [2000, 0, 0], [0, 10, 0]], { system: 'cw' })]);
run('valve-kind', [mk('A', 'copper', '3/4', [[0, 0, 0], [2000, 0, 0]], { system: 'cw', valves: [{ s: 500, kind: 'damper' }] })]);
run('valve-past', [mk('A', 'copper', '3/4', [[0, 0, 0], [2000, 0, 0]], { system: 'cw', valves: [{ s: 5000, kind: 'gate' }] })]);
run('short', [mk('A', 'copper', '3/4', [[0, 0, 0], [60, 0, 0], [60, 2000, 0]], { system: 'cw' })]);
run('short-tee', [
  mk('A', 'copper', '1/2', [[0, 0, 0], [100, 0, 0]], { system: 'cw' }),
  mk('B', 'copper', '1/2', [[50, 40, 0], [50, 0, 0]], { system: 'cw' }),
]);
run('short-double', [
  mk('H', 'pvc', '4', [[0, 0, 0], [300, 0, 0]], { system: 'san' }),
  mk('A', 'pvc', '3', [[150, 300, 0], [150, 0, 0]], { system: 'san' }),
  mk('B', 'pvc', '3', [[150, -300, 0], [150, 0, 0]], { system: 'san' }),
]);
fs.writeFileSync(path.resolve(process.argv[2]), JSON.stringify({ specs, cases }));
console.log(cases.length, 'cases', JSON.stringify(cases.map((c) => [c.name, c.out.error, c.out.noFit.length])));
