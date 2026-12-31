// Node oracle for rim-corners.js (0.17.0) on the real manifold-3d wasm.
//   node tests/oracle_js/rim_corners.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/rim_corners_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const Wasm = await import(pathToFileURL(path.resolve(process.argv[3] || 'manifold.js')).href);
const M = await Wasm.default(); M.setup();
const R = await import(pathToFileURL(path.join(appDir, 'rim-corners.js')).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const summary = (m) => {
  const g = m.getMesh(), np = g.numProp, Pv = g.vertProperties, I = g.triVerts;
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity]; let area = 0;
  for (let i = 0; i + 2 < Pv.length; i += np) for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], Pv[i + k]); hi[k] = Math.max(hi[k], Pv[i + k]); }
  for (let t = 0; t < I.length; t += 3) { const a = I[t] * np, b = I[t + 1] * np, c = I[t + 2] * np; const u = [Pv[b] - Pv[a], Pv[b + 1] - Pv[a + 1], Pv[b + 2] - Pv[a + 2]], v = [Pv[c] - Pv[a], Pv[c + 1] - Pv[a + 1], Pv[c + 2] - Pv[a + 2]]; area += Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) / 2; }
  return { volume: m.volume(), numTri: m.numTri(), numVert: m.numVert(), lo, hi, area };
};
const T = (x) => x;
const keep = [];
const out = { pairs: [], outline: [], balls: [] };

// ---- two edges meeting at the origin of a flat face (n = +z): the first runs along +x, the second along +y
const quarter = (r, n = 8) => Array.from({ length: n + 1 }, (_, i) => { const a = (Math.PI / 2) * i / n; return [r * (1 - Math.cos(a)), -r * (1 - Math.sin(a))]; });   // from (0,-r) .. (r,0): the round's own points
function face(name, n, u, r, o = {}) {
  const arc = quarter(r);   // touch: from the face (w = r, z = 0) round to the wall (w = 0, z = -r)
  const touch = arc.map(([w, z]) => [r - w, z]).reverse().reverse();
  const poly = [[0, 0], ...touch.slice().reverse().map(([w, z]) => [w, z]).reverse(), [0, -r]];
  return { name, n, u, square: true, poly: [[0, 0], [r, 0], ...touch.slice(1, -1).map(([w, z]) => [w, z]).reverse(), [0, -r]], touch: touch, ...o };
}
function end(key, P, d, convex, faces, o = {}) { return { key, P, d, convex, reach: 1, faces, ext: R.lineExt(M, T, P, d), ...o }; }
const scenarios = {
  outside: () => [end('a', [0, 0, 0], [1, 0, 0], true, [face('top', [0, 0, 1], [0, 1, 0], 1)]), end('b', [0, 0, 0], [0, 1, 0], true, [face('top', [0, 0, 1], [1, 0, 0], 1)])],
  inside: () => [end('a', [0, 0, 0], [1, 0, 0], false, [face('top', [0, 0, 1], [0, -1, 0], 1)]), end('b', [0, 0, 0], [0, 1, 0], false, [face('top', [0, 0, 1], [-1, 0, 0], 1)])],
  insideConvex: () => [end('a', [0, 0, 0], [1, 0, 0], true, [face('top', [0, 0, 1], [0, -1, 0], 1.5)]), end('b', [0, 0, 0], [0, 1, 0], true, [face('top', [0, 0, 1], [-1, 0, 0], 1.5)])],
  insideDifferent: () => [end('a', [0, 0, 0], [1, 0, 0], false, [face('top', [0, 0, 1], [0, -1, 0], 1)]), end('b', [0, 0, 0], [0, 1, 0], false, [face('top', [0, 0, 1], [-1, 0, 0], 2)])],
  insideLeaning: () => [end('a', [0, 0, 0], [1, 0, 0], false, [face('top', [0, 0, 1], [0, -1, 0], 1, { square: false })]), end('b', [0, 0, 0], [0, 1, 0], false, [face('top', [0, 0, 1], [-1, 0, 0], 1)])],
  insideAcute: () => { const d2 = [Math.cos(Math.PI / 3), Math.sin(Math.PI / 3), 0]; return [end('a', [0, 0, 0], [1, 0, 0], false, [face('top', [0, 0, 1], [0, -1, 0], 1)]), end('b', [0, 0, 0], d2, false, [face('top', [0, 0, 1], [-d2[1], d2[0], 0].map((x) => -x), 1)])]; },
  samekey: () => [end('a', [0, 0, 0], [1, 0, 0], true, [face('top', [0, 0, 1], [0, 1, 0], 1)]), end('a', [0, 0, 0], [0, 1, 0], true, [face('top', [0, 0, 1], [1, 0, 0], 1)])],
  parallel: () => [end('a', [0, 0, 0], [1, 0, 0], true, [face('top', [0, 0, 1], [0, 1, 0], 1)]), end('b', [0, 0, 0], [-1, 0, 0], true, [face('top', [0, 0, 1], [0, 1, 0], 1)])],
  differentFaces: () => [end('a', [0, 0, 0], [1, 0, 0], true, [face('top', [0, 0, 1], [0, 1, 0], 1)]), end('b', [0, 0, 0], [0, 1, 0], true, [face('side', [0, 0, 1], [1, 0, 0], 1)])],
  mixedConvex: () => [end('a', [0, 0, 0], [1, 0, 0], true, [face('top', [0, 0, 1], [0, 1, 0], 1)]), end('b', [0, 0, 0], [0, 1, 0], false, [face('top', [0, 0, 1], [1, 0, 0], 1)])],
  three: () => [...scenarios.outside(), end('c', [0, 0, 0], [0, 0, 1], true, [face('top', [0, 0, 1], [1, 0, 0], 1)])],
  twoCorners: () => [end('a', [0, 0, 0], [1, 0, 0], false, [face('top', [0, 0, 1], [0, -1, 0], 1)]), end('b', [0, 0, 0], [0, 1, 0], false, [face('top', [0, 0, 1], [-1, 0, 0], 1)]),
    end('c', [5, 5, 1], [1, 0, 0], true, [face('top', [0, 0, 1], [0, 1, 0], 1)]), end('d', [5, 5, 1], [0, 1, 0], true, [face('top', [0, 0, 1], [1, 0, 0], 1)]),
    end('e', [3, 0, 0], [1, 0, 0], false, [face('top', [0, 0, 1], [0, -1, 0], 1)]), end('f', [3, 0, 0], [0, 1, 0], false, [face('top', [0, 0, 1], [-1, 0, 0], 1)])],
};
for (const [name, make] of Object.entries(scenarios)) {
  const ends = make();
  const pairs = R.cornerPairs(ends);
  const row = { name, ends: jn(ends.map((e) => ({ key: e.key, P: e.P, d: e.d, convex: e.convex, reach: e.reach, faces: e.faces }))), pairs: pairs.map((p) => ({ a: ends.indexOf(p.a), b: ends.indexOf(p.b), fa: p.a.faces.indexOf(p.fa), fb: p.b.faces.indexOf(p.fb), inside: p.inside })), swept: [], mitre: [], sweptPiece: [] };
  for (const p of pairs) {
    row.swept.push(R.sweptProblem(p));
    if (p.inside) {
      row.mitre.push(summary(R.mitrePiece(p, T)));
      if (!R.sweptProblem(p)) { const s = R.sweptPiece(p, M, T, 32); row.sweptPiece.push({ s: summary(s.piece), touch: jn(s.touch) }); } else row.sweptPiece.push(null);
    } else { row.mitre.push(null); row.sweptPiece.push(null); }
  }
  out.pairs.push(row);
}

// ---- the corners from the outline alone: an L-shaped plate (top face + one side face per edge), then a plate with an arc edge
function plate(pts, arcs = {}) {
  const top = { row: { type: 'plane', n: [0, 0, 1] } };
  const edges = pts.map((p, i) => { const q = pts[(i + 1) % pts.length], side = { row: { type: i % 3 === 2 ? 'cylinder' : 'plane', n: [1, 0, 0] } }; return { a: [...p, 0], b: [...q, 0], at: arcs[i] ? [...arcs[i], 0] : undefined, type: arcs[i] ? 'arc' : 'line', of: [top, side] }; });
  return { edges, top };
}
const L = plate([[0, 0], [4, 0], [4, 2], [2, 2], [2, 4], [0, 4]]);
const arcPlate = plate([[0, 0], [4, 0], [4, 2], [2, 4], [0, 4]], { 2: [3.5, 3.2] });
const tri = plate([[0, 0], [4, 0], [2, 3]]);
const dup = plate([[0, 0], [4, 0], [4, 2], [4, 2], [0, 2]]);
for (const [name, P, pick] of [['L all', L, [0, 1, 2, 3, 4, 5]], ['L inside only', L, [2, 3]], ['L three', L, [1, 2, 3]], ['L one', L, [0]], ['L none', L, []], ['arc all', arcPlate, [0, 1, 2, 3, 4]], ['arc some', arcPlate, [1, 2, 3]], ['tri', tri, [0, 1, 2]], ['dup', dup, [0, 1, 2, 3, 4]]]) {
  const picked = pick.map((i) => P.edges[i]);
  out.outline.push({ name, edges: jn(P.edges.map((e) => ({ a: e.a, b: e.b, at: e.at, type: e.type, of: e.of.map((f) => (f === P.top ? 0 : P.edges.indexOf(P.edges.find((x) => x.of[1] === f)) + 1)) }))), rows: jn([P.top.row, ...P.edges.map((e) => e.of[1].row)]), pick, r: R.cornersByOutline(P.edges, picked) });
}

// ---- three rounded edges at the corners of a cube (side L, round r, plain)
function cube(L, r, o = {}) {
  const ends = [];
  const e = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
  for (let a = 0; a < 3; a++) {
    const b = (a + 1) % 3, c = (a + 2) % 3;
    for (const sb of [0, L]) for (const sc of [0, L]) {
      const nb = e[b].map((x) => (sb === 0 ? -x : x)), nc = e[c].map((x) => (sc === 0 ? -x : x));
      const ub = e[c].map((x) => (sc === 0 ? x : -x)), uc = e[b].map((x) => (sb === 0 ? x : -x));
      const cen = [0, 0, 0]; cen[b] = sb === 0 ? r : L - r; cen[c] = sc === 0 ? r : L - r;
      const arc = Array.from({ length: 5 }, (_, i) => { const t = (Math.PI / 2) * i / 4; return [0, 1, 2].map((k) => cen[k] + r * (Math.cos(t) * nb[k] + Math.sin(t) * nc[k])); });
      for (const at of [0, L]) {
        const P = [0, 0, 0]; P[a] = at; P[b] = sb; P[c] = sc;
        const d = [0, 0, 0]; d[a] = at === 0 ? 1 : -1;
        ends.push({ key: `e${a}${sb}${sc}`, P, d, convex: true, reach: r, r, plain: true, len: L, arc: arc.map((p) => p.map((x, k) => (k === a ? at : x))), faces: [{ name: 'f' + b + sb, n: nb, u: ub, square: true, poly: [], touch: [] }, { name: 'f' + c + sc, n: nc, u: uc, square: true, poly: [], touch: [] }], ...o });
      }
    }
  }
  return ends;
}
const cases = { 'cube 10 r1': cube(10, 1), 'cube 2 r1': cube(2, 1), 'cube 10 r1 concave': cube(10, 1, { convex: false }), 'cube 10 r4': cube(10, 4), 'cube 3 r1': cube(3, 1) };
{ const mixed = cube(10, 1); mixed[0].r = 2; cases['one other radius'] = mixed; const notPlain = cube(10, 1); notPlain[5].plain = false; cases['one not plain'] = notPlain; const none = cube(10, 1).slice(0, 3); cases['partial'] = none; }
for (const [name, ends] of Object.entries(cases)) {
  const corners = R.ballCorners(ends);
  const spent = R.ballSpent(corners);
  const row = { name, n: ends.length, ends: jn(ends.map((e) => ({ ...e, ext: undefined }))), corners: corners.map((k) => ({ P: k.P, c: k.c, r: k.r, convex: k.convex, ends: k.ends.map((e) => ends.indexOf(e)), normals: k.normals, along: k.along })), spent: [...spent].sort(), pieces: [] };
  if (name !== 'cube 10 r4' && name !== 'cube 3 r1' || true) for (const p of R.ballPieces(corners, M, T)) row.pieces.push({ s: summary(p.piece), convex: p.convex, c: p.c, r: p.r, at: p.at });
  out.balls.push(row);
}
console.log(JSON.stringify(out));
