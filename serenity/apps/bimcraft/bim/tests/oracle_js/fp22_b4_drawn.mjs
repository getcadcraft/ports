// Node oracle for sheet-drawn.js (BimCraft 0.17.0): the site, roof and build-up views on made-up numbers. Writes data/fp22_b4_drawn_oracle.json:
//   node tests/oracle_js/fp22_b4_drawn.mjs tests/data <bimcraft-0.17.0 release folder>
import { imp, run, save } from '../fp22_b2_lib.mjs';
const S = await imp('sheet-drawn.js'), E = await imp('dim-ends.js');
const words = { len: (mm) => (Math.round(mm) / 1000).toFixed(2) + ' m', setback: (t) => 'setback ' + t, line: (k) => 'L:' + k, total: (t) => 'total ' + t, side: (k) => 'S:' + k };
const proj = (k) => ([x, y]) => [20 + x * k, 200 - y * k];
const dashes = { none: {}, own: { property: [5, 2], site: [4, 4], eaves: [1, 1] } };
const sites = {
  plain: { ref: 'site', title: 'Site', metric: true, north: [0, 1], outline: [[0, 0], [30000, 0], [30000, 20000], [0, 20000]], footprint: [[[5000, 5000], [15000, 5000], [15000, 12000], [5000, 12000]]], eaves: [[[4500, 4500], [15500, 4500], [15500, 12500], [4500, 12500]]], lines: [], setbacks: [3000, 0, 5000, 2000] },
  full: { ref: 'site', title: 'Site', metric: false, north: [1, 1], outline: [[0, 0], [40000, 0], [38000, 25000], [10000, 30000], [-2000, 12000]], footprint: [[[8000, 6000], [20000, 6000], [20000, 16000], [8000, 16000]], [[22000, 8000], [26000, 8000], [26000, 12000], [22000, 12000]]], eaves: [[[7000, 5000], [21000, 5000], [21000, 17000], [7000, 17000]]],
    lines: [{ pts: [[1000, 1000], [30000, 2000], [30000, 20000]], closed: false, dashed: true, label: 'Fence' }, { pts: [[2000, 2000], [8000, 2000], [8000, 8000]], closed: true, dashed: false }, { pts: [[0, 0]], label: 'dot' }, { pts: [], label: 'none' }, { pts: [[0, 0], [100, 0]], dashed: true, label: 5 }], setbacks: [1500, 2500, 0, -3, 'x'] },
  nosetbacks: { ref: 'a', title: 'b', metric: true, north: [3, 4], outline: [[0, 0], [10, 0], [10, 10]], footprint: [], eaves: [], lines: [], setbacks: [] },
  northless: { ref: 'a', title: 'b', metric: true, north: [0, 0], outline: [[0, 0], [10000, 0], [5000, 8000]], footprint: [], eaves: [], lines: [], setbacks: [100, 100, 100] },
};
const roofs = {
  gable: { ref: 'roof', title: 'Roof', metric: true, roofs: [{ eave: [[0, 0], [10000, 0], [10000, 8000], [0, 8000]], faces: [{ poly: [[0, 0], [10000, 0], [10000, 4000], [0, 4000]], down: [0, -1], slope: '30°' }, { poly: [[0, 4000], [10000, 4000], [10000, 8000], [0, 8000]], down: [0, 1], slope: '30°', at: [5000, 6000] }, { poly: [[0, 0], [1, 0], [1, 1]], slope: 'flat' }], lines: [{ kind: 'ridge', a: [0, 4000], b: [10000, 4000] }, { kind: 'hip', a: [0, 0], b: [10, 0] }, { kind: 'valley', a: [0, 0], b: [5000, 5000] }], walls: [[[0, 0], [10000, 0], [10000, 8000], [0, 8000]]], openings: [[[1000, 1000], [2000, 1000], [2000, 2000], [1000, 2000]], [[0, 0], [1, 1]]] }], segs: [100, 100, 600, 600, 1, 2, 3, 4, 5, 6] },
  imperial: { ref: 'r', title: 't', metric: false, roofs: [{ eave: [[0, 0], [5000, 0], [5000, 5000]], faces: [], lines: [], walls: [], openings: [] }, { eave: [[6000, 0], [9000, 0], [9000, 3000]], faces: [{ poly: [[6000, 0], [9000, 0], [9000, 3000]], down: [1, 0], slope: '6:12' }], lines: [], walls: [[[6000, 0], [9000, 0]]], openings: [] }] },
  none: { ref: 'r', title: 't', metric: true, roofs: [] },
};
const layers = [{ name: 'Brick', t: 100, function: 'finish' }, { name: 'Air', t: 40, function: 'substrate' }, { name: 'Insulation', t: 120, function: 'insulation' }, { name: 'Block', t: 200, function: 'structure' }, { name: 'Membrane', t: 2, function: 'membrane' }, { name: 'Plaster', t: 15, function: 'finish' }, { name: 'Other', t: 10, function: 'other' }, { name: '', t: -5 }, { t: 7 }];
const builds = {};
for (const kind of ['wall', 'floor', 'roof', 'ceiling']) for (const metric of [true, false]) builds[kind + (metric ? 'M' : 'I')] = { ref: kind + ':1', title: 'T', kind, metric, layers };
builds.thin = { ref: 'a', title: 'b', kind: 'wall', metric: true, layers: [{ name: 'A very long name for a layer of a wall that goes on and on and on and on', t: 3, function: 'structure' }] };
builds.none = { ref: 'a', title: 'b', kind: 'floor', metric: true, layers: [] };
const getAct = (name) => { E.setActiveDrawing({ dashes: dashes[name] }); };
for (const [n, d] of Object.entries(sites)) for (const dn of ['none', 'own']) for (const k of [0.01, 1 / 120]) run('siteView', [n, dn, k], (nn, dd, kk) => { getAct(dd); const v = S.siteView(sites[nn], words); return { scales: v.scales, bounds: [0.5, 1, 100].map((r) => v.boundsAt(r)), items: v.items(proj(kk), kk) }; });
for (const [n, d] of Object.entries(roofs)) for (const k of [0.02, 1 / 48]) run('roofView', [n, k], (nn, kk) => { const v = S.roofView(roofs[nn], words); return { scales: v.scales, bounds: [1, 50, 100].map((r) => v.boundsAt(r)), items: v.items(proj(kk), kk) }; });
for (const [n, d] of Object.entries(builds)) for (const k of [0.2, 0.05, 1 / 8]) run('buildupView', [n, k], (nn, kk) => { const v = S.buildupView(builds[nn], words); return { scales: v.scales, labels: [4, 5, 8, 10, 16, 20].map((r) => v.label(r)), bounds: [1, 5, 10, 20].map((r) => v.boundsAt(r)), items: v.items(proj(kk), kk) }; });
for (const metric of [true, false]) for (const r of [10, 50, 100, 500, 1000, 1200, 48, 5, 0.5, 1e5]) run('barLength', [r, metric], S.barLength);
for (const kind of ['site', 'roof', 'buildup']) for (const m of [true, false]) run('scalesOf', [kind, m], S.scalesOf);
for (const [bx, step] of [[[0, 0, 100, 50], 10], [[0, 0, 100, 50], 7.3], [[10, 10, 11, 11], 0.3], [[0, 0, 5, 5], 20]]) { run('hatch', [bx, step], (b, s) => { const out = []; S.hatch(out, proj(0.1), b, s); return out; }); run('zigzag', [bx, true], (b, u) => { const out = []; S.zigzag(out, proj(0.1), b, u); return out; }); run('zigzag', [bx, false], (b, u) => { const out = []; S.zigzag(out, proj(0.1), b, u); return out; }); }
run('zigzag', [[0, 0, 0, 10], true], (b, u) => { const out = []; S.zigzag(out, proj(0.1), b, u); return out; });
save('fp22_b4_drawn_oracle.json', { sites, roofs, builds, dashes, layers });
