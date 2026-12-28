// Oracle for `class Sim` of cam-sim.js (PartCraft 0.17.0), run unchanged under node: the Z-map cut move by move, gouges, engraving
// and edge-break allowances, the report, the turned simulation and bothSides.
//   node tests/cam_zmap_a2_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_zmap_a2_oracle.json
import { start } from './cam_a2_lib.mjs';
const { run, imp, finish } = await start(import.meta, process.argv);
const S = await imp('cam-sim.js');
const sm = (a) => { const f = Array.from(a); const fin = f.filter(Number.isFinite); return { n: f.length, sum: fin.reduce((x, y) => x + y, 0), ninf: f.filter((v) => v === -Infinity).length, nnan: f.filter((v) => v !== v).length, sample: f.filter((_, k) => k % 37 === 0) }; };
const stocks = {
  box: { kind: 'box', min: [0, 0, -10], max: [40, 30, 0], c: [20, 15], r: 0 },
  cyl: { kind: 'cylinder', min: [0, 0, -10], max: [40, 30, 0], c: [20, 15], r: 15 },
};
const heights = {
  plate: (x, y) => (x >= 8 && x <= 32 && y >= 6 && y <= 24 ? -4 : -Infinity),
  hill: (x, y) => { const r = Math.hypot(x - 20, y - 15); return r < 12 ? -3 - 0.3 * r : -Infinity; },
  none: () => -Infinity,
};
const modelOf = (sn, hn) => ({ stock: stocks[sn], box: { min: [8, 6, -9], max: [32, 24, -3] }, heightAt: heights[hn] });
const tools = { flat: { kind: 'flat', d: 6 }, ball: { kind: 'ball', d: 4 }, bull: { kind: 'bull', d: 6, cornerR: 1 }, drill: { kind: 'drill', d: 5, angle: 118 }, chamfer: { kind: 'chamfer', d: 8, angle: 90, tipD: 1 } };
const R = (x, y, z) => ({ k: 'rapid', p: [x, y, z] }), F = (x, y, z, f = 500) => ({ k: 'feed', p: [x, y, z], f });
const rows = (z, y0 = 8, y1 = 22, step = 4) => { const m = [R(5, y0, 5), F(5, y0, z)]; let dir = 1; for (let y = y0; y <= y1; y += step) { m.push(F(dir > 0 ? 35 : 5, y, z)); if (y + step <= y1) m.push(F(dir > 0 ? 35 : 5, y + step, z)); dir = -dir; } m.push(R(dir > 0 ? 5 : 35, y1, 5)); return m; };
const paths = {
  shallow: { moves: rows(-2) },
  deep: { moves: rows(-6) },
  gouge: { moves: rows(-4.5, 10, 20, 5) },
  rapid: { moves: [R(0, 15, 5), R(0, 15, -3), R(40, 15, -3), R(40, 15, 5)] },
  ramp: { moves: [R(5, 5, 5), F(5, 5, -1), F(35, 5, -4), F(35, 25, -4), F(5, 25, -1)] },
  arcs: { moves: [R(20, 15, 5), F(20, 15, -3), F(26, 15, -3), { k: 'arc', p: [20, 21, -3], c: [20, 15], sw: Math.PI / 2, f: 300 }, { k: 'arc', p: [14, 15, -5], c: [20, 15], sw: Math.PI / 2, f: 300 }, F(14, 15, -3)] },
  plunge: { moves: [R(10, 10, 5), F(10, 10, -8, 100), F(10, 10, -2, 100)] },
  engrave: { moves: rows(-5, 10, 20, 5), info: { engraveDepth: 1.5 } },
  engraveDeep: { moves: rows(-6.5, 10, 20, 5), info: { engraveDepth: 1.5 } },
  breaks: { moves: [R(5, 6, 5), F(5, 6, -4.4), F(35, 6, -4.4), R(35, 6, 5)], breaks: [{ a: [8, 6, -4], b: [32, 6, -4], L: 1.5, depth: 0.5 }, { a: [8, 6, -4], b: [8, 24, -4], L: 1.5, depth: 0.2 }] },
  breaksEmpty: { moves: rows(-4.2, 10, 12, 2), breaks: [] },
  empty: { moves: [] },
};
const seqs = { a: ['shallow', 'deep', 'rapid'], b: ['gouge', 'ramp', 'arcs', 'plunge'], c: ['engrave', 'engraveDeep', 'breaks', 'breaksEmpty', 'empty', 'shallow'] };
const full = (n, tool, extra = {}) => ({ op: { id: n }, tool, ...paths[n], ...extra });
for (const sn of ['box', 'cyl']) for (const hn of ['plate', 'hill', 'none']) for (const [qn, seq] of Object.entries(seqs)) for (const tn of ['flat', 'ball', 'bull', 'drill', 'chamfer']) {
  if (qn !== 'a' && tn === 'drill') continue;
  if (qn === 'c' && tn === 'chamfer') continue;
  if (hn === 'none' && qn !== 'a') continue;
  run('Sim', { sn, hn, qn, tn }, () => {
    const m = modelOf(sn, hn);
    const sim = new S.Sim(m, { cell: 1 });
    const out = { cell: sim.cell, nx: sim.nx, ny: sim.ny, tolLat: sim.tolLat, results: [] };
    for (const n of seq) out.results.push(sim.run(full(n, tools[tn]), null));
    out.report = sim.report(); out.volume = sim.volume();
    out.at = [[-1, 0], [5, 5], [20, 15], [39.9, 29.9], [41, 3], [10.5, 7.5]].map(([x, y]) => sim.at(x, y));
    out.maxIn = [[20, 15, 3], [0, 0, 1], [45, 45, 2], [20, 15, 100]].map(([x, y, r]) => sim.maxIn(x, y, r));
    out.z = sm(sim.z); out.dev = sm(sim.deviation()); out.hp = sm(sim.partHeights()); out.gouge = sm(sim.gouge);
    out.colors = [-1, -0.02, 0, 0.5, 1, 3, NaN].map((d) => sim.colorAt(d, 1)).concat([sim.colorAt(0.3, 0.2)]);
    const mesh = sim.toMesh(2, { colors: true, scale: 2 });
    out.mesh = { pos: sm(mesh.positions), idx: { n: mesh.indices.length, sum: Array.from(mesh.indices).reduce((a, b) => a + b, 0) }, col: sm(mesh.colors) };
    const mesh1 = sim.toMesh(1); out.mesh1 = { pos: sm(mesh1.positions), n: mesh1.indices.length, hasColors: mesh1.colors !== undefined };
    out.turned = {};
    for (const about of ['x', 'y']) {
      const b = sim.turnedSim(m, about);
      const both = S.bothSides(sim, b, about);
      out.turned[about] = { x0: b.x0, y0: b.y0, z: sm(b.z), lo: sm(b.lo), inStock: sm(b.inStock), both: { remaining: both.remaining, maxLeft: both.maxLeft, volume: both.volume, empty: both.empty }, vol: b.volume() };
    }
    out.log = sim.log.map((l) => [l.op, l.removed, l.gouges, l.rapidCuts]);
    return out;
  });
}
// watch
run('watch', {}, () => {
  const m = modelOf('box', 'plate'), sim = new S.Sim(m, { cell: 1 });
  const seen = [];
  const p = full('ramp', tools.flat);
  const start = [0, 0, 5];
  const lead = { k: 'rapid', a: [0, 0, 5], b: [5, 5, 5], f: 0, op: 'o1' };
  const segsAll = [lead];
  const r = sim.run(p, start, { segs: [lead, ...Array.from({ length: 4 }, (_, i) => ({ k: 'feed', a: [i, 0, 0], b: [i + 1, 0, 0], f: 1, op: 'x' }))], after: (s) => seen.push(s.k + s.b[0]) });
  return { r, seen };
});
// the constructor limits
run('ctor', {}, () => {
  const out = {};
  for (const [name, o, st] of [['tol', { tolV: 0.05, tolLat: 0.3 }, stocks.box], ['coarse', { cell: 100 }, stocks.box], ['auto', {}, { ...stocks.box, max: [1000, 800, 0] }], ['huge', { cell: 0.01 }, { ...stocks.box, max: [1000, 800, 0] }], ['thin', {}, { ...stocks.box, max: [0.1, 0.1, 0] }]]) {
    try { const s = new S.Sim({ stock: st, box: { min: [0, 0, -10], max: [3, 4, 0] }, heightAt: heights.none }, o); out[name] = { cell: s.cell, nx: s.nx, ny: s.ny, tolV: s.tolV, tolLat: s.tolLat }; } catch (e) { out[name] = { error: e.message }; }
  }
  return out;
});
finish();
