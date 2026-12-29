//! cs-lib-linalg.js (0.17.0) — CraftScript builtins: dense and sparse linear algebra. Values are the script's shapes:
//! tensor `{shape, data}` column-major, sparse `{n, m, rowPtr, col, val}` CSR (0-based inside, columns sorted, no
//! duplicates); script-facing indices are 1-based. The registry calls (`register`) belong to the CraftScript runtime and are
//! not here; every builtin is a function over [`CsVal`] arguments that answers the list of outputs the JS returns (one
//! value, or several when `nargout` asks for them). The solver kernels it wraps (IC(0) and CG of thermal.js, RCM of
//! tetfea.js, AMG of amg.js) are private copies in [`crate::cs_linalg_kernels`].
//!
//! Errors come back as the text of the JS's `CsError` (catalog `script.linalg.*`). `check` is the script's budget / Stop
//! check (`ctx.check()`): an `Err` from it ends the call.

use crate::cs_linalg_kernels as kn;
use crate::cs_linalg_kernels::Prec;
use crate::i18n::t;
use crate::js;
use std::time::Instant;

pub const DENSE_MAX: usize = 3000;
pub const DENSE_EIG: usize = 400;
pub const ENVELOPE_CAP: f64 = 4e7;
pub const ENVELOPE_WORK: f64 = 3e9;
pub const AMG_AUTO: usize = 60000;

/// The script's check hook.
pub type Check<'a> = &'a mut dyn FnMut() -> Result<(), String>;
type R<T> = Result<T, String>;

/// A dense tensor, column-major. `u8` marks a logical mask (`dtype === 'u8'`).
#[derive(Clone, Debug, PartialEq)]
pub struct Tensor {
    pub shape: Vec<usize>,
    pub data: Vec<f64>,
    pub u8: bool,
}

/// A CSR sparse matrix.
#[derive(Clone, Debug, PartialEq)]
pub struct Sparse {
    pub n: usize,
    pub m: usize,
    pub row_ptr: Vec<usize>,
    pub col: Vec<usize>,
    pub val: Vec<f64>,
}

/// A script value, as far as these builtins look at it.
#[derive(Clone, Debug, PartialEq)]
pub enum CsVal {
    Nothing,
    Num(f64),
    Bool(bool),
    Str(String),
    Tensor(Tensor),
    Sparse(Sparse),
    Struct(Vec<(String, CsVal)>),
    /// The `:` index.
    Colon,
    /// An index argument as the VM passes it: `{type: '()', subs}`.
    Subs(String, Vec<CsVal>),
    /// Any other value, by its type name.
    Other(String),
}

/// `x.toExponential(d)`.
pub fn to_exponential(x: f64, d: usize) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    let s = format!("{x:.d$e}");
    match s.split_once('e') {
        Some((m, e)) => {
            let e = e.trim_start_matches('+');
            if e.starts_with('-') { format!("{m}e{e}") } else { format!("{m}e+{e}") }
        }
        None => s,
    }
}

fn err<T>(msg: String) -> R<T> {
    Err(msg)
}

/// `tensor(shape, data)`.
pub fn tensor(shape: &[usize], data: Vec<f64>) -> Tensor {
    Tensor { shape: shape.to_vec(), data, u8: false }
}
/// `mat(r, c, data)`.
pub fn mat(r: usize, c: usize, data: Vec<f64>) -> Tensor {
    Tensor { shape: vec![r, c], data, u8: false }
}
fn zmat(r: usize, c: usize) -> Tensor {
    mat(r, c, vec![0.0; r * c])
}
fn tv(x: Tensor) -> CsVal {
    CsVal::Tensor(x)
}
fn is_tensor(v: &CsVal) -> bool {
    matches!(v, CsVal::Tensor(_))
}
pub fn is_sparse(v: &CsVal) -> bool {
    matches!(v, CsVal::Sparse(_))
}
fn sp(n: usize, m: usize, row_ptr: Vec<usize>, col: Vec<usize>, val: Vec<f64>) -> Sparse {
    Sparse { n, m, row_ptr, col, val }
}
fn size_text(a: usize, b: usize) -> String {
    format!("{a}×{b}")
}
fn shape_text(s: &[usize]) -> String {
    s.iter().map(ToString::to_string).collect::<Vec<_>>().join("×")
}

/// `typeName(v)`.
pub fn type_name(v: &CsVal) -> String {
    match v {
        CsVal::Nothing => t("script.linalg.type.nothing", &[]),
        CsVal::Num(_) => "number".into(),
        CsVal::Bool(_) => "boolean".into(),
        CsVal::Str(_) => "string".into(),
        CsVal::Tensor(_) => "tensor".into(),
        CsVal::Sparse(_) => "sparse".into(),
        CsVal::Struct(_) => "struct".into(),
        CsVal::Colon => "colon".into(),
        CsVal::Subs(..) => "object".into(),
        CsVal::Other(s) => s.clone(),
    }
}

/// `asTensor(v, what)`: any number-like value → tensor.
pub fn as_tensor(v: &CsVal, what: Option<&str>) -> R<Tensor> {
    match v {
        CsVal::Num(x) => Ok(mat(1, 1, vec![*x])),
        CsVal::Bool(b) => Ok(mat(1, 1, vec![if *b { 1.0 } else { 0.0 }])),
        CsVal::Tensor(x) => Ok(x.clone()),
        CsVal::Sparse(s) => Ok(to_dense(s)),
        _ => {
            let w = what.map_or_else(|| t("script.linalg.what.argument", &[]), str::to_string);
            err(t("script.linalg.not_number", &[("what", w.into()), ("got", type_name(v).into())]))
        }
    }
}
fn what_matrix() -> String {
    t("script.linalg.what.matrix", &[])
}
fn t1(v: &CsVal, what: &str) -> R<Tensor> {
    as_tensor(v, Some(what))
}

/// `size2(tv, what)`: 2-D size of a tensor (trailing singleton dims allowed).
pub fn size2(x: &Tensor, what: Option<&str>) -> R<(usize, usize)> {
    let s = &x.shape;
    if s.len() > 2 && s[2..].iter().any(|&d| d != 1) {
        let w = what.map_or_else(what_matrix, str::to_string);
        return err(t("script.linalg.not_2d", &[("what", w.into()), ("size", shape_text(s).into())]));
    }
    Ok((s.first().copied().unwrap_or(1), if s.len() > 1 { s[1] } else { 1 }))
}

/// `scalarOf(v, what)`.
pub fn scalar_of(v: &CsVal, what: Option<&str>) -> R<f64> {
    match v {
        CsVal::Num(x) => Ok(*x),
        CsVal::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
        CsVal::Tensor(x) if x.data.len() == 1 => Ok(x.data[0]),
        _ => {
            let w = what.map_or_else(|| t("script.linalg.what.argument", &[]), str::to_string);
            err(t("script.linalg.not_scalar", &[("what", w.into())]))
        }
    }
}

/// A number from an option value (`undefined` and non-numbers make NaN, as the JS arithmetic would).
fn num_opt(v: &CsVal) -> f64 {
    match v {
        CsVal::Num(x) => *x,
        CsVal::Bool(b) => f64::from(u8::from(*b)),
        CsVal::Tensor(x) if x.data.len() == 1 => x.data[0],
        _ => f64::NAN,
    }
}

/// Options: a struct (or plain object) of settings (scalars unwrapped).
#[derive(Clone, Debug, Default)]
pub struct Opts(pub Vec<(String, CsVal)>);

impl Opts {
    pub fn get(&self, k: &str) -> Option<&CsVal> {
        self.0.iter().find(|(n, _)| n == k).map(|(_, v)| v)
    }
    /// `o.k ?? d` as a number.
    fn num(&self, k: &str, d: f64) -> f64 {
        match self.get(k) {
            None | Some(CsVal::Nothing) => d,
            Some(v) => num_opt(v),
        }
    }
    fn str_of(&self, k: &str) -> Option<String> {
        match self.get(k) {
            Some(CsVal::Str(s)) => Some(s.clone()),
            _ => None,
        }
    }
    fn truthy(&self, k: &str) -> Option<&CsVal> {
        match self.get(k) {
            None | Some(CsVal::Nothing) | Some(CsVal::Bool(false)) => None,
            Some(CsVal::Num(x)) if *x == 0.0 || x.is_nan() => None,
            Some(CsVal::Str(s)) if s.is_empty() => None,
            Some(v) => Some(v),
        }
    }
}

/// `optsOf(v)`.
pub fn opts_of(v: Option<&CsVal>) -> R<Opts> {
    match v {
        None | Some(CsVal::Nothing) => Ok(Opts::default()),
        Some(CsVal::Struct(f)) => Ok(Opts(
            f.iter()
                .map(|(k, x)| {
                    let x = match x {
                        CsVal::Tensor(tt) if tt.data.len() == 1 => CsVal::Num(tt.data[0]),
                        o => o.clone(),
                    };
                    (k.clone(), x)
                })
                .collect(),
        )),
        _ => err(t("script.linalg.opts_struct", &[])),
    }
}

fn vec_of(v: &CsVal) -> R<Vec<f64>> {
    Ok(match v {
        CsVal::Tensor(x) => x.data.clone(),
        o => as_tensor(o, None)?.data,
    })
}

fn nout(nargout: usize) -> usize {
    if nargout > 0 { nargout } else { 1 }
}

/// `indexList(v, n, what)`: a 1-based index list (tensor or number) → 0-based indices in [0, n); logical masks accepted.
pub fn index_list(v: &CsVal, n: usize, what: Option<&str>) -> R<Vec<usize>> {
    if matches!(v, CsVal::Colon) || matches!(v, CsVal::Str(s) if s == ":") {
        return Ok((0..n).collect());
    }
    let w = what.map_or_else(|| t("script.linalg.what.index", &[]), str::to_string);
    let x = as_tensor(v, Some(&w))?;
    if x.u8 {
        return Ok(x.data.iter().enumerate().filter(|(_, d)| **d != 0.0).map(|(i, _)| i).collect());
    }
    let mut out = Vec::with_capacity(x.data.len());
    for &k in &x.data {
        if !js::is_integer(k) || k < 1.0 {
            return err(t("script.linalg.index_not_positive", &[("what", w.clone().into()), ("k", k.into())]));
        }
        if k > n as f64 {
            return err(t("script.linalg.index_past_end", &[("what", w.clone().into()), ("k", k.into()), ("n", n.into())]));
        }
        out.push(k as usize - 1);
    }
    Ok(out)
}

// ─────────────────────────────────────────────────────────────── sparse core (CSR)

/// `fromTriplets(I, J, V, n, m)`: triplets (0-based) → CSR, duplicates summed, columns sorted.
pub fn from_triplets(ii: &[usize], jj: &[usize], vv: &[f64], n: usize, m: usize) -> Sparse {
    let nz = ii.len();
    let mut cc = vec![0usize; m + 1];
    for k in 0..nz {
        cc[jj[k] + 1] += 1;
    }
    for c in 0..m {
        cc[c + 1] += cc[c];
    }
    let mut o1 = vec![0usize; nz];
    let mut fc = cc[..m].to_vec();
    for k in 0..nz {
        o1[fc[jj[k]]] = k;
        fc[jj[k]] += 1;
    }
    let mut rc = vec![0usize; n + 1];
    for k in 0..nz {
        rc[ii[k] + 1] += 1;
    }
    for r in 0..n {
        rc[r + 1] += rc[r];
    }
    let mut o2 = vec![0usize; nz];
    let mut fr = rc[..n].to_vec();
    for q in 0..nz {
        let k = o1[q];
        o2[fr[ii[k]]] = k;
        fr[ii[k]] += 1;
    }
    let mut row_ptr = vec![0usize; n + 1];
    let mut col = vec![0usize; nz];
    let mut val = vec![0.0; nz];
    let mut w = 0;
    for r in 0..n {
        let start = w;
        for q in rc[r]..rc[r + 1] {
            let k = o2[q];
            let c = jj[k];
            if w > start && col[w - 1] == c {
                val[w - 1] += vv[k];
            } else {
                col[w] = c;
                val[w] = vv[k];
                w += 1;
            }
        }
        row_ptr[r + 1] = w;
    }
    col.truncate(w);
    val.truncate(w);
    sp(n, m, row_ptr, col, val)
}

/// `toDense(S)`.
pub fn to_dense(s: &Sparse) -> Tensor {
    let mut a = vec![0.0; s.n * s.m];
    for r in 0..s.n {
        for k in s.row_ptr[r]..s.row_ptr[r + 1] {
            a[r + s.col[k] * s.n] += s.val[k];
        }
    }
    mat(s.n, s.m, a)
}

/// `fromDense(t, drop)`.
pub fn from_dense(x: &Tensor, drop: f64) -> R<Sparse> {
    let (n, m) = size2(x, None)?;
    let mut row_ptr = vec![0usize; n + 1];
    let (mut col, mut val) = (Vec::new(), Vec::new());
    for r in 0..n {
        for c in 0..m {
            let v = x.data.get(r + c * n).copied().unwrap_or(f64::NAN);
            if v != 0.0 && v.abs() > drop {
                col.push(c);
                val.push(v);
            }
        }
        row_ptr[r + 1] = col.len();
    }
    Ok(sp(n, m, row_ptr, col, val))
}

/// `spTranspose(S)`.
pub fn sp_transpose(s: &Sparse) -> Sparse {
    let nz = s.col.len();
    let mut ptr = vec![0usize; s.m + 1];
    for k in 0..nz {
        ptr[s.col[k] + 1] += 1;
    }
    for c in 0..s.m {
        ptr[c + 1] += ptr[c];
    }
    let mut fill = ptr[..s.m].to_vec();
    let mut col = vec![0usize; nz];
    let mut val = vec![0.0; nz];
    for r in 0..s.n {
        for k in s.row_ptr[r]..s.row_ptr[r + 1] {
            let p = fill[s.col[k]];
            fill[s.col[k]] += 1;
            col[p] = r;
            val[p] = s.val[k];
        }
    }
    sp(s.m, s.n, ptr, col, val)
}

/// `spAdd(A, B, a, b)`: a·A + b·B (same size).
pub fn sp_add(a: &Sparse, b: &Sparse, sa: f64, sb: f64) -> R<Sparse> {
    if a.n != b.n || a.m != b.m {
        return err(t("script.linalg.sparse_sizes_differ", &[("a", size_text(a.n, a.m).into()), ("b", size_text(b.n, b.m).into())]));
    }
    let mut row_ptr = vec![0usize; a.n + 1];
    let (mut col, mut val) = (Vec::new(), Vec::new());
    for r in 0..a.n {
        let (mut i, mut j) = (a.row_ptr[r], b.row_ptr[r]);
        let (ie, je) = (a.row_ptr[r + 1], b.row_ptr[r + 1]);
        while i < ie || j < je {
            if j >= je || (i < ie && a.col[i] < b.col[j]) {
                col.push(a.col[i]);
                val.push(sa * a.val[i]);
                i += 1;
            } else if i >= ie || b.col[j] < a.col[i] {
                col.push(b.col[j]);
                val.push(sb * b.val[j]);
                j += 1;
            } else {
                col.push(a.col[i]);
                val.push(sa * a.val[i] + sb * b.val[j]);
                i += 1;
                j += 1;
            }
        }
        row_ptr[r + 1] = col.len();
    }
    Ok(sp(a.n, a.m, row_ptr, col, val))
}

/// `spScale(S, s)`.
pub fn sp_scale(s: &Sparse, k: f64) -> Sparse {
    sp(s.n, s.m, s.row_ptr.clone(), s.col.clone(), s.val.iter().map(|v| v * k).collect())
}

/// `spMulVec(S, x, y)`: y = S x.
pub fn sp_mul_vec(s: &Sparse, x: &[f64], y: &mut [f64]) {
    for r in 0..s.n {
        let mut acc = 0.0;
        for k in s.row_ptr[r]..s.row_ptr[r + 1] {
            acc += s.val[k] * x.get(s.col[k]).copied().unwrap_or(f64::NAN);
        }
        y[r] = acc;
    }
}

/// `spMulDense(S, B)`: S · B (B dense, m×c) → dense n×c.
pub fn sp_mul_dense(s: &Sparse, b: &Tensor) -> R<Tensor> {
    let (bm, c) = size2(b, None)?;
    if bm != s.m {
        return err(t("script.linalg.inner_sizes", &[("a", size_text(s.n, s.m).into()), ("b", size_text(bm, c).into())]));
    }
    let mut out = vec![0.0; s.n * c];
    for j in 0..c {
        let x = &b.data[j * bm..(j + 1) * bm];
        sp_mul_vec(s, x, &mut out[j * s.n..(j + 1) * s.n]);
    }
    Ok(mat(s.n, c, out))
}

/// `spMulSp(A, B)`: sparse × sparse (Gustavson).
pub fn sp_mul_sp(a: &Sparse, b: &Sparse) -> R<Sparse> {
    if a.m != b.n {
        return err(t("script.linalg.inner_sizes", &[("a", size_text(a.n, a.m).into()), ("b", size_text(b.n, b.m).into())]));
    }
    let mut mark: Vec<isize> = vec![-1; b.m];
    let mut acc = vec![0.0; b.m];
    let mut list = vec![0usize; b.m];
    let mut row_ptr = vec![0usize; a.n + 1];
    let (mut col, mut val): (Vec<usize>, Vec<f64>) = (Vec::new(), Vec::new());
    for i in 0..a.n {
        let mut m = 0;
        for k in a.row_ptr[i]..a.row_ptr[i + 1] {
            let (av, r) = (a.val[k], a.col[k]);
            for q in b.row_ptr[r]..b.row_ptr[r + 1] {
                let j = b.col[q];
                if mark[j] != i as isize {
                    mark[j] = i as isize;
                    acc[j] = 0.0;
                    list[m] = j;
                    m += 1;
                }
                acc[j] += av * b.val[q];
            }
        }
        list[..m].sort_unstable();
        for q in 0..m {
            col.push(list[q]);
            val.push(acc[list[q]]);
        }
        row_ptr[i + 1] = col.len();
    }
    Ok(sp(a.n, b.m, row_ptr, col, val))
}

/// `spSub(S, rows, cols)`: S(rows, cols) for 0-based index lists (any order, repeats allowed).
pub fn sp_sub(s: &Sparse, rows: &[usize], cols: &[usize]) -> Sparse {
    let mut cmap: std::collections::HashMap<usize, Vec<usize>> = std::collections::HashMap::new();
    for (j, &c) in cols.iter().enumerate() {
        cmap.entry(c).or_default().push(j);
    }
    let simple = cmap.len() == cols.len();
    let mut cm: Vec<isize> = vec![-1; s.m];
    if simple {
        for (j, &c) in cols.iter().enumerate() {
            cm[c] = j as isize;
        }
    }
    let mut row_ptr = vec![0usize; rows.len() + 1];
    let (mut cc, mut vv): (Vec<usize>, Vec<f64>) = (Vec::new(), Vec::new());
    for (i, &r) in rows.iter().enumerate() {
        let (mut tc, mut tvv): (Vec<usize>, Vec<f64>) = (Vec::new(), Vec::new());
        for k in s.row_ptr[r]..s.row_ptr[r + 1] {
            if simple {
                let j = cm[s.col[k]];
                if j >= 0 {
                    tc.push(j as usize);
                    tvv.push(s.val[k]);
                }
            } else if let Some(l) = cmap.get(&s.col[k]) {
                for &j in l {
                    tc.push(j);
                    tvv.push(s.val[k]);
                }
            }
        }
        let sorted = tc.windows(2).all(|w| w[0] <= w[1]);
        if sorted {
            cc.extend_from_slice(&tc);
            vv.extend_from_slice(&tvv);
        } else {
            let mut ord: Vec<usize> = (0..tc.len()).collect();
            ord.sort_by_key(|&q| tc[q]);
            for q in ord {
                cc.push(tc[q]);
                vv.push(tvv[q]);
            }
        }
        row_ptr[i + 1] = cc.len();
    }
    sp(rows.len(), cols.len(), row_ptr, cc, vv)
}

/// `spDiag(S)`.
pub fn sp_diag(s: &Sparse) -> Vec<f64> {
    let n = s.n.min(s.m);
    let mut d = vec![0.0; n];
    for r in 0..n {
        for k in s.row_ptr[r]..s.row_ptr[r + 1] {
            if s.col[k] == r {
                d[r] = s.val[k];
            }
        }
    }
    d
}

/// `spIsSymmetric(S, rel)`.
pub fn sp_is_symmetric(s: &Sparse, rel: f64) -> bool {
    if s.n != s.m {
        return false;
    }
    let tt = sp_transpose(s);
    let mut mx = 0.0_f64;
    for v in &s.val {
        mx = js::max(mx, v.abs());
    }
    let tol = rel * if mx != 0.0 && !mx.is_nan() { mx } else { 1.0 };
    let Ok(d) = sp_add(s, &tt, 1.0, -1.0) else { return false };
    !d.val.iter().any(|v| v.abs() > tol)
}

/// `checkSparse(S)`: a valid sparse (untrusted input, e.g. from a file).
pub fn check_sparse(s: &Sparse) -> R<()> {
    if s.row_ptr.len() != s.n + 1 || s.row_ptr[0] != 0 {
        return err(t("script.linalg.sparse_bad_rows", &[]));
    }
    if s.col.len() != s.val.len() || s.row_ptr[s.n] != s.col.len() {
        return err(t("script.linalg.sparse_bad_cols", &[]));
    }
    for r in 0..s.n {
        if s.row_ptr[r + 1] < s.row_ptr[r] {
            return err(t("script.linalg.sparse_bad_rows", &[]));
        }
        for k in s.row_ptr[r]..s.row_ptr[r + 1] {
            if k >= s.col.len() || s.col[k] >= s.m || (k > s.row_ptr[r] && s.col[k] <= s.col[k - 1]) {
                return err(t("script.linalg.sparse_cols_sorted", &[]));
            }
        }
    }
    Ok(())
}

// ─────────────────────────────────────────────────────────────── sparse direct: envelope Cholesky after RCM

/// `symGraph(S)`: symmetric adjacency (no diagonal) of a square CSR → (ptr, adj).
pub fn sym_graph(s: &Sparse) -> (Vec<usize>, Vec<usize>) {
    let tt = sp_transpose(s);
    let n = s.n;
    let mut ptr = vec![0usize; n + 1];
    let mut adj: Vec<usize> = Vec::new();
    for r in 0..n {
        let (mut i, mut j) = (s.row_ptr[r], tt.row_ptr[r]);
        let (ie, je) = (s.row_ptr[r + 1], tt.row_ptr[r + 1]);
        let mut cnt = 0;
        while i < ie || j < je {
            let c;
            if j >= je || (i < ie && s.col[i] < tt.col[j]) {
                c = s.col[i];
                i += 1;
            } else if i >= ie || tt.col[j] < s.col[i] {
                c = tt.col[j];
                j += 1;
            } else {
                c = s.col[i];
                i += 1;
                j += 1;
            }
            if c != r {
                adj.push(c);
                cnt += 1;
            }
        }
        ptr[r + 1] = ptr[r] + cnt;
    }
    (ptr, adj)
}

/// `envelopeOf(S, perm)` → (first, tot, work).
pub fn envelope_of(s: &Sparse, perm: &[usize]) -> (Vec<usize>, f64, f64) {
    let n = s.n;
    let mut first: Vec<usize> = (0..n).collect();
    for r in 0..n {
        for k in s.row_ptr[r]..s.row_ptr[r + 1] {
            let (a, b) = (perm[r], perm[s.col[k]]);
            let (hi, lo) = if a > b { (a, b) } else { (b, a) };
            if lo < first[hi] {
                first[hi] = lo;
            }
        }
    }
    let (mut tot, mut work) = (0.0, 0.0);
    for i in 0..n {
        let w = (i - first[i] + 1) as f64;
        tot += w;
        work += w * w / 2.0;
    }
    (first, tot, work)
}

/// Why an envelope factorisation stopped.
#[derive(Debug)]
pub enum EnvErr {
    NotPd(String),
    Other(String),
}

/// `envelopeCholesky(S)`'s answer: `solve(b, x)`.
pub struct EnvChol {
    pub n: usize,
    pub envelope: f64,
    pub ms: f64,
    pub kind: &'static str,
    perm: Vec<usize>,
    first: Vec<usize>,
    start: Vec<usize>,
    l: Vec<f64>,
    y: Vec<f64>,
}

impl EnvChol {
    pub fn solve(&mut self, b: &[f64], x: &mut [f64]) {
        let n = self.n;
        let (first, start, l, y, perm) = (&self.first, &self.start, &self.l, &mut self.y, &self.perm);
        for i in 0..n {
            y[perm[i]] = b[i];
        }
        for i in 0..n {
            let (fi, si) = (first[i], start[i]);
            let mut s = y[i];
            let mut p = si;
            for k in fi..i {
                s -= l[p] * y[k];
                p += 1;
            }
            y[i] = s / l[si + (i - fi)];
        }
        for i in (0..n).rev() {
            let (fi, si) = (first[i], start[i]);
            y[i] /= l[si + (i - fi)];
            let v = y[i];
            let mut p = si;
            for k in fi..i {
                y[k] -= l[p] * v;
                p += 1;
            }
        }
        for i in 0..n {
            x[i] = y[perm[i]];
        }
    }
}

/// `envelopeCholesky(S, {cap, maxWork, check})`: None when it does not fit.
pub fn envelope_cholesky(s: &Sparse, cap: f64, max_work: f64, check: Check) -> Result<Option<EnvChol>, EnvErr> {
    let t0 = Instant::now();
    let n = s.n;
    let (ptr, adj) = sym_graph(s);
    let perm = if n > 1 { kn::rcm(n, &ptr, &adj) } else { vec![0; n] };
    let (first, tot, work) = envelope_of(s, &perm);
    if tot > cap || work > max_work {
        return Ok(None);
    }
    let mut start = vec![0usize; n + 1];
    for i in 0..n {
        start[i + 1] = start[i] + (i - first[i] + 1);
    }
    let mut l = vec![0.0; tot as usize];
    for r in 0..n {
        for k in s.row_ptr[r]..s.row_ptr[r + 1] {
            let (a, b) = (perm[r], perm[s.col[k]]);
            if b > a {
                continue;
            }
            l[start[a] + (b - first[a])] += s.val[k];
        }
    }
    for i in 0..n {
        if i & 1023 == 0 {
            check().map_err(EnvErr::Other)?;
        }
        let (fi, si) = (first[i], start[i]);
        for j in fi..i {
            let (fj, sj) = (first[j], start[j]);
            let k0 = fi.max(fj);
            let mut sacc = l[si + (j - fi)];
            let mut p = si + (k0 - fi);
            let mut q = sj + (k0 - fj);
            for _k in k0..j {
                sacc -= l[p] * l[q];
                p += 1;
                q += 1;
            }
            l[si + (j - fi)] = sacc / l[sj + (j - fj)];
        }
        let mut d = l[si + (i - fi)];
        for p in si..si + (i - fi) {
            d -= l[p] * l[p];
        }
        if !(d > 0.0) {
            return Err(EnvErr::NotPd(t("script.linalg.not_pd", &[])));
        }
        l[si + (i - fi)] = d.sqrt();
    }
    Ok(Some(EnvChol {
        n,
        envelope: tot,
        ms: t0.elapsed().as_secs_f64() * 1000.0,
        kind: "envelope Cholesky (RCM)",
        perm,
        first,
        start,
        l,
        y: vec![0.0; n],
    }))
}

// ─────────────────────────────────────────────────────────────── iterative solvers and preconditioners

fn jacobi_prec(s: &Sparse) -> Prec {
    let inv: Vec<f64> = sp_diag(s).iter().map(|&v| if v != 0.0 { 1.0 / v } else { 1.0 }).collect();
    Prec::new(
        "jacobi",
        Box::new(move |r: &[f64], z: &mut [f64]| {
            for i in 0..r.len() {
                z[i] = r[i] * inv[i];
            }
        }),
    )
}
fn no_prec() -> Prec {
    Prec::new("none", Box::new(|r: &[f64], z: &mut [f64]| z[..r.len()].copy_from_slice(r)))
}

/// `nearNull(n, dpn, coords)`: near-null space for AMG: constants per dof direction, plus rotations when node coordinates are given.
fn near_null(n: usize, dpn: usize, coords: Option<&[f64]>) -> R<Vec<Vec<f64>>> {
    let mut b: Vec<Vec<f64>> = Vec::new();
    for d in 0..dpn {
        let mut v = vec![0.0; n];
        let mut i = d;
        while i < n {
            v[i] = 1.0;
            i += dpn;
        }
        b.push(v);
    }
    if let Some(x) = coords {
        if dpn == 2 || dpn == 3 {
            let nn = n / dpn;
            if x.len() < nn * dpn {
                return err(t("script.linalg.pcg_coords", &[("dpn", dpn.into()), ("nn", nn.into())]));
            }
            let mut c = [0.0; 3];
            for i in 0..nn {
                for a in 0..dpn {
                    c[a] += x[i * dpn + a] / nn as f64;
                }
            }
            if dpn == 2 {
                let mut v = vec![0.0; n];
                for i in 0..nn {
                    v[2 * i] = -(x[2 * i + 1] - c[1]);
                    v[2 * i + 1] = x[2 * i] - c[0];
                }
                b.push(v);
            } else {
                for (a, bb) in [(0usize, 1usize), (1, 2), (2, 0)] {
                    let mut v = vec![0.0; n];
                    for i in 0..nn {
                        v[3 * i + a] = -(x[3 * i + bb] - c[bb]);
                        v[3 * i + bb] = x[3 * i + a] - c[a];
                    }
                    b.push(v);
                }
            }
        }
    }
    Ok(b)
}

/// `makePrec(S, kind, {dofsPerNode, coords})`.
pub fn make_prec(s: &Sparse, kind: &str, dofs_per_node: f64, coords: Option<&[f64]>) -> R<Prec> {
    let kind = if kind == "auto" { if s.n >= AMG_AUTO { "amg" } else { "ic0" } } else { kind };
    match kind {
        "none" => Ok(no_prec()),
        "jacobi" => Ok(jacobi_prec(s)),
        "ic0" => {
            let mut p = kn::ic0(s.n, &s.row_ptr, &s.col, &s.val);
            if p.shift != 0.0 {
                p.kind =
                    format!("ic0 (shift {})", if p.shift == f64::INFINITY { "failed: jacobi".to_string() } else { js::num_str(p.shift) });
            }
            Ok(p)
        }
        "amg" => {
            let r = js::round(dofs_per_node);
            let dpn = if r.is_nan() || r < 1.0 { 1usize } else { r as usize };
            if s.n % dpn != 0 {
                return err(t("script.linalg.pcg_dpn", &[("n", s.n.into()), ("dpn", dpn.into())]));
            }
            let groups: Vec<usize> = (0..=s.n / dpn).map(|g| g * dpn).collect();
            let csr = kn::Csr { n: s.n, ptr: s.row_ptr.clone(), col: s.col.clone(), val: s.val.clone() };
            Ok(kn::build_amg(&csr, &groups, &near_null(s.n, dpn, coords)?))
        }
        other => err(t("script.linalg.unknown_prec", &[("kind", other.into())])),
    }
}

/// `pcgSolve(S, b, opts)`'s answer.
#[derive(Debug, Clone)]
pub struct PcgResult {
    pub x: Vec<f64>,
    pub iterations: usize,
    pub residual: f64,
    pub converged: bool,
    pub prec: String,
    pub setup_ms: f64,
    pub ms: f64,
}

/// What `pcgSolve` is told besides the system.
#[derive(Clone, Debug)]
pub struct PcgOpts {
    pub tol: f64,
    pub maxit: usize,
    pub prec: String,
    pub x0: Option<Vec<f64>>,
    pub dofs_per_node: f64,
    pub coords: Option<Vec<f64>>,
}
impl Default for PcgOpts {
    fn default() -> Self {
        PcgOpts { tol: 1e-8, maxit: 0, prec: "auto".into(), x0: None, dofs_per_node: 1.0, coords: None }
    }
}

/// `pcgSolve(S, b, opts)` with the preconditioner built here by name.
pub fn pcg_solve(s: &Sparse, b: &[f64], o: &PcgOpts, check: Check) -> R<PcgResult> {
    let t0 = Instant::now();
    pcg_square(s, b)?;
    let mut m = make_prec(s, &o.prec, o.dofs_per_node, o.coords.as_deref())?;
    let setup = t0.elapsed().as_secs_f64() * 1000.0;
    let mut r = pcg_run(s, b, o, &mut m, check)?;
    r.setup_ms = setup;
    r.ms = t0.elapsed().as_secs_f64() * 1000.0;
    Ok(r)
}
fn pcg_square(s: &Sparse, b: &[f64]) -> R<()> {
    if s.n != s.m {
        return err(t("script.linalg.pcg_square", &[("size", size_text(s.n, s.m).into())]));
    }
    if b.len() != s.n {
        return err(t("script.linalg.pcg_rhs", &[("b", b.len().into()), ("n", s.n.into())]));
    }
    Ok(())
}
/// `pcgSolve` with a preconditioner already built (as `solve` shares one among the columns).
pub fn pcg_run(s: &Sparse, b: &[f64], o: &PcgOpts, m: &mut Prec, check: Check) -> R<PcgResult> {
    let t0 = Instant::now();
    pcg_square(s, b)?;
    let x0: Option<Vec<f64>> = o.x0.as_ref().map(|v| (0..s.n).map(|i| v.get(i).copied().unwrap_or(f64::NAN)).collect());
    let r = kn::csr_pcg(s.n, &s.row_ptr, &s.col, &s.val, b, x0.as_deref(), o.tol, o.maxit, m, &mut || {
        check()?;
        Ok(false)
    })?;
    Ok(PcgResult {
        x: r.x,
        iterations: r.iterations,
        residual: r.residual,
        converged: r.converged,
        prec: m.kind.clone(),
        setup_ms: 0.0,
        ms: t0.elapsed().as_secs_f64() * 1000.0,
    })
}

/// `ilu0(S)`: ILU(0) of a square CSR with sorted columns.
pub fn ilu0(s: &Sparse) -> R<Prec> {
    let n = s.n;
    let (row_ptr, col) = (s.row_ptr.clone(), s.col.clone());
    let mut lu = s.val.clone();
    let mut diag: Vec<Option<usize>> = vec![None; n];
    for r in 0..n {
        for k in row_ptr[r]..row_ptr[r + 1] {
            if col[k] == r {
                diag[r] = Some(k);
            }
        }
    }
    let mut dg = vec![0usize; n];
    for r in 0..n {
        match diag[r] {
            Some(d) => dg[r] = d,
            None => return err(t("script.linalg.ilu0_diag", &[])),
        }
    }
    let mut pos: Vec<isize> = vec![-1; n];
    for i in 0..n {
        for k in row_ptr[i]..row_ptr[i + 1] {
            pos[col[k]] = k as isize;
        }
        let mut k = row_ptr[i];
        while k < row_ptr[i + 1] && col[k] < i {
            let j = col[k];
            let piv = lu[dg[j]];
            if piv == 0.0 {
                return err(t("script.linalg.ilu0_pivot", &[]));
            }
            lu[k] /= piv;
            let f = lu[k];
            for q in dg[j] + 1..row_ptr[j + 1] {
                let p = pos[col[q]];
                if p >= 0 {
                    lu[p as usize] -= f * lu[q];
                }
            }
            k += 1;
        }
        for k in row_ptr[i]..row_ptr[i + 1] {
            pos[col[k]] = -1;
        }
    }
    Ok(Prec::new(
        "ilu0",
        Box::new(move |r: &[f64], z: &mut [f64]| {
            for i in 0..n {
                let mut s = r[i];
                for k in row_ptr[i]..dg[i] {
                    s -= lu[k] * z[col[k]];
                }
                z[i] = s;
            }
            for i in (0..n).rev() {
                let mut s = z[i];
                for k in dg[i] + 1..row_ptr[i + 1] {
                    s -= lu[k] * z[col[k]];
                }
                z[i] = s / lu[dg[i]];
            }
        }),
    ))
}

/// `bicgstabSolve(S, b, opts)`'s answer.
#[derive(Debug, Clone)]
pub struct BicgResult {
    pub x: Vec<f64>,
    pub iterations: usize,
    pub residual: f64,
    pub converged: bool,
    pub prec: String,
    pub ms: f64,
}

/// `bicgstabSolve(S, b, {tol, maxit, prec, x0})`: right-preconditioned BiCGSTAB (van der Vorst 1992).
pub fn bicgstab_solve(s: &Sparse, b_in: &[f64], tol: f64, maxit: usize, prec: &str, x0: Option<&[f64]>, check: Check) -> R<BicgResult> {
    let n = s.n;
    let t0 = Instant::now();
    let mut m = match prec {
        "ilu0" => ilu0(s)?,
        "jacobi" => jacobi_prec(s),
        _ => no_prec(),
    };
    let b: Vec<f64> = (0..n).map(|i| b_in.get(i).copied().unwrap_or(f64::NAN)).collect();
    let mut x: Vec<f64> = match x0 {
        Some(v) => (0..n).map(|i| v.get(i).copied().unwrap_or(f64::NAN)).collect(),
        None => vec![0.0; n],
    };
    let (mut r, mut rh, mut p, mut v) = (vec![0.0; n], vec![0.0; n], vec![0.0; n], vec![0.0; n]);
    let (mut sv, mut tt, mut ph, mut sh) = (vec![0.0; n], vec![0.0; n], vec![0.0; n], vec![0.0; n]);
    let dot = |a: &[f64], c: &[f64]| {
        let mut q = 0.0;
        for i in 0..n {
            q += a[i] * c[i];
        }
        q
    };
    sp_mul_vec(s, &x, &mut r);
    for i in 0..n {
        r[i] = b[i] - r[i];
    }
    rh.copy_from_slice(&r);
    let bn0 = dot(&b, &b).sqrt();
    let bn = if bn0 != 0.0 { bn0 } else { 1.0 };
    let (mut rho, mut alpha, mut omega) = (1.0_f64, 1.0_f64, 1.0_f64);
    let mut it = 0usize;
    let mut res = dot(&r, &r).sqrt() / bn;
    let cap = if maxit != 0 { maxit } else { 1000usize.max(2 * n) };
    while it < cap && res >= tol {
        if it & 31 == 0 {
            check()?;
        }
        let rho1 = dot(&rh, &r);
        if rho1 == 0.0 {
            break;
        }
        let beta = (rho1 / rho) * (alpha / omega);
        rho = rho1;
        for i in 0..n {
            p[i] = r[i] + beta * (p[i] - omega * v[i]);
        }
        m.apply(&p, &mut ph);
        sp_mul_vec(s, &ph, &mut v);
        alpha = rho / dot(&rh, &v);
        for i in 0..n {
            sv[i] = r[i] - alpha * v[i];
        }
        if dot(&sv, &sv).sqrt() / bn < tol {
            for i in 0..n {
                x[i] += alpha * ph[i];
            }
            res = dot(&sv, &sv).sqrt() / bn;
            it += 1;
            break;
        }
        m.apply(&sv, &mut sh);
        sp_mul_vec(s, &sh, &mut tt);
        omega = dot(&tt, &sv) / dot(&tt, &tt);
        for i in 0..n {
            x[i] += alpha * ph[i] + omega * sh[i];
            r[i] = sv[i] - omega * tt[i];
        }
        res = dot(&r, &r).sqrt() / bn;
        if omega == 0.0 {
            // the JS breaks here, before the loop's increment
            break;
        }
        it += 1;
    }
    Ok(BicgResult { x, iterations: it, residual: res, converged: res < tol, prec: m.kind.clone(), ms: t0.elapsed().as_secs_f64() * 1000.0 })
}

// ─────────────────────────────────────────────────────────────── dense kernels (column-major)

/// `matmul(A, B)`.
pub fn matmul(a: &Tensor, b: &Tensor) -> R<Tensor> {
    let (n, k) = size2(a, None)?;
    let (k2, m) = size2(b, None)?;
    if k != k2 {
        return err(t("script.linalg.inner_sizes", &[("a", size_text(n, k).into()), ("b", size_text(k2, m).into())]));
    }
    let mut c = vec![0.0; n * m];
    for j in 0..m {
        let cj = j * n;
        for p in 0..k {
            let bv = b.data[p + j * k];
            if bv == 0.0 {
                continue;
            }
            let ap = p * n;
            for i in 0..n {
                c[cj + i] += a.data[ap + i] * bv;
            }
        }
    }
    Ok(mat(n, m, c))
}

/// `transposeD(A)`.
pub fn transpose_d(a: &Tensor) -> R<Tensor> {
    let (n, m) = size2(a, None)?;
    let mut d = vec![0.0; n * m];
    for j in 0..m {
        for i in 0..n {
            d[j + i * m] = a.data[i + j * n];
        }
    }
    Ok(mat(m, n, d))
}

/// What `luFactor` answers.
pub struct Lu {
    pub n: usize,
    pub lu: Vec<f64>,
    pub piv: Vec<usize>,
    pub sign: f64,
    pub singular: bool,
}

/// `luFactor(A)`: LU with partial pivoting.
pub fn lu_factor(a0: &Tensor) -> R<Lu> {
    let (n, m) = size2(a0, None)?;
    if n != m {
        return err(t("script.linalg.square", &[("size", size_text(n, m).into())]));
    }
    let mut a = a0.data.clone();
    let mut piv: Vec<usize> = (0..n).collect();
    let (mut sign, mut singular) = (1.0, false);
    let mut scale = 0.0_f64;
    for v in &a {
        scale = js::max(scale, v.abs());
    }
    for c in 0..n {
        let mut p = c;
        let mut best = a[c + c * n].abs();
        for r in c + 1..n {
            let v = a[r + c * n].abs();
            if v > best {
                best = v;
                p = r;
            }
        }
        if best <= 1e-15 * scale || best == 0.0 {
            singular = true;
            continue;
        }
        if p != c {
            for k in 0..n {
                a.swap(c + k * n, p + k * n);
            }
            piv.swap(c, p);
            sign = -sign;
        }
        let d = a[c + c * n];
        for r in c + 1..n {
            a[r + c * n] /= d;
        }
        for k in c + 1..n {
            let f = a[c + k * n];
            if f == 0.0 {
                continue;
            }
            let (ck, cc) = (k * n, c * n);
            for r in c + 1..n {
                a[r + ck] -= a[r + cc] * f;
            }
        }
    }
    Ok(Lu { n, lu: a, piv, sign, singular })
}

fn lu_solve_into(f: &Lu, b: &Tensor) -> R<Tensor> {
    let n = f.n;
    let (_, m) = size2(b, None)?;
    let mut xx = vec![0.0; n * m];
    for j in 0..m {
        let x = &mut xx[j * n..(j + 1) * n];
        let bb = &b.data[j * n..(j + 1) * n];
        for i in 0..n {
            x[i] = bb[f.piv[i]];
        }
        for c in 0..n {
            let v = x[c];
            if v != 0.0 && !v.is_nan() {
                for r in c + 1..n {
                    x[r] -= f.lu[r + c * n] * v;
                }
            }
        }
        for c in (0..n).rev() {
            x[c] /= f.lu[c + c * n];
            let v = x[c];
            if v != 0.0 && !v.is_nan() {
                for r in 0..c {
                    x[r] -= f.lu[r + c * n] * v;
                }
            }
        }
    }
    Ok(mat(n, m, xx))
}

/// `cholFactor(A)`: A = Rᵀ R (upper R), or None when not positive definite.
pub fn chol_factor(a: &Tensor) -> R<Option<Tensor>> {
    let (n, m) = size2(a, None)?;
    if n != m {
        return err(t("script.linalg.square", &[("size", size_text(n, m).into())]));
    }
    let ad = &a.data;
    let mut r = vec![0.0; n * n];
    for j in 0..n {
        let mut d = ad[j + j * n];
        for k in 0..j {
            d -= r[k + j * n] * r[k + j * n];
        }
        if !(d > 0.0) {
            return Ok(None);
        }
        let rjj = d.sqrt();
        r[j + j * n] = rjj;
        for i in j + 1..n {
            let mut s = ad[j + i * n];
            for k in 0..j {
                s -= r[k + j * n] * r[k + i * n];
            }
            r[j + i * n] = s / rjj;
        }
    }
    Ok(Some(mat(n, n, r)))
}

/// `isSymD(A, rel)`.
pub fn is_sym_d(a: &Tensor, rel: f64) -> R<bool> {
    let (n, m) = size2(a, None)?;
    if n != m {
        return Ok(false);
    }
    let mut mx = 0.0_f64;
    for v in &a.data {
        mx = js::max(mx, v.abs());
    }
    let sc = if mx != 0.0 && !mx.is_nan() { mx } else { 1.0 };
    for j in 0..n {
        for i in j + 1..n {
            if (a.data[i + j * n] - a.data[j + i * n]).abs() > rel * sc {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

fn chol_solve(r: &Tensor, b: &Tensor) -> R<Tensor> {
    let n = r.shape[0];
    let (_, m) = size2(b, None)?;
    let mut xx = b.data.clone();
    let rd = &r.data;
    for j in 0..m {
        let x = &mut xx[j * n..(j + 1) * n];
        for i in 0..n {
            let mut s = x[i];
            for k in 0..i {
                s -= rd[k + i * n] * x[k];
            }
            x[i] = s / rd[i + i * n];
        }
        for i in (0..n).rev() {
            let mut s = x[i];
            for k in i + 1..n {
                s -= rd[i + k * n] * x[k];
            }
            x[i] = s / rd[i + i * n];
        }
    }
    Ok(mat(n, m, xx))
}

/// `qrFactor(A, econ)`: Householder QR → (Q, R).
pub fn qr_factor(a0: &Tensor, econ: bool) -> R<(Tensor, Tensor)> {
    let (n, m) = size2(a0, None)?;
    let mut a = a0.data.clone();
    let k = n.min(m);
    let mut vs: Vec<Vec<f64>> = Vec::new();
    let mut betas: Vec<f64> = Vec::new();
    for c in 0..k {
        let mut nrm = 0.0;
        for r in c..n {
            nrm += a[r + c * n].powi(2);
        }
        nrm = nrm.sqrt();
        let mut v = vec![0.0; n - c];
        if nrm == 0.0 {
            vs.push(v);
            betas.push(0.0);
            continue;
        }
        let alpha = if a[c + c * n] > 0.0 { -nrm } else { nrm };
        for r in c..n {
            v[r - c] = a[r + c * n];
        }
        v[0] -= alpha;
        let mut vv = 0.0;
        for x in &v {
            vv += x * x;
        }
        let beta = if vv != 0.0 { 2.0 / vv } else { 0.0 };
        for j in c..m {
            let mut s = 0.0;
            for r in c..n {
                s += v[r - c] * a[r + j * n];
            }
            s *= beta;
            for r in c..n {
                a[r + j * n] -= s * v[r - c];
            }
        }
        vs.push(v);
        betas.push(beta);
    }
    let qc = if econ { k } else { n };
    let mut q = vec![0.0; n * qc];
    for i in 0..qc {
        q[i + i * n] = 1.0;
    }
    for c in (0..k).rev() {
        let (v, beta) = (&vs[c], betas[c]);
        if beta == 0.0 {
            continue;
        }
        for j in 0..qc {
            let mut s = 0.0;
            for r in c..n {
                s += v[r - c] * q[r + j * n];
            }
            s *= beta;
            for r in c..n {
                q[r + j * n] -= s * v[r - c];
            }
        }
    }
    let rr = if econ { k } else { n };
    let mut rm = vec![0.0; rr * m];
    for j in 0..m {
        if rr == 0 {
            break;
        }
        for i in 0..=j.min(rr - 1) {
            rm[i + j * rr] = a[i + j * n];
        }
    }
    Ok((mat(n, qc, q), mat(rr, m, rm)))
}

/// A typed array read: out of range gives NaN (`undefined` in arithmetic).
fn rd(v: &[f64], i: usize) -> f64 {
    v.get(i).copied().unwrap_or(f64::NAN)
}
/// A typed array write: out of range is ignored.
fn wr(v: &mut [f64], i: usize, x: f64) {
    if let Some(s) = v.get_mut(i) {
        *s = x;
    }
}

/// `symEigen(A, wantV)`: symmetric eigen-decomposition (tred2 + tql2) → (d ascending, V column-major n×n).
pub fn sym_eigen(a: &Tensor, want_v: bool) -> R<(Vec<f64>, Vec<f64>)> {
    let (n, m) = size2(a, None)?;
    if n != m {
        return err(t("script.linalg.eig_square", &[("size", size_text(n, m).into())]));
    }
    let mut vv = a.data.clone();
    let mut d = vec![0.0; n];
    let mut e = vec![0.0; n];
    macro_rules! v {
        ($i:expr, $j:expr) => {
            vv[($i) + ($j) * n]
        };
    }
    for j in 0..n {
        d[j] = v!(n - 1, j);
    }
    for i in (1..n).rev() {
        let mut scale = 0.0;
        let mut h = 0.0;
        for k in 0..i {
            scale += d[k].abs();
        }
        if scale == 0.0 {
            e[i] = d[i - 1];
            for j in 0..i {
                d[j] = v!(i - 1, j);
                v!(i, j) = 0.0;
                v!(j, i) = 0.0;
            }
        } else {
            for k in 0..i {
                d[k] /= scale;
                h += d[k] * d[k];
            }
            let mut f = d[i - 1];
            let mut g = h.sqrt();
            if f > 0.0 {
                g = -g;
            }
            e[i] = scale * g;
            h -= f * g;
            d[i - 1] = f - g;
            for j in 0..i {
                e[j] = 0.0;
            }
            for j in 0..i {
                f = d[j];
                v!(j, i) = f;
                g = e[j] + v!(j, j) * f;
                for k in j + 1..i {
                    g += v!(k, j) * d[k];
                    e[k] += v!(k, j) * f;
                }
                e[j] = g;
            }
            f = 0.0;
            for j in 0..i {
                e[j] /= h;
                f += e[j] * d[j];
            }
            let hh = f / (h + h);
            for j in 0..i {
                e[j] -= hh * d[j];
            }
            for j in 0..i {
                f = d[j];
                g = e[j];
                for k in j..i {
                    v!(k, j) -= f * e[k] + g * d[k];
                }
                d[j] = v!(i - 1, j);
                v!(i, j) = 0.0;
            }
        }
        d[i] = h;
    }
    for i in 0..n.saturating_sub(1) {
        v!(n - 1, i) = v!(i, i);
        v!(i, i) = 1.0;
        let h = d[i + 1];
        if h != 0.0 {
            for k in 0..=i {
                d[k] = v!(k, i + 1) / h;
            }
            for j in 0..=i {
                let mut g = 0.0;
                for k in 0..=i {
                    g += v!(k, i + 1) * v!(k, j);
                }
                for k in 0..=i {
                    v!(k, j) -= g * d[k];
                }
            }
        }
        for k in 0..=i {
            v!(k, i + 1) = 0.0;
        }
    }
    for j in 0..n {
        d[j] = v!(n - 1, j);
        v!(n - 1, j) = 0.0;
    }
    if n > 0 {
        v!(n - 1, n - 1) = 1.0;
        e[0] = 0.0;
    }
    // tql2
    for i in 1..n {
        e[i - 1] = e[i];
    }
    if n > 0 {
        e[n - 1] = 0.0;
    }
    let mut f = 0.0;
    let mut tst1 = 0.0_f64;
    let eps = 2.0_f64.powi(-52);
    for l in 0..n {
        tst1 = js::max(tst1, d[l].abs() + e[l].abs());
        let mut m2 = l;
        while m2 < n {
            if e[m2].abs() <= eps * tst1 {
                break;
            }
            m2 += 1;
        }
        if m2 > l {
            let mut iter = 0;
            loop {
                iter += 1;
                if iter > 60 {
                    return err(t("script.linalg.eig_noconv", &[]));
                }
                let mut g = d[l];
                let mut p = (rd(&d, l + 1) - g) / (2.0 * e[l]);
                let mut r = js::hypot2(p, 1.0);
                if p < 0.0 {
                    r = -r;
                }
                d[l] = e[l] / (p + r);
                wr(&mut d, l + 1, e[l] * (p + r));
                let dl1 = rd(&d, l + 1);
                let mut h = g - d[l];
                for i in l + 2..n {
                    d[i] -= h;
                }
                f += h;
                p = rd(&d, m2);
                let mut c = 1.0;
                let mut c2 = c;
                let mut c3 = c;
                let el1 = rd(&e, l + 1);
                let mut s = 0.0;
                let mut s2 = 0.0;
                let mut i = m2 as isize - 1;
                while i >= l as isize {
                    let iu = i as usize;
                    c3 = c2;
                    c2 = c;
                    s2 = s;
                    g = c * e[iu];
                    h = c * p;
                    r = js::hypot2(p, e[iu]);
                    wr(&mut e, iu + 1, s * r);
                    s = e[iu] / r;
                    c = p / r;
                    p = c * d[iu] - s * g;
                    let nd = h + s * (c * g + s * d[iu]);
                    wr(&mut d, iu + 1, nd);
                    if want_v {
                        for k in 0..n {
                            // column iu + 1 is past the end when a NaN kept the search from stopping: a typed array reads NaN there
                            h = rd(&vv, k + (iu + 1) * n);
                            let vi = v!(k, iu);
                            wr(&mut vv, k + (iu + 1) * n, s * vi + c * h);
                            v!(k, iu) = c * vi - s * h;
                        }
                    }
                    i -= 1;
                }
                p = -s * s2 * c3 * el1 * e[l] / dl1;
                e[l] = s * p;
                d[l] = c * p;
                if !(e[l].abs() > eps * tst1) {
                    break;
                }
            }
        }
        d[l] += f;
        e[l] = 0.0;
    }
    // sort ascending (stable, as a comparator d[a] − d[b] gives)
    let mut ord: Vec<usize> = Vec::with_capacity(n);
    for i in 0..n {
        let mut pos = ord.len();
        while pos > 0 {
            let diff = d[ord[pos - 1]] - d[i];
            if diff > 0.0 {
                pos -= 1;
            } else {
                break;
            }
        }
        ord.insert(pos, i);
    }
    let ds: Vec<f64> = ord.iter().map(|&i| d[i]).collect();
    let mut vs = vec![0.0; n * n];
    for (j, &i) in ord.iter().enumerate() {
        vs[j * n..(j + 1) * n].copy_from_slice(&vv[i * n..(i + 1) * n]);
    }
    Ok((ds, vs))
}

/// `symGenEigen(K, M)`: generalized symmetric-definite K v = λ M v (dense) → (d, V) with Vᵀ M V = I.
pub fn sym_gen_eigen(k: &Tensor, mm: &Tensor) -> R<(Vec<f64>, Vec<f64>)> {
    let Some(rt) = chol_factor(mm)? else { return err(t("script.linalg.eig_second_spd", &[])) };
    let n = k.shape[0];
    let r = &rt.data;
    let mut y = k.data.clone();
    for j in 0..n {
        for i in 0..n {
            let mut s = y[i + j * n];
            for kk in 0..i {
                s -= r[kk + i * n] * y[kk + j * n];
            }
            y[i + j * n] = s / r[i + i * n];
        }
    }
    let mut c = vec![0.0; n * n];
    for j in 0..n {
        for i in 0..n {
            c[j + i * n] = y[i + j * n];
        }
    }
    for j in 0..n {
        for i in 0..n {
            let mut s = c[i + j * n];
            for kk in 0..i {
                s -= r[kk + i * n] * c[kk + j * n];
            }
            c[i + j * n] = s / r[i + i * n];
        }
    }
    for j in 0..n {
        for i in j + 1..n {
            let mv = (c[i + j * n] + c[j + i * n]) / 2.0;
            c[i + j * n] = mv;
            c[j + i * n] = mv;
        }
    }
    let (d, mut vm) = sym_eigen(&mat(n, n, c), true)?;
    for j in 0..n {
        for i in (0..n).rev() {
            let mut s = vm[i + j * n];
            for kk in i + 1..n {
                s -= r[i + kk * n] * vm[kk + j * n];
            }
            vm[i + j * n] = s / r[i + i * n];
        }
    }
    Ok((d, vm))
}

// ─────────────────────────────────────────────────────────────── solve dispatch

/// What `solve` answers: X, the method used and the info fields.
pub struct Solved {
    pub x: Tensor,
    pub method: String,
    pub info: Vec<(String, CsVal)>,
}

/// What `solve` is told.
#[derive(Clone, Debug)]
pub struct SolveOpts {
    pub tol: f64,
    pub prec: String,
}
impl Default for SolveOpts {
    fn default() -> Self {
        SolveOpts { tol: 1e-10, prec: "auto".into() }
    }
}
impl SolveOpts {
    /// From a script's options (`tol`, `prec`).
    pub fn from_opts(o: &Opts) -> SolveOpts {
        SolveOpts { tol: o.num("tol", 1e-10), prec: o.str_of("prec").unwrap_or_else(|| "auto".into()) }
    }
}

fn plain(x: Tensor, method: &str) -> Solved {
    Solved { x, method: method.to_string(), info: Vec::new() }
}

/// `solve(A, B, opts)`: A \ B for dense or sparse A.
pub fn solve(a: &CsVal, b: &CsVal, o: &SolveOpts, check: Check) -> R<Solved> {
    let bt = as_tensor(b, Some(&t("script.linalg.what.rhs", &[])))?;
    let (bn, bm) = size2(&bt, None)?;
    if let CsVal::Sparse(s) = a {
        if s.n != s.m {
            return err(t("script.linalg.solve_square", &[("size", size_text(s.n, s.m).into())]));
        }
        if bn != s.n {
            return err(t("script.linalg.solve_rhs", &[("b", bn.into()), ("n", s.n.into())]));
        }
        let sym = sp_is_symmetric(s, 1e-10);
        if s.n <= 200 {
            return solve_dense(&to_dense(s), &bt, bn, bm);
        }
        if sym {
            match envelope_cholesky(s, ENVELOPE_CAP, ENVELOPE_WORK, &mut *check) {
                Ok(Some(mut f)) => {
                    let mut x = vec![0.0; bn * bm];
                    for j in 0..bm {
                        f.solve(&bt.data[j * bn..(j + 1) * bn], &mut x[j * bn..(j + 1) * bn]);
                    }
                    let info = vec![("envelope".to_string(), CsVal::Num(f.envelope)), ("ms".to_string(), CsVal::Num(f.ms))];
                    return Ok(Solved { x: mat(bn, bm, x), method: f.kind.to_string(), info });
                }
                Ok(None) => {
                    let mut m = make_prec(s, &o.prec, 1.0, None)?;
                    let mut x = vec![0.0; bn * bm];
                    let mut its: Vec<f64> = Vec::new();
                    for j in 0..bm {
                        let po = PcgOpts { tol: o.tol, ..PcgOpts::default() };
                        let r = pcg_run(s, &bt.data[j * bn..(j + 1) * bn], &po, &mut m, &mut *check)?;
                        if !r.converged {
                            return err(t(
                                "script.linalg.solve_pcg",
                                &[("res", to_exponential(r.residual, 2).into()), ("its", r.iterations.into())],
                            ));
                        }
                        x[j * bn..(j + 1) * bn].copy_from_slice(&r.x);
                        its.push(r.iterations as f64);
                    }
                    let info = vec![("iterations".to_string(), CsVal::Tensor(tensor(&[1, its.len()], its)))];
                    return Ok(Solved { x: mat(bn, bm, x), method: format!("pcg + {}", m.kind), info });
                }
                Err(EnvErr::NotPd(_)) => {}
                Err(EnvErr::Other(e)) => return err(e),
            }
        }
        if s.n <= DENSE_MAX {
            return solve_dense(&to_dense(s), &bt, bn, bm);
        }
        let mut x = vec![0.0; bn * bm];
        for j in 0..bm {
            let r = bicgstab_solve(s, &bt.data[j * bn..(j + 1) * bn], o.tol, 0, "ilu0", None, &mut *check)?;
            if !r.converged {
                return err(t("script.linalg.solve_bicg", &[("res", to_exponential(r.residual, 2).into())]));
            }
            x[j * bn..(j + 1) * bn].copy_from_slice(&r.x);
        }
        return Ok(Solved { x: mat(bn, bm, x), method: "bicgstab + ilu0".into(), info: Vec::new() });
    }
    let at = as_tensor(a, Some(&what_matrix()))?;
    solve_dense(&at, &bt, bn, bm)
}

fn solve_dense(a: &Tensor, b: &Tensor, bn: usize, bm: usize) -> R<Solved> {
    let (n, m) = size2(a, None)?;
    if n == 1 && m == 1 {
        return Ok(plain(mat(bn, bm, b.data.iter().map(|v| v / a.data[0]).collect()), "scalar"));
    }
    if bn != n {
        return err(t("script.linalg.solve_rhs", &[("b", bn.into()), ("n", n.into())]));
    }
    if n != m {
        if n < m {
            return err(t("script.linalg.solve_under", &[]));
        }
        let (q, r) = qr_factor(a, true)?;
        let qtb = matmul(&transpose_d(&q)?, b)?;
        let mut x = vec![0.0; m * bm];
        for j in 0..bm {
            for i in (0..m).rev() {
                let mut s = qtb.data[i + j * m];
                for k in i + 1..m {
                    s -= r.data[i + k * m] * x[k + j * m];
                }
                let d = r.data[i + i * m];
                if d.abs() < 1e-14 {
                    return err(t("script.linalg.solve_rank", &[]));
                }
                x[i + j * m] = s / d;
            }
        }
        return Ok(plain(mat(m, bm, x), "least squares (QR)"));
    }
    if is_sym_d(a, 1e-12)? {
        if let Some(r) = chol_factor(a)? {
            return Ok(plain(chol_solve(&r, b)?, "Cholesky"));
        }
    }
    let f = lu_factor(a)?;
    if f.singular {
        return err(t("script.linalg.solve_singular", &[]));
    }
    Ok(plain(lu_solve_into(&f, b)?, "LU"))
}

// ─────────────────────────────────────────────────────────────── eigs

/// What `eigsSolve` answers.
pub struct Eigs {
    pub d: Vec<f64>,
    pub v: Vec<f64>,
    pub iterations: usize,
    pub method: String,
}

fn speye_s(n: usize) -> Sparse {
    sp(n, n, (0..=n).collect(), (0..n).collect(), vec![1.0; n])
}

fn dim_of(v: &CsVal) -> R<usize> {
    Ok(match v {
        CsVal::Sparse(s) => s.n,
        o => size2(&as_tensor(o, None)?, None)?.0,
    })
}
fn dense_of(v: &CsVal) -> R<Tensor> {
    match v {
        CsVal::Sparse(s) => Ok(to_dense(s)),
        o => as_tensor(o, None),
    }
}
fn sparse_of(v: &CsVal) -> R<Sparse> {
    match v {
        CsVal::Sparse(s) => Ok(s.clone()),
        o => from_dense(&as_tensor(o, None)?, 0.0),
    }
}

/// `eigsSolve(K, M, k, {sigma, tol, maxit})`: the k smallest of K v = λ M v (symmetric, M SPD).
pub fn eigs_solve(kk: &CsVal, mm: Option<&CsVal>, k: f64, sigma: f64, tol: f64, maxit: f64, check: Check) -> R<Eigs> {
    let n = dim_of(kk)?;
    if !js::is_integer(k) || k < 1.0 || k > n as f64 {
        return err(t("script.linalg.eigs_k", &[("n", n.into())]));
    }
    let k = k as usize;
    if let Some(m) = mm {
        if dim_of(m)? != n {
            return err(t("script.linalg.eigs_size", &[]));
        }
    }
    if n <= DENSE_EIG {
        let kd = dense_of(kk)?;
        let (d, v) = match mm {
            Some(m) => sym_gen_eigen(&kd, &dense_of(m)?)?,
            None => sym_eigen(&kd, true)?,
        };
        return Ok(Eigs { d: d[..k].to_vec(), v: v[..n * k].to_vec(), iterations: 0, method: "dense".into() });
    }
    let ks = sparse_of(kk)?;
    let ms: Option<Sparse> = match mm {
        Some(m) => Some(sparse_of(m)?),
        None => None,
    };
    let shifted = if sigma != 0.0 && !sigma.is_nan() {
        let base = ms.clone().unwrap_or_else(|| speye_s(n));
        sp_add(&ks, &base, 1.0, -sigma)?
    } else {
        ks
    };
    let env = match envelope_cholesky(&shifted, ENVELOPE_CAP, ENVELOPE_WORK, &mut *check) {
        Ok(f) => f,
        Err(EnvErr::NotPd(e) | EnvErr::Other(e)) => return err(e),
    };
    let mut solver_env = env;
    let mut solver_prec: Option<Prec> = if solver_env.is_none() { Some(make_prec(&shifted, "auto", 1.0, None)?) } else { None };
    let p = n.min((2 * k).max(k + 8));
    let mut x = vec![0.0; n * p];
    let mut sd = 12345.0_f64;
    for v in x.iter_mut() {
        sd = (sd * 16807.0) % 2147483647.0;
        *v = sd / 2147483647.0 - 0.5;
    }
    let mut lam = vec![f64::INFINITY; k];
    let mut it = 0usize;
    let mut y = vec![0.0; n * p];
    let mut tw = vec![0.0; n];
    let mut u = vec![0.0; n];
    let maxit_n = if maxit.is_nan() { 0 } else { maxit.max(0.0) as usize };
    while it < maxit_n {
        check()?;
        for j in 0..p {
            match &ms {
                Some(m) => sp_mul_vec(m, &x[j * n..(j + 1) * n], &mut tw),
                None => tw.copy_from_slice(&x[j * n..(j + 1) * n]),
            }
            let yj = &mut y[j * n..(j + 1) * n];
            if let Some(f) = solver_env.as_mut() {
                f.solve(&tw, yj);
            } else if let Some(pr) = solver_prec.as_mut() {
                let po = PcgOpts { tol: 1e-12, ..PcgOpts::default() };
                let r = pcg_run(&shifted, &tw, &po, pr, &mut *check)?;
                yj.copy_from_slice(&r.x);
            }
        }
        let mut kr = vec![0.0; p * p];
        let mut mr = vec![0.0; p * p];
        let mut ky = vec![0.0; n * p];
        let mut my = vec![0.0; n * p];
        for j in 0..p {
            sp_mul_vec(&shifted, &y[j * n..(j + 1) * n], &mut u);
            ky[j * n..(j + 1) * n].copy_from_slice(&u);
            match &ms {
                Some(m) => sp_mul_vec(m, &y[j * n..(j + 1) * n], &mut u),
                None => u.copy_from_slice(&y[j * n..(j + 1) * n]),
            }
            my[j * n..(j + 1) * n].copy_from_slice(&u);
        }
        for a in 0..p {
            for b in a..p {
                let (mut s1, mut s2) = (0.0, 0.0);
                for i in 0..n {
                    let ya = y[a * n + i];
                    s1 += ya * ky[b * n + i];
                    s2 += ya * my[b * n + i];
                }
                kr[a + b * p] = s1;
                kr[b + a * p] = s1;
                mr[a + b * p] = s2;
                mr[b + a * p] = s2;
            }
        }
        let (d, q) = sym_gen_eigen(&mat(p, p, kr), &mat(p, p, mr))?;
        x = vec![0.0; n * p];
        for j in 0..p {
            for a in 0..p {
                let qq = q[a + j * p];
                if qq != 0.0 {
                    for i in 0..n {
                        x[j * n + i] += y[a * n + i] * qq;
                    }
                }
            }
        }
        let mut done = true;
        for j in 0..k {
            if !((d[j] - lam[j]).abs() <= tol * js::max(1e-300, d[j].abs())) {
                done = false;
            }
            lam[j] = d[j];
        }
        if done {
            break;
        }
        it += 1;
    }
    let method = if solver_env.is_some() { "subspace iteration (envelope Cholesky)" } else { "subspace iteration (pcg)" };
    Ok(Eigs { d: lam.iter().map(|v| v + sigma).collect(), v: x[..n * k].to_vec(), iterations: it + 1, method: method.into() })
}

// ─────────────────────────────────────────────────────────────── assembly of equal-size element matrices

/// `assembleElements(edof, Ke, w, n)`: K = Σ_e w_e · P_eᵀ Ke(e) P_e → sparse n × n.
pub fn assemble_elements(edof: &Tensor, ke: &Tensor, w: Option<&[f64]>, n0: f64, check: Check) -> R<Sparse> {
    let (ne, nd) = size2(edof, Some("edof"))?;
    let per = ke.shape.len() == 3 && ke.shape[2] > 1;
    if ke.shape.first() != Some(&nd) || ke.shape.get(1) != Some(&nd) || (per && ke.shape[2] != ne) {
        let sz = format!("{nd}×{nd}{}", if per { format!("×{ne}") } else { String::new() });
        return err(t("script.linalg.assemble_ke", &[("size", sz.into()), ("nd", nd.into())]));
    }
    if let Some(w) = w {
        if w.len() != ne {
            return err(t("script.linalg.assemble_w", &[("w", w.len().into()), ("ne", ne.into())]));
        }
    }
    let mut e = vec![0usize; ne * nd];
    let mut mx = 0.0_f64;
    for el in 0..ne {
        for a in 0..nd {
            let v = rd(&edof.data, el + a * ne);
            if !js::is_integer(v) || v < 1.0 {
                return err(t("script.linalg.assemble_dof", &[("dof", v.into()), ("e", (el + 1).into())]));
            }
            e[el * nd + a] = v as usize - 1;
            if v > mx {
                mx = v;
            }
        }
    }
    let n_f = if n0 != 0.0 && !n0.is_nan() { n0 } else { mx };
    if mx > n_f {
        return err(t("script.linalg.assemble_past", &[("dof", mx.into()), ("n", n_f.into())]));
    }
    let n = n_f as usize;
    let mut cnt = vec![0usize; n + 1];
    for &x in &e {
        cnt[x + 1] += 1;
    }
    for i in 0..n {
        cnt[i + 1] += cnt[i];
    }
    let mut el_of = vec![0usize; e.len()];
    let mut fill = cnt[..n].to_vec();
    for el in 0..ne {
        for a in 0..nd {
            let d = e[el * nd + a];
            el_of[fill[d]] = el;
            fill[d] += 1;
        }
    }
    let mut mark: Vec<isize> = vec![-1; n];
    let mut row_ptr = vec![0usize; n + 1];
    let mut rows: Vec<Vec<usize>> = Vec::with_capacity(n);
    let mut nnz = 0;
    for r in 0..n {
        let mut l: Vec<usize> = Vec::new();
        for q in cnt[r]..cnt[r + 1] {
            let el = el_of[q];
            for b in 0..nd {
                let c = e[el * nd + b];
                if mark[c] != r as isize {
                    mark[c] = r as isize;
                    l.push(c);
                }
            }
        }
        l.sort_unstable();
        nnz += l.len();
        row_ptr[r + 1] = nnz;
        rows.push(l);
        if r & 4095 == 0 {
            check()?;
        }
    }
    let mut col = vec![0usize; nnz];
    for r in 0..n {
        col[row_ptr[r]..row_ptr[r] + rows[r].len()].copy_from_slice(&rows[r]);
    }
    let mut val = vec![0.0; nnz];
    let kd = &ke.data;
    let find = |r: usize, c: usize| -> Option<usize> {
        let (mut lo, mut hi) = (row_ptr[r] as isize, row_ptr[r + 1] as isize - 1);
        while lo <= hi {
            let m = ((lo + hi) >> 1) as usize;
            let v = col[m];
            if v == c {
                return Some(m);
            }
            if v < c {
                lo = m as isize + 1;
            } else {
                hi = m as isize - 1;
            }
        }
        None
    };
    let mut loc = vec![None; nd * nd];
    for el in 0..ne {
        if el & 4095 == 0 {
            check()?;
        }
        let s = w.map_or(1.0, |w| w[el]);
        if s == 0.0 {
            continue;
        }
        let off = if per { el * nd * nd } else { 0 };
        for a in 0..nd {
            for b in 0..nd {
                loc[a * nd + b] = find(e[el * nd + a], e[el * nd + b]);
            }
        }
        for b in 0..nd {
            for a in 0..nd {
                if let Some(p) = loc[a * nd + b] {
                    val[p] += s * rd(kd, off + a + b * nd);
                }
            }
        }
    }
    Ok(sp(n, n, row_ptr, col, val))
}

// ─────────────────────────────────────────────────────────────── builtins

fn arg(args: &[CsVal], i: usize) -> Option<&CsVal> {
    args.get(i)
}
fn info_struct(items: Vec<(&str, Option<CsVal>)>) -> CsVal {
    CsVal::Struct(
        items
            .into_iter()
            .filter_map(|(k, v)| v.map(|v| (k.to_string(), v)))
            .map(|(k, v)| match v {
                CsVal::Tensor(x) => (k, CsVal::Tensor(x)),
                o => (k, o),
            })
            .collect(),
    )
}
fn out_or_one(nargout: usize, list: Vec<CsVal>) -> Vec<CsVal> {
    let k = nout(nargout);
    if k <= 1 { list.into_iter().take(1).collect() } else { list.into_iter().take(k.max(1)).collect() }
}
fn is_scalar_like(v: &CsVal) -> bool {
    matches!(v, CsVal::Num(_) | CsVal::Bool(_)) || matches!(v, CsVal::Tensor(x) if x.data.len() == 1)
}

/// `bi_mtimes([A, B])`.
pub fn bi_mtimes(args: &[CsVal]) -> R<CsVal> {
    let (a, b) = (arg(args, 0).unwrap_or(&CsVal::Nothing), arg(args, 1).unwrap_or(&CsVal::Nothing));
    if let (CsVal::Sparse(x), CsVal::Sparse(y)) = (a, b) {
        return Ok(CsVal::Sparse(sp_mul_sp(x, y)?));
    }
    if let CsVal::Sparse(x) = a {
        if matches!(b, CsVal::Num(_)) || matches!(b, CsVal::Tensor(tt) if tt.data.len() == 1 && x.m != 1) {
            return Ok(CsVal::Sparse(sp_scale(x, scalar_of(b, None)?)));
        }
        return Ok(tv(sp_mul_dense(x, &as_tensor(b, None)?)?));
    }
    if let CsVal::Sparse(y) = b {
        if matches!(a, CsVal::Num(_)) || matches!(a, CsVal::Tensor(tt) if tt.data.len() == 1 && y.n != 1) {
            return Ok(CsVal::Sparse(sp_scale(y, scalar_of(a, None)?)));
        }
        let at = transpose_d(&as_tensor(a, None)?)?;
        return Ok(tv(transpose_d(&sp_mul_dense(&sp_transpose(y), &at)?)?));
    }
    let (at, bt) = (as_tensor(a, None)?, as_tensor(b, None)?);
    if at.data.len() == 1 {
        return Ok(tv(Tensor { shape: bt.shape.clone(), data: bt.data.iter().map(|v| v * at.data[0]).collect(), u8: false }));
    }
    if bt.data.len() == 1 {
        return Ok(tv(Tensor { shape: at.shape.clone(), data: at.data.iter().map(|v| v * bt.data[0]).collect(), u8: false }));
    }
    Ok(tv(matmul(&at, &bt)?))
}

/// `bi_mldivide([A, B])`.
pub fn bi_mldivide(args: &[CsVal], check: Check) -> R<CsVal> {
    let (a, b) = (arg(args, 0).unwrap_or(&CsVal::Nothing), arg(args, 1).unwrap_or(&CsVal::Nothing));
    Ok(tv(solve(a, b, &SolveOpts::default(), check)?.x))
}

/// `bi_mrdivide([B, A])`: B / A = (Aᵀ \ Bᵀ)ᵀ.
pub fn bi_mrdivide(args: &[CsVal], check: Check) -> R<CsVal> {
    let (b, a) = (arg(args, 0).unwrap_or(&CsVal::Nothing), arg(args, 1).unwrap_or(&CsVal::Nothing));
    if matches!(a, CsVal::Num(_)) || matches!(a, CsVal::Tensor(x) if x.data.len() == 1) {
        let s = scalar_of(a, None)?;
        return Ok(match b {
            CsVal::Sparse(bs) => CsVal::Sparse(sp_scale(bs, 1.0 / s)),
            o => {
                let bt = as_tensor(o, None)?;
                tv(Tensor { shape: bt.shape.clone(), data: bt.data.iter().map(|v| v / s).collect(), u8: false })
            }
        });
    }
    let at = match a {
        CsVal::Sparse(s) => CsVal::Sparse(sp_transpose(s)),
        o => tv(transpose_d(&as_tensor(o, None)?)?),
    };
    let bt = match b {
        CsVal::Sparse(s) => to_dense(&sp_transpose(s)),
        o => transpose_d(&as_tensor(o, None)?)?,
    };
    Ok(tv(transpose_d(&solve(&at, &tv(bt), &SolveOpts::default(), check)?.x)?))
}

/// `bi_linsolve([A, B, opts])` → [x, info].
pub fn bi_linsolve(args: &[CsVal], nargout: usize, check: Check) -> R<Vec<CsVal>> {
    let o = opts_of(arg(args, 2))?;
    let r = solve(arg(args, 0).unwrap_or(&CsVal::Nothing), arg(args, 1).unwrap_or(&CsVal::Nothing), &SolveOpts::from_opts(&o), check)?;
    let mut items: Vec<(String, CsVal)> = vec![("method".into(), CsVal::Str(r.method.clone()))];
    items.extend(r.info);
    Ok(out_or_one(nargout, vec![tv(r.x), CsVal::Struct(items)]))
}

/// `bi_inv([A])`.
pub fn bi_inv(args: &[CsVal]) -> R<CsVal> {
    let a = t1(arg(args, 0).unwrap_or(&CsVal::Nothing), &what_matrix())?;
    let (n, _) = size2(&a, None)?;
    let f = lu_factor(&a)?;
    if f.singular {
        return err(t("script.linalg.inv_singular", &[]));
    }
    let mut id = vec![0.0; n * n];
    for i in 0..n {
        id[i + i * n] = 1.0;
    }
    Ok(tv(lu_solve_into(&f, &mat(n, n, id))?))
}

/// `bi_det([A])`.
pub fn bi_det(args: &[CsVal]) -> R<CsVal> {
    let f = lu_factor(&t1(arg(args, 0).unwrap_or(&CsVal::Nothing), &what_matrix())?)?;
    if f.singular {
        return Ok(CsVal::Num(0.0));
    }
    let mut d = f.sign;
    for i in 0..f.n {
        d *= f.lu[i + i * f.n];
    }
    Ok(CsVal::Num(d))
}

/// `bi_lu([A])`.
pub fn bi_lu(args: &[CsVal], nargout: usize) -> R<Vec<CsVal>> {
    let f = lu_factor(&t1(arg(args, 0).unwrap_or(&CsVal::Nothing), &what_matrix())?)?;
    let n = f.n;
    let (mut l, mut u, mut p) = (vec![0.0; n * n], vec![0.0; n * n], vec![0.0; n * n]);
    for j in 0..n {
        for i in 0..n {
            if i > j {
                l[i + j * n] = f.lu[i + j * n];
            } else {
                u[i + j * n] = f.lu[i + j * n];
            }
            if i == j {
                l[i + j * n] = 1.0;
            }
        }
    }
    for i in 0..n {
        p[i + f.piv[i] * n] = 1.0;
    }
    let k = nout(nargout);
    if k <= 1 {
        let mut y = u.clone();
        for j in 0..n {
            for i in j + 1..n {
                y[i + j * n] = l[i + j * n];
            }
        }
        return Ok(vec![tv(mat(n, n, y))]);
    }
    if k == 2 {
        let pl = matmul(&transpose_d(&mat(n, n, p))?, &mat(n, n, l))?;
        return Ok(vec![tv(pl), tv(mat(n, n, u))]);
    }
    Ok(vec![tv(mat(n, n, l)), tv(mat(n, n, u)), tv(mat(n, n, p))])
}

/// `bi_chol([A])`.
pub fn bi_chol(args: &[CsVal]) -> R<CsVal> {
    let a = dense_arg(arg(args, 0))?;
    if !is_sym_d(&a, 1e-10)? {
        return err(t("script.linalg.chol_sym", &[]));
    }
    match chol_factor(&a)? {
        Some(r) => Ok(tv(r)),
        None => err(t("script.linalg.chol_pd", &[])),
    }
}
fn dense_arg(v: Option<&CsVal>) -> R<Tensor> {
    let v = v.unwrap_or(&CsVal::Nothing);
    match v {
        CsVal::Sparse(s) => Ok(to_dense(s)),
        o => t1(o, &what_matrix()),
    }
}

/// `bi_qr([A, e])`.
pub fn bi_qr(args: &[CsVal], nargout: usize) -> R<Vec<CsVal>> {
    let a = t1(arg(args, 0).unwrap_or(&CsVal::Nothing), &what_matrix())?;
    let econ = match arg(args, 1) {
        Some(e) => scalar_of(e, None)? == 0.0,
        None => false,
    };
    let (q, r) = qr_factor(&a, econ)?;
    Ok(if nout(nargout) <= 1 { vec![tv(r)] } else { vec![tv(q), tv(r)] })
}

/// `bi_eig([A, B])`.
pub fn bi_eig(args: &[CsVal], nargout: usize) -> R<Vec<CsVal>> {
    let a = dense_arg(arg(args, 0))?;
    if !is_sym_d(&a, 1e-10)? {
        return err(t("script.linalg.eig_sym_only", &[]));
    }
    let n = a.shape[0];
    let (d, v) = if let Some(b) = arg(args, 1) {
        let bt = dense_arg(Some(b))?;
        if !is_sym_d(&bt, 1e-10)? {
            return err(t("script.linalg.eig_second_sym", &[]));
        }
        sym_gen_eigen(&a, &bt)?
    } else {
        sym_eigen(&a, nout(nargout) > 1)?
    };
    if nout(nargout) <= 1 {
        return Ok(vec![tv(mat(n, 1, d))]);
    }
    let mut dd = vec![0.0; n * n];
    for i in 0..n {
        dd[i + i * n] = d[i];
    }
    Ok(vec![tv(mat(n, n, v)), tv(mat(n, n, dd))])
}

/// The `p` of `norm(x, p)`.
#[derive(Clone, Debug, PartialEq)]
pub enum NormP {
    Num(f64),
    Str(String),
}

/// `normOf(A, p)`.
pub fn norm_of(a: &CsVal, p: &NormP) -> R<f64> {
    let at = match a {
        CsVal::Sparse(s) => to_dense(s),
        o => as_tensor(o, None)?,
    };
    let (n, m) = size2(&at, None)?;
    let d = &at.data;
    let inf = matches!(p, NormP::Num(x) if *x == f64::INFINITY) || matches!(p, NormP::Str(s) if s == "inf");
    let fro = matches!(p, NormP::Str(s) if s == "fro");
    let two = matches!(p, NormP::Num(x) if *x == 2.0);
    if fro || ((n == 1 || m == 1) && two) {
        let mut s = 0.0;
        for v in d {
            s += v * v;
        }
        return Ok(s.sqrt());
    }
    if n == 1 || m == 1 {
        if inf {
            let mut s = 0.0_f64;
            for v in d {
                s = js::max(s, v.abs());
            }
            return Ok(s);
        }
        if matches!(p, NormP::Num(x) if *x == f64::NEG_INFINITY) {
            let mut s = f64::INFINITY;
            for v in d {
                s = js::min(s, v.abs());
            }
            return Ok(s);
        }
        let NormP::Num(pn) = p else { return err(t("script.linalg.norm_p", &[])) };
        if !(*pn > 0.0) {
            return err(t("script.linalg.norm_p", &[]));
        }
        let mut s = 0.0;
        for v in d {
            s += js::pow(v.abs(), *pn);
        }
        return Ok(js::pow(s, 1.0 / pn));
    }
    if matches!(p, NormP::Num(x) if *x == 1.0) {
        let mut s = 0.0_f64;
        for j in 0..m {
            let mut c = 0.0;
            for i in 0..n {
                c += d[i + j * n].abs();
            }
            s = js::max(s, c);
        }
        return Ok(s);
    }
    if inf {
        let mut s = 0.0_f64;
        for i in 0..n {
            let mut c = 0.0;
            for j in 0..m {
                c += d[i + j * n].abs();
            }
            s = js::max(s, c);
        }
        return Ok(s);
    }
    if two {
        let (ev, _) = sym_eigen(&matmul(&transpose_d(&at)?, &at)?, false)?;
        let last = ev.last().copied().unwrap_or(f64::NAN);
        return Ok(js::max(0.0, last).sqrt());
    }
    err(t("script.linalg.norm_matrix_p", &[]))
}

/// `bi_norm([A, p])`.
pub fn bi_norm(args: &[CsVal]) -> R<CsVal> {
    let p = match arg(args, 1) {
        None => NormP::Num(2.0),
        Some(CsVal::Str(s)) => {
            if s == "inf" || s == "Inf" {
                NormP::Num(f64::INFINITY)
            } else {
                NormP::Str(s.clone())
            }
        }
        Some(o) => NormP::Num(scalar_of(o, None)?),
    };
    Ok(CsVal::Num(norm_of(arg(args, 0).unwrap_or(&CsVal::Nothing), &p)?))
}

/// `bi_cond([A])`.
pub fn bi_cond(args: &[CsVal]) -> R<CsVal> {
    let a = dense_arg(arg(args, 0))?;
    let (d, _) = sym_eigen(&matmul(&transpose_d(&a)?, &a)?, false)?;
    let lo = js::max(0.0, d.first().copied().unwrap_or(f64::NAN));
    let hi = js::max(0.0, d.last().copied().unwrap_or(f64::NAN));
    Ok(CsVal::Num(if lo == 0.0 { f64::INFINITY } else { (hi / lo).sqrt() }))
}

/// `bi_sparse(args)`: sparse(i, j, v, n, m) | sparse(A) | sparse(n, m).
pub fn bi_sparse(args: &[CsVal]) -> R<CsVal> {
    if args.len() == 1 {
        if let CsVal::Sparse(_) = &args[0] {
            return Ok(args[0].clone());
        }
        return Ok(CsVal::Sparse(from_dense(&t1(&args[0], &what_matrix())?, 0.0)?));
    }
    if args.len() == 2 {
        let n = scalar_of(&args[0], Some(&t("script.linalg.what.rows", &[])))?;
        let m = scalar_of(&args[1], Some(&t("script.linalg.what.columns", &[])))?;
        if !(js::is_integer(n) && js::is_integer(m) && n >= 0.0 && m >= 0.0) {
            return err(t("script.linalg.sparse_nm", &[]));
        }
        let (n, m) = (n as usize, m as usize);
        return Ok(CsVal::Sparse(sp(n, m, vec![0; n + 1], Vec::new(), Vec::new())));
    }
    let nothing = CsVal::Nothing;
    let (i, j, v) = (arg(args, 0).unwrap_or(&nothing), arg(args, 1).unwrap_or(&nothing), arg(args, 2).unwrap_or(&nothing));
    let ii = t1(i, &t("script.linalg.what.row_indices", &[]))?.data;
    let jj = t1(j, &t("script.linalg.what.column_indices", &[]))?.data;
    let mut vv = t1(v, &t("script.linalg.what.values", &[]))?.data;
    let nz = ii.len().max(jj.len());
    if vv.len() == 1 && nz > 1 {
        vv = vec![vv[0]; nz];
    }
    if ii.len() != jj.len() || vv.len() != nz {
        return err(t("script.linalg.sparse_len", &[("i", ii.len().into()), ("j", jj.len().into()), ("v", vv.len().into())]));
    }
    let (mut mi, mut mj) = (0.0_f64, 0.0_f64);
    let (mut i0, mut j0) = (vec![0usize; nz], vec![0usize; nz]);
    for k in 0..nz {
        let (a, b) = (ii[k], jj[k]);
        if !js::is_integer(a) || a < 1.0 {
            return err(t("script.linalg.sparse_row", &[("k", a.into())]));
        }
        if !js::is_integer(b) || b < 1.0 {
            return err(t("script.linalg.sparse_col", &[("k", b.into())]));
        }
        i0[k] = a as usize - 1;
        j0[k] = b as usize - 1;
        if a > mi {
            mi = a;
        }
        if b > mj {
            mj = b;
        }
    }
    let n = match arg(args, 3) {
        None => mi,
        Some(x) => scalar_of(x, Some("rows"))?,
    };
    let m = match arg(args, 4) {
        None => mj,
        Some(x) => scalar_of(x, Some("columns"))?,
    };
    if mi > n || mj > m {
        return err(t("script.linalg.sparse_past", &[("size", format!("{}×{}", js::num_str(n), js::num_str(m)).into())]));
    }
    // a negative or fractional size passes the JS's checks only when the indices are empty
    let (nu, mu) = (if n >= 0.0 { n as usize } else { 0 }, if m >= 0.0 { m as usize } else { 0 });
    Ok(CsVal::Sparse(from_triplets(&i0, &j0, &vv, nu, mu)))
}

/// `bi_full([S])`.
pub fn bi_full(args: &[CsVal]) -> R<CsVal> {
    match arg(args, 0).unwrap_or(&CsVal::Nothing) {
        CsVal::Sparse(s) => Ok(tv(to_dense(s))),
        o => Ok(tv(as_tensor(o, None)?)),
    }
}

/// `bi_speye([n, m])`.
pub fn bi_speye(args: &[CsVal]) -> R<CsVal> {
    let a = scalar_of(arg(args, 0).unwrap_or(&CsVal::Nothing), None)?;
    let b = match arg(args, 1) {
        None => a,
        Some(m) => scalar_of(m, None)?,
    };
    if !(a >= 0.0 && b >= 0.0 && a.is_finite() && b.is_finite()) {
        return err(t("script.linalg.sparse_nm", &[]));
    }
    let (a, b) = (a as usize, b as usize);
    let k = a.min(b);
    Ok(CsVal::Sparse(sp(a, b, (0..=a).map(|i| i.min(k)).collect(), (0..k).collect(), vec![1.0; k])))
}

/// `bi_nnz([S])`.
pub fn bi_nnz(args: &[CsVal]) -> R<CsVal> {
    let c = match arg(args, 0).unwrap_or(&CsVal::Nothing) {
        CsVal::Sparse(s) => s.val.iter().filter(|&&v| v != 0.0).count(),
        o => as_tensor(o, None)?.data.iter().filter(|&&v| v != 0.0).count(),
    };
    Ok(CsVal::Num(c as f64))
}

/// `bi_issparse([S])`.
pub fn bi_issparse(args: &[CsVal]) -> CsVal {
    CsVal::Bool(args.first().is_some_and(is_sparse))
}

/// `bi_csrmul([S, x])`.
pub fn bi_csrmul(args: &[CsVal]) -> R<CsVal> {
    let Some(CsVal::Sparse(s)) = arg(args, 0) else { return err(t("script.linalg.csrmul_sparse", &[])) };
    let x = t1(arg(args, 1).unwrap_or(&CsVal::Nothing), "vector")?;
    if x.data.len() == s.m && size2(&x, None)?.1 == 1 {
        let mut y = vec![0.0; s.n];
        sp_mul_vec(s, &x.data, &mut y);
        return Ok(tv(mat(s.n, 1, y)));
    }
    Ok(tv(sp_mul_dense(s, &x)?))
}

/// `bi_spadd([A, B, a, b])`.
pub fn bi_spadd(args: &[CsVal]) -> R<CsVal> {
    let sa = match arg(args, 2) {
        None => 1.0,
        Some(x) => scalar_of(x, None)?,
    };
    let sb = match arg(args, 3) {
        None => 1.0,
        Some(x) => scalar_of(x, None)?,
    };
    match (arg(args, 0), arg(args, 1)) {
        (Some(CsVal::Sparse(a)), Some(CsVal::Sparse(b))) => Ok(CsVal::Sparse(sp_add(a, b, sa, sb)?)),
        _ => err(t("script.linalg.spadd_sparse", &[])),
    }
}

fn must_sparse<'a>(args: &'a [CsVal], name: &str) -> R<&'a Sparse> {
    match arg(args, 0) {
        Some(CsVal::Sparse(s)) => Ok(s),
        _ => err(t("script.linalg.must_be_sparse", &[("fn", name.into())])),
    }
}
/// `bi_spscale([A, s])`.
pub fn bi_spscale(args: &[CsVal]) -> R<CsVal> {
    let s = must_sparse(args, "spscale")?;
    Ok(CsVal::Sparse(sp_scale(s, scalar_of(arg(args, 1).unwrap_or(&CsVal::Nothing), None)?)))
}
/// `bi_sptranspose([A])`.
pub fn bi_sptranspose(args: &[CsVal]) -> R<CsVal> {
    Ok(CsVal::Sparse(sp_transpose(must_sparse(args, "sptranspose")?)))
}
/// `bi_spindex([A, r, c])`.
pub fn bi_spindex(args: &[CsVal]) -> R<CsVal> {
    let s = must_sparse(args, "spindex")?;
    let nothing = CsVal::Nothing;
    let r = arg(args, 1).unwrap_or(&nothing);
    let rows = index_list(r, s.n, Some(&t("script.linalg.what.row_index", &[])))?;
    let cols = index_list(arg(args, 2).unwrap_or(r), s.m, Some(&t("script.linalg.what.column_index", &[])))?;
    Ok(CsVal::Sparse(sp_sub(s, &rows, &cols)))
}
/// `bi_spdiag([A])`.
pub fn bi_spdiag(args: &[CsVal]) -> R<CsVal> {
    let d = sp_diag(must_sparse(args, "spdiag")?);
    Ok(tv(mat(d.len(), 1, d)))
}

/// `bi_assemble([edof, Ke, w, n])`.
pub fn bi_assemble(args: &[CsVal], check: Check) -> R<CsVal> {
    let nothing = CsVal::Nothing;
    let ke = t1(arg(args, 1).unwrap_or(&nothing), "Ke")?;
    let edof = t1(arg(args, 0).unwrap_or(&nothing), "edof")?;
    let w: Option<Vec<f64>> = match arg(args, 2) {
        None => None,
        Some(CsVal::Tensor(x)) if x.data.is_empty() => None,
        Some(o) => Some(t1(o, &t("script.linalg.what.weights", &[]))?.data),
    };
    let n = match arg(args, 3) {
        None => 0.0,
        Some(x) => scalar_of(x, Some(&t("script.linalg.what.size", &[])))?,
    };
    Ok(CsVal::Sparse(assemble_elements(&edof, &ke, w.as_deref(), n, check)?))
}

fn count_opt(o: &Opts, k: &str) -> usize {
    let v = o.num(k, 0.0);
    if v.is_nan() || v < 0.0 { 0 } else { v as usize }
}

/// `bi_pcg([K, f, opts])` → [x, info].
pub fn bi_pcg(args: &[CsVal], nargout: usize, check: Check) -> R<Vec<CsVal>> {
    let nothing = CsVal::Nothing;
    let s = match arg(args, 0).unwrap_or(&nothing) {
        CsVal::Sparse(s) => s.clone(),
        o => from_dense(&t1(o, &what_matrix())?, 0.0)?,
    };
    let op = opts_of(arg(args, 2))?;
    let po = PcgOpts {
        tol: op.num("tol", 1e-8),
        maxit: count_opt(&op, "maxit"),
        prec: op.str_of("prec").filter(|p| !p.is_empty()).unwrap_or_else(|| "auto".into()),
        x0: op.truthy("x0").map(vec_of).transpose()?,
        dofs_per_node: op.num("dofsPerNode", 1.0),
        coords: op.truthy("coords").map(vec_of).transpose()?,
    };
    let f = vec_of(arg(args, 1).unwrap_or(&nothing))?;
    let r = pcg_solve(&s, &f, &po, check)?;
    let x = mat(s.n, 1, r.x.clone());
    if nout(nargout) <= 1 && !r.converged {
        return err(t("script.linalg.pcg_noconv", &[("res", to_exponential(r.residual, 2).into()), ("its", r.iterations.into())]));
    }
    let info = info_struct(vec![
        ("iterations", Some(CsVal::Num(r.iterations as f64))),
        ("residual", Some(CsVal::Num(r.residual))),
        ("converged", Some(CsVal::Bool(r.converged))),
        ("prec", Some(CsVal::Str(r.prec.clone()))),
        ("setupMs", Some(CsVal::Num(r.setup_ms))),
        ("ms", Some(CsVal::Num(r.ms))),
    ]);
    Ok(out_or_one(nargout, vec![tv(x), info]))
}

/// `bi_bicgstab([A, b, opts])` → [x, info].
pub fn bi_bicgstab(args: &[CsVal], nargout: usize, check: Check) -> R<Vec<CsVal>> {
    let nothing = CsVal::Nothing;
    let s = match arg(args, 0).unwrap_or(&nothing) {
        CsVal::Sparse(s) => s.clone(),
        o => from_dense(&t1(o, &what_matrix())?, 0.0)?,
    };
    let op = opts_of(arg(args, 2))?;
    let x0: Option<Vec<f64>> = op.truthy("x0").map(vec_of).transpose()?;
    let prec = op.str_of("prec").filter(|p| !p.is_empty()).unwrap_or_else(|| "ilu0".into());
    let b = vec_of(arg(args, 1).unwrap_or(&nothing))?;
    let r = bicgstab_solve(&s, &b, op.num("tol", 1e-8), count_opt(&op, "maxit"), &prec, x0.as_deref(), check)?;
    if nout(nargout) <= 1 && !r.converged {
        return err(t("script.linalg.bicg_noconv", &[("res", to_exponential(r.residual, 2).into()), ("its", r.iterations.into())]));
    }
    let info = info_struct(vec![
        ("iterations", Some(CsVal::Num(r.iterations as f64))),
        ("residual", Some(CsVal::Num(r.residual))),
        ("converged", Some(CsVal::Bool(r.converged))),
        ("prec", Some(CsVal::Str(r.prec.clone()))),
        ("ms", Some(CsVal::Num(r.ms))),
    ]);
    Ok(out_or_one(nargout, vec![tv(mat(s.n, 1, r.x)), info]))
}

/// `bi_eigs([K, M, k, opts])` → [V, D, info] or d.
pub fn bi_eigs(args: &[CsVal], nargout: usize, check: Check) -> R<Vec<CsVal>> {
    let nothing = CsVal::Nothing;
    let kk = arg(args, 0).unwrap_or(&nothing).clone();
    let mut m: Option<CsVal> = arg(args, 1).cloned();
    let mut k: Option<CsVal> = arg(args, 2).cloned();
    let mut o: Option<CsVal> = arg(args, 3).cloned();
    if let Some(mv) = &m {
        if !matches!(mv, CsVal::Sparse(_) | CsVal::Tensor(_) | CsVal::Num(_)) {
            o = k.take();
            k = m.take();
        }
    }
    if let Some(mv) = &m {
        if matches!(mv, CsVal::Num(_)) || (matches!(mv, CsVal::Tensor(x) if x.data.len() == 1) && k.is_none()) {
            o = k.take();
            k = m.take();
        }
    }
    let op = opts_of(o.as_ref())?;
    let kn_ = match &k {
        None => 6.0,
        Some(x) => scalar_of(x, Some("k"))?,
    };
    let r = eigs_solve(&kk, m.as_ref(), kn_, op.num("sigma", 0.0), op.num("tol", 1e-10), op.num("maxit", 300.0), check)?;
    let kk2 = r.d.len();
    let n = if kk2 == 0 { 0 } else { r.v.len() / kk2 };
    if nout(nargout) <= 1 {
        return Ok(vec![tv(mat(kk2, 1, r.d))]);
    }
    let mut dd = vec![0.0; kk2 * kk2];
    for i in 0..kk2 {
        dd[i + i * kk2] = r.d[i];
    }
    let info = info_struct(vec![("iterations", Some(CsVal::Num(r.iterations as f64))), ("method", Some(CsVal::Str(r.method.clone())))]);
    Ok(vec![tv(mat(n, kk2, r.v)), tv(mat(kk2, kk2, dd)), info])
}

// ─────────────────────────────────────────────────────────────── operators on sparse values

fn dense_of_val(v: &CsVal) -> R<Tensor> {
    match v {
        CsVal::Sparse(s) => Ok(to_dense(s)),
        o => as_tensor(o, None),
    }
}

/// `denseElementwise(a, b, f)`.
pub fn dense_elementwise(a: &CsVal, b: &CsVal, f: &dyn Fn(f64, f64) -> f64) -> R<CsVal> {
    let (x, y) = (dense_of_val(a)?, dense_of_val(b)?);
    if x.data.len() == 1 {
        return Ok(tv(Tensor { shape: y.shape.clone(), data: y.data.iter().map(|&v| f(x.data[0], v)).collect(), u8: false }));
    }
    if y.data.len() == 1 {
        return Ok(tv(Tensor { shape: x.shape.clone(), data: x.data.iter().map(|&v| f(v, y.data[0])).collect(), u8: false }));
    }
    if x.data.len() != y.data.len() || x.shape != y.shape {
        return err(t("script.linalg.sizes_differ", &[("a", shape_text(&x.shape).into()), ("b", shape_text(&y.shape).into())]));
    }
    Ok(tv(Tensor { shape: x.shape.clone(), data: x.data.iter().zip(&y.data).map(|(&p, &q)| f(p, q)).collect(), u8: false }))
}

/// `spTimesPattern(S, T)`: S .* T keeping S's pattern (T sparse or dense of the same size).
pub fn sp_times_pattern(s: &Sparse, tt: &CsVal) -> R<Sparse> {
    let mut out = s.val.clone();
    if let CsVal::Sparse(tm) = tt {
        for r in 0..s.n {
            let mut q = tm.row_ptr.get(r).copied().unwrap_or(0);
            let qe = tm.row_ptr.get(r + 1).copied().unwrap_or(0);
            for k in s.row_ptr[r]..s.row_ptr[r + 1] {
                while q < qe && tm.col[q] < s.col[k] {
                    q += 1;
                }
                out[k] *= if q < qe && tm.col[q] == s.col[k] { tm.val[q] } else { 0.0 };
            }
        }
    } else {
        let dm = as_tensor(tt, None)?;
        let (n, m) = size2(&dm, None)?;
        if n != s.n || m != s.m {
            return err(t("script.linalg.sizes_differ", &[("a", size_text(s.n, s.m).into()), ("b", size_text(n, m).into())]));
        }
        for r in 0..s.n {
            for k in s.row_ptr[r]..s.row_ptr[r + 1] {
                out[k] *= dm.data[r + s.col[k] * n];
            }
        }
    }
    Ok(sp(s.n, s.m, s.row_ptr.clone(), s.col.clone(), out))
}

/// `subsOf(rest)`: index arguments as the VM passes them (`{type: '()', subs}`) or as a plain list.
pub fn subs_of(rest: &[CsVal]) -> R<Vec<CsVal>> {
    if rest.len() == 1 {
        if let CsVal::Subs(kind, subs) = &rest[0] {
            if kind == "()" {
                return Ok(subs.clone());
            }
        }
    }
    if let Some(CsVal::Subs(kind, _)) = rest.first() {
        return err(t(if kind == "." { "script.linalg.no_fields" } else { "script.linalg.no_brace" }, &[]));
    }
    Ok(rest.to_vec())
}

/// `SPARSE_METHODS.plus`.
pub fn sparse_plus(a: &CsVal, b: &CsVal) -> R<CsVal> {
    match (a, b) {
        (CsVal::Sparse(x), CsVal::Sparse(y)) => Ok(CsVal::Sparse(sp_add(x, y, 1.0, 1.0)?)),
        _ => dense_elementwise(a, b, &|x, y| x + y),
    }
}
/// `SPARSE_METHODS.minus`.
pub fn sparse_minus(a: &CsVal, b: &CsVal) -> R<CsVal> {
    match (a, b) {
        (CsVal::Sparse(x), CsVal::Sparse(y)) => Ok(CsVal::Sparse(sp_add(x, y, 1.0, -1.0)?)),
        _ => dense_elementwise(a, b, &|x, y| x - y),
    }
}
/// `SPARSE_METHODS.uminus`.
pub fn sparse_uminus(a: &CsVal) -> R<CsVal> {
    match a {
        CsVal::Sparse(s) => Ok(CsVal::Sparse(sp_scale(s, -1.0))),
        _ => err(t("script.linalg.idx_sparse", &[])),
    }
}
/// `SPARSE_METHODS.times`.
pub fn sparse_times(a: &CsVal, b: &CsVal) -> R<CsVal> {
    if is_scalar_like(a) {
        if let CsVal::Sparse(s) = b {
            return Ok(CsVal::Sparse(sp_scale(s, scalar_of(a, None)?)));
        }
    }
    if is_scalar_like(b) {
        if let CsVal::Sparse(s) = a {
            return Ok(CsVal::Sparse(sp_scale(s, scalar_of(b, None)?)));
        }
    }
    match (a, b) {
        (CsVal::Sparse(s), o) => Ok(CsVal::Sparse(sp_times_pattern(s, o)?)),
        (o, CsVal::Sparse(s)) => Ok(CsVal::Sparse(sp_times_pattern(s, o)?)),
        _ => err(t("script.linalg.idx_sparse", &[])),
    }
}
/// `SPARSE_METHODS.rdivide`.
pub fn sparse_rdivide(a: &CsVal, b: &CsVal) -> R<CsVal> {
    if let CsVal::Sparse(s) = a {
        if is_scalar_like(b) {
            return Ok(CsVal::Sparse(sp_scale(s, 1.0 / scalar_of(b, None)?)));
        }
    }
    dense_elementwise(a, b, &|x, y| x / y)
}
/// `SPARSE_METHODS.mldivide`.
pub fn sparse_mldivide(a: &CsVal, b: &CsVal, check: Check) -> R<CsVal> {
    let bb = match b {
        CsVal::Sparse(s) => tv(to_dense(s)),
        o => o.clone(),
    };
    let aa = match a {
        CsVal::Sparse(_) => a.clone(),
        o => tv(as_tensor(o, None)?),
    };
    Ok(tv(solve(&aa, &bb, &SolveOpts::default(), check)?.x))
}
/// `SPARSE_METHODS.transpose` / `ctranspose`.
pub fn sparse_transpose(a: &CsVal) -> R<CsVal> {
    match a {
        CsVal::Sparse(s) => Ok(CsVal::Sparse(sp_transpose(s))),
        _ => err(t("script.linalg.idx_sparse", &[])),
    }
}

/// `SPARSE_METHODS.subsref([S, ...rest])`: S(rows, cols); one element comes back as a number.
pub fn sparse_subsref(s: &CsVal, rest: &[CsVal]) -> R<CsVal> {
    let CsVal::Sparse(sm) = s else { return err(t("script.linalg.idx_sparse", &[])) };
    let idx = subs_of(rest)?;
    if idx.len() != 2 {
        return err(t("script.linalg.idx_two", &[]));
    }
    let rows = index_list(&idx[0], sm.n, Some(&t("script.linalg.what.row_index", &[])))?;
    let cols = index_list(&idx[1], sm.m, Some(&t("script.linalg.what.column_index", &[])))?;
    let r = sp_sub(sm, &rows, &cols);
    if r.n == 1 && r.m == 1 {
        return Ok(CsVal::Num(r.val.first().copied().unwrap_or(0.0)));
    }
    Ok(CsVal::Sparse(r))
}

/// `SPARSE_METHODS.subsasgn([S, rhs, ...rest])`: the VM calls subsasgn(base, value, i1, i2).
pub fn sparse_subsasgn(s: &CsVal, rhs: &CsVal, rest: &[CsVal]) -> R<CsVal> {
    let CsVal::Sparse(sm) = s else { return err(t("script.linalg.asgn_sparse", &[])) };
    let mut idx = subs_of(rest)?;
    if idx.len() == 1 && (sm.m == 1 || sm.n == 1) {
        if sm.m == 1 {
            idx.push(CsVal::Num(1.0));
        } else {
            idx.insert(0, CsVal::Num(1.0));
        }
    }
    if idx.len() != 2 {
        return err(t("script.linalg.asgn_two", &[]));
    }
    let rr = index_list(&idx[0], sm.n, Some(&t("script.linalg.what.row_index", &[])))?;
    let cc = index_list(&idx[1], sm.m, Some(&t("script.linalg.what.column_index", &[])))?;
    let vv = match rhs {
        CsVal::Sparse(x) => to_dense(x).data,
        o => as_tensor(o, Some("values"))?.data,
    };
    if vv.len() != 1 && vv.len() != rr.len() * cc.len() {
        return err(t("script.linalg.places", &[("size", size_text(rr.len(), cc.len()).into()), ("v", vv.len().into())]));
    }
    let (mut row_sel, mut col_sel) = (vec![false; sm.n], vec![false; sm.m]);
    for &r in &rr {
        row_sel[r] = true;
    }
    for &c in &cc {
        col_sel[c] = true;
    }
    let (mut i, mut j, mut x): (Vec<usize>, Vec<usize>, Vec<f64>) = (Vec::new(), Vec::new(), Vec::new());
    for r in 0..sm.n {
        for k in sm.row_ptr[r]..sm.row_ptr[r + 1] {
            if !(row_sel[r] && col_sel[sm.col[k]]) {
                i.push(r);
                j.push(sm.col[k]);
                x.push(sm.val[k]);
            }
        }
    }
    // repeated places: the last value wins, as MATLAB (a Map keeps the first insertion's order, the last value)
    let mut last: Vec<(usize, f64)> = Vec::new();
    let mut at: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    for jj in 0..cc.len() {
        for ii in 0..rr.len() {
            let key = rr[ii] * sm.m + cc[jj];
            let v = if vv.len() == 1 { vv[0] } else { vv[ii + jj * rr.len()] };
            match at.get(&key) {
                Some(&p) => last[p].1 = v,
                None => {
                    at.insert(key, last.len());
                    last.push((key, v));
                }
            }
        }
    }
    for (key, v) in last {
        if v != 0.0 {
            i.push(key / sm.m);
            j.push(key % sm.m);
            x.push(v);
        }
    }
    Ok(CsVal::Sparse(from_triplets(&i, &j, &x, sm.n, sm.m)))
}
