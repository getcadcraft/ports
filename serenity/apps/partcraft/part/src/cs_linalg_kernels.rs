//! The solver kernels cs-lib-linalg.js wraps (its "solver-module adapter"): `ic0` and `csrPcg` of thermal.js, `rcm` of
//! tetfea.js and the smoothed-aggregation `buildAMG` of amg.js. Private copies for [`crate::cs_linalg`]: only what the
//! linear-algebra builtins call, with the JS operation order kept so the numbers agree.

use crate::js;

/// A preconditioner: `apply(r, z)` writes M⁻¹ r into z.
pub struct Prec {
    /// The name scripts read from `info.prec`.
    pub kind: String,
    pub shift: f64,
    pub levels: Vec<(usize, usize)>,
    f: Box<dyn FnMut(&[f64], &mut [f64])>,
}

impl Prec {
    pub fn new(kind: &str, f: Box<dyn FnMut(&[f64], &mut [f64])>) -> Prec {
        Prec { kind: kind.to_string(), shift: 0.0, levels: Vec::new(), f }
    }
    pub fn apply(&mut self, r: &[f64], z: &mut [f64]) {
        (self.f)(r, z)
    }
}

/// `pos(P, r, c)`: the place of column c in row r, or None.
fn pos(row_ptr: &[usize], cols: &[usize], r: usize, c: usize) -> Option<usize> {
    let mut lo = row_ptr[r] as isize;
    let mut hi = row_ptr[r + 1] as isize - 1;
    while lo <= hi {
        let m = ((lo + hi) >> 1) as usize;
        let v = cols[m];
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
}

/// `ic0(P, val)`: IC(0) on the lower part of a CSR matrix; a diagonal shift is added on breakdown (Jacobi as the last resort).
pub fn ic0(n: usize, row_ptr: &[usize], cols: &[usize], val: &[f64]) -> Prec {
    let diag: Vec<Option<usize>> = (0..n).map(|r| pos(row_ptr, cols, r, r)).collect();
    let mut shift = 0.0_f64;
    for _attempt in 0..8 {
        let mut l = vec![0.0; val.len()];
        let mut ok = true;
        let mut i = 0;
        while i < n && ok {
            // a missing diagonal: the JS loop `p <= -1` never runs
            let dp: isize = diag[i].map_or(-1, |d| d as isize);
            let mut p = row_ptr[i] as isize;
            while p <= dp {
                let pu = p as usize;
                let j = cols[pu];
                let mut s = val[pu] * if j == i { 1.0 + shift } else { 1.0 };
                let (mut a, mut b) = (row_ptr[i], row_ptr[j]);
                let djp: isize = diag[j].map_or(-1, |d| d as isize);
                while (a as isize) < p && (b as isize) < djp {
                    let (ca, cb) = (cols[a], cols[b]);
                    if ca == cb {
                        s -= l[a] * l[b];
                        a += 1;
                        b += 1;
                    } else if ca < cb {
                        a += 1;
                    } else {
                        b += 1;
                    }
                }
                if j == i {
                    if !(s > 0.0) {
                        ok = false;
                        break;
                    }
                    l[pu] = s.sqrt();
                } else {
                    l[pu] = s / diag[j].map_or(f64::NAN, |d| l[d]);
                }
                p += 1;
            }
            i += 1;
        }
        if ok {
            let rp = row_ptr.to_vec();
            let cs = cols.to_vec();
            let dg = diag.clone();
            let mut y = vec![0.0; n];
            let mut pr = Prec::new(
                "ic0",
                Box::new(move |r: &[f64], z: &mut [f64]| {
                    let ld = |i: usize| dg[i].map_or(f64::NAN, |d| l[d]);
                    let dp = |i: usize| dg[i].map_or(-1isize, |d| d as isize);
                    for i in 0..n {
                        let mut s = r[i];
                        let mut p = rp[i] as isize;
                        while p < dp(i) {
                            s -= l[p as usize] * y[cs[p as usize]];
                            p += 1;
                        }
                        y[i] = s / ld(i);
                    }
                    z[..n].copy_from_slice(&y[..n]);
                    for i in (0..n).rev() {
                        z[i] /= ld(i);
                        let zi = z[i];
                        let mut p = rp[i] as isize;
                        while p < dp(i) {
                            z[cs[p as usize]] -= l[p as usize] * zi;
                            p += 1;
                        }
                    }
                }),
            );
            pr.shift = shift;
            return pr;
        }
        shift = if shift != 0.0 { shift * 4.0 } else { 1e-3 };
    }
    let inv: Vec<f64> = diag.iter().map(|d| 1.0 / d.map_or(f64::NAN, |d| val[d])).collect();
    let mut pr = Prec::new(
        "ic0",
        Box::new(move |r: &[f64], z: &mut [f64]| {
            for i in 0..r.len() {
                z[i] = r[i] * inv[i];
            }
        }),
    );
    pr.shift = f64::INFINITY;
    pr
}

/// `csrMul(P, val, x, y)`.
pub fn csr_mul(n: usize, row_ptr: &[usize], cols: &[usize], val: &[f64], x: &[f64], y: &mut [f64]) {
    for r in 0..n {
        let mut s = 0.0;
        for k in row_ptr[r]..row_ptr[r + 1] {
            s += val[k] * x[cols[k]];
        }
        y[r] = s;
    }
}

/// What `csrPcg` answers.
pub struct PcgOut {
    pub x: Vec<f64>,
    pub iterations: usize,
    pub residual: f64,
    pub converged: bool,
}

/// `csrPcg(P, val, b, {x0, tol, maxIter, prec, cancelled})`. `cancelled` answers true to stop ("Canceled") or fails with the
/// error it raises (the script's budget check).
#[allow(clippy::too_many_arguments)]
pub fn csr_pcg(
    n: usize,
    row_ptr: &[usize],
    cols: &[usize],
    val: &[f64],
    b: &[f64],
    x0: Option<&[f64]>,
    tol: f64,
    max_iter: usize,
    prec: &mut Prec,
    cancelled: &mut dyn FnMut() -> Result<bool, String>,
) -> Result<PcgOut, String> {
    let mut x: Vec<f64> = x0.map_or_else(|| vec![0.0; n], <[f64]>::to_vec);
    let (mut r, mut z, mut p, mut q) = (vec![0.0; n], vec![0.0; n], vec![0.0; n], vec![0.0; n]);
    let mut bn = 0.0;
    for v in b.iter().take(n) {
        bn += v * v;
    }
    bn = js::sqrt(bn);
    if bn == 0.0 {
        return Ok(PcgOut { x: vec![0.0; n], iterations: 0, residual: 0.0, converged: true });
    }
    csr_mul(n, row_ptr, cols, val, &x, &mut q);
    for i in 0..n {
        r[i] = b[i] - q[i];
    }
    prec.apply(&r, &mut z);
    p.copy_from_slice(&z);
    let mut rz = 0.0;
    for i in 0..n {
        rz += r[i] * z[i];
    }
    let cap = if max_iter != 0 { max_iter } else { js::max(1000.0, 10.0 * js::round((n as f64).cbrt()) * 10.0) as usize };
    let mut it = 0;
    let mut res = 1.0;
    while it < cap {
        let mut rn = 0.0;
        for v in &r {
            rn += v * v;
        }
        res = rn.sqrt() / bn;
        if res < tol {
            break;
        }
        if it & 31 == 0 && cancelled()? {
            return Err("Canceled".to_string());
        }
        csr_mul(n, row_ptr, cols, val, &p, &mut q);
        let mut pq = 0.0;
        for i in 0..n {
            pq += p[i] * q[i];
        }
        if !(pq > 0.0) {
            break;
        }
        let a = rz / pq;
        for i in 0..n {
            x[i] += a * p[i];
            r[i] -= a * q[i];
        }
        prec.apply(&r, &mut z);
        let mut rz2 = 0.0;
        for i in 0..n {
            rz2 += r[i] * z[i];
        }
        let beta = rz2 / rz;
        rz = rz2;
        for i in 0..n {
            p[i] = z[i] + beta * p[i];
        }
        it += 1;
    }
    Ok(PcgOut { x, iterations: it, residual: res, converged: res < tol })
}

/// `rcm(n, ptr, adj)`: reverse Cuthill–McKee order of a graph (CSR adjacency) → perm (new index of each old node).
pub fn rcm(n: usize, ptr: &[usize], adj: &[usize]) -> Vec<usize> {
    let deg: Vec<usize> = (0..n).map(|i| ptr[i + 1] - ptr[i]).collect();
    let mut order: Vec<usize> = Vec::with_capacity(n);
    let mut seen = vec![false; n];
    let mut by_deg: Vec<usize> = (0..n).collect();
    by_deg.sort_by_key(|&i| deg[i]);
    for &s0 in &by_deg {
        if seen[s0] {
            continue;
        }
        // a pseudo-peripheral start: the last node of a BFS from s0 (one pass)
        let mut q = vec![s0];
        let mut sn = std::collections::HashSet::new();
        sn.insert(s0);
        let mut h = 0;
        while h < q.len() {
            for k in ptr[q[h]]..ptr[q[h] + 1] {
                let w = adj[k];
                if !seen[w] && sn.insert(w) {
                    q.push(w);
                }
            }
            h += 1;
        }
        let s = q[q.len() - 1];
        seen[s] = true;
        let mut q = vec![s];
        let mut h = 0;
        while h < q.len() {
            let v = q[h];
            let mut nb = Vec::new();
            for k in ptr[v]..ptr[v + 1] {
                let w = adj[k];
                if !seen[w] {
                    seen[w] = true;
                    nb.push(w);
                }
            }
            nb.sort_by_key(|&a| deg[a]);
            q.extend(nb);
            h += 1;
        }
        order.extend(q);
    }
    let mut perm = vec![0usize; n];
    for i in 0..n {
        perm[order[n - 1 - i]] = i;
    }
    perm
}

// ───────────────────────────────────────────────────────────────────────────────────────────────── amg.js

/// A full CSR (both triangles), columns sorted: `{ n, ptr, col, val }`.
#[derive(Clone, Debug, Default)]
pub struct Csr {
    pub n: usize,
    pub ptr: Vec<usize>,
    pub col: Vec<usize>,
    pub val: Vec<f64>,
}

/// `sortRow(C, V, a, b)`: insertion sort of one row by column.
fn sort_row(c: &mut [usize], v: &mut [f64], a: usize, b: usize) {
    for i in a + 1..b {
        let (ci, vi) = (c[i], v[i]);
        let mut j = i as isize - 1;
        while j >= a as isize && c[j as usize] > ci {
            c[j as usize + 1] = c[j as usize];
            v[j as usize + 1] = v[j as usize];
            j -= 1;
        }
        c[(j + 1) as usize] = ci;
        v[(j + 1) as usize] = vi;
    }
}

/// `fullFromLower(N, rp, col, val)`: lower-triangle CSR (diagonal last in each row) → full CSR.
pub fn full_from_lower(n: usize, rp: &[usize], col: &[usize], val: &[f64]) -> Csr {
    let mut cnt = vec![0usize; n + 1];
    for r in 0..n {
        cnt[r + 1] += rp[r + 1] - rp[r];
        for k in rp[r]..rp[r + 1] - 1 {
            cnt[col[k] + 1] += 1;
        }
    }
    for r in 0..n {
        cnt[r + 1] += cnt[r];
    }
    let ptr = cnt.clone();
    let mut fill = cnt[..n].to_vec();
    let mut c = vec![0usize; ptr[n]];
    let mut v = vec![0.0; ptr[n]];
    for r in 0..n {
        for k in rp[r]..rp[r + 1] {
            let cc = col[k];
            c[fill[r]] = cc;
            v[fill[r]] = val[k];
            fill[r] += 1;
            if cc != r {
                c[fill[cc]] = r;
                v[fill[cc]] = val[k];
                fill[cc] += 1;
            }
        }
    }
    for r in 0..n {
        sort_row(&mut c, &mut v, ptr[r], ptr[r + 1]);
    }
    Csr { n, ptr, col: c, val: v }
}

/// `spgemm(A, B, ncols)`: C = A·B (CSR, B with ncols columns).
pub fn spgemm(a: &Csr, b: &Csr, ncols: usize) -> Csr {
    let mut ptr = vec![0usize; a.n + 1];
    let mut mark: Vec<isize> = vec![-1; ncols];
    let mut acc = vec![0.0; ncols];
    let mut list = vec![0usize; ncols];
    let (mut gc, mut gv): (Vec<usize>, Vec<f64>) = (Vec::new(), Vec::new());
    for i in 0..a.n {
        let mut m = 0;
        for k in a.ptr[i]..a.ptr[i + 1] {
            let (av, r) = (a.val[k], a.col[k]);
            for q in b.ptr[r]..b.ptr[r + 1] {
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
        for t in 0..m {
            gc.push(list[t]);
            gv.push(acc[list[t]]);
        }
        ptr[i + 1] = gc.len();
    }
    Csr { n: a.n, ptr, col: gc, val: gv }
}

/// `transpose(A, ncols)`: of an n × ncols CSR → ncols × n.
pub fn transpose(a: &Csr, ncols: usize) -> Csr {
    let mut ptr = vec![0usize; ncols + 1];
    for k in 0..a.col.len() {
        ptr[a.col[k] + 1] += 1;
    }
    for c in 0..ncols {
        ptr[c + 1] += ptr[c];
    }
    let mut fill = ptr[..ncols].to_vec();
    let mut col = vec![0usize; a.col.len()];
    let mut val = vec![0.0; a.col.len()];
    for r in 0..a.n {
        for k in a.ptr[r]..a.ptr[r + 1] {
            let c = a.col[k];
            let p = fill[c];
            fill[c] += 1;
            col[p] = r;
            val[p] = a.val[k];
        }
    }
    Csr { n: ncols, ptr, col, val }
}

/// `gaussSeidel(M, diag, b, x, forward)`: one sweep, x updated in place.
pub fn gauss_seidel(m: &Csr, diag: &[f64], b: &[f64], x: &mut [f64], forward: bool) {
    let sweep = |r: usize, x: &mut [f64]| {
        let mut s = b[r];
        for k in m.ptr[r]..m.ptr[r + 1] {
            let c = m.col[k];
            if c != r {
                s -= m.val[k] * x[c];
            }
        }
        x[r] = if diag[r] != 0.0 { s / diag[r] } else { 0.0 };
    };
    if forward {
        for r in 0..m.n {
            sweep(r, x);
        }
    } else {
        for r in (0..m.n).rev() {
            sweep(r, x);
        }
    }
}

/// `csrMul(A, x, y)` on a full CSR.
pub fn csr_mul_full(a: &Csr, x: &[f64], y: &mut [f64]) {
    csr_mul(a.n, &a.ptr, &a.col, &a.val, x, y)
}

/// `aggregate(ng, strong, nbr)`: greedy aggregation of a graph → (agg, na).
fn aggregate(ng: usize, strong: &[Vec<usize>], nbr: &[Vec<(usize, f64)>]) -> (Vec<isize>, usize) {
    let mut agg = vec![-1isize; ng];
    let mut na = 0usize;
    for g in 0..ng {
        if agg[g] >= 0 || strong[g].is_empty() || strong[g].iter().any(|&h| agg[h] >= 0) {
            continue;
        }
        agg[g] = na as isize;
        for &h in &strong[g] {
            agg[h] = na as isize;
        }
        na += 1;
    }
    for g in 0..ng {
        if agg[g] >= 0 {
            continue;
        }
        let (mut best, mut bw) = (-1isize, 0.0);
        let st: std::collections::HashSet<usize> = strong[g].iter().copied().collect();
        for &(h, w) in &nbr[g] {
            if agg[h] >= 0 && w > bw && st.contains(&h) {
                bw = w;
                best = agg[h];
            }
        }
        if best >= 0 {
            agg[g] = best;
        }
    }
    for g in 0..ng {
        if agg[g] >= 0 {
            continue;
        }
        agg[g] = na as isize;
        for &h in &strong[g] {
            if agg[h] < 0 {
                agg[h] = na as isize;
            }
        }
        na += 1;
    }
    (agg, na)
}

/// `csrFromRows(rows)`: rows of (column, value) pairs → CSR with sorted rows.
fn csr_from_rows(rows: &[Vec<(usize, f64)>]) -> Csr {
    let n = rows.len();
    let mut ptr = vec![0usize; n + 1];
    for r in 0..n {
        ptr[r + 1] = ptr[r] + rows[r].len();
    }
    let mut col = vec![0usize; ptr[n]];
    let mut val = vec![0.0; ptr[n]];
    for r in 0..n {
        for (i, &(c, v)) in rows[r].iter().enumerate() {
            col[ptr[r] + i] = c;
            val[ptr[r] + i] = v;
        }
        sort_row(&mut col, &mut val, ptr[r], ptr[r + 1]);
    }
    Csr { n, ptr, col, val }
}

/// `addCsr(A, B)`.
fn add_csr(a: &Csr, b: &Csr) -> Csr {
    let (mut gc, mut gv): (Vec<usize>, Vec<f64>) = (Vec::new(), Vec::new());
    let mut ptr = vec![0usize; a.n + 1];
    for r in 0..a.n {
        let (mut i, mut j) = (a.ptr[r], b.ptr[r]);
        let (ie, je) = (a.ptr[r + 1], b.ptr[r + 1]);
        while i < ie || j < je {
            if j >= je || (i < ie && a.col[i] < b.col[j]) {
                gc.push(a.col[i]);
                gv.push(a.val[i]);
                i += 1;
            } else if i >= ie || b.col[j] < a.col[i] {
                gc.push(b.col[j]);
                gv.push(b.val[j]);
                j += 1;
            } else {
                gc.push(a.col[i]);
                gv.push(a.val[i] + b.val[j]);
                i += 1;
                j += 1;
            }
        }
        ptr[r + 1] = gc.len();
    }
    Csr { n: a.n, ptr, col: gc, val: gv }
}

/// `powerMax(A, diag)`: λmax of D⁻¹A by power iteration (15 steps, +5 % margin).
fn power_max(a: &Csr, diag: &[f64]) -> f64 {
    let mut x = vec![0.0; a.n];
    let mut y = vec![0.0; a.n];
    let mut lam = 1.0;
    let mut s = 7.0_f64;
    for v in x.iter_mut() {
        s = (s * 16807.0) % 2147483647.0;
        *v = s / 2147483647.0 - 0.5;
    }
    for _ in 0..15 {
        csr_mul_full(a, &x, &mut y);
        for i in 0..a.n {
            y[i] = if diag[i] != 0.0 { y[i] / diag[i] } else { 0.0 };
        }
        let (mut nx, mut ny) = (0.0, 0.0);
        for i in 0..a.n {
            nx += x[i] * x[i];
            ny += y[i] * y[i];
        }
        lam = (ny / if nx != 0.0 { nx } else { 1.0 }).sqrt();
        let l = if ny.sqrt() != 0.0 { ny.sqrt() } else { 1.0 };
        for i in 0..a.n {
            x[i] = y[i] / l;
        }
    }
    1.05 * lam
}

struct Level {
    a: Csr,
    n: usize,
    diag: Vec<f64>,
    p: Option<Csr>,
    pt: Option<Csr>,
}

/// `buildAMG(A, groups, B, {theta 0.08, coarse 600, maxLevels 12, merge [0], smooth [true, false]})` → the V-cycle as a
/// preconditioner (`levels` = (n, nnz) of each).
pub fn build_amg(a: &Csr, groups: &[usize], b: &[Vec<f64>]) -> Prec {
    let (theta, coarse, max_levels) = (0.08, 600usize, 12usize);
    let merge = [0usize];
    let smooth = [true, false];
    let mut levels: Vec<Level> = Vec::new();
    let mut cur = a.clone();
    let mut grp: Vec<usize> = groups.to_vec();
    let mut bc: Vec<Vec<f64>> = b.to_vec();
    loop {
        let n = cur.n;
        let mut diag = vec![0.0; n];
        for r in 0..n {
            for k in cur.ptr[r]..cur.ptr[r + 1] {
                if cur.col[k] == r {
                    diag[r] = cur.val[k];
                }
            }
        }
        levels.push(Level { a: cur.clone(), n, diag, p: None, pt: None });
        let li = levels.len() - 1;
        if n <= coarse || levels.len() >= max_levels {
            break;
        }
        let ng = grp.len() - 1;
        let mut gof = vec![0usize; n];
        for g in 0..ng {
            for d in grp[g]..grp[g + 1] {
                gof[d] = g;
            }
        }
        let mut gd = vec![0.0; ng];
        let mut nbr: Vec<Vec<(usize, f64)>> = vec![Vec::new(); ng];
        let mut acc = vec![0.0; ng];
        let mut mark: Vec<isize> = vec![-1; ng];
        for g in 0..ng {
            let mut lst: Vec<usize> = Vec::new();
            for r in grp[g]..grp[g + 1] {
                for k in cur.ptr[r]..cur.ptr[r + 1] {
                    let h = gof[cur.col[k]];
                    if mark[h] != g as isize {
                        mark[h] = g as isize;
                        acc[h] = 0.0;
                        lst.push(h);
                    }
                    acc[h] += cur.val[k] * cur.val[k];
                }
            }
            for &h in &lst {
                if h == g {
                    gd[g] = acc[h].sqrt();
                } else {
                    nbr[g].push((h, acc[h].sqrt()));
                }
            }
        }
        let strong: Vec<Vec<usize>> = nbr
            .iter()
            .enumerate()
            .map(|(g, l)| l.iter().filter(|(h, w)| *w > theta * (gd[g] * gd[*h]).sqrt()).map(|(h, _)| *h).collect())
            .collect();
        let (mut agg, mut na) = aggregate(ng, &strong, &nbr);
        for _mp in 0..merge.get(levels.len() - 1).copied().unwrap_or(0) {
            let mut sa: Vec<Vec<usize>> = vec![Vec::new(); na];
            for g in 0..ng {
                for &h in &strong[g] {
                    if agg[h] != agg[g] && !sa[agg[g] as usize].contains(&(agg[h] as usize)) {
                        sa[agg[g] as usize].push(agg[h] as usize);
                    }
                }
            }
            let n2: Vec<Vec<(usize, f64)>> = sa.iter().map(|l| l.iter().map(|&h| (h, 1.0)).collect()).collect();
            let (ragg, rna) = aggregate(na, &sa, &n2);
            for g in 0..ng {
                agg[g] = ragg[agg[g] as usize];
            }
            na = rna;
        }
        if na >= ng {
            break;
        }
        let mut members: Vec<Vec<usize>> = vec![Vec::new(); na];
        for g in 0..ng {
            members[agg[g] as usize].push(g);
        }
        let nb = bc.len();
        let mut rows_p: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
        let mut new_b: Vec<Vec<f64>> = Vec::new();
        let mut cgrp = vec![0usize];
        let mut nc = 0usize;
        for ag in 0..na {
            let mut dofs: Vec<usize> = Vec::new();
            for &g in &members[ag] {
                for d in grp[g]..grp[g + 1] {
                    dofs.push(d);
                }
            }
            let m = dofs.len();
            let mut q: Vec<Vec<f64>> = bc.iter().map(|bv| dofs.iter().map(|&d| bv[d]).collect()).collect();
            let mut rr: Vec<Vec<f64>> = Vec::new();
            let mut scale = 0.0_f64;
            for qq in &q {
                for v in qq {
                    scale = js::max(scale, v.abs());
                }
            }
            let mut kept: Vec<usize> = Vec::new();
            for j in 0..nb {
                let mut r = vec![0.0; nb];
                for _t in 0..2 {
                    for &i in &kept {
                        let mut s = 0.0;
                        for k in 0..m {
                            s += q[i][k] * q[j][k];
                        }
                        r[i] += s;
                        for k in 0..m {
                            let qi = q[i][k];
                            q[j][k] -= s * qi;
                        }
                    }
                }
                let mut l = 0.0;
                for k in 0..m {
                    l += q[j][k] * q[j][k];
                }
                l = l.sqrt();
                if l > 1e-10 * js::max(scale, 1e-300) * (m as f64).sqrt() {
                    for k in 0..m {
                        q[j][k] /= l;
                    }
                    r[j] = l;
                    kept.push(j);
                }
                rr.push(r);
            }
            for (ci, &i) in kept.iter().enumerate() {
                let c = nc + ci;
                for (k, &d) in dofs.iter().enumerate() {
                    if q[i][k] != 0.0 {
                        rows_p[d].push((c, q[i][k]));
                    }
                }
            }
            for &i in &kept {
                let row: Vec<f64> = (0..nb).map(|j| rr[j][i]).collect();
                new_b.push(row);
            }
            nc += kept.len();
            cgrp.push(nc);
        }
        if nc == 0 {
            break;
        }
        let pt = csr_from_rows(&rows_p);
        let mut p = pt.clone();
        let do_smooth = smooth.get(levels.len() - 1).copied().unwrap_or(smooth[smooth.len() - 1]);
        if do_smooth {
            let lam = power_max(&cur, &levels[li].diag);
            let w = 4.0 / (3.0 * lam);
            let mut ap = spgemm(&cur, &pt, nc);
            for r in 0..cur.n {
                let s = if levels[li].diag[r] > 0.0 { w / levels[li].diag[r] } else { 0.0 };
                for k in ap.ptr[r]..ap.ptr[r + 1] {
                    ap.val[k] *= -s;
                }
            }
            p = add_csr(&pt, &ap);
        }
        let ptm = transpose(&p, nc);
        let next = spgemm(&ptm, &spgemm(&cur, &p, nc), nc);
        levels[li].p = Some(p);
        levels[li].pt = Some(ptm);
        cur = next;
        grp = cgrp;
        bc = (0..nb).map(|j| new_b.iter().map(|row| row[j]).collect()).collect();
    }
    // coarsest: dense Cholesky (with a tiny shift if singular)
    let last = &levels[levels.len() - 1];
    let n = last.n;
    let mut dm = vec![0.0; n * n];
    for r in 0..n {
        for k in last.a.ptr[r]..last.a.ptr[r + 1] {
            dm[r * n + last.a.col[k]] = last.a.val[k];
        }
    }
    let mut dmax = 0.0_f64;
    for i in 0..n {
        dmax = js::max(dmax, dm[i * n + i]);
    }
    for i in 0..n {
        for j in 0..=i {
            let mut s = dm[i * n + j];
            for k in 0..j {
                s -= dm[i * n + k] * dm[j * n + k];
            }
            if i == j {
                dm[i * n + i] = if s > 1e-12 * dmax { s } else { 1e-12 * dmax + s.abs() }.sqrt();
            } else {
                dm[i * n + j] = s / dm[j * n + j];
            }
        }
    }
    let info: Vec<(usize, usize)> = levels.iter().map(|l| (l.n, l.a.col.len())).collect();
    let nl = levels.len();
    let mut work: Vec<(Vec<f64>, Vec<f64>, Vec<f64>)> = levels.iter().map(|l| (vec![0.0; l.n], vec![0.0; l.n], vec![0.0; l.n])).collect();
    let mut pr = Prec::new(
        &format!("amg ({nl} levels)"),
        Box::new(move |r: &[f64], z: &mut [f64]| {
            amg_cycle(&levels, &dm, &mut work, 0, r, z);
        }),
    );
    pr.levels = info;
    pr
}

fn coarse_solve(dm: &[f64], n: usize, b: &[f64], x: &mut [f64]) {
    for i in 0..n {
        let mut s = b[i];
        for k in 0..i {
            s -= dm[i * n + k] * x[k];
        }
        x[i] = s / dm[i * n + i];
    }
    for i in (0..n).rev() {
        let mut s = x[i];
        for k in i + 1..n {
            s -= dm[k * n + i] * x[k];
        }
        x[i] = s / dm[i * n + i];
    }
}

/// `cycle(l, b, x)`: a V-cycle, one symmetric Gauss–Seidel sweep before (forward) and after (backward).
#[allow(clippy::type_complexity)]
fn amg_cycle(levels: &[Level], dm: &[f64], work: &mut [(Vec<f64>, Vec<f64>, Vec<f64>)], l: usize, b: &[f64], x: &mut [f64]) {
    let lev = &levels[l];
    if l == levels.len() - 1 {
        coarse_solve(dm, lev.n, b, x);
        return;
    }
    for v in x.iter_mut() {
        *v = 0.0;
    }
    gauss_seidel(&lev.a, &lev.diag, b, x, true);
    let mut r = std::mem::take(&mut work[l].0);
    csr_mul_full(&lev.a, x, &mut r);
    for i in 0..lev.n {
        r[i] = b[i] - r[i];
    }
    let mut bcv = std::mem::take(&mut work[l + 1].2);
    let mut xc = std::mem::take(&mut work[l + 1].1);
    if let (Some(p), Some(pt)) = (&lev.p, &lev.pt) {
        csr_mul_full(pt, &r, &mut bcv);
        amg_cycle(levels, dm, work, l + 1, &bcv, &mut xc);
        // e shares work[l].r with r in the JS: r is no longer needed
        csr_mul_full(p, &xc, &mut r);
        for i in 0..lev.n {
            x[i] += r[i];
        }
    }
    work[l + 1].2 = bcv;
    work[l + 1].1 = xc;
    work[l].0 = r;
    gauss_seidel(&lev.a, &lev.diag, b, x, false);
}
