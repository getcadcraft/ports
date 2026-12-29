// CC_APP=<0.17.0 app folder> node pdfimport_curves_oracle.mjs > pdfimport_curves_oracle.json
// Runs app/pdfimport-curves.js (CadCraft 0.17.0): pathGeometry on 40 paths (lines, circles, arcs, ellipses, rounded rectangles, smooth
// curves, long runs, corners, degenerate and hostile ones), fitEllipse, flattenPoly, bezier, and (through a loader hook) smallestEigen,
// sameCircle, inDir, outDir.
import { register } from 'node:module';
const A = process.env.CC_APP || 'cadcraft-0.17.0/app';
const hooks = `export async function load(url, ctx, next){ const r = await next(url, ctx); if (url.endsWith('/pdfimport-curves.js')) r.source = String(r.source)+'\\nexport { smallestEigen, sameCircle, inDir, outDir };'; return r; }`;
register('data:text/javascript,' + encodeURIComponent(hooks));
const C = await import(A + '/pdfimport-curves.js');
const J = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x)));
const K = 0.5522847498307936;
const circle = (cx, cy, r, ccw = true) => {
  const k = K * r, s = ccw ? 1 : -1;
  return [['M', cx + r, cy], ['C', cx + r, cy + s * k, cx + k, cy + s * r, cx, cy + s * r], ['C', cx - k, cy + s * r, cx - r, cy + s * k, cx - r, cy], ['C', cx - r, cy - s * k, cx - k, cy - s * r, cx, cy - s * r], ['C', cx + k, cy - s * r, cx + r, cy - s * k, cx + r, cy]];
};
const ell = (cx, cy, a, b, rot = 0, n = 4, from = 0) => {   // n quarter-arcs
  const c = Math.cos(rot), s = Math.sin(rot), T = (x, y) => [cx + x * c - y * s, cy + x * s + y * c], ops = [];
  for (let i = 0; i < n; i++) {
    const t0 = from + i * Math.PI / 2, t1 = t0 + Math.PI / 2, k = 4 / 3 * Math.tan((t1 - t0) / 4);
    const p0 = [a * Math.cos(t0), b * Math.sin(t0)], p3 = [a * Math.cos(t1), b * Math.sin(t1)];
    const p1 = [p0[0] - k * a * Math.sin(t0), p0[1] + k * b * Math.cos(t0)], p2 = [p3[0] + k * a * Math.sin(t1), p3[1] - k * b * Math.cos(t1)];
    if (i === 0) ops.push(['M', ...T(...p0)]);
    ops.push(['C', ...T(...p1), ...T(...p2), ...T(...p3)]);
  }
  return ops;
};
const rrect = (x, y, w, h, r) => { const k = K * r; return [['M', x + r, y], ['L', x + w - r, y], ['C', x + w - r + k, y, x + w, y + r - k, x + w, y + r], ['L', x + w, y + h - r], ['C', x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h], ['L', x + r, y + h], ['C', x + r - k, y + h, x, y + h - r + k, x, y + h - r], ['L', x, y + r], ['C', x, y + r - k, x + r - k, y, x + r, y]]; };
const wave = (n) => { const ops = [['M', 0, 0]]; for (let i = 0; i < n; i++) { const x = i * 10; ops.push(['C', x + 3, 4 * (i % 2 ? -1 : 1), x + 7, 4 * (i % 2 ? -1 : 1), x + 10, 0]); } return ops; };
const cases = [
  ['rect', [['M', 0, 0], ['L', 10, 0], ['L', 10, 5], ['L', 0, 5]], true], ['rect open', [['M', 0, 0], ['L', 10, 0], ['L', 10, 5], ['L', 0, 5]], false],
  ['line', [['M', 1, 2], ['L', 5, 9]], false], ['line closed', [['M', 1, 2], ['L', 5, 9]], true], ['dot', [['M', 1, 2], ['L', 1, 2]], false], ['no M', [['L', 1, 2], ['L', 5, 6]], false],
  ['empty', [], false], ['M only', [['M', 3, 3]], true],
  ['circle', circle(50, 50, 20), true], ['circle open', circle(50, 50, 20), false], ['circle cw', circle(50, 50, 20, false), true], ['small circle', circle(1e-3, 2e-3, 5e-4), true], ['far circle', circle(1e6, 1e6, 3), true],
  ['half circle', circle(0, 0, 10).slice(0, 3), false], ['quarter arc', circle(0, 0, 10).slice(0, 2), false], ['three quarter', circle(0, 0, 10).slice(0, 4), false], ['quarter cw', circle(0, 0, 10, false).slice(0, 2), false],
  ['ellipse', ell(0, 0, 20, 10), true], ['ellipse rot', ell(5, 5, 20, 8, 0.7), true], ['ellipse thin', ell(0, 0, 100, 2), true], ['ellipse nearly round', ell(0, 0, 10, 9.99), true], ['elliptic arc', ell(0, 0, 20, 10, 0.3, 2, 0.4), false],
  ['elliptic arc 3', ell(0, 0, 20, 10, 0, 3, 1), false], ['ellipse open', ell(0, 0, 20, 10), false], ['one quarter ellipse', ell(0, 0, 20, 10, 0, 1), false],
  ['rrect', rrect(0, 0, 40, 20, 5), true], ['rrect open', rrect(0, 0, 40, 20, 5), false], ['rrect + tail', rrect(0, 0, 40, 20, 5).concat([['L', 40, 40]]), false],
  ['S curve', [['M', 0, 0], ['C', 10, 0, 10, 10, 20, 10], ['C', 30, 10, 30, 20, 40, 20]], false], ['corner', [['M', 0, 0], ['C', 5, 5, 10, 5, 15, 0], ['C', 20, -5, 25, -5, 30, 0]], false],
  ['wave 5', wave(5), false], ['wave 70', wave(70), false], ['wave 130 closed', wave(130).concat([['L', 1300, -50], ['L', 0, -50]]), true],
  ['curve + line', [['M', 0, 0], ['C', 5, 5, 10, 5, 15, 0], ['L', 30, 0], ['L', 30, 10]], false], ['line + curve + line', [['M', 0, 0], ['L', 5, 0], ['C', 8, 4, 12, 4, 15, 0], ['L', 20, 0]], true],
  ['straight cubic', [['M', 0, 0], ['C', 3, 3, 6, 6, 9, 9]], false], ['straight beyond', [['M', 0, 0], ['C', -3, -3, 12, 12, 9, 9]], false], ['degenerate cubic', [['M', 2, 2], ['C', 2, 2, 2, 2, 2, 2]], false],
  ['cusp', [['M', 0, 0], ['C', 10, 10, -10, 10, 0, 0]], true], ['nan', [['M', 0, 0], ['L', NaN, 1], ['C', 1, 1, 2, 2, 3, 3]], false], ['huge', [['M', 0, 0], ['C', 1e300, 1e300, -1e300, 1e300, 0, 0]], false],
  ['arc then curve', circle(0, 0, 10).slice(0, 2).concat([['C', 14, 14, 18, 14, 20, 20]]), false], ['two circles chained', circle(0, 0, 10).concat(circle(30, 0, 10).slice(1)), false],
  ['closed ring', [['M', 0, 0], ['C', 10, 0, 20, 10, 20, 20], ['C', 20, 30, 10, 40, 0, 40], ['C', -10, 40, -20, 30, -20, 20], ['C', -20, 10, -10, 0, 0, 0]], true],
];
const Ps = [{ sx: 1, sy: 1, ox: 0, oy: 0 }, { sx: 0.352778, sy: -0.352778, ox: 5, oy: 800 }];
const out = { paths: [] };
for (const [name, ops, closed] of cases) for (const [pi, Pd] of Ps.entries()) for (const tol of [0.01, 1]) {
  const P = (x, y) => ({ x: Pd.ox + Pd.sx * x, y: Pd.oy + Pd.sy * y });
  out.paths.push({ name, ops, closed, P: Pd, tol, r: J(C.pathGeometry(ops, closed, P, tol)) });
}
out.default = J(C.pathGeometry(circle(0, 0, 10), true, (x, y) => ({ x, y })));
out.fit = [];
const piece = (ops) => { const cs = []; let at = null; for (const o of ops) { if (o[0] === 'M') at = { x: o[1], y: o[2] }; else { const b = { x: o[5], y: o[6] }; cs.push({ a: at, c1: { x: o[1], y: o[2] }, c2: { x: o[3], y: o[4] }, b }); at = b; } } return cs; };
for (const [name, ops] of [['circle', circle(0, 0, 10)], ['ellipse', ell(0, 0, 20, 10)], ['ellipse rot', ell(3, 4, 20, 8, 1.1)], ['arc2', ell(0, 0, 20, 10, 0, 2, 0.5)], ['wave', wave(4)], ['quarter', ell(0, 0, 20, 10, 0, 1)], ['cubic', [['M', 0, 0], ['C', 5, 5, 10, 5, 15, 0]]]]) {
  const cs = piece(ops);
  for (const closed of [false, true]) for (const tol of [0, 0.01, 5]) out.fit.push({ name, cs: J(cs), closed, tol, r: J(C.fitEllipse(cs, tol, closed)) });
}
out.fit.push({ name: 'empty', cs: [], closed: false, tol: 1, r: J(C.fitEllipse([], 1, false)) });
out.fit.push({ name: 'default closed', cs: J(piece(ell(0, 0, 5, 3))), tol: 0.01, r: J(C.fitEllipse(piece(ell(0, 0, 5, 3)), 0.01)) });
out.bezier = [0, 0.25, 0.5, 1, -0.5, 2].map((t) => ({ t, p: J(piece(wave(1))[0]), r: J(C.bezier(piece(wave(1))[0], t)) }));
out.eigen = [[[2, 0], [0, 1]], [[1, 2, 0], [2, 1, 0], [0, 0, 5]], [[4, 1, 0, 0], [1, 3, 0, 0], [0, 0, 2, 0.5], [0, 0, 0.5, 1]], [[1, 0], [0, 1]], [[0, 1], [1, 0]], [[1e-310, 0], [0, 2]], [[5]]].map((M) => ({ M, r: J(C.smallestEigen(M)) }));
out.same = [[{ r: 10, cx: 0, cy: 0 }, { r: 10.005, cx: 0.001, cy: 0 }], [{ r: 10, cx: 0, cy: 0 }, { r: 11, cx: 0, cy: 0 }], [{ r: 10, cx: 0, cy: 0 }, { r: 10, cx: 1, cy: 0 }], [{ r: 0, cx: 0, cy: 0 }, { r: 0, cx: 0, cy: 0 }]].map(([p, q]) => ({ p, q, r: C.sameCircle(p, q) }));
out.dirs = piece(wave(2)).concat(piece(circle(0, 0, 3)), piece([['M', 0, 0], ['C', 0, 0, 0, 0, 5, 5]]), piece([['M', 0, 0], ['C', 0, 0, 0, 0, 0, 0]])).map((p) => ({ p: J(p), inDir: C.inDir(p), outDir: C.outDir(p) }));
out.flat = [];
const polys = [[[{ x: 0, y: 0, b: 0 }, { x: 10, y: 0, b: 0 }, { x: 10, y: 10, b: 0 }], true], [[{ x: 0, y: 0, b: 1 }, { x: 10, y: 0, b: 0 }], false], [[{ x: 0, y: 0, b: 1 }, { x: 10, y: 0, b: -0.5 }, { x: 10, y: 10, b: 0.3 }], true], [[{ x: 0, y: 0, b: 1 }, { x: 10, y: 0, b: -0.5 }, { x: 10, y: 10, b: 0.3 }], false],
  [[{ x: 0, y: 0, b: 0.5 }, { x: 0, y: 0, b: 0.5 }], true], [[], true], [[{ x: 1, y: 1 }], true], [[{ x: 0, y: 0, b: 1e-9 }, { x: 10, y: 0 }], true], [[{ x: 0, y: 0, b: 50 }, { x: 10, y: 0, b: 0 }], true], [[{ x: 0, y: 0, b: NaN }, { x: 10, y: 0 }], true]];
for (const [pts, closed] of polys) out.flat.push({ pts: J(pts), closed, r: J(C.flattenPoly(pts, closed)) });
console.log(JSON.stringify(out));
