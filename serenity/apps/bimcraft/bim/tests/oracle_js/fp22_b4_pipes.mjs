// Node oracle for mep/pipes-3d.js (BimCraft 0.17.0). Writes data/fp22_b4_pipes_oracle.json:
//   node tests/oracle_js/fp22_b4_pipes.mjs tests/data <bimcraft-0.17.0 release folder>
import { imp, run, save } from '../fp22_b2_lib.mjs';
const M = await imp('mep/pipes-3d.js');
const rays = [
  { o: [0, 0, 1000], d: [0, 0, -1] }, { o: [0, 0, 1000], d: [1, 0, -1] }, { o: [100, 200, 3000], d: [0.3, -0.2, -1] }, { o: [0, 0, 1000], d: [1, 0, 0] }, { o: [0, 0, 1000], d: [1, 0, 0.04] }, { o: [0, 0, 1000], d: [1, 0, -0.06] },
  { o: [0, 0, 1000], d: [0, 0, 1] }, { o: [0, 0, 0], d: [1, 1, 1] }, { o: [0, 0, 0], d: [0, 0, 0] }, { o: [5, 5, 5], d: [-1, -1, -1] }, { o: [1e5, -1e5, 2e3], d: [-0.4, 0.5, -0.2] }, { o: [0, 0, 500], d: [0.5, 0.5, -0.7] },
];
const zs = [0, 100, 1000, -500, 2500, 1e6];
for (const [i, r] of rays.entries()) for (const z of zs) run('rayZ', [i, z], (k, zz) => M.rayZ(rays[k], zz));
const lines = [[[0, 0, 0], [0, 0, 1]], [[100, 100, 0], [0, 0, 1]], [[0, 0, 0], [1, 0, 0]], [[10, 20, 30], [0.6, 0.8, 0]], [[0, 0, 0], [0, 1, 0]]];
for (const [i] of rays.entries()) for (const [j] of lines.entries()) run('rayLineParam', [i, j], (k, l) => M.rayLineParam(rays[k], lines[l][0], lines[l][1]));
for (const [i] of rays.entries()) for (const [x, y] of [[0, 0], [100, 100], [-300, 250], [1e4, 0]]) run('rayHeight', [i, x, y], (k, a, b) => M.rayHeight(rays[k], a, b));
const runs = { empty: [], one: [[0, 0, 0]], flat: [[0, 0, 0], [1000, 0, 0], [1000, 1000, 0]], mixed: [[0, 0, 0], [1000, 0, 0], [1000, 0, 800], [1000, 1000, 800], [2000, 1000, 800]], vert: [[0, 0, 0], [0, 0, 500], [0, 0, 1000]], sloped: [[0, 0, 0], [1000, 0, 300]], zigzag: [[0, 0, 0], [1000, 0, 0], [1000, 1000, 0], [2000, 1000, 0], [2000, 2000, 0]], upright: [[0, 0, 0], [0, 0, 1000], [500, 0, 1000]], tiny: [[0, 0, 0], [0.2, 0.1, 0.1], [0.4, 0, 0]], dup: [[0, 0, 0], [0, 0, 0], [100, 0, 0]], skew: [[0, 0, 0], [1000, 0, 0], [1000, 700, 0], [1500, 700, 0]], fine: [[0.0004, 0.0005, 0.0006], [1000.1234, 0, 5.5555]] };
for (const n of Object.keys(runs)) {
  for (const at of [[0, 0, 0], [500, 500, 500], [1000, 1000, 0], [1000.5, 0.5, 100], [1000, 0, 800.5], [3000, 0, 0], [0, 0, 5]]) run('landPoints', [n, at], (k, a) => M.landPoints(runs[k], a));
  for (const z of [0, 800, 800.5, 1, 1e6, NaN, Infinity, -50]) run('riserPoints', [n, z], (k, a) => M.riserPoints(runs[k], a));
  for (const [mode, target] of [['corner', [300, 400]], ['riser', 900], ['riser', 0], ['land', [1500, 500, 900]], ['land', [0, 0, 5]], ['corner', null], ['other', [1, 2]], ['land', null]]) run('preview', [n, mode, target], (k, m, t) => M.preview(runs[k], m, t));
  for (let i = 0; i < 6; i++) { run('moveVertex', [n, i, [7, 8, 9]], (k, ii, to) => M.moveVertex(runs[k], ii, to)); run('legKind', [n, i], (k, ii) => M.legKind(runs[k], ii)); run('slideDir', [n, i], (k, ii) => M.slideDir(runs[k], ii)); for (const t of [0, 100, -250.12345, 0.0004]) run('slideLeg', [n, i, [0, 1, 0], t], (k, ii, d, tt) => M.slideLeg(runs[k], ii, d, tt)); }
}
for (const [i, dir] of [[1, [1, 0, 0]], [0, [0, 0, 1]], [2, [0.6, 0.8, 0]]]) run('slideLeg', ['mixed', i, dir, 123.4567], (k, ii, d, tt) => M.slideLeg(runs[k], ii, d, tt));
const ports = [{ id: 'p1' }, { id: 'p2' }];
const ends = { both: [ports[0], ports[1]], first: [ports[0], null], last: [null, ports[1]], none: [null, null], nul: null };
for (const [en, e] of Object.entries(ends)) for (const [pn, pts] of [['same', runs.flat], ['moved', runs.flat.map((p, i) => (i === 0 ? [5, 0, 0] : p))], ['movedEnd', runs.flat.map((p, i, a) => (i === a.length - 1 ? [1000, 1010, 0] : p))], ['small', runs.flat.map((p, i, a) => (i === a.length - 1 ? [1000, 1000.5, 0] : p))]]) for (const tol of [undefined, 0.1, 10]) run('releaseEnds', [en, pn, tol === undefined ? null : tol], (a, b, t) => M.releaseEnds(ends[a], pts, runs.flat, t === null ? undefined : t));
const proj = (p) => (p[2] < -100 ? null : { x: p[0] * 0.1 + p[2] * 0.03 + 5, y: 400 - p[1] * 0.1 - p[2] * 0.02 });
const cands = [{ p: [0, 0, 0], id: 'a' }, { p: [100, 100, 0], id: 'b' }, { p: [1000, 0, 0], id: 'c' }, { p: [500, 500, -500], id: 'd' }, { p: [200, 100, 0], id: 'e' }, { p: [200, 100, 0], id: 'f' }];
for (const px of [[5, 400], [15, 390], [100, 300], [300, 380], [25, 380], [0, 0]]) for (const tol of [1, 5, 30, 500]) run('pickNearest', [px, tol], (p, t) => { const r = M.pickNearest(cands, proj, p, t); return r ? { id: r.cand.id, d: r.d } : null; });
run('pickNearest', ['empty'], () => M.pickNearest([], proj, [0, 0], 10));
for (const n of Object.keys(runs)) for (const px of [[5, 400], [60, 390], [100, 380], [150, 350], [40, 395]]) for (const tol of [1, 8, 100]) run('nearestOnPolyline', [n, px, tol], (k, p, t) => M.nearestOnPolyline(runs[k], proj, p, t));
const hidden = [[0, 0, 0], [100, 0, -500], [200, 0, 0]]; runs.hidden = hidden;
run('nearestOnPolyline', ['hidden', [10, 400], 100], (k, p, t) => M.nearestOnPolyline(runs[k], proj, p, t));
save('fp22_b4_pipes_oracle.json', { rays, lines, runs, ends: { ...ends }, cands, ports });
