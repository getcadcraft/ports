// Node oracle for print-objects.js (0.17.0): findGroups on small solids, the hand choice, and the lists for a 3MF.
//   node tests/oracle_js/print_objects.mjs <partcraft-0.17.0>/app > tests/data/print_objects_oracle.json
import { pathToFileURL } from "node:url";
import path from "node:path";
const appDir = path.resolve(process.argv[2] || ".");
const imp = (f) => import(pathToFileURL(path.join(appDir, f)).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === "number" && !Number.isFinite(x) ? (Number.isNaN(x) ? "NaN" : x > 0 ? "Inf" : "-Inf") : ArrayBuffer.isView(x) ? Array.from(x) : x === undefined ? null : x)));
const tryit = (f) => { try { return { r: jn(f()) }; } catch (e) { return { threw: String(e.message) }; } };
const P = await imp('print-objects.js');
// a closed box (12 triangles, outward) from two corners; n = cuts per side (more triangles)
function box(x0, y0, z0, x1, y1, z1, n = 1, flip = false) {
  const pos = [], idx = [];
  const face = (o, u, v) => { // a grid of n x n quads on the face o + s u + t v, wound so that u x v points out
    const base = pos.length / 3;
    for (let j = 0; j <= n; j++) for (let i = 0; i <= n; i++) pos.push(o[0] + u[0] * i / n + v[0] * j / n, o[1] + u[1] * i / n + v[1] * j / n, o[2] + u[2] * i / n + v[2] * j / n);
    for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) { const a = base + j * (n + 1) + i, b = a + 1, c = a + n + 1, d = c + 1; idx.push(a, b, d, a, d, c); }
  };
  const dx = x1 - x0, dy = y1 - y0, dz = z1 - z0;
  face([x0, y0, z0], [0, dy, 0], [dx, 0, 0]); face([x0, y0, z1], [dx, 0, 0], [0, dy, 0]);
  face([x0, y0, z0], [dx, 0, 0], [0, 0, dz]); face([x0, y1, z0], [0, 0, dz], [dx, 0, 0]);
  face([x0, y0, z0], [0, 0, dz], [0, dy, 0]); face([x1, y0, z0], [0, dy, 0], [0, 0, dz]);
  if (flip) for (let i = 0; i < idx.length; i += 3) { const t = idx[i + 1]; idx[i + 1] = idx[i + 2]; idx[i + 2] = t; }
  return { positions: pos, indices: idx };
}
function sphere(cx, cy, cz, r, seg = 12, rings = 8) {
  const pos = [cx, cy, cz + r], idx = [];
  for (let k = 1; k < rings; k++) for (let i = 0; i < seg; i++) { const a = Math.PI * k / rings, b = 2 * Math.PI * i / seg; pos.push(cx + r * Math.sin(a) * Math.cos(b), cy + r * Math.sin(a) * Math.sin(b), cz + r * Math.cos(a)); }
  pos.push(cx, cy, cz - r);
  const south = pos.length / 3 - 1, ring = (k, i) => 1 + (k - 1) * seg + (i % seg);
  for (let i = 0; i < seg; i++) idx.push(0, ring(1, i), ring(1, i + 1));
  for (let k = 1; k < rings - 1; k++) for (let i = 0; i < seg; i++) { const a = ring(k, i), b = ring(k, i + 1), c = ring(k + 1, i), d = ring(k + 1, i + 1); idx.push(a, c, b, b, c, d); }
  for (let i = 0; i < seg; i++) idx.push(south, ring(rings - 1, i + 1), ring(rings - 1, i));
  return { positions: pos, indices: idx };
}
const M = {
  host: box(0, 0, 0, 20, 20, 10), inlay: box(5, 5, 2, 10, 10, 8), onTop: box(5, 5, 10, 10, 10, 12), onTopWide: box(5, 5, 10, 30, 10, 12), apart: box(100, 0, 0, 105, 5, 5), gap: box(5, 5, 10.2, 10, 10, 12), nearGap: box(5, 5, 10.04, 10, 10, 12),
  flush: box(5, 5, 5, 10, 10, 10), tiny: box(1, 1, 1, 2, 2, 2), inner: box(6, 6, 4, 8, 8, 6), same: box(0, 0, 0, 20, 20, 10), flipped: box(5, 5, 2, 10, 10, 8, 1, true), fine: box(0, 0, 0, 20, 20, 10, 10), fineIn: box(5, 5, 2, 10, 10, 8, 8), ball: sphere(10, 10, 5, 3), ballOut: sphere(10, 10, 20, 3), empty: { positions: [], indices: [] },
  side: box(20, 2, 2, 24, 8, 8), side2: box(20.03, 2, 2, 24, 8, 8), overlap: box(15, 5, 2, 25, 10, 8), big: box(-5, -5, -5, 40, 40, 30), long: box(0, 0, 0, 200, 5, 5),
};
const out = { meshes: M, find: [], clean: [], apply: [], entries: [], modes: [], with: [], consts: { tol: P.TOL, share: P.FLAT_SHARE } };
const body = (id, k, extra = {}) => ({ id, ...M[k], ...extra });
const sets = {
  one: [['a', 'host']], pair: [['a', 'host'], ['b', 'inlay']], onTop: [['a', 'host'], ['b', 'onTop']], wide: [['a', 'host'], ['b', 'onTopWide']], apart: [['a', 'host'], ['b', 'apart']], gap: [['a', 'host'], ['b', 'gap']], nearGap: [['a', 'host'], ['b', 'nearGap']], flush: [['a', 'host'], ['b', 'flush']],
  nested: [['a', 'host'], ['b', 'inlay'], ['c', 'inner']], nestedRev: [['c', 'inner'], ['b', 'inlay'], ['a', 'host']], tie: [['a', 'host'], ['b', 'same']], flipped: [['a', 'host'], ['b', 'flipped']], fine: [['a', 'fine'], ['b', 'fineIn'], ['c', 'inner']], ball: [['a', 'host'], ['b', 'ball'], ['c', 'ballOut']],
  empty: [['a', 'host'], ['b', 'empty']], side: [['a', 'host'], ['b', 'side'], ['c', 'side2']], overlap: [['a', 'host'], ['b', 'overlap']], big: [['a', 'big'], ['b', 'host'], ['c', 'inlay'], ['d', 'apart']], many: [['x1', 'host'], ['x10', 'inlay'], ['x2', 'onTop'], ['x3', 'tiny'], ['x4', 'ball']], long: [['a', 'long'], ['b', 'tiny']], none: [], tiny: [['a', 'host'], ['b', 'tiny']],
};
const sorted = (l) => l;
out.sets = sets;
const found = {};
for (const [name, list] of Object.entries(sets)) for (const tol of [undefined, 0.5, 0.001]) {
  const bodies = list.map(([id, k]) => body(id, k));
  const r = tryit(() => P.findGroups(bodies, tol === undefined ? undefined : { tol }));
  out.find.push({ set: name, tol: tol ?? null, r }); if (tol === undefined && r.r) found[name] = r.r;
  if (name === 'pair' && tol === undefined) out.find.push({ set: 'pair-shuffled', tol: null, r: tryit(() => P.findGroups([...bodies].reverse())) , reversed: true, base: 'pair' });
}
out.find.push({ set: 'mesh-key', tol: null, r: tryit(() => P.findGroups([{ id: 'a', mesh: M.host }, { id: 'b', mesh: M.inlay }])) }, { set: 'null', tol: null, r: tryit(() => P.findGroups(null)) });
// cleanPrintObjects
const raws = [undefined, null, 0, 'x', [], {}, { off: true }, { off: 1 }, { one: true }, { off: true, one: true }, { alone: ['b', 'a', 'a', '', 5, '__proto__', 'x'.repeat(201), 'x'.repeat(200)] }, { alone: 'b' }, { into: { b: 'a', c: 'c', d: '', '': 'a', e: 5, __proto__x: 'a', z: 'a', y: 'a' } }, { into: [] }, { into: null }, { off: false, one: false, alone: [], into: {} }, { off: true, alone: ['a'], into: { b: 'a' }, extra: 1 }, { alone: Array.from({ length: 2100 }, (_, i) => 'id' + i) }, { into: Object.fromEntries(Array.from({ length: 2100 }, (_, i) => ['k' + i, 'v' + i])) }];
for (const r of raws) out.clean.push({ raw: jn(r ?? null), undef: r === undefined, r: tryit(() => P.cleanPrintObjects(r)) });
// applyChoice on the groups found
const choices = [undefined, null, {}, { off: true }, { alone: ['b'] }, { alone: ['c'] }, { into: { b: 'c' } }, { into: { c: 'b' } }, { into: { a: 'b' } }, { into: { b: 'zz' } }, { into: { zz: 'a' } }, { into: { x4: 'x1', x3: 'x4' } }, { alone: ['b', 'c'], into: { a: 'c' } }, { into: { c: 'a' }, alone: ['c'] }, { one: true }];
for (const [name, g] of Object.entries(found)) for (const ch of choices) for (const ids of [null, ['a', 'b'], ['a', 'b', 'c', 'x1', 'x3', 'x4']]) out.apply.push({ set: name, groups: g, choice: jn(ch ?? null), undef: ch === undefined, ids, r: tryit(() => P.applyChoice(g, ch, ids)) });
out.apply.push({ set: 'hand', groups: [{ host: 'a', parts: ['b', 'c'], why: { b: 'in' } }], choice: null, undef: true, ids: null, r: tryit(() => P.applyChoice([{ host: 'a', parts: ['b', 'c'], why: { b: 'in' } }], undefined, null)) }, { set: 'undefined groups', groups: null, choice: { into: { b: 'a' } }, undef: false, ids: ['a', 'b'], r: tryit(() => P.applyChoice(undefined, { into: { b: 'a' } }, ['a', 'b'])) });
// the lists for a 3MF
const obj = (id, k, extra = {}) => ({ ...(id === undefined ? {} : { id }), name: 'N' + id, ...M[k], ...extra });
const objectSets = {
  plain: [obj('1', 'host'), obj('2', 'apart')], inlay: [obj('1', 'host', { color: '#ff0000' }), obj('2', 'inlay', { color: '#00ff00' })], colored: [obj('1', 'host', { color: '#FF0000', triColors: ['#ff0000', '#FF0000', null] }), obj('2', 'inlay', { color: '#00ff00', triColors: ['#00ff00', '#0000ff'] }), obj('3', 'inner', { triColors: ['#aaa', '#AAA'] })],
  noid: [obj(undefined, 'host'), obj('2', 'inlay')], numeric: [obj(1, 'host'), obj(2, 'inlay')], single: [obj('1', 'host')], none: [], three: [obj('1', 'host'), obj('2', 'inlay'), obj('3', 'inner'), obj('4', 'apart')], dup: [obj('1', 'host'), obj('1', 'inlay')], noindices: [obj('1', 'host'), { id: '2', name: 'x', positions: [], indices: [] }],
};
out.objectSets = Object.fromEntries(Object.entries(objectSets).map(([k, v]) => [k, v.map((o) => ({ ...o, positions: undefined, indices: undefined, mesh: Object.entries(M).find(([, m]) => m.positions === o.positions)?.[0] ?? null }))]));
const sum = (list) => list?.map((o) => ({ id: o.id ?? null, name: o.name ?? null, color: o.color ?? null, triColors: o.triColors ?? null, parts: o.parts ? sum(o.parts) : null }));
for (const [name, list] of Object.entries(objectSets)) {
  out.entries.push({ set: name, groups: tryit(() => P.autoGroups(list)) });
  for (const ch of [undefined, {}, { off: true }, { one: true }, { alone: ['2'] }, { into: { 3: 'x', 2: '1', 4: '1' } }, { into: { 2: '3' } }]) for (const nm of [undefined, 'Whole']) {
    out.modes.push({ set: name, choice: jn(ch ?? null), undef: ch === undefined, name: nm ?? null, mode: P.objectsMode(ch), auto: tryit(() => sum(P.autoEntries(list, ch, nm))), modeE: tryit(() => sum(P.modeEntries(list, ch, nm))), one: tryit(() => sum(P.oneEntry(list, nm))) });
  }
  const g = P.autoGroups(list);
  out.entries.push({ set: name, grouped: tryit(() => sum(P.groupEntries(list, g))), none: tryit(() => sum(P.groupEntries(list, []))), nullG: tryit(() => sum(P.groupEntries(list, null))) });
}
for (const [part, mode] of [[undefined, 'each'], [{}, 'one'], [{}, 'setup'], [{ printObjects: { off: true } }, 'one'], [{ printObjects: { one: true, alone: ['a'] } }, 'each'], [{ printObjects: { alone: ['b'], into: { c: 'a' } }, name: 'p' }, 'setup'], [{ printObjects: 5 }, 'each'], [null, 'one']]) out.with.push({ part: jn(part ?? null), undef: part === undefined, mode, r: tryit(() => P.withObjectsMode(part, mode)) });
console.log(JSON.stringify(out));
