// Node oracle for slice-query.js (0.17.0), run with the app's English catalog (the Rust catalog has the same slice.* texts).
//   node tests/oracle_js/slice_query_oracle.mjs <partcraft-0.17.0>/app > tests/data/slice_query_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
import { readFileSync } from 'node:fs';
const I18N = await import(pathToFileURL(path.join(appDir, 'i18n.js')).href);
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const S = await import(pathToFileURL(path.join(appDir, 'slice-query.js')).href);
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const run = (fn) => { try { return { ok: J(fn()) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [];
const K = (op, args, fn, extra = {}) => cases.push({ op, args: J(args), out: run(fn), ...extra });

// ---- meshes (outward triangles; positions and indices as plain arrays)
const mesh = () => ({ positions: [], indices: [] });
const addBox = (m, x0, y0, z0, x1, y1, z1) => {
  const b = m.positions.length / 3;
  m.positions.push(x0, y0, z0, x1, y0, z0, x1, y1, z0, x0, y1, z0, x0, y0, z1, x1, y0, z1, x1, y1, z1, x0, y1, z1);
  for (const t of [[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7], [0, 1, 5], [0, 5, 4], [1, 2, 6], [1, 6, 5], [2, 3, 7], [2, 7, 6], [3, 0, 4], [3, 4, 7]]) m.indices.push(b + t[0], b + t[1], b + t[2]);
  return m;
};
const tube = (R, r, h, n, cx = 0, cz = 0) => {
  const m = mesh();
  for (let i = 0; i < n; i++) { const a = 2 * Math.PI * i / n, c = Math.cos(a), s = Math.sin(a); m.positions.push(cx + R * c, 0, cz + R * s, cx + R * c, h, cz + R * s, cx + r * c, 0, cz + r * s, cx + r * c, h, cz + r * s); }
  for (let i = 0; i < n; i++) { const j = (i + 1) % n, o = (k) => 4 * i + k, p = (k) => 4 * j + k;
    m.indices.push(o(0), p(0), p(1), o(0), p(1), o(1)); m.indices.push(o(2), o(3), p(3), o(2), p(3), p(2));
    m.indices.push(o(1), p(1), p(3), o(1), p(3), o(3)); m.indices.push(o(0), o(2), p(2), o(0), p(2), p(0)); }
  return m;
};
const sphere = (R, nu, nv) => {
  const m = mesh();
  m.positions.push(0, R, 0);
  for (let j = 1; j < nv; j++) for (let i = 0; i < nu; i++) { const th = Math.PI * j / nv, ph = 2 * Math.PI * i / nu; m.positions.push(R * Math.sin(th) * Math.cos(ph), R * Math.cos(th), R * Math.sin(th) * Math.sin(ph)); }
  m.positions.push(0, -R, 0);
  const last = m.positions.length / 3 - 1, ring = (j, i) => 1 + (j - 1) * nu + (i % nu);
  for (let i = 0; i < nu; i++) m.indices.push(0, ring(1, i + 1), ring(1, i));
  for (let j = 1; j < nv - 1; j++) for (let i = 0; i < nu; i++) { m.indices.push(ring(j, i), ring(j, i + 1), ring(j + 1, i)); m.indices.push(ring(j, i + 1), ring(j + 1, i + 1), ring(j + 1, i)); }
  for (let i = 0; i < nu; i++) m.indices.push(last, ring(nv - 1, i), ring(nv - 1, i + 1));
  return m;
};
const merge = (...ms) => { const o = mesh(); for (const m of ms) { const b = o.positions.length / 3; o.positions.push(...m.positions); o.indices.push(...m.indices.map((i) => i + b)); } return o; };
const rot = (m, ax, deg) => { const a = deg * Math.PI / 180, c = Math.cos(a), s = Math.sin(a), p = m.positions.slice(); for (let i = 0; i < p.length; i += 3) { const x = p[i], y = p[i + 1], z = p[i + 2]; if (ax === 'z') { p[i] = c * x - s * y; p[i + 1] = s * x + c * y; } else if (ax === 'x') { p[i + 1] = c * y - s * z; p[i + 2] = s * y + c * z; } else { p[i] = c * x + s * z; p[i + 2] = -s * x + c * z; } } return { positions: p, indices: m.indices.slice() }; };
const meshes = {
  cube: addBox(mesh(), 0, 0, 0, 10, 10, 10),
  slab: addBox(mesh(), -20, -2, -15, 20, 2, 15),
  tube: tube(10, 6, 8, 24),
  tube_big: tube(1000, 998, 5, 16, 5000, -7000),
  sphere: sphere(12, 16, 10),
  two: merge(addBox(mesh(), 0, 0, 0, 5, 5, 5), addBox(mesh(), 10, 0, 0, 15, 5, 5)),
  nested: merge(addBox(mesh(), 0, 0, 0, 20, 20, 20), addBox(mesh(), 5, 5, 5, 15, 15, 15)),
  touching: merge(addBox(mesh(), 0, 0, 0, 5, 5, 5), addBox(mesh(), 5, 0, 0, 10, 5, 5)),
  rotated: rot(rot(addBox(mesh(), -5, -3, -2, 5, 3, 2), 'z', 30), 'x', 20),
  open_cube: (() => { const m = addBox(mesh(), 0, 0, 0, 10, 10, 10); m.indices.splice(0, 6); return m; })(),
  one_tri: { positions: [0, 0, 0, 10, 0, 0, 0, 10, 5], indices: [0, 1, 2] },
  empty: { positions: [], indices: [] },
  nan_pos: { positions: [0, 0, 0, NaN, 0, 0, 0, 10, 5, 4, 4, 4], indices: [0, 1, 2, 0, 2, 3] },
  bad_index: { positions: [0, 0, 0, 10, 0, 0, 0, 10, 5], indices: [0, 1, 2, 0, 1, 9, 5, 6, 7] },
  short: { positions: [0, 0, 0, 10, 0, 0, 0, 10, 5], indices: [0, 1, 2, 0, 1] },
  sliver: addBox(mesh(), 0, 0, 0, 10, 10, 1e-9),
  tiny: addBox(mesh(), 0, 0, 0, 1e-4, 1e-4, 1e-4),
};
const asMesh = (m) => ({ positions: m.positions, indices: m.indices });
for (const [mn, m] of Object.entries(meshes)) {
  m.positions = m.positions.map((x) => (Number.isNaN(x) ? x : +x.toPrecision(15)));
}
const planes = [
  { plane: 'top', height: 5 }, { plane: 'top', height: 0 }, { plane: 'top', height: 10 }, { plane: 'top', height: 4 }, { plane: 'top', height: -3 }, { plane: 'top', height: 50 },
  { plane: 'front', height: 5 }, { plane: 'front', height: 2.5 }, { plane: 'right', height: 3 }, { plane: 'right', height: 0 }, { plane: 'right', height: 7.5 },
  { normal: [1, 1, 0], height: 4 }, { normal: [0, 0, -1], height: -5 }, { normal: [0, -1, 0], height: -5 }, { normal: [0.2, 0.9, 0.3], height: 2 }, { normal: [1, 2, 3], point: [3, 3, 3], height: 0 }, { normal: [0, 1, 0], point: [0, 4, 0] },
  { normal: [0.9999999, 0.0001, 0], height: 5 }, { normal: [0, 0.9999995, 0.001], height: 5 }, { normal: [0, 1e-3, 1], height: 1 },
];
const results = {};
for (const [mn, m] of Object.entries(meshes)) {
  for (const [pi, spec] of planes.entries()) {
    if (['tube_big', 'sliver', 'tiny', 'nan_pos', 'bad_index', 'short', 'open_cube', 'one_tri', 'empty'].includes(mn) && pi % 3 !== 0) continue;
    if (['two', 'nested', 'touching', 'rotated', 'sphere', 'slab'].includes(mn) && pi % 2 === 1 && pi > 10) continue;
    K('slice', [mn, spec], () => { const pl = S.slicePlane(spec); const r = S.slicePart(asMesh(m), pl); return { plane: pl, r }; });
  }
}
// plane errors
for (const spec of [{ height: NaN }, { height: Infinity }, { plane: 'bad' }, { plane: 'bad', normal: [0, 1, 0] }, { normal: [0, 0, 0] }, { normal: [1, 2] }, { normal: [] }, { normal: [NaN, 1, 0] }, { normal: [1e-13, 0, 0] }, { normal: [1, 0, 0], point: [1, 2] }, { normal: [1, 0, 0], point: [1, NaN, 0] }, { normal: [1, 0, 0], point: [] }, {}, { plane: 'front' }, { plane: 'toString' }, { normal: [-0, -0, 5] }, { normal: [3, 4, 0], height: 1.5 }])
  K('slicePlane', [spec], () => S.slicePlane(spec));
// slicer on many heights; mesh missing; bad c
for (const mn of ['cube', 'tube', 'sphere']) {
  const sl = S.slicer(asMesh(meshes[mn]), [0, 1, 0]);
  for (const c of [-1, 0, 1, 5, 9.999999, 10, 10.5]) K('slicer', [mn, [0, 1, 0], c], () => sl(c));
  for (const c of [NaN, Infinity, -Infinity]) K('slicer', [mn, [0, 1, 0], c], () => sl(c));
}
K('slicer_nomesh', [[0, 1, 0]], () => S.slicer(undefined, [0, 1, 0])(1));
K('slicer_nomesh', [[0, 1, 0]], () => S.slicer({}, [0, 1, 0])(1));
K('slicer_badnormal', [[0, 0, 0]], () => S.slicer(asMesh(meshes.cube), [0, 0, 0])(1));
K('slicer_badnormal', [[1, 2]], () => S.slicer(asMesh(meshes.cube), [1, 2])(1));
// toWorld
for (const spec of [{ plane: 'top', height: 5 }, { normal: [1, 1, 1], height: 2 }, { plane: 'right', height: 1 }]) {
  const r = S.slicePart(asMesh(meshes.sphere), S.slicePlane(spec));
  for (const p of [[0, 0], [1, 2], [-3.5, 4.25]]) K('toWorld', [spec, p], () => S.toWorld(r.frame, p));
}
// heights
for (const [a, b, s] of [[0, 10, 1], [0, 10, 3], [5, 5, 1], [10, 0, 1], [0, 1, 0], [0, 1, -1], [0, NaN, 1], [0, 499, 1], [0, 500, 1], [0, 499.99, 1], [0, 1, 0.001], [0, 0.3, 0.1], [-2, 2, 0.5], [0, Infinity, 1], [1, 2, 0.25], [0, 1e9, 1e6], [0, 0.7, 0.1]]) K('sliceHeights', [a, b, s], () => S.sliceHeights(a, b, s));
K('consts', [], () => ({ MAX_ROWS: S.MAX_ROWS, SLICE_PLANES: S.SLICE_PLANES }));
process.stdout.write(JSON.stringify({ meshes, cases }));
