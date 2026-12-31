// The Node oracle for measure-shapes.js (BimCraft 0.17.0). Writes <out-dir>/measure_shapes_oracle.json.
//   node tests/oracle_js/measure_shapes.mjs <out-dir> <bimcraft-0.17.0 release folder>
import { imp, write } from './pure.mjs';
const M = await imp(process.argv[3], 'measure-shapes.js');
const tri = (a, b, c) => [...a, ...b, ...c];
const quad = (a, b, c, d) => [...tri(a, b, c), ...tri(a, c, d)];
function box(x0, y0, z0, x1, y1, z1, skip = -1) {
  const p = (x, y, z) => [x, y, z];
  const f = [
    quad(p(x0, y0, z0), p(x0, y1, z0), p(x1, y1, z0), p(x1, y0, z0)), quad(p(x0, y0, z1), p(x1, y0, z1), p(x1, y1, z1), p(x0, y1, z1)),
    quad(p(x0, y0, z0), p(x1, y0, z0), p(x1, y0, z1), p(x0, y0, z1)), quad(p(x1, y0, z0), p(x1, y1, z0), p(x1, y1, z1), p(x1, y0, z1)),
    quad(p(x1, y1, z0), p(x0, y1, z0), p(x0, y1, z1), p(x1, y1, z1)), quad(p(x0, y1, z0), p(x0, y0, z0), p(x0, y0, z1), p(x0, y1, z1))];
  return f.filter((_, i) => i !== skip).flat();
}
function cylinder(n, r, h, cx = 0, cy = 0) {
  const out = [];
  for (let i = 0; i < n; i++) {
    const a = 2 * Math.PI * i / n, b = 2 * Math.PI * (i + 1) / n;
    const p0 = [cx + r * Math.cos(a), cy + r * Math.sin(a)], p1 = [cx + r * Math.cos(b), cy + r * Math.sin(b)];
    out.push(...quad([p0[0], p0[1], 0], [p1[0], p1[1], 0], [p1[0], p1[1], h], [p0[0], p0[1], h]));
    out.push(...tri([cx, cy, h], [p0[0], p0[1], h], [p1[0], p1[1], h]), ...tri([cx, cy, 0], [p1[0], p1[1], 0], [p0[0], p0[1], 0]));
  }
  return out;
}
function sphere(nu, nv, r) {
  const P = (u, v) => [r * Math.sin(Math.PI * v / nv) * Math.cos(2 * Math.PI * u / nu), r * Math.sin(Math.PI * v / nv) * Math.sin(2 * Math.PI * u / nu), r * Math.cos(Math.PI * v / nv)];
  const out = [];
  for (let u = 0; u < nu; u++) for (let v = 0; v < nv; v++) {
    if (v > 0) out.push(...tri(P(u, v), P(u + 1, v), P(u + 1, v + 1)).slice(0, 9));
    if (v < nv - 1) out.push(...tri(P(u, v), P(u + 1, v + 1), P(u, v + 1)));
  }
  return out;
}
const disc = (n, r) => { const o = []; for (let i = 0; i < n; i++) { const a = 2 * Math.PI * i / n, b = 2 * Math.PI * (i + 1) / n; o.push(...tri([0, 0, 0], [r * Math.cos(a), r * Math.sin(a), 0], [r * Math.cos(b), r * Math.sin(b), 0])); } return o; };
const rot = (T, ang) => { const c = Math.cos(ang), s = Math.sin(ang), o = []; for (let i = 0; i < T.length; i += 3) o.push(T[i], c * T[i + 1] - s * T[i + 2], s * T[i + 1] + c * T[i + 2]); return o; };
const soups = {
  empty: [], short: [1, 2, 3, 4], box: box(0, 0, 0, 2, 3, 4), boxOpen: box(0, 0, 0, 2, 3, 4, 1), boxDup: [...box(0, 0, 0, 1, 1, 1), ...box(0, 0, 0, 1, 1, 1)],
  boxTilt: rot(box(0, 0, 0, 2, 3, 4), 0.4), cyl24: cylinder(24, 0.5, 2), cyl8: cylinder(8, 0.3, 1), cyl12: cylinder(12, 1.5, 0.2, 3, 4), sph: sphere(16, 8, 1.2),
  disc: disc(24, 1), degenerate: [0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 2, 0, 0, 3, 0, 0, 0, 0, 0, 1, 0, 0, 0, 1, 0], nan: [NaN, 0, 0, 1, 0, 0, 0, 1, 0],
  twoBox: [...box(0, 0, 0, 1, 1, 1), ...box(1, 0, 0, 2, 1, 1)], lShape: [...box(0, 0, 0, 3, 1, 1), ...box(0, 1, 0, 1, 3, 1)],
};
const out = { soups, slope: [], volume: {}, round: {}, arcFit: {}, nearest: {}, twoFaces: [], arcPath: [], circlePath: [] };
for (const d of [[1, 0, 0], [3, 4, 0], [3, 4, 1], [3, 4, -5], [0, 0, 2], [0, 0.0001, 0.0001], [0.0004, 0, 1], [1, 1, 0.0005], [-2, 0, 1], [NaN, 0, 1], [0, 0, 0]]) out.slope.push({ d, out: M.slopeOf(d) });
for (const [k, T] of Object.entries(soups)) out.volume[k] = M.solidVolume(T);
for (const [k, T] of Object.entries(soups)) { const n = Math.floor(T.length / 9); out.round[k] = [-1, 0, 1, 2, Math.max(0, n - 1), n, 0.5, 5, 17, 40].map((s) => ({ s, out: M.roundFit(T, s) })); }
const pts = [[0, 0, 0], [1, 0, 0], [0.5, 0, 0], [1, 0, 0.0001], [0.5, 0.5, 0], [3, 3, 3], [0.5, 0, 2], [0.5, 0.0003, 0], [0.5, 0.01, 0], [2, 3, 0], [0, 0, 2]];
for (const [k, T] of Object.entries(soups)) out.arcFit[k] = pts.map((p) => ({ p, out: M.arcFit(T, p), out10: M.arcFit(T, p, 10), out80: M.arcFit(T, p, 80) }));
for (const [k, T] of Object.entries(soups)) out.nearest[k] = pts.map((p) => ({ p, out: M.nearestTriangle(T, p) }));
const B = soups.box, tf = [
  [B.slice(0, 18), [1, 1, 0], B.slice(18, 36), [1, 0, 1]], [B.slice(0, 18), [1, 1, 0], B.slice(18, 36), [2, 0, 1]], [B.slice(0, 18), [1, 1, 0], B.slice(0, 18), [1, 2, 0]],
  [B.slice(0, 18), [1, 1, 0], B.slice(6 * 3 * 3, 6 * 3 * 3 + 18), [1, 1, 4]], [B.slice(0, 18), [1, 1, 0], B.slice(18, 36), [0, 0, 0]], [[], [0, 0, 0], B.slice(0, 18), [0, 0, 0]],
  [B.slice(0, 18), [0, 0, 0], B.slice(18, 36), [0, 0, 0]], [B.slice(18, 36), [0, 0, 0], B.slice(0, 18), [0, 0, 0]],
  [soups.boxTilt.slice(0, 18), [1, 1, 0], soups.boxTilt.slice(18, 36), [1, 0, 1]], [B.slice(0, 18), [1, 1, 0], B.slice(36, 54), [2, 1, 1]], [B.slice(0, 18), [1, 1, 0], B.slice(54, 72), [2, 2, 1]],
  [B.slice(0, 18), [1, 1, 0], B.slice(0, 18), [1, 1, 0]], [[0, 0, 0, 1, 0, 0, 0, 1, 0], [0, 0, 0], [0, 0, 0, 1, 0, 0.001, 0, 1, 0], [0, 1, 0]]];
for (const a of tf) out.twoFaces.push({ in: a, out: M.twoFaces(...a), loose: M.twoFaces(a[0], a[1], a[2], a[3], 20) });
for (const [c, a, b, n] of [[[0, 0, 0], [1, 0, 0], [0, 1, 0], 24], [[0, 0, 0], [1, 0, 0], [0, 1, 0], undefined], [[1, 2, 3], [2, 2, 3], [1, 3, 3], 4], [[0, 0, 0], [1, 0, 0], [1, 0, 0], 3], [[0, 0, 0], [1, 0, 0], [-1, 0, 0], 6], [[0, 0, 0], [0, 0, 0], [1, 0, 0], 2], [[0, 0, 0], [2, 0, 0], [1, 1, 0], 0]]) out.arcPath.push({ in: [c, a, b, n], out: M.arcPath(c, a, b, n) });
for (const [c, t, th, n] of [[[0, 0, 0], [0, 0, 1], [1, 0, 0], 8], [[0, 0, 0], [0, 0, 1], [1, 0, 0], undefined], [[1, 1, 1], [1, 1, 2], [1, 1, 1], 4], [[0, 0, 0], [1, 0, 0], [0, 2, 0], 6], [[0, 0, 0], [0, 0, 0], [1, 0, 0], 4], [[0, 0, 0], [0, 0, 1], [0, 0, 5], 4], [[0, 0, 0], [0, 1, 0], [1, 1, 1], 3]]) out.circlePath.push({ in: [c, t, th, n], out: M.circlePath(c, t, th, n) });
write(process.argv[2], 'measure_shapes_oracle.json', out);
