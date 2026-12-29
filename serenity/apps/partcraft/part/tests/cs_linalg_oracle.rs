//! cs-lib-linalg.js against the JS: `tests/cs_linalg_oracle.mjs` ran the 0.17.0 module (with the thermal.js, amg.js and
//! tetfea.js kernels behind it) under node and saved what each builtin answered. Numbers are compared at 1e-9; long arrays are
//! summarised on both sides (count, sum, sum of squares, first and last three); timings (`ms`, `setupMs`) are left out.

mod a2_common;
use a2_common::replay;
use cc_part::cs_linalg as k;
use cc_part::cs_linalg::{CsVal, Sparse, Tensor};
use cc_part::jv;
use serde_json::{Map, Value, json};

const DATA: &str = include_str!("data/cs_linalg_oracle.json");

fn num(v: &Value) -> f64 {
    jv::as_num(Some(v)).unwrap_or(f64::NAN)
}
fn nums(v: Option<&Value>) -> Vec<f64> {
    jv::arr(v).iter().map(num).collect()
}
fn idx(v: Option<&Value>) -> Vec<usize> {
    jv::arr(v).iter().map(|x| num(x) as usize).collect()
}

fn lap(nx: usize, ny: usize, shift: f64, dpn: usize) -> Sparse {
    let n = nx * ny;
    let (mut row_ptr, mut col, mut val) = (vec![0usize], Vec::new(), Vec::new());
    for i in 0..n {
        let ix = i % nx;
        let mut nb: Vec<(usize, f64)> = Vec::new();
        if i >= nx {
            nb.push((i - nx, -1.0));
        }
        if ix > 0 {
            nb.push((i - 1, -1.0));
        }
        nb.push((i, 4.0 + shift));
        if ix < nx - 1 {
            nb.push((i + 1, -1.0));
        }
        if i + nx < n {
            nb.push((i + nx, -1.0));
        }
        for a in 0..dpn {
            for &(j, v) in &nb {
                for b in 0..dpn {
                    col.push(j * dpn + b);
                    val.push(if dpn == 1 { v } else { v * if a == b { 2.0 } else { 0.3 } });
                }
            }
            row_ptr.push(col.len());
        }
    }
    Sparse { n: n * dpn, m: n * dpn, row_ptr, col, val }
}
fn conv(n: usize, a: f64, b: f64, c: f64) -> Sparse {
    let (mut row_ptr, mut col, mut val) = (vec![0usize], Vec::new(), Vec::new());
    for i in 0..n {
        if i > 0 {
            col.push(i - 1);
            val.push(b);
        }
        col.push(i);
        val.push(a);
        if i + 1 < n {
            col.push(i + 1);
            val.push(c);
        }
        row_ptr.push(col.len());
    }
    Sparse { n, m: n, row_ptr, col, val }
}
fn col_t(data: Vec<f64>) -> CsVal {
    CsVal::Tensor(Tensor { shape: vec![data.len(), 1], data, u8: false })
}
fn getn(d: &Value, key: &str, dflt: f64) -> f64 {
    d.get(key).filter(|v| !v.is_null()).map_or(dflt, num)
}

/// The JS test's `dec`: a description → a script value.
fn dec(d: &Value) -> CsVal {
    match d {
        Value::Number(_) => CsVal::Num(num(d)),
        Value::Bool(b) => CsVal::Bool(*b),
        Value::String(s) => match jv::nonfinite(d) {
            Some(x) => CsVal::Num(x),
            None => CsVal::Str(s.clone()),
        },
        Value::Object(o) => {
            if let Some(g) = o.get("gen").and_then(Value::as_str) {
                return match g {
                    "lap" => CsVal::Sparse(lap(
                        getn(d, "nx", 1.0) as usize,
                        getn(d, "ny", 1.0) as usize,
                        getn(d, "shift", 0.0),
                        getn(d, "dpn", 1.0) as usize,
                    )),
                    "conv" => CsVal::Sparse(conv(getn(d, "n", 1.0) as usize, getn(d, "a", 4.0), getn(d, "b", -1.0), getn(d, "c", -2.0))),
                    "coords" => {
                        let mut v = Vec::new();
                        for j in 0..getn(d, "ny", 0.0) as usize {
                            for i in 0..getn(d, "nx", 0.0) as usize {
                                v.push(i as f64);
                                v.push(j as f64);
                            }
                        }
                        col_t(v)
                    }
                    "ones" => col_t(vec![getn(d, "v", 1.0); getn(d, "n", 0.0) as usize]),
                    "ramp" => col_t((0..getn(d, "n", 0.0) as usize).map(|i| (i as f64 + 1.0).sin() + 0.5).collect()),
                    _ => CsVal::Nothing,
                };
            }
            if let Some(s) = o.get("$str").and_then(Value::as_str) {
                return CsVal::Str(s.to_string());
            }
            match o.get("t").and_then(Value::as_str) {
                Some("tensor") => CsVal::Tensor(Tensor {
                    shape: idx(o.get("shape")),
                    data: nums(o.get("data")),
                    u8: o.get("dtype").and_then(Value::as_str) == Some("u8"),
                }),
                Some("sparse") => CsVal::Sparse(Sparse {
                    n: num(&o["n"]) as usize,
                    m: num(&o["m"]) as usize,
                    row_ptr: idx(o.get("rowPtr")),
                    col: idx(o.get("col")),
                    val: nums(o.get("val")),
                }),
                Some("struct") => CsVal::Struct(
                    o.get("fields")
                        .and_then(Value::as_object)
                        .map(|f| f.iter().map(|(k, v)| (k.clone(), dec(v))).collect())
                        .unwrap_or_default(),
                ),
                Some("colon") => CsVal::Colon,
                _ => match o.get("type").and_then(Value::as_str) {
                    Some(ty) => CsVal::Subs(ty.to_string(), jv::arr(o.get("subs")).iter().map(dec).collect()),
                    None => CsVal::Nothing,
                },
            }
        }
        Value::Null => CsVal::Nothing,
        Value::Array(_) => CsVal::Other("list".into()),
    }
}

fn ints(v: &[usize]) -> Value {
    Value::Array(v.iter().map(|&x| json!(x)).collect())
}
fn flts(v: &[f64]) -> Value {
    Value::Array(v.iter().map(|&x| jv::num(x)).collect())
}
fn enc(v: &CsVal) -> Value {
    match v {
        CsVal::Num(x) => jv::num(*x),
        CsVal::Bool(b) => json!(b),
        CsVal::Str(s) => json!(s),
        CsVal::Tensor(t) => json!({"t": "tensor", "shape": ints(&t.shape), "data": flts(&t.data)}),
        CsVal::Sparse(s) => {
            json!({"t": "sparse", "n": s.n, "m": s.m, "rowPtr": ints(&s.row_ptr), "col": ints(&s.col), "val": flts(&s.val)})
        }
        CsVal::Struct(f) => {
            let mut m = Map::new();
            for (k, x) in f {
                m.insert(k.clone(), enc(x));
            }
            json!({"t": "struct", "fields": Value::Object(m)})
        }
        _ => Value::Null,
    }
}
/// The JS side's `strip` (timings out) and `summ` (long number lists summarised).
fn strip(v: &Value) -> Value {
    match v {
        Value::Array(a) => Value::Array(a.iter().map(strip).collect()),
        Value::Object(o) => Value::Object(
            o.iter().filter(|(k, _)| !matches!(k.as_str(), "ms" | "setupMs" | "dtype")).map(|(k, x)| (k.clone(), strip(x))).collect(),
        ),
        _ => v.clone(),
    }
}
fn summ(v: &Value) -> Value {
    match v {
        Value::Array(a) => {
            if a.len() > 64 && a.iter().all(|x| x.is_number() || x.is_string()) {
                let ns: Vec<f64> = a.iter().map(|x| if x.is_number() { num(x) } else { f64::NAN }).collect();
                let sum = ns.iter().fold(0.0, |p, q| p + q);
                let sq = ns.iter().fold(0.0, |p, q| p + q * q);
                return json!({"_n": a.len(), "_sum": jv::num(sum), "_sq": jv::num(sq), "_first": a[..3], "_last": a[a.len() - 3..]});
            }
            Value::Array(a.iter().map(summ).collect())
        }
        Value::Object(o) => Value::Object(o.iter().map(|(k, x)| (k.clone(), summ(x))).collect()),
        _ => v.clone(),
    }
}

fn call(f: &str, args: &[CsVal], nargout: usize) -> Result<Vec<CsVal>, String> {
    let mut check = || -> Result<(), String> { Ok(()) };
    let one = |r: Result<CsVal, String>| r.map(|v| vec![v]);
    let a0 = args.first().cloned().unwrap_or(CsVal::Nothing);
    let a1 = args.get(1).cloned().unwrap_or(CsVal::Nothing);
    match f {
        "bi_mtimes" | "m_mtimes" => one(k::bi_mtimes(args)),
        "bi_mldivide" => one(k::bi_mldivide(args, &mut check)),
        "bi_mrdivide" | "m_mrdivide" => one(k::bi_mrdivide(args, &mut check)),
        "bi_linsolve" => k::bi_linsolve(args, nargout, &mut check),
        "bi_inv" => one(k::bi_inv(args)),
        "bi_det" => one(k::bi_det(args)),
        "bi_lu" => k::bi_lu(args, nargout),
        "bi_chol" => one(k::bi_chol(args)),
        "bi_qr" => k::bi_qr(args, nargout),
        "bi_eig" => k::bi_eig(args, nargout),
        "bi_norm" => one(k::bi_norm(args)),
        "bi_cond" => one(k::bi_cond(args)),
        "bi_sparse" => one(k::bi_sparse(args)),
        "bi_full" => one(k::bi_full(args)),
        "bi_speye" => one(k::bi_speye(args)),
        "bi_nnz" => one(k::bi_nnz(args)),
        "bi_issparse" => Ok(vec![k::bi_issparse(args)]),
        "bi_csrmul" => one(k::bi_csrmul(args)),
        "bi_spadd" => one(k::bi_spadd(args)),
        "bi_spscale" => one(k::bi_spscale(args)),
        "bi_sptranspose" => one(k::bi_sptranspose(args)),
        "bi_spindex" => one(k::bi_spindex(args)),
        "bi_spdiag" => one(k::bi_spdiag(args)),
        "bi_assemble" => one(k::bi_assemble(args, &mut check)),
        "bi_pcg" => k::bi_pcg(args, nargout, &mut check),
        "bi_bicgstab" => k::bi_bicgstab(args, nargout, &mut check),
        "bi_eigs" => k::bi_eigs(args, nargout, &mut check),
        "m_plus" => one(k::sparse_plus(&a0, &a1)),
        "m_minus" => one(k::sparse_minus(&a0, &a1)),
        "m_uminus" => one(k::sparse_uminus(&a0)),
        "m_uplus" => Ok(vec![a0]),
        "m_times" => one(k::sparse_times(&a0, &a1)),
        "m_rdivide" => one(k::sparse_rdivide(&a0, &a1)),
        "m_mldivide" => one(k::sparse_mldivide(&a0, &a1, &mut check)),
        "m_transpose" | "m_ctranspose" => one(k::sparse_transpose(&a0)),
        "m_subsref" => one(k::sparse_subsref(&a0, &args[1.min(args.len())..])),
        "m_subsasgn" => one(k::sparse_subsasgn(&a0, &a1, &args[2.min(args.len())..])),
        other => Err(format!("unknown builtin {other}")),
    }
}

#[test]
fn cs_linalg_matches_the_js() {
    let (n, bad) = replay(DATA, &|f, i| {
        let args: Vec<CsVal> = jv::arr(i.get("args")).iter().map(dec).collect();
        let nargout = num(&i["nargout"]) as usize;
        let out = call(f, &args, nargout)?;
        let v = if out.len() == 1 { enc(&out[0]) } else { Value::Array(out.iter().map(enc).collect()) };
        Ok(summ(&strip(&v)))
    });
    assert!(bad.is_empty(), "{} cases, {} wrong:\n{}", n, bad.len(), bad.join("\n"));
    assert!(n > 400);
}

#[test]
fn sparse_checks() {
    let s = Sparse { n: 2, m: 2, row_ptr: vec![0, 2, 3], col: vec![0, 1, 1], val: vec![1.0, 2.0, 3.0] };
    assert!(k::check_sparse(&s).is_ok());
    let bad = Sparse { col: vec![1, 0, 1], ..s.clone() };
    assert!(k::check_sparse(&bad).is_err());
    let worse = Sparse { row_ptr: vec![0, 2], ..s };
    assert!(k::check_sparse(&worse).is_err());
}
