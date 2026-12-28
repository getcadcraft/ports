// The Node oracle for the helpers of `swmacro.js` (0.17.0) listed in tests/swmacro_oracle.rs. The functions swmacro.js does not export are reached
// through a copy of the module with one extra export line (in a temporary folder that links the other files of the app).
// Run from the crate directory:
//   node tests/swmacro_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/swmacro_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync, writeFileSync, mkdtempSync, symlinkSync, readdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';

const appDir = path.resolve(process.argv[2] || '.');
const tmp = mkdtempSync(path.join(tmpdir(), 'swm-'));
for (const f of readdirSync(appDir)) if (f !== 'swmacro.js') symlinkSync(path.join(appDir, f), path.join(tmp, f));
writeFileSync(path.join(tmp, 'swmacro.js'), readFileSync(path.join(appDir, 'swmacro.js'), 'utf8') + '\nexport const __hook = { balancedInside, frameOfSketch, faceNameOf, facePoint, nearestBy, edgePoint, faceRefPoint };\n');
const S = await import(pathToFileURL(path.join(tmp, 'swmacro.js')).href);
const H = S.__hook;

const cases = [];
const clone = (x) => (x === undefined ? undefined : JSON.parse(JSON.stringify(x)));
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : v }; } catch (e) { return { err: String(e && e.message) }; } };
const C = (op, args, fn) => cases.push({ op, args: clone(args), out: run(fn) });
const rnd = (x) => (typeof x === 'number' && Number.isFinite(x) ? Number(x.toPrecision(13)) : x);

// ---- text
const texts = ['', 'Part 1', '  spaced  ', 'a@b"c\\d/e:f*g?h<i>j|k', 'x'.repeat(100), '  ' + 'y'.repeat(70), '€‚ƒ„…†‡ˆ‰Š‹ŒŽ‘’“”•–—˜™š›œžŸ', 'caf\u00e9 \u00ff \u00a0 \u00a1', 'tab\there\nnew\rline', '日本語', '😀 emoji', '\u0081\u008d\u008f\u0090\u009d', '\u0000\u0001\u001f\u007f', '@@@', '   ', 'a'.repeat(59) + '@' + 'b', '\u2019quoted\u201d'];
for (const s of texts) {
  C('swName', { s }, () => S.swName(s));
  C('cp1252', { s }, () => S.cp1252(s));
  C('toCp1252', { s }, () => [...S.toCp1252(s)]);
  C('balancedInside', { s }, () => H.balancedInside(s));
}
for (const v of [null, undefined, 0, 5, false, true, [], 'Feature']) C('swNameRaw', { v }, () => S.swName(v));
for (const ch of ['a', ' ', '\t', '\n', '\r', '\u0000', '\u007f', '\u0080', '\u00a0', '\u00ff', '\u0100', '€', 'Ÿ', '\u0081', '😀', '日']) C('in1252', { ch }, () => S.in1252(ch));
for (const s of ['()', '(a)', '(a)(b)', '((a)(b))', '(a)+b', 'a(b)', ')(', '(()', '())', '((a)+(b))*c', '', '(', ')', '(a(b)c)', '(a)(']) C('balancedInside', { s }, () => H.balancedInside(s));

// ---- frames and refs
const plane = { kind: 'base', name: 'front' };
const frames = { s5: { o: [0, 0, 10], x: [1, 0, 0], y: [0, 1, 0], n: [0, 0, 1] }, s6: { o: [1, 2, 3], x: [0, 1, 0], y: [0, 0, 1], n: [1, 0, 0] } };
const mkRg = (fr) => ({ frames: new Map(Object.entries(fr)) });
const ctxFrom = (c) => ({ regen: c.regen ? mkRg(c.regen) : null, at: (i) => (c.at && c.at[i] ? mkRg(c.at[i]) : null) });
const fcases = [
  [{ id: 's1', plane: { kind: 'base', name: 'front' } }, 0, {}], [{ id: 's1', plane: { kind: 'base', name: 'top' } }, 0, {}], [{ id: 's1', plane: { kind: 'base', name: 'right' } }, 0, {}], [{ id: 's1', plane: { kind: 'base', name: 'nope' } }, 0, {}],
  [{ id: 's1', plane: { kind: 'fixed', n: [0, 0, 1], o: [0, 0, 5] } }, 0, {}], [{ id: 's1', plane: { kind: 'fixed', n: [0, 1, 0], o: [0, 2, 0] } }, 0, {}], [{ id: 's1', plane: { kind: 'fixed', n: [1, 1, 1], o: [1, 2, 3] } }, 0, {}], [{ id: 's1', plane: { kind: 'fixed', n: [0, 0, 0], o: [0, 0, 0] } }, 0, {}],
  [{ id: 's5', plane: { kind: 'face' } }, 3, { regen: frames }], [{ id: 's6', plane: { kind: 'face' } }, 3, { regen: frames }], [{ id: 's9', plane: { kind: 'face' } }, 3, { regen: frames }], [{ id: 's5', plane: { kind: 'face' } }, 3, {}],
  [{ id: 's5', plane: { kind: 'face' } }, 3, { regen: { s5: frames.s6 }, at: { 4: frames } }], [{ id: 's5', plane: { kind: 'face' } }, 2, { regen: { s5: frames.s6 }, at: { 4: frames } }], [{ id: 's5', plane: { kind: 'face' } }, 0, { at: { 1: { s6: frames.s6 } } }],
  [{ id: 's5', plane: { kind: 'offset' } }, 0, {}], [{ id: 's5', plane: { kind: 'face' } }, 0, { regen: { s5: null } }], [{ id: 's5' }, 0, {}], [{ id: 's5', plane: null }, 0, {}],
];
for (const [f, i, c] of fcases) C('frameOfSketch', { f, i, ctx: c }, () => H.frameOfSketch(f, i, ctxFrom(c)));
for (const r of [{ name: 'f1.top' }, { feature: 'f2', face: 'side' }, { feature: 'f2', face: 'side', entity: 'e1' }, { feature: 'f2', face: 'side', entity: '' }, { name: '', feature: 'f3', face: 'x' }, {}, { feature: 5, face: 0, entity: 0 }, { name: 0, feature: 'a', face: 'b' }]) C('faceNameOf', { ref: r }, () => H.faceNameOf(r));

// ---- a regen with a triangle mesh: two faces (a plane 0 and a cylinder 1), several triangles of different area
const rg = {
  faces: [{ name: 'f1.top', type: 'plane', n: [0, 0, 1], o: [0, 0, 5], at: [1, 1, 5] }, { name: 'f1.cyl', type: 'cylinder', at: [10, 0, 2] }, { name: 'f1.top', type: 'plane', n: [0, 0, 1], o: [0, 0, 9], at: [20, 20, 9] }, { name: 'f1.cone', type: 'cone' }, { name: 'f1.pl2', type: 'plane' }],
  mesh: {
    positions: [0, 0, 5, 4, 0, 5, 0, 4, 5, 1, 1, 5.5, 2, 1, 5.5, 1, 2, 5.5, 10, 0, 0, 12, 0, 0, 10, 0, 4, 20, 20, 9, 24, 20, 9, 20, 26, 9, 0, 0, 0, 1, 0, 0, 0, 1, 0],
    indices: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14],
    triFace: [0, 0, 1, 2, 3],
  },
  edges: [{ key: 'f1.a|f1.b', at: [0, 0, 0] }, { key: 'f1.a|f1.b', at: [10, 0, 0] }, { key: 'f1.a|f1.c', at: [5, 5, 5] }, { key: 'f1.a|f1.b', at: [-3, 0, 0] }],
};
const rgBad = { faces: rg.faces, mesh: { positions: [0, 0, 0], indices: [0, 5, 9, 1, 2, 3], triFace: [0, 4] }, edges: [] };
const tests = [['name', 'f1.top'], ['name', 'f1.cyl'], ['name', 'none'], ['type', 'plane'], ['type', 'cylinder'], ['type', 'cone'], ['index', 0], ['index', 1], ['index', 2], ['index', 3], ['index', 4], ['index', 9], ['all', 0], ['type', 'sphere']];
const testFn = ([k, v]) => (k === 'name' ? (f) => f.name === v : k === 'type' ? (f) => f.type === v : k === 'index' ? (_f, i) => i === v : () => true);
for (const [label, g] of [['rg', rg], ['bad', rgBad], ['nomesh', { faces: rg.faces }], ['notri', { faces: rg.faces, mesh: { positions: [], indices: [] } }], ['nofaces', { mesh: rg.mesh }], ['null', null], ['undef', undefined]]) {
  for (const t of tests) C('facePoint', { rg: label, rgv: g === undefined ? { $undef: 1 } : g, test: t }, () => { const p = H.facePoint(g, testFn(t)); return p && p.map(rnd); });
}
for (const ref of [{ faces: ['f1.a', 'f1.b'], at: [9, 0, 0] }, { faces: ['f1.b', 'f1.a'], at: [-2, 0, 0] }, { faces: ['f1.a', 'f1.b'] }, { faces: ['f1.a', 'f1.c'], at: [0, 0, 0] }, { faces: ['f1.z'], at: [0, 0, 0] }, { faces: [] }, { faces: ['f1.a', 'f1.b'], at: null }, { faces: ['f1.a', 'f1.b'], at: [1, 2] }, { faces: [10, 9], at: [0, 0, 0] }, { faces: ['b', 'B', 'a'] }]) {
  for (const [label, g] of [['rg', rg], ['noedges', { faces: [] }], ['null', null]]) C('edgePoint', { rg: label, rgv: g, ref }, () => { const p = H.edgePoint(g, ref); return p && p.map(rnd); });
}
for (const ref of [{ name: 'f1.top', at: [0, 0, 5] }, { name: 'f1.top', at: [20, 20, 9] }, { name: 'f1.top', at: [12, 12, 12] }, { name: 'f1.top' }, { name: 'f1.cyl', at: [10, 0, 2] }, { name: 'f1.cone', at: [0, 0, 0] }, { name: 'f1.pl2', at: [0, 0, 0] }, { name: 'nope', at: [0, 0, 0] }, { at: [0, 0, 0] }, { name: 'f1.top', at: [1, 2] }]) {
  for (const [label, g] of [['rg', rg], ['bad', rgBad], ['null', null], ['nofaces', { mesh: rg.mesh }]]) C('faceRefPoint', { rg: label, rgv: g, ref }, () => { const p = H.faceRefPoint(g, ref); return p && p.map(rnd); });
}
for (const [list, at] of [[[[0, 0, 0], [5, 0, 0], [1, 0, 0]], [2, 0, 0]], [[[0, 0, 0], [5, 0, 0]], null], [[], [0, 0, 0]], [[[1, 0, 0], [-1, 0, 0]], [0, 0, 0]], [[[1, 0, 0], [0, 1, 0]], [0, 0, 0]], [[[NaN, 0, 0], [3, 0, 0]], [0, 0, 0]]]) C('nearestBy', { list, at }, () => { const r = H.nearestBy(list, at, (x) => x); return r === null ? null : r; });
const out = { cases };
process.stdout.write(JSON.stringify(out));
