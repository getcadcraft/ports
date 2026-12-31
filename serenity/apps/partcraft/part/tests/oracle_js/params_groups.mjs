// Node oracle for params-groups.js (0.17.0): reading, the group tree, listing order and the group-in-the-name plan.
//   node tests/oracle_js/params_groups.mjs <partcraft-0.17.0>/app > tests/data/params_groups_oracle.json
import { pathToFileURL } from "node:url";
import path from "node:path";
const appDir = path.resolve(process.argv[2] || ".");
const imp = (f) => import(pathToFileURL(path.join(appDir, f)).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === "number" && !Number.isFinite(x) ? (Number.isNaN(x) ? "NaN" : x > 0 ? "Inf" : "-Inf") : x === undefined ? null : x)));
const tryit = (f) => { try { return { r: jn(f()) }; } catch (e) { return { threw: String(e.message) }; } };
const G = await imp('params-groups.js');
const cp = (x) => JSON.parse(JSON.stringify(x));
const V = (name, group, fav) => ({ name, expr: '1', ...(group !== undefined ? { group } : {}), ...(fav ? { fav: true } : {}) });
const out = { read: [], names: [], tree: [], order: [], rows: [], ops: [], plan: [], safe: [], prefix: [], consts: { max: G.MAX_GROUPS, nameMax: G.NAME_MAX, depth: G.MAX_DEPTH } };
// ---- cleanName
for (const s of [undefined, null, 5, '', '  a  ', 'a\u0001b\u007fc', 'x'.repeat(50), 'x'.repeat(39) + ' y', '\ud83d\ude00'.repeat(21), ' \u00a0 z \u2003', {}]) out.names.push({ s: jn(s ?? null), undef: s === undefined, r: G.cleanName(s) });
// ---- readGroups
const raws = [undefined, null, 'x', {}, [], [{ name: 'A' }, { name: 'a' }, { name: 'B', folded: true }], [{ name: ' A ', folded: 1 }, null, 5, { name: '' }, { name: 'C', folded: true }],
  [{ name: 'A' }, { name: 'B', parent: 'A' }, { name: 'C', parent: 'B' }, { name: 'D', parent: 'C' }], [{ name: 'A', parent: 'B' }, { name: 'B', parent: 'A' }], [{ name: 'A', parent: 'A' }], [{ name: 'A', parent: 'zz' }, { name: 'B', parent: 'a' }], [{ name: 'A', parent: 'b' }, { name: 'B' }, { name: 'a', parent: 'B' }],
  Array.from({ length: 120 }, (_, i) => ({ name: 'G' + i })), Array.from({ length: 250 }, (_, i) => ({ name: 'H' + i })), [{ name: 'A' }, { name: 'B', parent: 'A', folded: true }, { name: 'C', parent: 'A' }]];
const varLists = [[], [V('x', 'A'), V('y', 'Z'), V('z'), V('w', '  Q  ')], [V('x', 'a'), V('y', 'b')], [V('p', 5), V('q', ''), V('r', null)], Array.from({ length: 5 }, (_, i) => V('v' + i, 'N' + i))];
const rawVarLists = [undefined, null, [], [{ name: 'x', group: 'File' }, { name: 'y', group: null }, null, { name: 'z', group: '' }], [{ name: 'x', group: 'One' }, { name: 'x', group: 'Two' }], 'x'];
for (const [ri, raw] of raws.entries()) for (const [vi, vars] of varLists.entries()) for (const [qi, rv] of rawVarLists.entries()) {
  if (ri > 3 && ((vi + qi + ri) % 4)) continue;
  const vs = cp(vars); const r = tryit(() => G.readGroups(raw, vs, rv));
  out.read.push({ raw: jn(raw ?? null), undefRaw: raw === undefined, vi, rawVars: jn(rv ?? null), undefRv: rv === undefined, r, varsAfter: jn(vs) });
}
out.varLists = varLists;
// ---- parts
const base = { paramGroups: [{ name: 'Frame' }, { name: 'Legs', parent: 'Frame' }, { name: 'Feet', parent: 'Legs' }, { name: 'Top', folded: true }, { name: 'Misc', parent: 'Gone' }], params: { vars: [V('w', 'Frame', true), V('h', 'Legs'), V('d'), V('t', 'Top'), V('f', 'Feet', true), V('m', 'Misc'), V('q', 'Nope', true), V('1st', 'Top')], shared: { vars: [{ name: 'sh' }] } }, picParams: [{ name: 'pic1' }] };
const parts = { base, none: { params: { vars: [V('a'), V('b', undefined, true)] } }, empty: {}, noparams: { paramGroups: [{ name: 'A' }, { name: 'B' }] }, loop: { paramGroups: [{ name: 'A', parent: 'B' }, { name: 'B', parent: 'A' }, { name: 'C', parent: 'C' }], params: { vars: [V('a', 'A')] } }, prefixOn: { ...base, paramGroupPrefix: true }, accents: { paramGroups: [{ name: 'Éléphant Ñu' }, { name: '3D bits', parent: 'Éléphant Ñu' }, { name: '***' }, { name: 'a  b' }], params: { vars: [V('x', 'Éléphant Ñu'), V('y', '3D bits'), V('z', '***'), V('w', 'a  b')] }, paramGroupPrefix: true } };
out.parts = parts;
const names = ['Frame', 'Legs', 'Feet', 'Top', 'Misc', 'Gone', 'nope', '', 'A', 'B', 'C'];
for (const [pn, p] of Object.entries(parts)) {
  for (const n of names) {
    out.tree.push({ part: pn, n, r: tryit(() => ({ parentOf: G.parentOf(p, n), children: G.childrenOf(p, n), depth: G.depthOf(p, n), path: G.pathOf(p, n), within: G.within(p, n) })) });
    for (const par of [...names, null, undefined]) out.tree.push({ part: pn, n, par: par ?? null, undefPar: par === undefined, err: tryit(() => G.parentError(p, n, par)) });
  }
  out.order.push({ part: pn, r: tryit(() => ({ groups: G.treeOrder(G.groupsOf(p)), arrange: G.arrange(p.params?.vars || [], G.groupsOf(p)), vars: G.orderedVars(p), params: G.orderedParams(p) })) });
}
const cfg = { cols: ['w'], rows: [{ id: 1, values: { w: 1, h: 2, d: 3, zz: 9 } }, { id: 2, values: { d: 1, w: 2 } }, { id: 3, values: {} }, { id: 4 }].map((r) => r) };
for (const c of [null, undefined, cfg, { rows: [] }, { rows: [{ values: { f: 1, 1: 2, t: 3 } }] }]) for (const pn of ['base', 'none', 'empty']) { let r; try { r = jn(G.orderedRows(c, parts[pn])); } catch (e) { r = { threw: String(e.message) }; } out.rows.push({ cfg: jn(c ?? null), undef: c === undefined, part: pn, r }); }
// ---- nameError and the changes, one at a time on a copy
const ops = [];
for (const n of ['New', ' ', '', 'frame', 'FRAME', 'x'.repeat(60), 'a\u0001', undefined, null, 5]) ops.push(['nameError', n], ['nameError', n, 'Frame'], ['addGroup', n]);
for (const [f, t] of [['Frame', 'Body'], ['Frame', 'legs'], ['Frame', 'Frame'], ['Frame', ' Frame '], ['zz', 'Q'], ['Legs', ''], ['Legs', 'LEGS'], ['Top', 'Roof'], ['A', 'Z'], ['Feet', 5]]) ops.push(['renameGroup', f, t]);
for (const n of ['Frame', 'Legs', 'Feet', 'Top', 'zz', 'Misc', 'A']) ops.push(['removeGroup', n]);
for (const n of ['Frame', 'Legs', 'Feet', 'Top', 'zz', 'A']) for (const d of [-1, 1, 0, 2, 0.5, NaN]) ops.push(['moveGroup', n, d]);
for (const n of ['Frame', 'Top', 'zz']) for (const f of [true, false]) ops.push(['setFolded', n, f]);
for (const [v, g] of [['w', 'Top'], ['w', 'Frame'], ['w', null], ['w', ''], ['w', 'zz'], ['d', 'Feet'], ['d', null], ['zz', 'Top'], ['d', ''], ['q', 'Frame']]) ops.push(['setGroup', v, g]);
for (const [n, par] of [['Feet', 'Frame'], ['Feet', null], ['Feet', ''], ['Legs', 'Feet'], ['Frame', 'Legs'], ['Frame', 'Top'], ['Top', 'Feet'], ['Top', 'Top'], ['zz', 'Top'], ['Top', 'zz'], ['Legs', 'Frame'], ['A', 'B'], ['A', 'A']]) ops.push(['setParent', n, par]);
for (const [n, t] of [['w', 'h'], ['w', 'zz'], ['w', 'w'], ['d', 'w'], ['w', 'q'], ['zz', 'w'], ['q', 'd']]) ops.push(['moveVar', n, t]);
for (const c of [{ move: 'w', group: 'Top' }, { rename: 'Frame', to: 'Body' }, { parent: 'Top', into: 'Frame' }, { remove: 'Legs' }, { on: true }, {}, { move: 'zz', group: 'Top' }]) ops.push(['applyChange', c]);
for (const pn of ['base', 'none', 'loop', 'accents']) for (const op of ops) {
  const p = cp(parts[pn]);
  const r = tryit(() => { const [f, ...a] = op; return G[f](f === 'nameError' ? p : p, ...a); });
  out.ops.push({ part: pn, op: jn(op), undefArg: op.map((x) => x === undefined), r, after: jn({ paramGroups: p.paramGroups, vars: p.params?.vars }) });
}
// ---- the plan
const changes = [{ on: true }, { move: 'w', group: 'Top' }, { move: 'w', group: null }, { move: 'f', group: 'Frame' }, { rename: 'Frame', to: 'Body' }, { rename: 'Frame', to: 'Top' }, { parent: 'Top', into: 'Frame' }, { parent: 'Feet', into: null }, { remove: 'Legs' }, { remove: 'Frame' }, { remove: 'zz' }, { rename: 'Top', to: 'x'.repeat(40) }, { rename: 'Frame', to: 'int' }, { rename: 'Frame', to: 'sin' }, { rename: 'Frame', to: '9lives' }, { rename: 'Éléphant Ñu', to: 'Ñandú' }, { move: 'x', group: '3D bits' }, {}];
for (const pn of ['base', 'prefixOn', 'none', 'noparams', 'accents', 'empty']) for (const c of changes) { const p = cp(parts[pn]); out.plan.push({ part: pn, change: c, r: tryit(() => G.plan(p, cp(c))), after: jn(p) }); }
for (const pn of ['base', 'prefixOn']) { const p = cp({ ...parts[pn], params: { vars: [V('a', 'Frame'), V('b', 'Top'), V('c', 'Feet'), V('d', 'Top'), V('e', 'Frame'), V('frame_f', 'Frame'), V('frame_f2', 'Frame'), V('lo', 'Frame'), V('long_name_over_forty_chars_for_sure_yes_it_is', 'Top')] } }); for (const c of changes) out.plan.push({ part: pn + '+', params: p.params, groups: p.paramGroups, change: c, r: tryit(() => G.plan(p, cp(c))) }); }
// ---- safeWord and prefixes
for (const s of ['Frame', 'door', 'Éléphant Ñu', 'a  b', '***', '_x_', '__a__b__', 'a-b', 'a.b c', '', 'ÀÉÎÕÜ', '日本', 'x\u0301y', 'a_b', '  a  ', 5, null, undefined, 'e\u0301']) out.safe.push({ s: jn(s ?? null), undef: s === undefined, r: G.safeWord(s) });
for (const pn of Object.keys(parts)) for (const g of [...names, 'Éléphant Ñu', '3D bits', '***', 'a  b', null, undefined]) { const p = parts[pn]; out.prefix.push({ part: pn, g: g ?? null, undef: g === undefined, prefixOf: G.prefixOf(p, g), prefixed: ['x', 'frame_x', 'legs_x', '', 'frame_legs_x'].map((n) => G.prefixed(p, g, n)) }); }
console.log(JSON.stringify(out));
