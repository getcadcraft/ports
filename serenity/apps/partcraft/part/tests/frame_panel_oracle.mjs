// The Node oracle for frame/frame-panel.js (0.17.0): defaultAnalysis, cleanAnalysis (the settings blocks of other modules absent), dirKey/six/flags
// (not exported: their source lines are evaluated as they stand), partResults on a real solved frame.
//   node fp_oracle.mjs <partcraft-0.17.0>/app > tests/data/frame_panel_oracle.json
import { readFileSync } from 'node:fs';
const appDir = new URL((process.argv[2] || '.').replace(/\/?$/, '/'), 'file://' + process.cwd() + '/');
const I18N = await import(new URL('i18n.js', appDir).href);
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(new URL('lang/en.json', appDir), 'utf8')) });
const FP = await import(new URL('frame/frame-panel.js', appDir).href);
const FD = await import(new URL('frame/frame-design.js', appDir).href);
const FS = await import(new URL('frame/frame-solve.js', appDir).href);
const src = readFileSync(new URL('frame/frame-panel.js', appDir), 'utf8');
const line = (re) => { const m = src.match(re); if (!m) throw new Error('no ' + re); return m[0]; };
const helpers = new Function(`${line(/^const dirKey = .*$/m)}\n${line(/^const txt = .*$/m)}\n${line(/^const fin = .*$/m)}\n${line(/^const vec3 = .*$/m)}\n${line(/^const six = .*$/m)}\n${line(/^const flags = .*$/m)}\nreturn { dirKey, txt, fin, vec3, six, flags };`)();
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? null : x === undefined ? null : x)));
const cases = [];
const t = (k) => '«' + k + '»';
const designDefault = FD.cleanDesign(undefined);
if (JSON.stringify(designDefault) !== JSON.stringify(FD.cleanDesign({}))) throw new Error('design default differs');
cases.push({ op: 'default', out: jn(FP.defaultAnalysis(t)), design: jn(designDefault) });
for (const d of ['down', 'X', 'Y', 'Z', 'x', 'y', 'z', 'Q', 'q', '']) cases.push({ op: 'dirKey', d, out: helpers.dirKey(d) });
cases.push({ op: 'consts', out: { MODES: FP.MODES, DIRS: FP.DIRS } });
const vals = [undefined, null, 0, 1, '5', ' 7 ', 'x', '', true, false, [], [3], [1, 2], 1e13, -1e13, 1e12, -1e12, '0x10', '1e3', {}];
for (const v of vals) cases.push({ op: 'fin', v: jn(v) ?? null, undef: v === undefined, out: jn([helpers.fin(v), helpers.fin(v, 0, 10), helpers.fin(v, -100, 100)]) });
const arrs = [undefined, null, [], [1, 2, 3], [1, 2, '3'], [1, 2, 'x'], [1, 2, null], [0, 0, 0, 0, 0, 0], [1, null, 3, 4, 5, 6], [1, 2, 3, 4, 5, 'z'], [true, 1, 0, '1', false, null], [1, 1, 1, 1, 1, 1, 1], [1e13, 0, 0, 0, 0, 0], 'abc'];
for (const a of arrs) cases.push({ op: 'arrays', a: jn(a) ?? null, out: jn([helpers.vec3(a), helpers.six(a), helpers.flags(a)]) });
for (const [s, m] of [['  hello\u0001world\u007f ', 60], [null, 60], [undefined, 10], [12345678, 4], ['é'.repeat(70), 60], ['日'.repeat(40), 5], [{ a: 1 }, 60], [['a', 'b'], 60], [true, 60], ['\t\n x \t', 60]]) cases.push({ op: 'txt', s: jn(s) ?? null, undef: s === undefined, max: m, out: helpers.txt(s, m) });
const L = (o) => ({ type: 'udl', member: 'm1', dir: 'Z', w: -2, ...o });
const analyses = {
  empty: {}, nothing: null, number: 5, string: 'x', array: [], full_default: JSON.parse(JSON.stringify(FP.defaultAnalysis(t))),
  flags: { bases: 'pinned', beamEnds: 'pinned', braces: 'rigid' }, flags_bad: { bases: 'fixed', beamEnds: 'rigid', braces: 'pinned' }, flags_junk: { bases: 3, beamEnds: null, braces: [] },
  cases: { cases: [{ id: 'D', name: 'Dead', kind: 'dead', selfWeight: 1, loads: [] }, { id: 'D', name: 'dup' }, { id: '', name: 'noid' }, null, 5, { id: 'W', kind: 'wind', gen: 'wind', loads: [] }, { id: 'E', kind: 'zz', gen: 'elf', selfWeight: 500 }, { id: 'X'.repeat(30), name: 'N'.repeat(100) }, { id: 'S', selfWeight: '2', name: '  ' }, { id: 'N', selfWeight: null }, { id: 'Q', selfWeight: 'x' }] },
  many_cases: { cases: Array.from({ length: 60 }, (_, i) => ({ id: 'c' + i })) },
  combos: { cases: [{ id: 'D' }, { id: 'L' }], combos: [{ id: 'C1', name: 'DL', factors: [{ case: 'D', f: 1 }, { case: 'L', f: 1.5 }, { case: 'Z', f: 1 }, { case: 'L', f: 5000 }, { case: 'D' }, { case: 'D', f: null }, null, { case: 'D', f: '2' }] }, { id: 'C1' }, { id: 'S', limit: 'strength', clause: 'c'.repeat(200), factors: [] }, { id: 'T', limit: 'service', factors: [{ case: 'D', f: 1 }] }, { id: 'U', limit: 'other', clause: 'x' }, 7, { id: 'V', name: '' }] },
  loads: { cases: [{ id: 'D', loads: [
    L({}), L({ w2: -3 }), L({ w2: -2 }), L({ a: 100, b: 500 }), L({ a: 500, b: 100 }), L({ a: 100, b: 100 }), L({ a: -1 }), L({ b: 7 }), L({ a: null, b: null, w2: null }), L({ w: 'x' }), L({ w: '5' }), L({ dir: 'down' }), L({ dir: 'Q' }), L({ member: '' }), L({ member: null }),
    { type: 'point', member: 'm2', dir: 'z', P: -1000, a: 250 }, { type: 'point', member: 'm2', dir: 'z', P: 1, a: -5 }, { type: 'point', member: 'm2', dir: 'z', P: null, a: 5 }, { type: 'point', member: 'm2', dir: 'z', P: 1 },
    { type: 'node', at: [0, 0, 0], F: [0, 0, -100, 0, 0, 0] }, { type: 'node', at: [0, 0], F: [0, 0, -100, 0, 0, 0] }, { type: 'node', at: [0, 0, 0], F: [0, 0, -100] }, { type: 'node', at: [0, 0, 0], F: [1, null, 'a', 4, 5, 6] },
    { type: 'floor', p: -0.005 }, { type: 'floor', p: 0 }, { type: 'floor', p: 50 }, { type: 'floor' },
    { type: 'total', members: ['a', 'b', 'a', '', null, 'c'], dir: 'X', F: 1000, share: 'length' }, { type: 'total', members: ['a'], dir: 'x', F: 1000, share: 'length' }, { type: 'total', members: ['a'], dir: 'X', F: 0, share: 'equal' }, { type: 'total', members: [], dir: 'X', F: 5, share: 'equal' }, { type: 'total', members: ['a'], dir: 'X', F: 5, share: 'half' },
    { type: 'weird', member: 'm' }, null, 3, 'x', [], { type: 'udl' },
  ] }] },
  many_loads: { cases: [{ id: 'D', loads: Array.from({ length: 30 }, (_, i) => L({ w: i + 1 })) }] },
  supports: { supports: [{ at: [0, 0, 0], fix: [true, true, true, true, true, true] }, { at: [1, 2, 3], fix: [1, 0, 1, 0, 1, 0] }, { at: [1, 2], fix: [1, 0, 1, 0, 1, 0] }, { at: [0, 0, 0], fix: [1] }, null, 3, { at: ['1', '2', '3'], fix: [true, 'true', 1, 2, null, undefined] }, { at: [1e13, 0, 0], fix: [0, 0, 0, 0, 0, 0] }] },
  ends: { ends: [{ member: 'm1', end: 'start', kind: 'pinned' }, { member: 'm1', end: 'end', kind: 'rigid' }, { member: '', end: 'end', kind: 'rigid' }, { member: 'm2', end: 'mid', kind: 'rigid' }, { member: 'm2', end: 'end', kind: 'fixed' }, null, { member: 'x'.repeat(60), end: 'start', kind: 'rigid' }, { member: 12, end: 'start', kind: 'pinned' }] },
  extras: { secondOrder: true, fem: { modes: 10, bending: 'dkq' } }, extras2: { secondOrder: 1, fem: { modes: 7 } }, extras3: { fem: 'x' }, extras4: { fem: { modes: '20', bending: 'x' } }, extras5: { fem: [] }, extras6: { secondOrder: false, fem: null },
  not_arrays: { cases: 'x', combos: {}, supports: 5, ends: 'e' },
};
for (const [name, a] of Object.entries(analyses)) { let out; try { out = FP.cleanAnalysis(a); } catch (e) { out = { threw: e.message }; } cases.push({ op: 'clean', name, a: jn(a) ?? null, out: jn(out ?? null) }); }
// partResults on a real frame: a cantilever of two members with a distributed and a point load, and a second drawn member on piece 2 alone
const model = { format: 'cadcraft-frame', version: 1, name: 'T',
  nodes: [{ id: 'a', x: 0, y: 0, z: 0 }, { id: 'b', x: 1000, y: 0, z: 0 }, { id: 'c', x: 2000, y: 0, z: 0 }],
  materials: [{ id: 'S', name: 'Steel', E: 210000, G: 81000, rho: 7850 }], sections: [{ id: 's1', name: 'S1', A: 1000, Iy: 1e6, Iz: 5e5, J: 2e5 }],
  members: [{ id: 'm1', i: 'a', j: 'b', section: 's1', material: 'S', roll: 0, rel: { i: [false, false, false, false, false, false], j: [false, false, false, false, false, false] } }, { id: 'm2', i: 'b', j: 'c', section: 's1', material: 'S', roll: 0, rel: { i: [false, false, false, false, false, false], j: [false, false, false, false, false, false] } }],
  supports: [{ node: 'a', fix: [true, true, true, true, true, true] }],
  cases: [{ id: 'D', name: 'Dead', kind: 'dead', selfWeight: 0, loads: [{ type: 'udl', member: 'm1', dir: 'Z', w: -3 }, { type: 'udl', member: 'm2', dir: 'Z', w: -1, w2: -2 }, { type: 'point', member: 'm2', dir: 'Y', P: 500, a: 400 }, { type: 'node', node: 'c', F: [200, 0, 0, 0, 0, 0] }] }, { id: 'L', name: 'Live', kind: 'live', selfWeight: 0, loads: [{ type: 'point', member: 'm1', dir: 'Z', P: -4000, a: 300 }] }],
  combos: [{ id: 'C1', name: 'D+L', factors: [{ case: 'D', f: 1.2 }, { case: 'L', f: 1.6 }] }] };
const sol = FS.solveFrame(model);
if (!sol.ok) throw new Error('solve failed ' + JSON.stringify(sol.error));
const parts = new Map([['beamA', [{ k: 0, s0: 0, s1: 1000 }, { k: 1, s0: 1000, s1: 2000 }]], ['beamB', [{ k: 1, s0: 0, s1: 1000 }]], ['beamC', [{ k: 1, s0: 500, s1: 1500 }, { k: 0, s0: 0, s1: 500 }]], ['empty', []]]);
for (const key of ['case:D', 'case:L', 'combo:C1', 'case:nope']) {
  const ex = {};
  if (sol.results[key]) for (const k of [0, 1]) ex[k] = jn(FS.memberExtremes(sol.prep, sol.results[key], k));
  const got = FP.partResults(parts, sol, key);
  cases.push({ op: 'results', key, parts: [...parts].map(([id, list]) => [id, list]), has: !!sol.results[key], extremes: ex, out: jn([...got].map(([id, v]) => [id, v])) });
}
console.log(JSON.stringify({ cases }));
