// Node oracle for drawing-tangent.js (0.17.0): the mode lookups, the tangent edges of meshes, clipping, chaining and polylines.
//   node tests/oracle_js/drawing_tangent.mjs <partcraft-0.17.0>/app > tests/data/drawing_tangent_oracle.json
import { pathToFileURL } from "node:url";
import path from "node:path";
const appDir = path.resolve(process.argv[2] || ".");
const imp = (f) => import(pathToFileURL(path.join(appDir, f)).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === "number" && !Number.isFinite(x) ? (Number.isNaN(x) ? "NaN" : x > 0 ? "Inf" : "-Inf") : ArrayBuffer.isView(x) ? Array.from(x) : x === undefined ? null : x)));
const tryit = (f) => { try { return { r: jn(f()) }; } catch (e) { return { threw: String(e.message) }; } };
const T = await imp('drawing-tangent.js'), D = await imp('drawing.js');
const out = { mode: [], asks: [], hidden: [], tangent: [], clip: [], chain: [], poly: [], consts: { modes: T.TANGENT_MODES, phantom: T.PHANTOM, width: T.TANGENT_WIDTH } };
const drawings = [undefined, null, {}, { tangent: 'thin' }, { tangent: 'off' }, { tangent: 'on', hiddenEdges: 'off' }, { layout: {} }, { layout: { v1: {} } }, { layout: { v1: { tangent: 'on' }, v2: { tangent: 'off' } }, tangent: 'thin' }, { layout: { v1: { perBody: {} } } }, { layout: { v1: { perBody: { b1: { tangent: 'on' } } } } }, { layout: { v1: { perBody: { b1: { tangent: 'off' }, b2: {} }, tangent: 'thin' }, v2: { hiddenEdges: 'off', perBody: { b1: { hiddenEdges: 'on' } } } }, hiddenEdges: 'off' }, { layout: { v1: { hiddenEdges: 'on' } }, hiddenEdges: 'off' }, { layout: { v1: { tangent: '' }, v2: null }, tangent: 'on' }, { layout: { v1: { perBody: { b1: { tangent: 'off' } } } }, tangent: 'thin' }, { layout: { v1: { perBody: { b1: { hiddenEdges: 'off' } } } } }, { hiddenEdges: 'on', layout: { v1: { hiddenEdges: '' } } }, { layout: { v1: { perBody: { b1: null } } } }];
for (const d of drawings) {
  const dd = d === undefined ? null : d;
  for (const id of ['v1', 'v2', 'zz']) for (const body of [null, 'b1', 'b2']) out.mode.push({ d: jn(dd), undef: d === undefined, id, body, mode: tryit(() => T.tangentMode(d, id, body)), hidden: tryit(() => T.hiddenEdgesOn(d, id, body)) });
  out.asks.push({ d: jn(dd), undef: d === undefined, perBody: tryit(() => T.asksPerBody(d)), tangent: tryit(() => T.asksTangent(d)) });
}
// meshes with faces: a profile extruded; a profile segment is one face, the segments of a round share one id
function prism(profile, faceOf, h = 10) {
  const P = [], I = [], F = [], n = profile.length;
  for (const [x, y] of profile) P.push(x, y, 0);
  for (const [x, y] of profile) P.push(x, y, h);
  for (let i = 0; i < n; i++) { const j = (i + 1) % n; I.push(i, j, n + j, i, n + j, n + i); F.push(faceOf(i), faceOf(i)); }
  // the end faces, fanned from the first corner
  for (let i = 1; i < n - 1; i++) { I.push(0, i + 1, i); F.push(100); }
  for (let i = 1; i < n - 1; i++) { I.push(n, n + i, n + i + 1); F.push(101); }
  return { positions: Float32Array.from(P), indices: Uint32Array.from(I), triFace: Int32Array.from(F) };
}
const arc = (cx, cy, r, a0, a1, k) => Array.from({ length: k + 1 }, (_, i) => [cx + r * Math.cos(a0 + (a1 - a0) * i / k), cy + r * Math.sin(a0 + (a1 - a0) * i / k)]);
const rounded = [[0, 0], ...arc(15, 5, 5, -Math.PI / 2, 0, 6), [20, 10], [0, 10]];
const circle = Array.from({ length: 24 }, (_, i) => [5 * Math.cos(2 * Math.PI * i / 24), 5 * Math.sin(2 * Math.PI * i / 24)]);
const slot = [[0, 0], ...arc(17, 5, 5, -Math.PI / 2, Math.PI / 2, 8), [0, 10]];
const meshes = { box: prism([[0, 0], [10, 0], [10, 10], [0, 10]], (i) => i), rounded: prism(rounded, (i) => (i >= 1 && i <= 6 ? 50 : i)), cylinder: prism(circle, () => 7), cylinderSplit: prism(circle, (i) => (i < 12 ? 7 : 8)), cylinderQuarters: prism(circle, (i) => 20 + Math.floor(i / 6)), slot: prism(slot, (i) => (i >= 1 && i <= 8 ? 30 : i)), lShape: prism([[0, 0], [20, 0], [20, 5], [5, 5], [5, 15], [0, 15]], (i) => (i === 3 ? 3 : 1)), sameFace: prism([[0, 0], [10, 0], [10, 10], [0, 10]], () => 1) };
const noFace = { ...meshes.box, triFace: undefined };
const withNeg = { ...meshes.rounded, triFace: Int32Array.from(Array.from(meshes.rounded.triFace).map((f, i) => (i % 5 === 0 ? -1 : f))) };
const all = { ...meshes, noFace, withNeg };
out.meshes = jn(all);
for (const [name, m] of Object.entries(all)) {
  const info = D.meshEdges(m);
  const owners = [null, (t) => (t % 2 ? 'b1' : 'b2'), (t) => (t < 4 ? undefined : t)];
  owners.forEach((o, oi) => {
    const segs = T.tangentSegments(m, info, o);
    out.tangent.push({ mesh: name, owner: oi, edges: info.edges.length, r: jn(segs.map((s) => ({ p: Array.from(s), body: s.body ?? null }))) });
  });
}
// clipSegments
const segs = [[0, 0, 0, 1, 1, 1], [-1, 0, 0, 1, 0, 0], [2, 0, 0, 3, 0, 0], [1, 0, 0, -1, 0, 0], [0, 5, 5, 0, -5, -5], [5, 5, 5, 6, 6, 6]];
for (const s of segs) s.body = undefined;
const tagged = segs.map((s, i) => { const c = [...s]; if (i % 2) c.body = 'b' + i; return c; });
for (const list of [segs, tagged, []]) for (const [n, d] of [[[1, 0, 0], 0], [[1, 0, 0], 0.5], [[0, 1, 0], 10], [[-1, 0, 0], -0.5], [[0, 0, 1], 0], [[1, 1, 1], 1.5], [[1, 0, 0], 100]]) out.clip.push({ segs: list.map((s) => ({ p: Array.from(s), body: s.body ?? null })), n, d, r: jn(T.clipSegments(list, { n, d }).map((s) => ({ p: Array.from(s), body: s.body ?? null }))) });
// chainSegments: scrambled pieces of a circle, a line, two open chains and loose segments
const circ = Array.from({ length: 12 }, (_, i) => [Math.cos(2 * Math.PI * i / 12), Math.sin(2 * Math.PI * i / 12), Math.cos(2 * Math.PI * (i + 1) / 12), Math.sin(2 * Math.PI * (i + 1) / 12)]);
const line = Array.from({ length: 6 }, (_, i) => [3 + i, 0, 4 + i, 0]);
const loose = [[10, 10, 11, 11], [20, 20, 20, 21], [11, 11, 12, 10], [30, 0, 30, 0], [7.00004, 0, 7.5, 0.5]];
const shuffle = (a, k) => a.map((x, i) => [((i * 7 + k) % a.length), x]).sort((p, q) => p[0] - q[0] || 0).map((p) => p[1]);
const sets = { circle: circ, line, loose, mixed: [...circ, ...line, ...loose], rev: [...line].reverse().map((s) => [s[2], s[3], s[0], s[1]]), shuffled: shuffle([...circ, ...line, ...loose], 3), shuffled2: shuffle([...circ, ...line, ...loose], 5), empty: [], one: [[0, 0, 1, 1]], dup: [[0, 0, 1, 0], [0, 0, 1, 0], [1, 0, 2, 0]], tee: [[0, 0, 1, 0], [1, 0, 2, 0], [1, 0, 1, 1], [1, 0, 1, -1]] };
for (const [name, s] of Object.entries(sets)) for (const tol of [undefined, 1e-4, 0.1, 1e-9]) { const c = T.chainSegments(s, tol); out.chain.push({ name, segs: s, tol: tol ?? null, r: jn(c) }); out.poly.push({ name, tol: tol ?? null, r: jn(T.polylines(c)), raw: jn(T.polylines(s)) }); }
console.log(JSON.stringify(out));
