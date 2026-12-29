// Node oracle for spring.js and spring-mesh.js (0.17.0): sizes, refusals, outlines, stiffness and the solid (on the real manifold-3d wasm).
//   node tests/spring_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/spring_oracle.json
// (i18n is not started, so a material's name is its catalog key `study.mat.<id>`.)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const Wasm = await import(pathToFileURL(path.resolve(process.argv[3])).href);
const M = await Wasm.default(); M.setup();
const S = await import(url('spring.js'));
const SM = await import(url('spring-mesh.js'));
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const summary = (m) => {
  const g = m.getMesh(), np = g.numProp, P = g.vertProperties, I = g.triVerts;
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity]; let area = 0;
  for (let i = 0; i + 2 < P.length; i += np) for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], P[i + k]); hi[k] = Math.max(hi[k], P[i + k]); }
  for (let t = 0; t < I.length; t += 3) { const a = I[t] * np, b = I[t + 1] * np, c = I[t + 2] * np; const u = [P[b] - P[a], P[b + 1] - P[a + 1], P[b + 2] - P[a + 2]], v = [P[c] - P[a], P[c + 1] - P[a + 1], P[c + 2] - P[a + 2]]; area += Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) / 2; }
  return { volume: m.volume(), numTri: m.numTri(), numVert: m.numVert(), lo, hi, area };
};
const feats = [], seen = new Map(), calls = [];
const idOf = (f) => { const k = JSON.stringify(f); if (!seen.has(k)) { seen.set(k, feats.length); feats.push(jn(f)); } return seen.get(k); };
const call = (fn, f, arg) => {
  let out;
  try { out = jn({ springProblem: () => S.springProblem(f), springGap: () => S.springGap(f), springWarnings: () => S.springWarnings(f), springShape: () => S.springShape(f), springStiffness: () => S.springStiffness(f, arg), armClearances: () => S.armClearances(f),
    serpentineLength: () => S.serpentineLength(f), spiralPitch: () => S.spiralPitch(f), spiralStart: () => S.spiralStart(f), springShows: () => S.springShows(f, arg), springWords: () => S.springWords(f), usesSpring: () => S.usesSpring(f),
    spiralLine: () => S.spiralLine(f, arg), serpentineLine: () => S.serpentineLine(f), leafLine: () => S.leafLine(f, arg), armLine: () => S.armLine(f, arg), springModulus: () => S.springModulus(f) }[fn]()); } catch (e) { out = { threw: String(e.message) }; }
  calls.push({ fn, i: idOf(f), arg: jn(arg), out });
};
const D = { kind: 'spring', ...S.SPRING_DEFAULTS };
const bases = [D, { ...D, spForm: 'serpentine' }, { ...D, spForm: 'leaf' }, { ...D, spForm: 'centering' }, { ...D, spForm: 'x' }, { ...D, op: 'cut' }, { ...D, op: 'add' }, { ...D, spHole: 0 }, { ...D, spBore: 0 }, { ...D, spTurns: 1.5 },
  { ...D, spForm: 'serpentine', spBends: 1 }, { ...D, spForm: 'serpentine', spBends: 5 }, { ...D, spForm: 'leaf', spCamber: 0 }, { ...D, spForm: 'leaf', spCamber: 30 }, { ...D, spForm: 'centering', spArms: 2 }, { ...D, spForm: 'centering', spArms: 5, spCurve: 0 },
  { ...D, spForm: 'centering', spOuter: 100, spCurve: 8 }, { ...D, spStrip: 0.5 }, { ...D, spForm: 'serpentine', spPitch: 1.5 }, { ...D, spForm: 'centering', spStrip: 3, spOuter: 40 }];
const feats2 = [];
for (const f of bases) feats2.push(f);
for (const f of bases.slice(0, 4)) for (const k of S.SPRING_FIELDS) for (const x of [0, -1, 0.5, 3, 40, 1e4, NaN]) feats2.push({ ...f, [k]: x });
for (const f of feats2) { call('springProblem', f); }
for (const f of bases) { for (const fn of ['springGap', 'springWarnings', 'armClearances', 'serpentineLength', 'spiralPitch', 'spiralStart']) call(fn, f); if (bases.indexOf(f) < 4) for (const k of S.SPRING_FIELDS.concat(['zzz'])) call('springShows', f, k); call('springWords', f); }
for (const p of [{ features: [] }, { features: [D] }, { features: [{ type: 'hardware', kind: 'spring' }] }, { features: [{ type: 'hardware', kind: 'knob' }, { type: 'box' }] }]) call('usesSpring', p);
for (const f of feats2.filter((x, i) => i % 7 === 0)) { call('springGap', f); call('springWarnings', f); }
for (const f of bases.filter((x) => !S.springProblem(x)).slice(0, 5)) { call('springShape', f); for (const E of [3600, 200000]) call('springStiffness', f, E); }
for (const f of bases.slice(0, 4)) { call('spiralLine', f, 8); call('spiralLine', f, 24); call('serpentineLine', f); call('leafLine', f, 16); call('leafLine', f, 40); call('armLine', f, 16); call('armLine', f, 40); }
const parts = [{}, { material: { card: { E: 5000 }, name: 'Custom' } }, { material: { name: 'PLA' } }, { material: { name: 'steel' } }, { material: { name: 'Study.mat.abs' } }, { material: { name: 'study.mat.nylon' } }, { material: { name: 'Unknown', card: { E: 0 } } }, { printChoice: { material: { kind: 'ABS' } } },
  { printChoice: { material: { kind: 'ss304', name: 'K' } } }, { material: { name: '' }, printChoice: { material: { name: 'Kept' } } }, { material: { name: 'Zzz' }, printChoice: { material: { name: 'Kept' } } }, { material: { name: ' pla ' } }, { material: null }, { material: { card: { E: -1 }, name: 'Ti64' } }, { material: { name: 'al6061' } }];
for (const p of parts) call('springModulus', p);
const solids = [];
for (const f of bases.filter((x) => !S.springProblem(x)).concat([{ ...D, spForm: 'spiral', spTurns: 2.5, spStrip: 2, spGap: 2 }, { ...D, spForm: 'serpentine', spBends: 3, spStrip: 1.6 }, { ...D, spForm: 'centering', spArms: 4 }, { ...D, spForm: 'leaf', spLength: 80, spCamber: 12 }])) for (const res of [16, 64]) {
  let out;
  try { out = jn(summary(SM.springSolid(f, { M, T: (x) => x, circle: (r) => Array.from({ length: res }, (_, i) => [r * Math.cos(2 * Math.PI * i / res), r * Math.sin(2 * Math.PI * i / res)]), poly: (loops) => new M.CrossSection(loops, 'Positive') }))); } catch (e) { out = { threw: String(e.message) }; }
  solids.push({ f: jn(f), res, out });
}
const strips = [];
for (const [pts, w] of [[[[0, 0], [10, 0]], 2], [[[0, 0], [10, 0], [10, 10]], 2], [[[0, 0], [5, 5], [10, 0], [15, 5]], 1.5], [[[0, 0], [10, 0], [20, 0]], 3], [[[0, 0], [10, 0], [0, 0.1]], 1], [[[0, 0], [0, 0]], 1], [[[0, 0]], 1], [[], 1], [[[0, 0], [1, 1], [2, 0], [3, 1], [4, 0]], 0.2]]) {
  let out; try { out = jn(S.stripOutline(pts, w)); } catch (e) { out = { threw: String(e.message) }; } strips.push({ pts, w, out });
}
const consts = jn({ SPRING_KINDS: S.SPRING_KINDS, SPRING_FORMS: S.SPRING_FORMS, SPRING_FIELDS: S.SPRING_FIELDS, SPRING_DEFAULTS: S.SPRING_DEFAULTS, SPRING_MAX: S.SPRING_MAX });
console.log(JSON.stringify({ consts, feats, calls, solids, strips }));
