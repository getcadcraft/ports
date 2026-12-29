// Node oracle for print-warp.js (0.17.0): the Warp estimate, its helpers, hostile inputs.
//   node tests/print_warp_oracle.mjs <partcraft-0.17.0>/app > tests/data/print_warp_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const PW = await import(url('print-warp.js'));

const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : ArrayBuffer.isView(v) ? Array.from(v) : v))));
const run = (fn) => { try { const v = fn(); return { ok: J(v === undefined ? null : v) }; } catch (e) { return { err: String(e && e.message) }; } };
const S = (a) => { const v = Array.from(a), f = v.filter((x) => Number.isFinite(x)); let sum = 0, w = 0; v.forEach((x, i) => { if (Number.isFinite(x)) { sum += x; w += x * ((i % 7) + 1); } });
  return { n: v.length, nan: v.length - f.length, sum, wsum: w, min: f.length ? Math.min(...f) : null, max: f.length ? Math.max(...f) : null, first: v.slice(0, 5), last: v.slice(-5) }; };
const box = (x0, y0, z0, x1, y1, z1) => {
  const positions = [x0, y0, z0, x1, y0, z0, x1, y1, z0, x0, y1, z0, x0, y0, z1, x1, y0, z1, x1, y1, z1, x0, y1, z1];
  const q = [[0, 4, 7, 3], [1, 2, 6, 5], [0, 1, 5, 4], [3, 7, 6, 2], [0, 3, 2, 1], [4, 5, 6, 7]];
  const indices = [];
  q.forEach(([a, b, c, d]) => { indices.push(a, b, c, a, c, d); });
  return { positions, indices };
};
const join = (...ms) => { const positions = [], indices = []; for (const m of ms) { const o = positions.length / 3; positions.push(...m.positions); indices.push(...m.indices.map((i) => i + o)); } return { positions, indices }; };
const live = (m) => ({ positions: Float64Array.from(m.positions), indices: Uint32Array.from(m.indices) });
const cases = [];
const K = (op, args, fn, name) => { const t0 = Date.now(); cases.push({ op, name, args: J(args), out: run(() => fn(args)) }); if (process.env.TIMES) console.error(name, Date.now() - t0); };
const step = (s) => ({ band: s.band, z: s.z, drop: s.drop, cubes: s.cubes, bend: s.bend, bendAt: s.bendAt, move: s.move, maxStressOn: s.maxStressOn, maxStressOff: s.maxStressOff,
  onU: S(s.on.u), onStress: S(s.on.stress), offU: S(s.off.u), offStress: S(s.off.stress) });
const res = (r) => { const o = { ...r }; o.steps = r.steps.map(step); o.bandOf = S(r.bandOf); o.bed = { ...r.bed, nodes: S(r.bed.nodes), pull: S(r.bed.pull) }; delete o.ms; return o; };
const warp = (a) => {
  const o = { ...(a.opts || {}) };
  if (a.shrinkConst !== undefined) o.shrink = () => a.shrinkConst;
  if (a.shrinkRamp) o.shrink = (b, z) => 20 - 3 * b + z;
  return res(PW.warpEstimate(live(a.mesh), o));
};
const plate = box(0, 0, 0, 30, 10, 2);
K('warp', { mesh: plate, opts: { cell: 1, steps: 4 } }, warp, 'plate PLA cell 1');
K('warp', { mesh: plate, opts: { cell: 1, steps: 4, material: 'ABS' } }, warp, 'plate ABS');
K('warp', { mesh: plate, opts: { cell: 1, steps: 3, material: 'PETG', hold: 'stuck' } }, warp, 'stuck');
K('warp', { mesh: plate, opts: { cell: 1, steps: 3, material: 'PC', bedT: 100, roomT: 20 } }, warp, 'PC bed 100');
K('warp', { mesh: plate, opts: { cell: 1, steps: 3 }, shrinkConst: 12 }, warp, 'shrink const');
K('warp', { mesh: plate, opts: { cell: 1, steps: 5 }, shrinkRamp: true }, warp, 'shrink ramp');
K('warp', { mesh: plate, opts: { material: { E: 3000, nu: 0.3, alpha: 70e-6, tset: 70, bed: 50 }, cell: 1, steps: 3 } }, warp, 'own material');
K('warp', { mesh: plate, opts: { figures: { alpha: 100e-6, nu: 5, tset: 'x' }, material: 'ASA', cell: 1, steps: 3 } }, warp, 'own figures over ASA');
K('warp', { mesh: plate, opts: { steps: 3 } }, warp, 'plate auto cell');
K('warp', { mesh: join(box(0, 0, 0, 20, 10, 2), box(0, 0, 4, 10, 10, 6)), opts: { cell: 1, steps: 3, material: 'ABS' } }, warp, 'floating body');
K('warp', { mesh: join(box(0, 0, 0, 12, 12, 3), box(14, 0, 0, 24, 6, 3)), opts: { cell: 1, steps: 3 } }, warp, 'two pieces');
K('warp', { mesh: box(0, 0, 0, 6, 6, 20), opts: { cell: 1.5, steps: 6, material: 'ABS' } }, warp, 'tall');
K('warp', { mesh: box(0, 0, 0, 8, 6, 5), opts: { cell: 0.5, steps: 8, layer: 0.1 } }, warp, 'fine cell layer 0.1');
K('warp', { mesh: box(0, 0, 0, 16, 16, 1), opts: { cell: 0.5, steps: 2 } }, warp, 'thin plate direct');
K('warp', { mesh: plate, opts: { material: 'NYLON', cell: 1 } }, warp, 'unknown material');
K('warp', { mesh: { positions: [], indices: [] }, opts: {} }, warp, 'empty');
K('warp', { mesh: box(0, 0, 0, 10, 10, 0), opts: {} }, warp, 'flat');
K('warp', { mesh: box(0, 0, 0, 100, 100, 100), opts: { cell: 0.1 } }, warp, 'too large');
K('warp', { mesh: box(0, 0, 0, 100, 100, 100), opts: { maxElements: 1000 } }, warp, 'max elements');
K('warp', { mesh: plate, opts: { cell: 1, steps: 100 } }, warp, 'many steps clamp');
K('autoSize', null, () => [PW.autoCell(800, [30, 10, 2]), PW.autoCell(1e6, [100, 100, 100]), PW.autoCell(5, [1, 1, 5]), PW.autoCell(1234.5, [10, 10, 12.345])], 'autoCell');
K('settle', null, () => [PW.settleTemperature(0, 60, 23), PW.settleTemperature(5, 60, 23), PW.settleTemperature(20, 100, 20), PW.settleTemperature(-3, 60, 23)], 'settleTemperature');
K('figuresOf', null, () => [PW.figuresOf('PLA'), PW.figuresOf('X'), PW.figuresOf({ E: 1, nu: 0, alpha: 0, tset: -60, bed: 200 }), PW.figuresOf({ E: 0, nu: 0, alpha: 0, tset: 0, bed: 0 }), PW.figuresOf('ABS', { E: 5000, bed: 500 }), PW.figuresOf('PC', { nu: NaN, tset: Infinity })], 'figuresOf');
K('volume', { mesh: plate }, (a) => [PW.meshVolume(live(a.mesh)), PW.meshVolume(live(join(box(0, 0, 0, 1, 2, 3), box(5, 5, 5, 6, 6, 6)))), PW.warpSignature(live(a.mesh))], 'meshVolume');
{
  const sum = { estimate: true };
  const r = PW.warpEstimate(live(plate), { cell: 1, steps: 3 });
  cases.push({ op: 'summary', name: 'warpSummary', args: null, out: { ok: J(PW.warpSummary(r)) } });
  PW.rememberWarp('a', { x: 1 }, 'sig'); PW.rememberWarp('b', { x: 2 }, 'sig2');
  cases.push({ op: 'recall', name: 'recallWarp', args: null, out: { ok: J([PW.recallWarp('a', 'sig'), PW.recallWarp('a', 'other'), PW.recallWarp('b', 'sig2'), PW.recallWarp('zz', 'sig')]) } });
}
console.log(JSON.stringify({ cases }));
