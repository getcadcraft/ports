// Node oracle for stackup.js (0.17.0), the chains with turns (MW.1798): analyzeChain, analyzeVector with turns, guaranteedRange,
// inputTable, chainEnd, chainInputs, unturn, hasAngles, isVector. Stacks are made by the JS's own readStackups from raw ones.
//   node tests/oracle_js/stackup_chain.mjs <partcraft-0.17.0>/app > tests/data/stackup_chain_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const SU = await import(pathToFileURL(path.join(appDir, 'stackup.js')).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const tryit = (fn) => { try { return { v: jn(fn()) }; } catch (e) { return { threw: e.constructor.name }; } };
let n = 0;
const L = (nominal, t, dir = [1, 0, 0], extra = {}) => ({ id: 'l' + ++n, label: '', inst: null, sign: 1, nominal, up: t, lo: -t, sens: 1, source: 'typed', dir, ...extra });
const Q = (angle, t, axis = [0, 0, 1], extra = {}) => ({ id: 'l' + ++n, label: '', inst: null, sign: 1, nominal: 0, up: 0, lo: 0, sens: 1, source: 'typed', turn: { axis, angle, up: t, lo: -t, ...extra } });
const chain = (links, extra = {}) => { n = 0; return { id: 's1', name: 'Bent', dir: [1, 0, 0], spec: null, outputs: SU.directionsFor('xyz'), links, ...extra }; };
const mk = (f) => { n = 0; return f(); };
const raws = {
  hand: mk(() => chain([L(100, 0.1), Q(90, 0.5), L(200, 0.1)])),
  handRigid: mk(() => chain([L(100, 0.1), Q(90, 0), L(200, 0.1)])),
  threeD: mk(() => chain([L(120, 0.15, [1, 0, 0], { ang: { axis: [0, 1, 0], up: 0.4, lo: -0.2 } }), Q(35, 0.5, [0, 1, 1]), L(80, 0.1, [0, 1, 0]), Q(-70, 0.3, [1, 0, 0]),
    L(60, 0.1, [0.6, 0, 0.8], { sign: -1, ang: { axis: [1, 1, 0], up: 0.2, lo: -0.2 } }), Q(15, 0.25, [0, 0, 1]), L(40, 0.05)])),
  onlyTurn: mk(() => chain([Q(30, 1)])),
  twoTurns: mk(() => chain([L(50, 0.05), Q(45, 0.4, [0, 0, 1]), L(50, 0.05), Q(45, 0.4, [0, 0, 1]), L(50, 0.05)])),
  planarZ: mk(() => chain([L(100, 0.1), Q(90, 0.5), L(200, 0.1), Q(-90, 0.5), L(30, 0.02)], { outputs: SU.directionsFor('z') })),
  withSpecs: mk(() => chain([L(100, 0.1), Q(90, 0.5), L(200, 0.1)], { outputs: [{ id: 'o1', name: 'X', dir: [1, 0, 0], spec: { min: 99, max: 101.5 } }, { id: 'o2', name: 'Y', dir: [0, 1, 0], spec: { min: 199 } }, { id: 'o3', name: 'Z', dir: [0, 0, 1], spec: { max: 0.01 } }, { id: 'o4', name: 'D', dir: [1, 1, 0], spec: { min: 250, max: 400 } }] })),
  margin001: mk(() => chain([L(100, 0.1), Q(90, 0.5), L(200, 0.1)], { margin: 0.01 })),
  margin50: mk(() => chain([L(100, 0.1), Q(90, 0.5), L(200, 0.1)], { margin: 50 })),
  margin7: mk(() => chain([L(100, 0.1), Q(90, 0.5), L(200, 0.1)], { margin: 7 })),
  noOutputs: mk(() => { const s = chain([L(100, 0.1), Q(90, 0.5), L(200, 0.1)]); delete s.outputs; return s; }),
  signSens: mk(() => chain([L(100, 0.1, [1, 0, 0], { sign: -1, sens: 0.5 }), Q(20, 0.5, [0, 1, 0]), L(80, 0.2, [1, 0.5, 0.2], { sens: -2 })])),
  fixed: mk(() => chain([L(100, 0), Q(90, 0), L(200, 0)])),
  longChain: mk(() => { const links = []; for (let i = 0; i < 8; i++) { links.push(L(20 + i, 0.05 + 0.01 * i, [1, 0, 0], i % 2 ? { ang: { axis: [0, 0, 1], up: 0.3, lo: -0.1 } } : {}), Q(15 + 10 * i, 0.2 + 0.05 * i, [0, i % 3 === 0 ? 1 : 0, i % 3 === 0 ? 0 : 1])); } return chain(links); }),
  manyTurns: mk(() => { const links = []; for (let i = 0; i < 14; i++) links.push(L(10, 0.02), Q(12, 0.3, [i % 2, (i + 1) % 2, 0.3])); return chain(links); }),
  swingOnly: mk(() => chain([L(100, 0.1, [1, 0, 0], { ang: { axis: [0, 0, 1], up: 0.5, lo: -0.5 } }), L(50, 0.05, [0, 1, 0], { ang: { axis: [1, 0, 0], up: 0.2, lo: -0.4 } })])),
  swingOnlyNoOut: mk(() => { const s = chain([L(100, 0.1, [1, 0, 0], { ang: { axis: [0, 0, 1], up: 0.5, lo: -0.5 } })]); delete s.outputs; return s; }),
  plain1d: mk(() => chain([L(100, 0.1), L(50, 0.05, [0, 1, 0])])),
  turnAboutD: mk(() => chain([L(100, 0.1), Q(10, 0.5, [1, 0, 0]), L(5, 0.1)], { outputs: SU.directionsFor('x') })),
  bigAngles: mk(() => chain([L(100, 0.1), Q(170, 10, [0, 0, 1]), L(100, 0.1), Q(-170, 10, [0, 1, 0]), L(100, 0.1)])),
};
const stacks = {};
for (const [k, s] of Object.entries(raws)) { const r = SU.readStackups([s], []); stacks[k] = r[0] ? jn(r[0]) : null; }
const dirs = [[1, 0, 0], [0, 1, 0], [0, 0, 1], [1, 1, 0], [0.3, -0.5, 0.8], [0, 0, 0], [5, 0, 0], [-1, 0, 0]];
const cases = [];
for (const [k, s0] of Object.entries(stacks)) {
  if (!s0) { cases.push({ name: k, missing: true }); continue; }
  const s = JSON.parse(JSON.stringify(s0));
  const c = { name: k, stack: s };
  const inp = SU.chainInputs(s);
  c.isVector = SU.isVector(s); c.hasAngles = SU.hasAngles(s); c.hasTurns = SU.hasTurns(s);
  c.chainInputs = jn(inp);
  c.endNominal = jn(SU.chainEnd(s, null));
  const mid = inp.map((i) => (i.lo + i.hi) / 2), lo = inp.map((i) => i.lo), hi = inp.map((i) => i.hi);
  c.ends = [mid, lo, hi, inp.map((i, j) => (j % 2 ? i.lo : i.hi))].map((v) => ({ v, end: jn(SU.chainEnd(s, v)) }));
  if (inp.length <= 14) c.analyzeChain = tryit(() => SU.analyzeChain(s));
  else c.analyzeChain = tryit(() => SU.analyzeChain(s));
  const vres = tryit(() => SU.analyzeVector(s));
  c.analyzeVector = vres;
  if (vres.v) c.inputTable = tryit(() => SU.inputTable(s, vres.v));
  c.ranges = [];
  for (const d of dirs.slice(0, k === 'longChain' || k === 'manyTurns' ? 3 : 7)) for (const mg of (k === 'longChain' || k === 'manyTurns' ? [undefined] : [undefined, 5, NaN])) c.ranges.push({ d, mg: mg === undefined ? 'undef' : mg, want: tryit(() => SU.guaranteedRange(s, d, mg)) });
  c.unturn = [];
  for (const l of s.links) for (const v of [[1, 0, 0], [0, 1, 0], [0.3, 0.4, 0.5], [0, 0, 0]]) c.unturn.push({ id: l.id, v, want: tryit(() => SU.unturn(s, l.id, v)) });
  c.unturn.push({ id: 'zz', v: [1, 0, 0], want: tryit(() => SU.unturn(s, 'zz', [1, 0, 0])) });
  cases.push(c);
}
process.stdout.write(JSON.stringify({ cases }));
