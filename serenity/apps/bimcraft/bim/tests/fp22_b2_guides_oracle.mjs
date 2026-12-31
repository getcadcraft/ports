// Node oracle for the circle and arc half of guides.js (BimCraft 0.17.0). Writes data/fp22_b2_guides_oracle.json:
//   node tests/fp22_b2_guides_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
import { imp, run, save } from './fp22_b2_lib.mjs';
const G = await imp('guides.js');
// a polyline is recorded as its count, first and last point and the sums of its coordinates (the Rust test sums the same way)
const sumPoly = (f) => (...a) => { const l = f(...a); return { count: l.length, first: l[0] ?? null, last: l[l.length - 1] ?? null, sumX: l.reduce((s, q) => s + q[0], 0), sumY: l.reduce((s, q) => s + q[1], 0) }; };
let st = 12345;
const rnd = () => { st = (Math.imul(st, 1103515245) + 12345) >>> 0; return st / 4294967296; };
const R = (a, b) => a + (b - a) * rnd();
const P = () => [Math.round(R(-5000, 5000)), Math.round(R(-5000, 5000))];
const PI = Math.PI, TAU = 2 * PI;
// ---- cleanGuides on circle and arc rows only (ids that are not given or repeat are made new: the test maps those to NEW)
const rows = [
  { id: 'c1', scope: 'level', level: 'L1', c: [10, 20], r: 500 }, { id: 'c1', scope: 'level', level: 'L1', c: [10, 20], r: 600 }, { id: '', scope: 'model', c: [0, 0], r: 1 }, { id: 'v1', scope: 'view', view: 'section:AbC', c: [1, 2], r: 3 },
  { id: 'v2', scope: 'view', view: 'bad', c: [1, 2], r: 3 }, { id: 'x', scope: 'level', c: [1, 2], r: 3 }, { id: 'x2', c: [1, 2], r: 0 }, { id: 'x3', c: [1, 2], r: -4, scope: 'model' }, { id: 'x4', c: [1e10, 2], r: 4, scope: 'model' },
  { id: 'x5', c: ['1', '2'], r: '7', scope: 'model' }, { id: 'x6', c: [1], r: 7, scope: 'model' }, { id: 'a b$c', c: [1, 1], r: 2, scope: 'model' }, { id: 'n'.repeat(40), c: [1, 1], r: 2, scope: 'model' }, { id: 5, c: [1, 1], r: 2, scope: 'model' },
  { id: 'lv', scope: 'level', level: 'q'.repeat(100), c: [1, 1], r: 2 },
  { id: 'a1', scope: 'level', level: 'L1', arc: { c: [0, 0], r: 100, a0: 0, a1: 1 } }, { id: 'a2', scope: 'model', arc: { c: [0, 0], r: 100, a0: -1, a1: 1 } }, { id: 'a3', scope: 'model', arc: { c: [0, 0], r: 100, a0: 7, a1: 14 } },
  { id: 'a4', scope: 'model', arc: { c: [0, 0], r: 100, a0: 0, a1: TAU + 1e-10 } }, { id: 'a5', scope: 'model', arc: { c: [0, 0], r: 100, a0: 0, a1: TAU + 0.1 } }, { id: 'a6', scope: 'model', arc: { c: [0, 0], r: 100, a0: 1, a1: 1 } },
  { id: 'a7', scope: 'model', arc: { c: [0, 0], r: 0, a0: 0, a1: 1 } }, { id: 'a8', scope: 'model', arc: { c: [0, 0], r: 100, a0: 2e6, a1: 2e6 + 1 } }, { id: 'a9', scope: 'view', view: 'elevation:N', arc: { c: [5, 6], r: 7, a0: 1, a1: 2 } },
  { id: 'a10', scope: 'view', view: 'nope', arc: { c: [5, 6], r: 7, a0: 1, a1: 2 } }, { id: 'a11', scope: 'level', arc: { c: [5, 6], r: 7, a0: 1, a1: 2 } }, { id: 'a12', scope: 'model', arc: null }, { id: 'a13', scope: 'model', arc: 5 }, { id: 'a14', scope: 'model', arc: { c: 'x', r: 7, a0: 1, a1: 2 } },
  { id: 'a15', scope: 'model', arc: { c: [0, 0], r: 100, a0: 'x', a1: 2 } }, { id: 'a15', scope: 'model', arc: { c: [0, 0], r: 100, a0: -7, a1: -6 } }, { id: 'a16', scope: 'model', arc: { c: ['3', '4'], r: '9', a0: '1', a1: '2' } }, { id: 'a17', scope: 'model', arc: [1] }, { id: 'a18', scope: 'model', arc: { c: [0, 0], r: 1e10, a0: 0, a1: 1 } }];
// ids the cleaner makes up (`Date.now()`) are recorded as NEW
const cleanNew = (raw) => G.cleanGuides(raw).map((g) => (/^g[0-9a-z]{6,}$/.test(g.id) ? { ...g, id: 'NEW' } : g));
for (const r of rows) run('cleanGuides', [[r]], cleanNew);
run('cleanGuides', [rows], cleanNew);
run('cleanGuides', [{ guides: rows.slice(0, 4) }], cleanNew);
run('cleanGuides', [JSON.stringify(rows.slice(0, 20))], cleanNew);
// ---- arcs
const arcs = [{ c: [0, 0], r: 100, a0: 0, a1: PI / 2 }, { c: [10, -20], r: 50, a0: 5.5, a1: 5.5 + 2 }, { c: [0, 0], r: 10, a0: 0, a1: TAU }, { c: [5, 5], r: 300, a0: 3, a1: 4 }, { c: [-100, 40], r: 70, a0: 6, a1: 6.5 + 0.0 }];
for (let i = 0; i < 20; i++) { const a0 = R(0, TAU); arcs.push({ c: P(), r: Math.round(R(10, 2000)), a0, a1: a0 + R(0.05, TAU) }); }
const forms = (a) => [a, { arc: a }, { arc: true, ...a }, { id: 'q', arc: { ...a } }];
for (const a of arcs) for (const g of forms(a)) { run('arcPoints', [g], G.arcPoints); run('isArc', [g], G.isArc); run('isCircle', [g], G.isCircle); run('isLine', [g], G.isLine); }
for (const g of [null, undefined, 5, {}, { c: [0, 0], r: 5 }, { c: [0, 0], r: 5, a0: 'x', a1: 2 }, { c: [0, 0], r: 5, a0: '1', a1: 2 }, { arc: {} }, { arc: { c: 5 } }, { p: [0, 0], d: [1, 0] }, 'x']) { run('arcPoints', [g], G.arcPoints); run('isArc', [g], G.isArc); run('isCircle', [g], G.isCircle); run('isLine', [g], G.isLine); run('inArc', [g, [1, 1]], G.inArc); }
for (const a of arcs) for (let i = 0; i < 6; i++) {
  const p = i < 2 ? [a.c[0] + Math.cos(a.a0 + 0.3) * a.r * R(0.5, 1.5), a.c[1] + Math.sin(a.a0 + 0.3) * a.r * R(0.5, 1.5)] : i === 2 ? a.c.slice() : [a.c[0] + R(-3000, 3000), a.c[1] + R(-3000, 3000)];
  run('inArc', [a, p], G.inArc); if (i !== 2) run('onArc', [{ arc: a }, p], G.onArc);   // the centre is a tie between the two ends: one ulp of cos or sin decides
}
run('onArc', [null, [0, 0]], G.onArc); run('onArc', [{}, [0, 0]], G.onArc);
for (const a of arcs) { run('arcPolyline', [a], sumPoly(G.arcPolyline)); run('arcPolyline', [{ arc: a }, 10], sumPoly(G.arcPolyline)); run('arcPolyline', [a, 0.5], sumPoly(G.arcPolyline)); run('arcPolyline', [a, 5], sumPoly(G.arcPolyline)); }
run('arcPolyline', [null], sumPoly(G.arcPolyline));
// arcThrough
const threes = [[[0, 0], [1, 1], [2, 0]], [[2, 0], [1, 1], [0, 0]], [[0, 0], [1, 0], [2, 0]], [[0, 0], [0, 0], [2, 0]], [[0, 0], [1, 1], [0, 0]], [[100, 0], [0, 100], [-100, 0]], [[-100, 0], [0, -100], [100, 0]], [[0, 0], [1e-7, 0], [1, 1]], [['1', '2'], [3, 4], [5, 0]], [[0, 0], [1], [2, 2]], [null, [1, 1], [2, 2]], [[1e9, 0], [0, 1e9], [-1e9, 0]],
  [[0, 0], [1000, 1], [2000, 0]], [[0, 0], [1000, 0.001], [2000, 0]], [[0, 0], [1000, 1e-3], [2000, 1e-9]], [[0, 0], [10, 10], [20, 0]]];
for (let i = 0; i < 40; i++) threes.push([P(), P(), P()]);
for (const t of threes) run('arcThrough', t, G.arcThrough);
for (const a of arcs.slice(0, 12)) for (const which of ['start', 'mid', 'end', 'other']) for (const to of [P(), [1, 1], null, ['x', 2], [1]]) run('arcBy', [{ arc: a }, which, to], G.arcBy);
run('arcBy', [null, 'start', [0, 0]], G.arcBy);
// circles
const circles = [{ c: [0, 0], r: 100 }, { c: [100, 0], r: 100 }, { c: [200, 0], r: 100 }, { c: [0, 0], r: 50 }, { c: [10, 0], r: 40 }, { c: [0, 0], r: 100 }, { c: [30, 40], r: 1e-3 }];
for (let i = 0; i < 14; i++) circles.push({ c: P(), r: Math.round(R(50, 3000)) });
const lines = [{ p: [0, 0], d: [1, 0] }, { p: [0, 100], d: [1, 0] }, { p: [0, 101], d: [1, 0] }, { p: [0, 0], d: [0, 1] }, { p: [50, 50], d: [Math.SQRT1_2, Math.SQRT1_2] }];
for (let i = 0; i < 12; i++) { const a = R(0, TAU); lines.push({ p: P(), d: [Math.cos(a), Math.sin(a)] }); }
for (const ci of circles) { for (const l of lines) run('crossCircle', [ci, l], G.crossCircle); for (let j = 0; j < 4; j++) run('crossCircle', [ci, circles[Math.floor(R(0, circles.length))]], G.crossCircle); run('onCircle', [ci, P()], G.onCircle); run('onCircle', [ci, ci.c], G.onCircle); run('radiusTo', [ci, P()], G.radiusTo); run('radiusTo', [ci, ci.c], G.radiusTo); run('circlePolyline', [ci], sumPoly(G.circlePolyline)); }
run('circlePolyline', [circles[0], 8], sumPoly(G.circlePolyline)); run('circlePolyline', [circles[0], 1], sumPoly(G.circlePolyline));
for (const [c, r] of [[[0, 0], 5], [[0, 0], 0], [[0, 0], -1], [[1], 5], [['1', '2'], '4'], [[0, 0], Infinity], [null, 5], [[0, 0], 'x'], [['x', 0], 5]]) run('circleOf', [c, r], G.circleOf);
for (const a of arcs) { for (const l of lines.slice(0, 8)) run('crossArc', [{ arc: a }, l], G.crossArc); for (const c of circles.slice(0, 10)) run('crossArc', [a, c], G.crossArc); for (let j = 0; j < 3; j++) run('crossArc', [a, arcs[Math.floor(R(0, arcs.length))]], G.crossArc); }
run('crossArc', [null, lines[0]], G.crossArc);
// bisector
const wl = (a, b, t) => ({ a, b, ...(t ? { t } : {}) });
const bis = [[wl([0, 0], [10, 0]), wl([0, 0], [0, 10]), [5, 5]], [wl([0, 0], [10, 0]), wl([0, 0], [0, 10]), [-5, 5]], [wl([0, 0], [10, 0]), wl([0, 0], [0, 10]), [5, -5]], [wl([0, 0], [10, 0]), wl([0, 0], [0, 10]), null], [wl([0, 0], [10, 0]), wl([0, 0], [0, 10]), [0, 0]],
  [wl([0, 0], [10, 0]), wl([0, 100], [10, 100]), null], [wl([0, 0], [10, 0]), wl([5, 0], [50, 0]), null], [wl([0, 0], [10, 0]), wl([0, 0], [10, 0]), [1, 1]], [wl([0, 0], [0, 0]), wl([0, 0], [10, 0]), null], [null, wl([0, 0], [10, 0]), null], [{ p: [0, 0], d: [1, 0] }, { p: [10, 0], d: [0, 1] }, [20, 20]], [{ p: [0, 0], d: [1, 0] }, { p: [10, 0], d: [0, 2] }, [20, -20]],
  [wl([0, 0], [10, 0]), { p: [3, 4], d: [1, 1] }, [3, 5]], [{}, {}, null], [{ p: [0, 0], d: [1] }, wl([0, 0], [1, 0]), null]];
for (let i = 0; i < 40; i++) { const a = P(), b = P(), c = P(), d = P(); bis.push([wl(a, b), wl(c, d), P()]); bis.push([{ p: a, d: [b[0] - a[0], b[1] - a[1]] }, { p: c, d: [d[0] - c[0] || 1, d[1] - c[1]] }, i % 5 ? P() : null]); }
for (const b of bis) run('bisector', b, G.bisector);
// snapView: lines are guides with an id
const gl = lines.map((l, i) => ({ id: 'g' + (i + 1), scope: 'model', level: '', ...l }));
const ringsOf = (n) => circles.slice(0, 5).concat(circles.slice(7, 7 + n)).map((c) => ({ c: c.c, r: c.r }));
const arcRows = arcs.map((a) => ({ arc: true, ...a }));
for (let i = 0; i < 160; i++) {
  const nl = Math.floor(R(0, 5)), nr = Math.floor(R(0, 4)), na = Math.floor(R(0, 4));
  const ls = [], rs = [], as = [];
  for (let k = 0; k < nl; k++) ls.push(gl[Math.floor(R(0, gl.length))]);
  for (let k = 0; k < nr; k++) rs.push(ringsOf(8)[Math.floor(R(0, 13))]);
  for (let k = 0; k < na; k++) as.push(arcRows[Math.floor(R(0, arcRows.length))]);
  // a point near something: a line, a ring, an arc, an end, a crossing
  let p = P();
  const pick = Math.floor(R(0, 5));
  if (pick === 0 && ls.length) { const l = ls[0]; p = [l.p[0] + l.d[0] * R(-500, 500) + R(-5, 5), l.p[1] + l.d[1] * R(-500, 500) + R(-5, 5)]; }
  else if (pick === 1 && rs.length) { const c = rs[0], a = R(0, TAU); p = [c.c[0] + Math.cos(a) * (c.r + R(-8, 8)), c.c[1] + Math.sin(a) * (c.r + R(-8, 8))]; }
  else if (pick === 2 && as.length) { const A = as[0], a = (A.a0 + A.a1) / 2 + R(-0.3, 0.3); p = [A.c[0] + Math.cos(a) * (A.r + R(-8, 8)), A.c[1] + Math.sin(a) * (A.r + R(-8, 8))]; }
  else if (pick === 3 && as.length) { const A = as[0]; p = [A.c[0] + Math.cos(A.a0) * A.r + R(-6, 6), A.c[1] + Math.sin(A.a0) * A.r + R(-6, 6)]; }
  else if (pick === 4 && rs.length && ls.length) { const q = G.crossCircle(rs[0], ls[0])[0]; if (q) p = [q[0] + R(-5, 5), q[1] + R(-5, 5)]; }
  run('snapView', [p, ls, rs, [4, 10, 25][i % 3], as], G.snapView);
}
run('snapView', [[0, 0], gl, [], 10, []], G.snapView); run('snapView', [[50, 100], gl, null, 10], G.snapView); run('snapView', [[0, 0], [], [{ c: [0, 0], r: 5 }], 10], G.snapView);
save('fp22_b2_guides_oracle.json');
