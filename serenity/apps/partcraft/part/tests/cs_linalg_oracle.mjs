// Oracle for cs-lib-linalg.js (PartCraft 0.17.0, with thermal.js, amg.js and tetfea.js behind it), run unchanged under node.
//   node tests/cs_linalg_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cs_linalg_oracle.json
// Inputs are plain JSON descriptions of script values (tensor / sparse / struct / colon / '()' index) and generators for the
// big matrices; outputs longer than 64 numbers are summarised (count, sum, sum of squares, first and last three).
import { start } from './cam_a2_lib.mjs';
const { run, imp, rnd, cases } = await start(import.meta, process.argv);
const L = await imp('cs-lib-linalg.js');
const { writeFileSync } = await import('node:fs');

// ---- value descriptions → script values
function lap(nx, ny, shift = 0, dpn = 1, cpl = 0.3) {
  const n = nx * ny, N = n * dpn, rowPtr = [0], col = [], val = [];
  for (let i = 0; i < n; i++) {
    const ix = i % nx, nb = [];
    if (i - nx >= 0) nb.push([i - nx, -1]);
    if (ix > 0) nb.push([i - 1, -1]);
    nb.push([i, 4 + shift]);
    if (ix < nx - 1) nb.push([i + 1, -1]);
    if (i + nx < n) nb.push([i + nx, -1]);
    for (let a = 0; a < dpn; a++) {
      for (const [j, v] of nb) for (let b = 0; b < dpn; b++) { col.push(j * dpn + b); val.push(dpn === 1 ? v : v * (a === b ? 2 : cpl)); }
      rowPtr.push(col.length);
    }
  }
  return { t: 'sparse', n: N, m: N, rowPtr: Int32Array.from(rowPtr), col: Int32Array.from(col), val: Float64Array.from(val) };
}
function conv(n, a = 4, b = -1, c = -2) {
  const rowPtr = [0], col = [], val = [];
  for (let i = 0; i < n; i++) { if (i > 0) { col.push(i - 1); val.push(b); } col.push(i); val.push(a); if (i < n - 1) { col.push(i + 1); val.push(c); } rowPtr.push(col.length); }
  return { t: 'sparse', n, m: n, rowPtr: Int32Array.from(rowPtr), col: Int32Array.from(col), val: Float64Array.from(val) };
}
const dec = (d) => {
  if (Array.isArray(d)) return d.map(dec);
  if (!d || typeof d !== 'object') return d;
  if (d.gen === 'lap') return lap(d.nx, d.ny, d.shift ?? 0, d.dpn ?? 1);
  if (d.gen === 'conv') return conv(d.n, d.a, d.b, d.c);
  if (d.gen === 'coords') { const o = []; for (let j = 0; j < d.ny; j++) for (let i = 0; i < d.nx; i++) o.push(i, j); return { t: 'tensor', shape: [o.length, 1], data: Float64Array.from(o) }; }
  if (d.gen === 'ones') return { t: 'tensor', shape: [d.n, 1], data: new Float64Array(d.n).fill(d.v ?? 1) };
  if (d.gen === 'ramp') return { t: 'tensor', shape: [d.n, 1], data: Float64Array.from({ length: d.n }, (_, i) => Math.sin(i + 1) + 0.5) };
  if (d.t === 'tensor') { const o = { t: 'tensor', shape: d.shape.slice(), data: Float64Array.from(d.data.map((x) => (x === '$NaN' ? NaN : x === '$Inf' ? Infinity : x === '$-Inf' ? -Infinity : x))) }; if (d.dtype) o.dtype = d.dtype; return o; }
  if (d.t === 'sparse') return { t: 'sparse', n: d.n, m: d.m, rowPtr: Int32Array.from(d.rowPtr), col: Int32Array.from(d.col), val: Float64Array.from(d.val) };
  if (d.t === 'struct') return { t: 'struct', fields: Object.fromEntries(Object.entries(d.fields).map(([k, v]) => [k, dec(v)])) };
  if (d.t === 'colon') return { t: 'colon' };
  if (d.type) return { type: d.type, subs: d.subs.map(dec) };
  if (d.$str !== undefined) return d.$str;
  return d;
};
const strip = (v) => {
  if (Array.isArray(v)) return v.map(strip);
  if (v instanceof Float64Array || v instanceof Int32Array) return Array.from(v);
  if (v && typeof v === 'object') { const o = {}; for (const [k, x] of Object.entries(v)) { if (k === 'ms' || k === 'setupMs' || k === 'dtype') continue; o[k] = strip(x); } return o; }
  return v;
};
const summ = (v) => {
  if (Array.isArray(v)) {
    if (v.length > 64 && v.every((x) => typeof x === 'number' || typeof x === 'string')) {
      const nums = v.map((x) => (typeof x === 'number' ? x : NaN));
      return { _n: v.length, _sum: nums.reduce((a, b) => a + b, 0), _sq: nums.reduce((a, b) => a + b * b, 0), _first: v.slice(0, 3), _last: v.slice(-3) };
    }
    return v.map(summ);
  }
  if (v && typeof v === 'object') return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, summ(x)]));
  return v;
};
const tens = (r, c, f) => ({ t: 'tensor', shape: [r, c], data: Array.from({ length: r * c }, (_, k) => f(k % r, Math.floor(k / r))) });
const rr = () => Math.round((rnd() - 0.5) * 2000) / 100;
const rand = (r, c) => tens(r, c, () => rr());
const spd = (n) => { const A = rand(n, n); const d = new Array(n * n).fill(0); for (let i = 0; i < n; i++) for (let j = 0; j < n; j++) { let s = 0; for (let k = 0; k < n; k++) s += A.data[k + i * n] * A.data[k + j * n]; d[i + j * n] = s + (i === j ? 1 : 0); } return { t: 'tensor', shape: [n, n], data: d.map((x) => Math.round(x * 1e6) / 1e6) }; };
const sym = (n) => { const A = rand(n, n); const d = A.data.slice(); for (let i = 0; i < n; i++) for (let j = 0; j < i; j++) d[i + j * n] = d[j + i * n]; return { t: 'tensor', shape: [n, n], data: d }; };
const vecT = (n) => ({ t: 'tensor', shape: [n, 1], data: Array.from({ length: n }, () => rr()) });
const sparseOf = (n, m, dens) => { const I = [], J = [], V = []; for (let i = 0; i < n; i++) for (let j = 0; j < m; j++) if (rnd() < dens) { I.push(i + 1); J.push(j + 1); V.push(rr()); } return { I, J, V }; };
const spT = (n, m, dens) => { const { I, J, V } = sparseOf(n, m, dens); const f = (a) => ({ t: 'tensor', shape: [a.length, 1], data: a }); return L.bi_sparse([dec(f(I)), dec(f(J)), dec(f(V)), n, m]); };
const encSp = (S) => ({ t: 'sparse', n: S.n, m: S.m, rowPtr: Array.from(S.rowPtr), col: Array.from(S.col), val: Array.from(S.val) });
const rspd = (n, extra = 0.3) => { // a random sparse symmetric positive definite matrix (diagonally dominant)
  const A = new Map(); const add = (i, j, v) => { A.set(i + ',' + j, (A.get(i + ',' + j) || 0) + v); };
  for (let i = 0; i < n; i++) for (let j = 0; j < i; j++) if (rnd() < extra) { const v = Math.round(rnd() * 100) / 100 + 0.1; add(i, j, -v); add(j, i, -v); add(i, i, v); add(j, j, v); }
  for (let i = 0; i < n; i++) add(i, i, 1 + rnd());
  const I = [], J = [], V = []; for (const [k, v] of A) { const [i, j] = k.split(',').map(Number); I.push(i + 1); J.push(j + 1); V.push(v); }
  const f = (a) => dec({ t: 'tensor', shape: [a.length, 1], data: a });
  return encSp(L.bi_sparse([f(I), f(J), f(V), n, n]));
};

// ---- the case runner: name, args (descriptions), nargout
const calls = { bi_mtimes: L.bi_mtimes, bi_mldivide: L.bi_mldivide, bi_mrdivide: L.bi_mrdivide, bi_linsolve: L.bi_linsolve, bi_inv: L.bi_inv, bi_det: L.bi_det, bi_lu: L.bi_lu, bi_chol: L.bi_chol, bi_qr: L.bi_qr, bi_eig: L.bi_eig, bi_norm: L.bi_norm, bi_cond: L.bi_cond, bi_sparse: L.bi_sparse, bi_full: L.bi_full, bi_speye: L.bi_speye, bi_nnz: L.bi_nnz, bi_issparse: L.bi_issparse, bi_csrmul: L.bi_csrmul, bi_spadd: L.bi_spadd, bi_spscale: L.bi_spscale, bi_sptranspose: L.bi_sptranspose, bi_spindex: L.bi_spindex, bi_spdiag: L.bi_spdiag, bi_assemble: L.bi_assemble, bi_pcg: L.bi_pcg, bi_bicgstab: L.bi_bicgstab, bi_eigs: L.bi_eigs };
for (const k of Object.keys(L.SPARSE_METHODS)) calls['m_' + k] = L.SPARSE_METHODS[k];
const go = (fn, args, nargout = 1, tag = '') => run(fn, { args, nargout, tag }, () => { const out = calls[fn](args.map(dec), { nargout, check() {} }); return summ(strip(out)); });
// the oracle's `run` encodes the input as given; large generated inputs stay descriptors

const T = (r, c, data) => ({ t: 'tensor', shape: [r, c], data });
// scalars and shapes
go('bi_inv', [T(2, 2, [4, 2, 7, 6])]); go('bi_inv', [T(2, 2, [1, 2, 2, 4])]); go('bi_inv', [3]); go('bi_inv', [T(2, 3, [1, 2, 3, 4, 5, 6])]); go('bi_inv', [{ $str: 'x' }]); go('bi_inv', [{ t: 'struct', fields: {} }]);
for (const n of [1, 2, 3, 5, 8]) { go('bi_inv', [rand(n, n)]); go('bi_det', [rand(n, n)]); go('bi_chol', [spd(n)]); go('bi_lu', [rand(n, n)], 1); go('bi_lu', [rand(n, n)], 2); go('bi_lu', [rand(n, n)], 3); go('bi_eig', [sym(n)], 1); go('bi_eig', [sym(n)], 2); go('bi_cond', [spd(n)]); go('bi_eig', [spd(n), spd(n)], 2); go('bi_eig', [spd(n), spd(n)], 1); }
go('bi_det', [T(2, 2, [1, 2, 2, 4])]); go('bi_det', [T(0, 0, [])]); go('bi_det', [5]); go('bi_chol', [T(2, 2, [1, 2, 2, 1])]); go('bi_chol', [T(2, 2, [1, 2, 3, 1])]); go('bi_chol', [T(2, 3, [1, 2, 3, 4, 5, 6])]);
go('bi_eig', [T(2, 2, [1, 2, 3, 4])]); go('bi_eig', [spd(3), T(3, 3, [1, 0, 0, 0, 1, 0, 0, 0, -1])]); go('bi_eig', [spd(3), sym(3)]); go('bi_eig', [sym(3), T(3, 3, [1, 0, 0, 0, 1, 0, 0, 0, 1])], 2);
go('bi_eig', [T(0, 0, [])], 2); go('bi_eig', [T(1, 1, [3])], 2); go('bi_eig', [T(2, 2, ['$NaN', 0, 0, 1])], 2); go('bi_eig', [T(2, 2, ['$Inf', 0, 0, 1])], 1);
go('bi_eig', [T(4, 4, [2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 2])], 2); go('bi_eig', [T(3, 3, [1, 1e-12, 0, 1e-12, 1, 0, 0, 0, 1])], 2);
for (const [r, c] of [[3, 3], [5, 3], [3, 5], [4, 1], [1, 4], [6, 6]]) { go('bi_qr', [rand(r, c)], 1); go('bi_qr', [rand(r, c)], 2); go('bi_qr', [rand(r, c), 0], 2); go('bi_qr', [rand(r, c), 1], 2); }
go('bi_qr', [T(3, 2, [0, 0, 0, 0, 0, 0])], 2); go('bi_qr', [T(0, 0, [])], 2);
// norms
const nm = [rand(3, 4), rand(4, 1), rand(1, 4), T(1, 1, [-3]), rand(4, 4)];
for (const A of nm) for (const p of [undefined, 1, 2, 3, 0.5, 0, -1, 'fro', 'inf', 'Inf', { $str: 'nuc' }, 1e300]) go('bi_norm', p === undefined ? [A] : [A, p]);
go('bi_norm', [rand(4, 1), -Infinity]); go('bi_norm', [rand(4, 1), Infinity]); go('bi_norm', [rand(3, 3), -Infinity]); go('bi_norm', [rand(3, 3), Infinity]); go('bi_norm', [{ $str: 'q' }]); go('bi_norm', [T(0, 0, [])]); go('bi_norm', [rand(2, 2), T(1, 2, [1, 2])]);
go('bi_cond', [T(2, 2, [1, 2, 2, 4])]); go('bi_cond', [rand(4, 4)]); go('bi_cond', [{ gen: 'lap', nx: 4, ny: 3 }]);
// mtimes and friends
const sa = encSp(spT(4, 5, 0.4)), sb = encSp(spT(5, 3, 0.4)), sc = encSp(spT(4, 5, 0.5));
go('bi_mtimes', [sa, sb]); go('bi_mtimes', [sa, rand(5, 2)]); go('bi_mtimes', [rand(2, 4), sa]); go('bi_mtimes', [sa, 2.5]); go('bi_mtimes', [2.5, sa]); go('bi_mtimes', [sa, T(1, 1, [3])]); go('bi_mtimes', [T(1, 1, [3]), sb]); go('bi_mtimes', [sa, rand(4, 2)]); go('bi_mtimes', [rand(2, 3), sa]);
go('bi_mtimes', [rand(2, 3), rand(3, 2)]); go('bi_mtimes', [T(1, 1, [2]), rand(2, 2)]); go('bi_mtimes', [rand(2, 2), T(1, 1, [2])]); go('bi_mtimes', [rand(2, 3), rand(2, 3)]); go('bi_mtimes', [true, rand(2, 2)]); go('bi_mtimes', [{ $str: 'a' }, 1]);
go('bi_mtimes', [encSp(spT(1, 3, 1)), T(1, 1, [2])]); go('bi_mtimes', [T(1, 1, [2]), encSp(spT(1, 3, 1))]);
go('bi_mldivide', [rand(3, 3), rand(3, 2)]); go('bi_mldivide', [spd(4), rand(4, 2)]); go('bi_mldivide', [rand(5, 3), rand(5, 1)]); go('bi_mldivide', [rand(3, 5), rand(3, 1)]); go('bi_mldivide', [T(2, 2, [1, 2, 2, 4]), rand(2, 1)]); go('bi_mldivide', [T(1, 1, [2]), rand(3, 2)]); go('bi_mldivide', [rand(3, 3), rand(4, 1)]); go('bi_mldivide', [T(3, 2, [1, 2, 3, 2, 4, 6]), rand(3, 1)]);
go('bi_mrdivide', [rand(2, 3), rand(3, 3)]); go('bi_mrdivide', [rand(2, 3), 4]); go('bi_mrdivide', [sa, 4]); go('bi_mrdivide', [sa, T(1, 1, [2])]); go('bi_mrdivide', [rand(2, 4), sb]); go('bi_mrdivide', [sa, spT(5, 5, 0.9) && encSp(spT(5, 5, 0.9))]);
go('bi_linsolve', [spd(4), rand(4, 1)], 1); go('bi_linsolve', [spd(4), rand(4, 1)], 2); go('bi_linsolve', [rand(4, 4), rand(4, 2)], 2); go('bi_linsolve', [rand(5, 2), rand(5, 1)], 2); go('bi_linsolve', [1, 1], 2); go('bi_linsolve', [spd(3), rand(3, 1), { t: 'struct', fields: { tol: 1e-6 } }], 2); go('bi_linsolve', [spd(3), rand(3, 1), 5], 2);
// sparse linsolve: small (dense path), envelope Cholesky, symmetric indefinite, unsymmetric, bicgstab
go('bi_linsolve', [rspd(30), { gen: 'ramp', n: 30 }], 2, 'small'); go('bi_linsolve', [{ gen: 'lap', nx: 20, ny: 15 }, { gen: 'ramp', n: 300 }], 2, 'envelope'); go('bi_linsolve', [{ gen: 'lap', nx: 20, ny: 15, shift: -4.2 }, { gen: 'ramp', n: 300 }], 2, 'indef');
go('bi_linsolve', [{ gen: 'conv', n: 250 }, { gen: 'ramp', n: 250 }], 2, 'unsym dense'); go('bi_linsolve', [{ gen: 'conv', n: 3200 }, { gen: 'ramp', n: 3200 }], 2, 'bicgstab');
go('bi_linsolve', [{ gen: 'lap', nx: 20, ny: 15 }, { gen: 'ramp', n: 299 }], 2); go('bi_linsolve', [T(2, 3, []) && encSp(spT(3, 4, 0.5)), rand(3, 1)], 2);
go('bi_mldivide', [{ gen: 'lap', nx: 20, ny: 15 }, { gen: 'ramp', n: 300 }]); go('bi_mldivide', [{ gen: 'lap', nx: 12, ny: 12 }, T(144, 2, Array.from({ length: 288 }, (_, i) => Math.cos(i)))]);
// sparse construction and access
go('bi_sparse', [T(2, 3, [1, 0, 0, 2, 0, 3])]); go('bi_sparse', [sa]); go('bi_sparse', [3, 4]); go('bi_sparse', [-1, 4]); go('bi_sparse', [2.5, 4]); go('bi_sparse', [{ $str: 'a' }, 4]);
go('bi_sparse', [T(3, 1, [1, 2, 2]), T(3, 1, [1, 2, 2]), T(3, 1, [1, 2, 3])]); go('bi_sparse', [T(3, 1, [1, 2, 3]), T(3, 1, [1, 1, 1]), 5]); go('bi_sparse', [T(3, 1, [1, 2, 3]), T(3, 1, [3, 2, 1]), T(3, 1, [4, 5, 6]), 4, 4]);
go('bi_sparse', [T(3, 1, [1, 2, 3]), T(2, 1, [3, 2]), T(3, 1, [4, 5, 6])]); go('bi_sparse', [T(2, 1, [0, 2]), T(2, 1, [1, 2]), T(2, 1, [1, 2])]); go('bi_sparse', [T(2, 1, [1, 2]), T(2, 1, [1, 1.5]), T(2, 1, [1, 2])]); go('bi_sparse', [T(2, 1, [3, 2]), T(2, 1, [1, 2]), T(2, 1, [1, 2]), 2, 2]);
go('bi_sparse', [T(2, 1, [1, 2]), T(2, 1, [1, 2]), T(2, 1, [1, 2]), 5]); go('bi_sparse', [T(0, 1, []), T(0, 1, []), T(0, 1, []), 3, 3]); go('bi_sparse', [T(2, 1, [1, 2]), T(2, 1, [1, 2]), T(2, 1, [0, 2])]);
go('bi_full', [sa]); go('bi_full', [T(2, 2, [1, 2, 3, 4])]); go('bi_full', [4]); go('bi_speye', [3]); go('bi_speye', [3, 5]); go('bi_speye', [5, 2]); go('bi_speye', [0]); go('bi_nnz', [sa]); go('bi_nnz', [T(2, 2, [0, 1, 0, 2])]); go('bi_nnz', [{ $str: 'z' }]);
go('bi_issparse', [sa]); go('bi_issparse', [T(1, 1, [1])]); go('bi_issparse', [3]);
go('bi_csrmul', [sa, T(5, 1, [1, 2, 3, 4, 5])]); go('bi_csrmul', [sa, rand(5, 2)]); go('bi_csrmul', [sa, rand(4, 1)]); go('bi_csrmul', [T(2, 2, [1, 2, 3, 4]), rand(2, 1)]);
go('bi_spadd', [sa, sc]); go('bi_spadd', [sa, sc, 2, -3]); go('bi_spadd', [sa, sb]); go('bi_spadd', [sa, T(4, 5, [])]); go('bi_spscale', [sa, 3]); go('bi_spscale', [T(1, 1, [1]), 3]); go('bi_sptranspose', [sa]); go('bi_sptranspose', [4]);
go('bi_spindex', [sa, T(2, 1, [1, 3])]); go('bi_spindex', [sa, T(2, 1, [1, 3]), T(3, 1, [5, 2, 2])]); go('bi_spindex', [sa, { t: 'colon' }, T(1, 1, [2])]); go('bi_spindex', [sa, T(1, 1, [9])]); go('bi_spindex', [sa, T(1, 1, [0])]); go('bi_spindex', [sa, T(4, 1, [1, 0, 1, 0], ) && { t: 'tensor', shape: [4, 1], data: [1, 0, 1, 0], dtype: 'u8' }]);
go('bi_spindex', [sa, T(1, 1, [1.5])]); go('bi_spindex', [T(2, 2, [1, 2, 3, 4]), 1]); go('bi_spindex', [sa, { $str: ':' }, { $str: ':' }]); go('bi_spindex', [sa, T(3, 1, [4, 1, 4]), T(2, 1, [2, 2])]);
go('bi_spdiag', [sa]); go('bi_spdiag', [{ gen: 'lap', nx: 3, ny: 3 }]); go('bi_spdiag', [T(2, 2, [1, 2, 3, 4])]);
// assemble: two quad-like elements with 4 dofs each
const edof = T(3, 4, [1, 3, 5, 2, 4, 6, 3, 5, 7, 4, 6, 8]), ke = T(4, 4, Array.from({ length: 16 }, (_, i) => ((i % 4) === Math.floor(i / 4) ? 2 : -0.25 * (1 + ((i * 7) % 3)))));
go('bi_assemble', [edof, ke]); go('bi_assemble', [edof, ke, T(3, 1, [1, 2, 0])]); go('bi_assemble', [edof, ke, T(3, 1, [1, 2, 0]), 10]); go('bi_assemble', [edof, ke, T(3, 1, [1, 2, 0]), 6]);
go('bi_assemble', [edof, { t: 'tensor', shape: [4, 4, 3], data: Array.from({ length: 48 }, (_, i) => Math.sin(i)) }, T(0, 0, [])]); go('bi_assemble', [edof, { t: 'tensor', shape: [4, 4, 2], data: Array.from({ length: 32 }, (_, i) => i) }]);
go('bi_assemble', [edof, T(3, 3, [1, 2, 3, 4, 5, 6, 7, 8, 9])]); go('bi_assemble', [edof, ke, T(2, 1, [1, 2])]); go('bi_assemble', [T(1, 2, [0, 1]), T(2, 2, [1, 0, 0, 1])]); go('bi_assemble', [T(1, 2, [1.5, 1]), T(2, 2, [1, 0, 0, 1])]);
// iterative solvers
const pcgs = [{ gen: 'lap', nx: 12, ny: 10 }, { gen: 'lap', nx: 30, ny: 30 }];
for (const A of pcgs) { const n = A.nx * A.ny; for (const prec of [undefined, 'none', 'jacobi', 'ic0', 'amg', 'auto']) { const o = { t: 'struct', fields: prec ? { prec: { $str: prec }, tol: 1e-10 } : {} }; go('bi_pcg', [A, { gen: 'ramp', n }, o], 2, 'pcg'); go('bi_pcg', [A, { gen: 'ramp', n }, o], 1); } }
go('bi_pcg', [{ gen: 'lap', nx: 15, ny: 15, dpn: 2 }, { gen: 'ramp', n: 450 }, { t: 'struct', fields: { prec: { $str: 'amg' }, dofsPerNode: 2, coords: { gen: 'coords', nx: 15, ny: 15 } } }], 2); go('bi_pcg', [{ gen: 'lap', nx: 15, ny: 15, dpn: 2 }, { gen: 'ramp', n: 450 }, { t: 'struct', fields: { prec: { $str: 'amg' }, dofsPerNode: 2 } }], 2);
go('bi_pcg', [{ gen: 'lap', nx: 18, ny: 18, dpn: 2 }, { gen: 'ramp', n: 648 }, { t: 'struct', fields: { prec: { $str: 'amg' }, dofsPerNode: 2, coords: { gen: 'coords', nx: 18, ny: 18 }, tol: 1e-9 } }], 2, 'amg2');
go('bi_pcg', [{ gen: 'lap', nx: 15, ny: 15, dpn: 3 }, { gen: 'ramp', n: 675 }, { t: 'struct', fields: { prec: { $str: 'amg' }, dofsPerNode: 3 } }], 2); go('bi_pcg', [{ gen: 'lap', nx: 15, ny: 15, dpn: 3 }, { gen: 'ramp', n: 675 }, { t: 'struct', fields: { prec: { $str: 'amg' }, dofsPerNode: 2 } }], 2);
go('bi_pcg', [{ gen: 'lap', nx: 15, ny: 15, dpn: 2 }, { gen: 'ramp', n: 450 }, { t: 'struct', fields: { prec: { $str: 'amg' }, dofsPerNode: 2, coords: { gen: 'ones', n: 10 } } }], 2);
go('bi_pcg', [{ gen: 'lap', nx: 10, ny: 10 }, { gen: 'ramp', n: 100 }, { t: 'struct', fields: { maxit: 3 } }], 2); go('bi_pcg', [{ gen: 'lap', nx: 10, ny: 10 }, { gen: 'ramp', n: 100 }, { t: 'struct', fields: { maxit: 3 } }], 1);
go('bi_pcg', [{ gen: 'lap', nx: 10, ny: 10 }, { gen: 'ramp', n: 100 }, { t: 'struct', fields: { x0: { gen: 'ones', n: 100, v: 0.2 }, tol: 1e-12 } }], 2); go('bi_pcg', [{ gen: 'lap', nx: 10, ny: 10 }, { gen: 'ones', n: 100, v: 0 }, { t: 'struct', fields: {} }], 2);
go('bi_pcg', [{ gen: 'lap', nx: 10, ny: 10 }, { gen: 'ramp', n: 99 }], 2); go('bi_pcg', [{ gen: 'lap', nx: 10, ny: 10 }, { gen: 'ramp', n: 100 }, { t: 'struct', fields: { prec: { $str: 'magic' } } }], 2); go('bi_pcg', [T(2, 2, [1, 0, 0, 1]), T(2, 1, [1, 2])], 2); go('bi_pcg', [rspd(25), { gen: 'ramp', n: 25 }, { t: 'struct', fields: { prec: { $str: 'ic0' } } }], 2);
go('bi_pcg', [encSp(L.bi_sparse([dec(T(3, 1, [1, 2, 3])), dec(T(3, 1, [1, 2, 3])), dec(T(3, 1, [-1, 2, 3]))])), T(3, 1, [1, 1, 1]), { t: 'struct', fields: { prec: { $str: 'ic0' } } }], 2);
go('bi_pcg', [encSp(L.bi_sparse([dec(T(3, 1, [1, 2, 3])), dec(T(3, 1, [1, 2, 3])), dec(T(3, 1, [-1, 2, 3]))])), T(3, 1, [1, 1, 1]), { t: 'struct', fields: { prec: { $str: 'ic0' } } }], 1);
go('bi_pcg', [{ gen: 'lap', nx: 10, ny: 10 }, { gen: 'ramp', n: 100 }, 7], 2);
go('bi_pcg', [encSp(L.bi_sparse([dec(T(3, 1, [1, 2, 3])), dec(T(3, 1, [1, 2, 3])), dec(T(3, 1, [4, 5, 6]))])), T(3, 1, [1, 1, 1])], 1);
go('bi_pcg', [T(3, 3, [4, 1, 0, 1, 4, 1, 0, 1, 4]), T(3, 1, [1, 2, 3])], 2);
go('bi_pcg', [encSp(L.bi_sparse([dec(T(2, 1, [1, 2])), dec(T(2, 1, [2, 1])), dec(T(2, 1, [1, 1])), 3, 3])), T(3, 1, [1, 2, 3]), { t: 'struct', fields: { prec: { $str: 'ic0' } } }], 2);
for (const A of [{ gen: 'conv', n: 40 }, { gen: 'conv', n: 400 }]) { const n = A.n; for (const prec of [undefined, 'none', 'jacobi', 'ilu0']) { const o = { t: 'struct', fields: prec ? { prec: { $str: prec } } : {} }; go('bi_bicgstab', [A, { gen: 'ramp', n }, o], 2); go('bi_bicgstab', [A, { gen: 'ramp', n }, o], 1); } }
go('bi_bicgstab', [{ gen: 'conv', n: 40 }, { gen: 'ramp', n: 40 }, { t: 'struct', fields: { maxit: 2 } }], 2); go('bi_bicgstab', [{ gen: 'conv', n: 40 }, { gen: 'ramp', n: 40 }, { t: 'struct', fields: { maxit: 2 } }], 1); go('bi_bicgstab', [{ gen: 'conv', n: 40 }, { gen: 'ones', n: 40, v: 0 }], 2);
go('bi_bicgstab', [{ gen: 'conv', n: 40 }, { gen: 'ramp', n: 40 }, { t: 'struct', fields: { x0: { gen: 'ones', n: 40, v: 0.1 } } }], 2); go('bi_bicgstab', [T(2, 2, [0, 1, 1, 0]), T(2, 1, [1, 2])], 2); go('bi_bicgstab', [T(2, 2, [4, 1, 1, 3]), T(2, 1, [1, 2])], 2); go('bi_bicgstab', [{ gen: 'lap', nx: 10, ny: 10 }, { gen: 'ramp', n: 90 }], 2);
go('bi_bicgstab', [encSp(L.bi_sparse([dec(T(2, 1, [1, 2])), dec(T(2, 1, [2, 1])), dec(T(2, 1, [1, 1])), 2, 2])), T(2, 1, [1, 2])], 2);
// eigs
go('bi_eigs', [spd(6), 2], 2); go('bi_eigs', [spd(6), 2], 1); go('bi_eigs', [spd(6), spd(6), 3], 2); go('bi_eigs', [spd(6), 9], 2); go('bi_eigs', [spd(6), 0], 1); go('bi_eigs', [spd(6)], 1); go('bi_eigs', [spd(6), spd(5), 2], 1); go('bi_eigs', [spd(6), 2.5], 1);
go('bi_eigs', [spd(6), T(1, 1, [3])], 1); go('bi_eigs', [spd(6), 2, { t: 'struct', fields: { sigma: 1 } }], 1); go('bi_eigs', [{ gen: 'lap', nx: 12, ny: 12 }, 3], 2); go('bi_eigs', [rspd(40), rspd(40), 4], 2);
go('bi_eigs', [{ gen: 'lap', nx: 25, ny: 20 }, 3], 2, 'subspace'); go('bi_eigs', [{ gen: 'lap', nx: 25, ny: 20 }, 3, { t: 'struct', fields: { sigma: 1.5 } }], 2, 'subspace sigma'); go('bi_eigs', [{ gen: 'lap', nx: 25, ny: 20 }, { gen: 'lap', nx: 25, ny: 20, shift: 1 }, 2], 2, 'subspace generalized');
go('bi_eigs', [{ gen: 'lap', nx: 25, ny: 20 }, 3, { t: 'struct', fields: { maxit: 2 } }], 2); go('bi_eigs', [{ gen: 'lap', nx: 25, ny: 20, shift: -4 }, 3, { t: 'struct', fields: { sigma: 0.1 } }], 2);
// operators on sparse values
const A1 = encSp(spT(4, 4, 0.5)), A2 = encSp(spT(4, 4, 0.5)), A3 = encSp(spT(3, 4, 0.5));
go('m_plus', [A1, A2]); go('m_plus', [A1, A3]); go('m_plus', [A1, 2]); go('m_plus', [3, A1]); go('m_plus', [A1, rand(4, 4)]); go('m_plus', [A1, rand(4, 3)]); go('m_plus', [rand(4, 4), A1]);
go('m_minus', [A1, A2]); go('m_minus', [A1, 2]); go('m_minus', [rand(4, 4), A1]); go('m_uminus', [A1]); go('m_uplus', [A1]); go('m_mtimes', [A1, A2]);
go('m_times', [A1, 2]); go('m_times', [2, A1]); go('m_times', [A1, A2]); go('m_times', [A1, rand(4, 4)]); go('m_times', [rand(4, 4), A1]); go('m_times', [A1, rand(3, 4)]); go('m_times', [A1, T(1, 1, [3])]); go('m_times', [true, A1]);
go('m_rdivide', [A1, 2]); go('m_rdivide', [A1, T(1, 1, [4])]); go('m_rdivide', [A1, A2]); go('m_rdivide', [A1, rand(4, 4)]); go('m_rdivide', [2, A1]); go('m_rdivide', [A1, 0]);
go('m_mrdivide', [A1, 2]); go('m_mrdivide', [rand(2, 4), A1]); go('m_mldivide', [A1, rand(4, 1)]); go('m_mldivide', [spd(3) && encSp(rspd(5) && L.bi_sparse([dec(T(2, 1, [1, 2])), dec(T(2, 1, [1, 2])), dec(T(2, 1, [3, 4]))])), rand(2, 1)]); go('m_mldivide', [rand(3, 3), A1]);
go('m_transpose', [A3]); go('m_ctranspose', [A3]);
const Sx = encSp(spT(5, 5, 0.6)), Sv = encSp(spT(5, 1, 0.8)), Sr = encSp(spT(1, 5, 0.8));
const sub = (...s) => ({ type: '()', subs: s }); const tt1 = (...v) => T(v.length, 1, v);
go('m_subsref', [Sx, sub(tt1(1, 2), tt1(3, 4))]); go('m_subsref', [Sx, sub(2, 3)]); go('m_subsref', [Sx, sub({ t: 'colon' }, 2)]); go('m_subsref', [Sx, sub(2, { t: 'colon' })]); go('m_subsref', [Sx, tt1(1, 2), tt1(1, 2)]); go('m_subsref', [Sx, sub(2)]); go('m_subsref', [Sx, sub(9, 1)]);
go('m_subsref', [Sx, { type: '.', subs: ['a'] }]); go('m_subsref', [Sx, { type: '{}', subs: [1] }]); go('m_subsref', [Sx, sub(1, 1), sub(1, 1)]); go('m_subsref', [4, sub(1, 1)]); go('m_subsref', [Sx, sub(tt1(5, 1, 5), tt1(2, 2))]); go('m_subsref', [Sx, sub(1, 1)]);
go('m_subsasgn', [Sx, 7, sub(1, 2)]); go('m_subsasgn', [Sx, 0, sub(tt1(1, 2), tt1(1, 2))]); go('m_subsasgn', [Sx, T(2, 2, [1, 2, 3, 4]), sub(tt1(2, 3), tt1(4, 5))]); go('m_subsasgn', [Sx, T(2, 2, [1, 2, 3, 4]), sub(tt1(2, 3), tt1(4, 4))]); go('m_subsasgn', [Sx, T(3, 1, [1, 2, 3]), sub(tt1(2, 3), tt1(4, 5))]);
go('m_subsasgn', [Sv, 5, sub(3)]); go('m_subsasgn', [Sr, 5, sub(3)]); go('m_subsasgn', [Sx, 5, sub(3)]); go('m_subsasgn', [Sx, 1, sub(1, 2, 3)]); go('m_subsasgn', [Sx, Sx, sub({ t: 'colon' }, { t: 'colon' })]); go('m_subsasgn', [Sx, 9, sub({ t: 'colon' }, 1)]); go('m_subsasgn', [3, 1, sub(1, 1)]); go('m_subsasgn', [Sx, 1, { type: '{}', subs: [1] }]);
go('m_subsasgn', [Sx, encSp(spT(2, 2, 1)), sub(tt1(1, 2), tt1(1, 2))]); go('m_subsasgn', [Sx, 4, sub(tt1(1, 1, 2), tt1(2, 2))]); go('m_subsasgn', [Sx, 4, 1, 2]); go('m_subsasgn', [Sx, 4, sub(7, 1)]);
writeFileSync(process.argv[3], JSON.stringify(cases));
console.log(cases.length, 'cases,', JSON.stringify(cases).length, 'bytes');
