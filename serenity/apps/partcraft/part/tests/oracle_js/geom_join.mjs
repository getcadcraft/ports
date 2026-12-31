// Node oracle for geom-join.js (0.17.0): surfaceEntries, rimsOf and joinSurfaces on small patch sets (the gaps come from geom-check.js).
//   node tests/oracle_js/geom_join.mjs <partcraft-0.17.0>/app > tests/data/geom_join_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
import fs from 'node:fs';
import os from 'node:os';
const appDir = path.resolve(process.argv[2] || '.');
const imp = (f) => import(pathToFileURL(path.join(appDir, f)).href);
const N = await imp('nurbs/index.js'), G = await imp('geom-check.js');
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'gj-'));
for (const f of fs.readdirSync(appDir)) { try { fs.symlinkSync(path.join(appDir, f), path.join(tmp, f)); } catch (e) { /* skip */ } }
fs.writeFileSync(path.join(tmp, 'x-geom-join.js'), fs.readFileSync(path.join(appDir, 'geom-join.js'), 'utf8') + '\nexport { sideAt, mergeTwo, compatible, reversedOf };\n');
const J = await import(pathToFileURL(path.join(tmp, 'x-geom-join.js')).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : ArrayBuffer.isView(x) ? Array.from(x) : x === undefined ? null : x)));
const tryit = (f) => { try { return { r: jn(f()) }; } catch (e) { return { threw: String(e.code || e.message) }; } };
const sum = (a) => { let s = 0; for (const x of a) s += x; return s; };

const plane = (a, b, c, d) => ({ degU: 1, degV: 1, knotsU: [0, 0, 1, 1], knotsV: [0, 0, 1, 1], cvs: [[a, d], [b, c]], w: null });
const flat = (x0, x1) => plane([x0, 0, 0], [x1, 0, 0], [x1, 50, 0], [x0, 50, 0]);
const quad = (x0, x1) => ({ degU: 2, degV: 1, knotsU: [0, 0, 0, 1, 1, 1], knotsV: [0, 0, 1, 1], cvs: [[[x0, 0, 0], [x0, 50, 0]], [[(x0 + x1) / 2, 0, 0], [(x0 + x1) / 2, 50, 0]], [[x1, 0, 0], [x1, 50, 0]]], w: null });
const knotted = (x0, x1) => ({ degU: 1, degV: 1, knotsU: [0, 0, 0.5, 1, 1], knotsV: [0, 0, 1, 1], cvs: [[[x0, 0, 0], [x0, 50, 0]], [[(x0 + x1) / 2, 0, 0], [(x0 + x1) / 2, 50, 0]], [[x1, 0, 0], [x1, 50, 0]]], w: null });
const transposed = (x0, x1) => ({ degU: 1, degV: 1, knotsU: [0, 0, 1, 1], knotsV: [0, 0, 1, 1], cvs: [[[x0, 0, 0], [x1, 0, 0]], [[x0, 50, 0], [x1, 50, 0]]], w: null });   // v runs along x
const reversedU = (x0, x1) => ({ degU: 1, degV: 1, knotsU: [0, 0, 1, 1], knotsV: [0, 0, 1, 1], cvs: [[[x1, 0, 0], [x1, 50, 0]], [[x0, 0, 0], [x0, 50, 0]]], w: null });
const rational = (x0, x1, w) => ({ ...flat(x0, x1), w: [[1, 1], [w, w]] });
const tall = (x0, x1) => plane([x0, 0, 0], [x1, 0, 0], [x1, 30, 0], [x0, 30, 0]);
const docOf = (list, trims = {}) => { let d = N.doc.newDoc(); list.forEach((x, i) => { d = N.doc.add(d, 'surface', x).doc; if (trims[i]) d = N.doc.setTrim(d, d.items[d.items.length - 1].id, trims[i]); }); return d; };
const a = 0.1 * Math.SQRT1_2, L = 40 - a;
const plane6 = [plane([a, a, 0], [L, a, 0], [L, L, 0], [a, L, 0]), plane([a, a, 40], [L, a, 40], [L, L, 40], [a, L, 40]), plane([a, 0, a], [L, 0, a], [L, 0, L], [a, 0, L]),
  plane([a, 40, a], [L, 40, a], [L, 40, L], [a, 40, L]), plane([0, a, a], [0, L, a], [0, L, L], [0, a, L]), plane([40, a, a], [40, L, a], [40, L, L], [40, a, L])];
const summaryDoc = (d) => ({ items: d.items.map((i) => ({ id: i.id, name: i.name, hidden: !!i.hidden, trim: i.trim ?? null, patch: i.patch ?? null, surface: i.surface })), solids: (d.solids || []).map((s) => ({ id: s.id, faces: s.faces })), links: d.links || [], keys: Object.keys(d) });
const thin = (pts, n = 12) => (pts.length <= n ? pts : Array.from({ length: n }, (_, i) => pts[Math.round(i * (pts.length - 1) / (n - 1))]));
const gapOf = (g) => ({ kind: g.kind, a: g.a, b: g.b, widest: g.widest, where: thin(g.where), to: thin(g.to) });
const out = { cases: [], entries: [], sides: [], docs: {} };
const cases = [
  ['two flats 0.2', [flat(0, 30), flat(30.2, 60)], 0.2003, {}], ['two flats too wide', [flat(0, 30), flat(31, 60)], 1, {}], ['two flats 0.2 dist 0.1', [flat(0, 30), flat(30.2, 60)], 0.1, {}],
  ['wedge', [flat(0, 30), plane([30, 0, 0], [60, 0, 0], [60, 50, 0], [30.5, 50, 0])], 0.5003, {}], ['touching', [flat(0, 30), flat(30, 60)], 0.1, {}], ['far', [flat(0, 30), flat(100, 130)], 5, {}],
  ['box six', plane6, 0.1003, { allOpt: true }], ['box six all gaps, links', plane6, 0.1003, { links: [['s1', 's2']], allOpt: true }], ['box five', plane6.slice(0, 5), 0.1003, { allOpt: true }], ['box six small dist', plane6, 0.05, { allOpt: true }],
  ['quad next to flat', [quad(0, 30), flat(30.2, 60)], 0.2003, {}], ['flat next to quad', [flat(0, 30), quad(30.2, 60)], 0.2003, {}], ['knotted next to flat', [knotted(0, 30), flat(30.2, 60)], 0.2003, {}],
  ['transposed', [flat(0, 30), transposed(30.2, 60)], 0.2003, {}], ['reversed u', [flat(0, 30), reversedU(30.2, 60)], 0.2003, {}], ['reversed u first', [reversedU(0, 30), flat(30.2, 60)], 0.2003, {}],
  ['rational same', [rational(0, 30, 2), rational(30.2, 60, 2)], 0.2003, {}], ['rational differ', [rational(0, 30, 2), rational(30.2, 60, 3)], 0.2003, {}], ['rational next to plain', [rational(0, 30, 2), flat(30.2, 60)], 0.2003, {}],
  ['three in a row', [flat(0, 30), flat(30.2, 60), flat(60.2, 90)], 0.2003, {}], ['three in a row all', [flat(0, 30), flat(30.2, 60), flat(60.2, 90)], 0.2003, { allOpt: true }], ['shorter neighbour', [flat(0, 30), tall(30.2, 60)], 0.2003, {}],
  ['trimmed', [flat(0, 30), flat(30.2, 60)], 0.2003, { trims: { 0: { outer: [[0, 0], [1, 0], [1, 0.9], [0, 0.9]], holes: [] } } }],
  ['hidden', [flat(0, 30), flat(30.2, 60)], 0.2003, { hide: 1 }],
];
for (const [name, list, dist, o] of cases) {
  let d = docOf(list, o.trims || {});
  if (o.hide !== undefined) d = { ...d, items: d.items.map((i, k) => (k === o.hide ? { ...i, hidden: true } : i)) };
  const ents = J.surfaceEntries(N, d), r = G.checkSurfaces(ents);
  const gaps = r.gaps.map(gapOf);
  const res = tryit(() => { const j = J.joinSurfaces(N, d, gaps, { dist, ...(o.allOpt ? { all: gaps, links: r.links } : {}), ...(o.links ? { links: o.links } : {}) }); return j.doc ? { ...j, doc: summaryDoc(j.doc) } : j; });
  out.docs[name] = summaryDoc(d);
  out.cases.push({ name, dist, all: !!o.allOpt, links: o.allOpt ? (o.links || r.links || []) : (o.links || []), gaps, res });
}
// surfaceEntries and rimsOf: the entries of some patch sets, summarised
const trimmed = docOf([flat(0, 30), quad(40, 70), transposed(80, 110)], { 0: { outer: [[0.1, 0.1], [0.9, 0.1], [0.9, 0.8], [0.1, 0.8]], holes: [[[0.3, 0.3], [0.6, 0.3], [0.6, 0.5], [0.3, 0.5]]] }, 1: { outer: [[0, 0], [1, 0], [1, 1], [0, 1]], holes: [] } });
const hid = { ...trimmed, items: trimmed.items.map((i, k) => (k === 2 ? { ...i, hidden: true } : i)) };
for (const [name, d, tol] of [['plain', docOf([flat(0, 30), quad(40, 70)]), 0.02], ['trimmed', trimmed, 0.05], ['trimmed fine', trimmed, 0.005], ['hidden', hid, 0.02], ['empty', N.doc.newDoc(), 0.02], ['unnamed', docOf([flat(0, 1)]), 1]]) {
  const e = J.surfaceEntries(N, d, { tol });
  out.entries.push({ name, tol, doc: summaryDoc(d), r: jn(e.map((x) => ({ id: x.id, name: x.name, nPos: x.positions.length, sumPos: sum(x.positions), firstPos: Array.from(x.positions.slice(0, 6)), lastPos: Array.from(x.positions.slice(-6)), nIdx: x.indices.length, sumIdx: sum(x.indices), firstIdx: Array.from(x.indices.slice(0, 9)), edges: x.edges.map((q) => ({ n: q.points.length, points: q.points.slice(0, 3).concat(q.points.slice(-2)), sumP: sum(q.points.flat()), inward: q.inward.slice(0, 3).concat(q.inward.slice(-2)), sumI: sum(q.inward.flat()) })) }))) });
}
const rims = J.surfaceEntries(N, docOf([flat(0, 30)]));
out.rims = jn(rims.map((x) => x.edges));
{
  const d = docOf([flat(0, 30)], { 0: { outer: [[0.1, 0.1], [0.9, 0.1], [0.5, 0.9]], holes: [] } });
  out.rims_tri = jn(J.surfaceEntries(N, d)[0].edges);
}
// sideAt on its own: points along each side of a flat and of a quad, with a little noise, and short or off lines
{
  const d = docOf([flat(0, 30), quad(0, 30), transposed(0, 30)]);
  const line = (p, q, n = 12, noise = 0) => Array.from({ length: n + 1 }, (_, i) => p.map((x, k) => x + (q[k] - x) * i / n + (i % 2 ? noise : 0)));
  const lines = { u0: line([0, 0, 0], [0, 50, 0]), u1: line([30, 0, 0], [30, 50, 0]), v0: line([0, 0, 0], [30, 0, 0]), v1: line([0, 50, 0], [30, 50, 0]), half: line([0, 0, 0], [0, 25, 0]), off: line([5, 0, 0], [5, 50, 0]), noisy: line([30, 0, 0], [30, 50, 0], 12, 0.02), back: line([30, 50, 0], [30, 0, 0]), diag: line([0, 0, 0], [30, 50, 0]), single: [[0, 0, 0]], none: [] };
  for (const [li, item] of d.items.entries()) for (const [ln, pts] of Object.entries(lines)) for (const near of [1e-3, 0.05, 1]) out.sides.push({ item: li, line: ln, near, pts, r: jn(J.sideAt(N, item, pts, near)) });
  out.sides_doc = summaryDoc(d);
  // a trimmed one is never a side
  const t = docOf([flat(0, 30)], { 0: { outer: [[0, 0], [1, 0], [1, 1], [0, 1]], holes: [] } });
  out.sides_trim = { doc: summaryDoc(t), r: jn(J.sideAt(N, t.items[0], lines.u0, 0.05)) };
}
console.log(JSON.stringify(out));
