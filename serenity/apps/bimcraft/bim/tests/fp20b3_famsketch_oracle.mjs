// Node oracle for family-sketch.js (BimCraft 0.17.0): node tests/fp20b3_famsketch_oracle.mjs <out-file> <bimcraft-0.17.0 release folder>
// gsolve.js and expr.js are the real ones; i18n.js is a stand-in whose words are 'T:<key>'.
import path from 'node:path'; import fs from 'node:fs'; import os from 'node:os'; import { pathToFileURL } from 'node:url';
import { clean } from './fp19f3_lib.mjs';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const real = (f) => pathToFileURL(path.join(APP, f)).href;
const stub = path.join(os.tmpdir(), `fp20b3-i18n-${process.pid}.mjs`); fs.writeFileSync(stub, "export const t = (k) => 'T:' + k;");
let src = fs.readFileSync(path.join(APP, 'family-sketch.js'), 'utf8');
src = src.replace(/from '\.\/([^']+)'/g, (m, f) => `from '${f === 'i18n.js' ? pathToFileURL(stub).href : real(f)}'`);
src += "\nexport { ents, fix, pins, toSolver, system, freeId };\n";
const out = path.join(os.tmpdir(), `fp20b3-famsketch-${process.pid}.mjs`); fs.writeFileSync(out, src);
const E = await import(pathToFileURL(out).href);
const cases = [];
const REFS = {};
const shrink = (a) => { const j = JSON.stringify(a); for (const [n, v] of Object.entries(REFS)) if (JSON.stringify(v) === j) return { $ref: n }; return a; };
const rec = (fn, args, f) => { let o; try { o = clean(f(...JSON.parse(JSON.stringify(args)))); } catch (e) { o = { $throws: true }; } cases.push({ fn, args: args.map(shrink), out: o }); };
const STATE = { pts: [[0, 0, 0], [3000, 0, 0], [3000, 2000, 0.4], [0, 2000, 0], [-500, 1000, 0]], lit: [[1, 1], [1, 1], [0, 1], [1, 0], [0, 0]], planes: [{ name: 'Ref', axis: 'x', at: 1000 }, { name: 'Lvl', axis: 'z', at: 800 }, { name: 'Dp', axis: 'y', at: 5 }], env: { W: 3000 } };
const SOLID = { plane: 'xy', thin: false, guides: [[0, -500, 3000, -500], [500, 0, 500, 2000], [10, 10, 20, 30]], cons: [] };
REFS.STATE = STATE; REFS.SOLID = SOLID;
const SK = (o) => ({ ...SOLID, ...o });
const CONS = [
  { id: 'c1', t: 'dist', r: ['v0', 'v1'], val: 3000 }, { id: 'c2', t: 'dist', r: ['s0'], val: 3000, locked: true }, { id: 'c3', t: 'dist', r: ['g0', 'v4'], val: 400 }, { id: 'c4', t: 'dist', r: ['v2', 's0'], val: -5 }, { id: 'c5', t: 'radius', r: ['s2'], val: 1200 }, { id: 'c6', t: 'radius', r: ['s0'], val: 100 }, { id: 'c7', t: 'radius', r: ['s2'], val: 0 },
  { id: 'c8', t: 'angle', r: ['s0', 's1'], val: 90, dirs: [1, -1], sign: -1 }, { id: 'c9', t: 'angle', r: ['s0', 'g1'], val: 45 }, { id: 'c10', t: 'align', r: ['v4', 'pl:Ref'] }, { id: 'c11', t: 'align', r: ['pl:Lvl', 'g0'] }, { id: 'c12', t: 'eqspace', r: ['v0', 'v1', 'v2'], dir: [0, 1] }, { id: 'c13', t: 'eqspace', r: ['v0', 'v1', 'v3'] },
  { id: 'c14', t: 'equal', r: ['s0', 's2'] }, { id: 'c15', t: 'horizontal', r: ['s0'] }, { id: 'c16', t: 'vertical', r: ['v0', 'v3'] }, { id: 'c17', t: 'parallel', r: ['s0', 'g0'] }, { id: 'c18', t: 'perpendicular', r: ['s0', 's3'] }, { id: 'c19', t: 'coincident', r: ['v4', 'g2a'] }, { id: 'c20', t: 'coincident', r: ['s0', 'v4'] },
  { id: 'c21', t: 'tangent', r: ['s1', 's2'] }, { id: 'c22', t: 'tangent', r: ['s2', 's1'] }, { id: 'c23', t: 'tangent', r: ['g1', 's2'] }, { id: 'c24', t: 'tangent', r: ['s2', 's3'] }, { id: 'c25', t: 'dist', r: ['v9', 'v1'], val: 1 }, { id: 'c26', t: 'dist', r: ['v0', 'v1'], val: 'W*2' }, { id: 'c27', t: 'dist', r: ['v0', 'v1'], val: 100, show: true },
  { id: 'c28', t: 'dist', r: ['av', 'v1'], val: 5 }, { id: 'c29', t: 'dist', r: ['pl:Ref', 'pl:Lvl'], val: 5 }, { id: 'c30', t: 'dist', r: ['pl:Ref', 'g1'], val: 5 },
];
REFS.CONS = CONS;
for (const sk of [{}, { cons: [] }, { guides: [] }, { cons: [1] }, { guides: [[1, 2, 3, 4]] }]) rec('hasSketch', [sk], (a) => E.hasSketch(a));
for (const sk of [SK({ cons: CONS }), SK({ cons: [...CONS, ...CONS, null, 5, { t: 'dist' }, { id: 'c1', t: 'dist', r: ['v0', 'v1'], val: 1 }, { id: 'x1', t: 'horizontal', r: ['s0'] }, { id: 'c99999', t: 'horizontal', r: ['s0'] }, { id: 'c123456', t: 'horizontal', r: ['s0'] }, { id: 'c40', t: 'bogus', r: ['s0'] }, { id: 'c41', t: 'horizontal', r: [] }, { id: 'c42', t: 'horizontal', r: ['s0', 5] }, { id: 'c43', t: 'horizontal', r: ['zz'] }, { id: 'c44', t: 'dist', r: ['v0', 'v1'], val: 1e8 }, { id: 'c45', t: 'dist', r: ['v0', 'v1'], val: '  3*4  ' }, { id: 'c46', t: 'dist', r: ['v0', 'v1'], val: '' }, { id: 'c47', t: 'dist', r: ['v0', 'v1'], val: 'x'.repeat(201) }, { id: 'c48', t: 'dist', r: ['v0', 'v1'], show: true }, { id: 'c49', t: 'dist', r: ['v0', 'v1'] }, { id: 'c50', t: 'horizontal', r: ['s0'], locked: 'yes', sign: 2, dirs: [1, 2], dir: [1, 'a'], show: true }, { id: 'c51', t: 'angle', r: ['s0', 's1'], val: 10, sign: -1, dirs: [-1, 1], dir: [0.5, 0.5], show: true, locked: true }, { id: 'c52', t: 'horizontal', r: ['pl:' + 'a'.repeat(41)] }, { id: 'c53', t: 'horizontal', r: ['pl:A_b9', 'pl:9a', 'g12b', 'g123', 'v1234', 'v12', 's1'] }], guides: [[1, 2, 3, 4], [1, 2, 3], [1, 2, 3, 'x'], [1e8, 0, 0, 0], [5, 5, 5, 5], ...Array(60).fill([1, 1, 1, 1])] }), { cons: 'x', guides: 'y' }, {}]) rec('readSketch', [sk], (a) => E.readSketch(a));
for (const plane of ['xy', 'xz', 'yz', 'qq', undefined]) rec('planeLines', [{ plane }, STATE.planes], (a, b) => E.planeLines(a, b)); rec('planeLines', [SOLID, null], (a, b) => E.planeLines(a, b));
for (const q of ['v0', 'v12', 'v', 'vx', 's3', 's', 'g0', 'au', 'v1a', 'V1', '']) { rec('vindex', [q], (a) => E.vindex(a)); rec('sindex', [q], (a) => E.sindex(a)); }
rec('vref', [7], (a) => E.vref(a));
const REFL = ['v0', 'v1', 'v2', 'v3', 'v4', 'v5', 's0', 's1', 's2', 's3', 's4', 's5', 'g0', 'g0a', 'g0b', 'g1', 'g2a', 'g2b', 'g3', 'au', 'av', 'pl:Ref', 'pl:Lvl', 'pl:Dp', 'pl:Nope'];
const SOLIDS = { plain: SK({ cons: [] }), arcs: SK({ cons: [CONS[4], CONS[13], CONS[20], CONS[22]] }), thin: SK({ thin: true, cons: [{ id: 'c1', t: 'radius', r: ['s2'], val: 5, show: true }, CONS[20]] }), xz: SK({ plane: 'xz', cons: [CONS[0]] }), noguides: SK({ guides: undefined, cons: [CONS[0]] }) };
for (const [sn, sol] of Object.entries(SOLIDS)) {
  REFS['SOL_' + sn] = sol;
  rec('ents', [sol, STATE], (a, b) => [...E.ents(a, b)].map(([k, v]) => [k, v]));
  rec('pins', [sol, STATE], (a, b) => [...E.pins(E.ents(a, b), b)]);
  for (const q of REFL) rec('kindOfRef', [sol, STATE, q], (a, b, c) => E.kindOfRef(a, b, c));
  for (const q of REFL.slice(0, 8)) rec('fix', [q], (a) => E.fix(a));
  rec('levelCons', [sol, STATE], (a, b) => E.levelCons(a, b));
  rec('levelCons', [sol, { ...STATE, pts: [[0, 0, 0], [3000, 0, 0], [3000, 2000, 0], [0, 2000, 0]] }], (a, b) => E.levelCons(a, b));
  rec('levelCons', [sol, { ...STATE, pts: [[0, 0, 0], [3000, 1e-10, 0], [3000, 2000, 0], [0, 2000, 0.5], [0, 0, 0]] }], (a, b) => E.levelCons(a, b));
}
// toSolver / system
for (const c of CONS) for (const [sn, sol] of Object.entries(SOLIDS)) if (sn === 'arcs' || sn === 'thin' || sn === 'plain') {
  rec('toSolver', [c, sol, STATE, null], (cc, s, st) => E.toSolver(cc, E.ents(s, st), st, null));
  rec('toSolver', [c, sol, STATE, [[c.id, 777]]], (cc, s, st, ov) => E.toSolver(cc, E.ents(s, st), st, new Map(ov)));
}
for (const [sn, sol] of Object.entries(SOLIDS)) { const s2 = { ...sol, cons: CONS.filter((c) => c.val !== 'W*2') }; REFS['SYS_' + sn] = s2; rec('system', [s2, STATE, null], (s, st) => { const r = E.system(s, st, null); return { cons: r.cons, failed: r.failed, pinned: [...r.pinned] }; }); rec('system', [s2, STATE, [['c1', 1234], ['c5', 50]]], (s, st, ov) => { const r = E.system(s, st, new Map(ov)); return { cons: r.cons, failed: r.failed, pinned: [...r.pinned] }; }); }
// makeCon over ref combinations
const MK = ['v0', 'v4', 's0', 's2', 's3', 'g0', 'g1', 'au', 'pl:Ref'];
for (const [sn, sol] of Object.entries(SOLIDS)) if (sn === 'plain' || sn === 'arcs') for (const t of ['dist', 'radius', 'angle', 'align', 'equal', 'horizontal', 'vertical', 'parallel', 'perpendicular', 'coincident', 'tangent']) {
  for (const a of MK) { rec('makeCon', [sol, STATE, t, [a]], (s, st, tt, r) => E.makeCon(s, st, tt, r)); for (const b of MK) if (sn === 'plain' || !(a.startsWith('g') || b.startsWith('g'))) rec('makeCon', [sol, STATE, t, [a, b]], (s, st, tt, r) => E.makeCon(s, st, tt, r)); }
}
for (const refs of [['v0', 'v1', 'v2'], ['v2', 'v0', 'v1'], ['v0', 'v1', 'v3', 'v4'], ['s0', 's2', 'g0'], ['s1', 's3', 'g1'], ['v0', 's2', 'v4'], ['v0', 'v0', 'v1'], ['v0', 'v1'], ['au', 'av', 'pl:Ref'], ['g0a', 'g1a', 'g2a'], ['v4', 'v0', 'v1', 'v2']]) for (const [sn, sol] of Object.entries(SOLIDS)) if (sn === 'plain') rec('makeCon', [sol, STATE, 'eqspace', refs], (s, st, tt, r) => E.makeCon(s, st, tt, r));
rec('makeCon', [SOLIDS.plain, STATE, 'bogus', ['v0']], (s, st, tt, r) => E.makeCon(s, st, tt, r));
// measure
for (const c of [{ t: 'dist', r: ['v0', 'v1'] }, { t: 'dist', r: ['s0'] }, { t: 'dist', r: ['v4', 's1'] }, { t: 'dist', r: ['s0', 's2'] }, { t: 'dist', r: ['v0'] }, { t: 'radius', r: ['s2'] }, { t: 'radius', r: ['s0'] }, { t: 'radius', r: ['v0'] }, { t: 'angle', r: ['s0', 's1'] }, { t: 'angle', r: ['s0', 'g1'], dirs: [-1, 1] }, { t: 'angle', r: ['s0', 'v0'] }, { t: 'dist', r: ['au', 'v3'] }, { t: 'dist', r: ['pl:Ref', 'pl:Lvl'] }, { t: 'dist', r: ['g0', 'v9'] }]) for (const [sn, sol] of Object.entries(SOLIDS)) if (sn !== 'thin') rec('measure', [sol, STATE, c], (s, st, cc) => E.measure(s, st, cc));
// remap
for (const open of [false, true]) for (let i = 0; i < 5; i++) for (const n of [5, 6]) { rec('remapInsert', [CONS, i, n, open], (c, ii, nn, o) => E.remapInsert(c, ii, nn, o)); rec('remapRemove', [CONS, i, n, open], (c, ii, nn, o) => E.remapRemove(c, ii, nn, o)); }
for (const g of [0, 1, 2, 5]) rec('removeGuide', [SK({ cons: CONS }), g], (s, gg) => E.removeGuide(s, gg));
rec('removeGuide', [{}, 0], (s, gg) => E.removeGuide(s, gg));
// words
const WC = [{ id: 'c1', t: 'dist', r: ['v0', 'v1'], val: 3000.123456789 }, { id: 'c2', t: 'angle', r: ['s0', 's1'], val: 60 }, { id: 'c3', t: 'angle', r: ['s0', 's1'], val: 'A+10' }, { id: 'c4', t: 'dist', r: ['s0'], val: 'W' }, { id: 'c5', t: 'dist', r: ['s0'], show: true }, { id: 'c6', t: 'horizontal', r: ['s0'] }, { id: 'c7', t: 'radius', r: ['s2'], val: -0.0000001 }, { id: 'c8', t: 'equal', r: ['s0', 's2'], val: 5 }];
REFS.WC = WC;
for (const c of WC) rec('conName', [c], (cc) => E.conName(cc, null));
for (const ids of [[], ['c1'], ['c2', 'c6', 'zz', 'c7'], ['c8', 'c1', 'c1']]) rec('conNames', [WC, ids], (cs, i) => E.conNames(cs, i, null));
rec('conNames', [WC, null], (cs, i) => E.conNames(cs, i, null));
fs.writeFileSync(process.argv[2], JSON.stringify({ refs: REFS, cases }));
