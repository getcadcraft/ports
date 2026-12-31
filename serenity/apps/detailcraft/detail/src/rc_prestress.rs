//! frame/rc-prestress.js (0.17.0): a check of a simply supported, pretensioned beam under uniform load to ACI 318-19 (SI): the strand
//! stress at jacking, the concrete stresses at transfer and in service, the class (U, T or C), the bending strength, the least strength
//! and the transfer and development lengths. N, mm, MPa; line loads in kN/m (= N/mm); moments in the rows in kN·m; tension positive.
//!
//! [`clean_prestress`] (every figure clamped), [`prestress_check`] (the rows), and the words: [`prestress_num`], [`prestress_value`],
//! [`prestress_limit`], [`prestress_state`], [`prestress_problems`] and [`prestress_table`]. The words come from the catalog through the
//! `t` handed in, as in the JS; a length shown in the user's units is the `len` handed in.

#![allow(clippy::too_many_lines, clippy::many_single_char_names)]

use crate::i18n::F;
use crate::js;
use crate::rc::aci318::{EDITION, beta1, phi_axial_flexure};
use serde_json::{Map, Value, json};

pub const STRAND_TYPES: [&str; 3] = ["low", "relieved", "bar"];
const EPS: f64 = 1e-9;

/// `FPY`: fpy / fpu.
fn fpy_of(t: &str) -> f64 {
    match t {
        "relieved" => 0.85,
        "bar" => 0.80,
        _ => 0.90,
    }
}
/// `GAMMA_P`: Table 20.3.2.3.1.
fn gamma_p(t: &str) -> f64 {
    match t {
        "relieved" => 0.40,
        "bar" => 0.55,
        _ => 0.28,
    }
}

/// `isNum(x)`: a finite number, or a string holding one.
fn is_num(x: Option<&Value>) -> Option<f64> {
    let v = match x {
        Some(Value::Number(n)) => n.as_f64()?,
        Some(Value::String(s)) if !js::trim(s).is_empty() => js::str_to_number(s),
        _ => return None,
    };
    v.is_finite().then_some(v)
}
/// `c(x, d, lo, hi)`: the number held inside [lo, hi]; the default when it is not a number at all.
fn c(x: Option<&Value>, d: f64, lo: f64, hi: f64) -> f64 {
    js::min(hi, js::max(lo, is_num(x).unwrap_or(d)))
}
/// `obj(x)`: the object, or an empty one.
fn obj(x: Option<&Value>) -> Value {
    match x {
        Some(v @ (Value::Object(_) | Value::Array(_))) => v.clone(),
        _ => Value::Object(Map::new()),
    }
}

/// `section`.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub kind: &'static str,
    pub b: f64,
    pub h: f64,
    pub a: f64,
    pub i: f64,
    pub yb: f64,
    pub bw: f64,
    pub hf: f64,
}
/// `strand`.
#[derive(Debug, Clone, PartialEq)]
pub struct Strand {
    pub aps: f64,
    pub fpu: f64,
    pub kind: &'static str,
    pub fpi: Option<f64>,
    pub e_mid: f64,
    pub e_end: Option<f64>,
    pub db: f64,
}
/// What `cleanPrestress` returns.
#[derive(Debug, Clone, PartialEq)]
pub struct Prestress {
    pub section: Section,
    pub strand: Strand,
    pub at_transfer: f64,
    pub total: f64,
    pub fci: f64,
    pub fc: f64,
    pub lambda: f64,
    pub weight: f64,
    pub l: f64,
    pub self_weight: Option<f64>,
    pub w_sd: f64,
    pub w_l: f64,
}
fn opt(x: Option<f64>) -> Value {
    x.map_or(Value::Null, crate::js::n)
}
impl Prestress {
    /// The JS object.
    pub fn to_json(&self) -> Value {
        let (s, st) = (&self.section, &self.strand);
        json!({
            "section": { "kind": s.kind, "b": js::n(s.b), "h": js::n(s.h), "A": js::n(s.a), "I": js::n(s.i), "yb": js::n(s.yb), "bw": js::n(s.bw), "hf": js::n(s.hf) },
            "strand": { "Aps": js::n(st.aps), "fpu": js::n(st.fpu), "type": st.kind, "fpi": opt(st.fpi), "eMid": js::n(st.e_mid), "eEnd": opt(st.e_end), "db": js::n(st.db) },
            "losses": { "atTransfer": js::n(self.at_transfer), "total": js::n(self.total) },
            "concrete": { "fci": js::n(self.fci), "fc": js::n(self.fc), "lambda": js::n(self.lambda), "weight": js::n(self.weight) },
            "L": js::n(self.l),
            "loads": { "selfWeight": opt(self.self_weight), "wSd": js::n(self.w_sd), "wL": js::n(self.w_l) },
        })
    }
}

/// `cleanPrestress(x)`: every figure clamped; `None` when absent.
pub fn clean_prestress(x: &Value) -> Option<Prestress> {
    if !matches!(x, Value::Object(_)) {
        return None;
    }
    let (s, st, lo, co, ld) =
        (obj(x.get("section")), obj(x.get("strand")), obj(x.get("losses")), obj(x.get("concrete")), obj(x.get("loads")));
    let typed = s.get("kind").and_then(Value::as_str) == Some("typed");
    let b = c(s.get("b"), 300.0, 50.0, 10000.0);
    let h = c(s.get("h"), 600.0, 100.0, 5000.0);
    let h3 = h.powf(3.0);
    let section = if typed {
        let yb = c(s.get("yb"), h / 2.0, 0.05 * h, 0.95 * h);
        Section {
            kind: "typed",
            b,
            h,
            a: c(s.get("A"), b * h, 1000.0, 1e8),
            i: c(s.get("I"), b * h3 / 12.0, 1e6, 1e14),
            yb,
            bw: c(s.get("bw"), b, 20.0, b),
            hf: c(s.get("hf"), 0.0, 0.0, h),
        }
    } else {
        Section { kind: "rect", b, h, a: b * h, i: b * h3 / 12.0, yb: h / 2.0, bw: b, hf: 0.0 }
    };
    let fpu = c(st.get("fpu"), 1860.0, 1000.0, 2100.0);
    let (e_lo, e_hi) = (-(h - section.yb), section.yb);
    let kind = st.get("type").and_then(Value::as_str).and_then(|t| STRAND_TYPES.iter().find(|k| **k == t).copied()).unwrap_or("low");
    let strand = Strand {
        aps: c(st.get("Aps"), 592.2, 10.0, 100_000.0),
        fpu,
        kind,
        fpi: is_num(st.get("fpi")).map(|_| c(st.get("fpi"), 0.0, 100.0, fpu)),
        e_mid: c(st.get("eMid"), js::min(200.0, e_hi), e_lo, e_hi),
        e_end: is_num(st.get("eEnd")).map(|_| c(st.get("eEnd"), 0.0, e_lo, e_hi)),
        db: c(st.get("db"), 12.7, 5.0, 50.0),
    };
    let at_transfer = c(lo.get("atTransfer"), 8.0, 0.0, 30.0);
    Some(Prestress {
        section,
        strand,
        at_transfer,
        total: c(lo.get("total"), 20.0, at_transfer, 50.0),
        fci: c(co.get("fci"), 30.0, 10.0, 100.0),
        fc: c(co.get("fc"), 40.0, 17.0, 120.0),
        lambda: c(co.get("lambda"), 1.0, 0.75, 1.0),
        weight: c(co.get("weight"), 24.0, 10.0, 30.0),
        l: c(x.get("L"), 10000.0, 1000.0, 100_000.0),
        self_weight: is_num(ld.get("selfWeight")).map(|_| c(ld.get("selfWeight"), 0.0, 0.0, 1000.0)),
        w_sd: c(ld.get("wSd"), 0.0, 0.0, 1000.0),
        w_l: c(ld.get("wL"), 0.0, 0.0, 1000.0),
    })
}

/// One row of the check.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: String,
    pub clause: String,
    pub value: Option<f64>,
    pub limit: Option<f64>,
    pub op: &'static str,
    pub unit: &'static str,
    /// `ok`, `fail`, `look` or `not-checked`.
    pub state: &'static str,
    pub why: Option<&'static str>,
    pub klass: Option<&'static str>,
}
impl Row {
    fn json(&self) -> Value {
        json!({
            "id": self.id, "clause": self.clause, "value": opt(self.value), "limit": opt(self.limit), "op": self.op, "unit": self.unit,
            "state": self.state, "why": self.why, "vars": self.klass.map_or_else(|| json!({}), |k| json!({ "klass": k })),
        })
    }
}
/// The `figures` of a check; `None` is the JS's `null`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Figures {
    pub a: f64,
    pub i: f64,
    pub st: f64,
    pub sb: f64,
    pub fpi: f64,
    pub fpy: f64,
    pub e_mid: f64,
    pub e_end: f64,
    pub self_weight: f64,
    pub pi: f64,
    pub pe: f64,
    pub msw: f64,
    pub msd: f64,
    pub ml: f64,
    pub mu: f64,
    pub dp: f64,
    pub fse: f64,
    pub beta1: f64,
    pub gamma_p: f64,
    pub rho: Option<f64>,
    pub fps: Option<f64>,
    pub a_depth: Option<f64>,
    pub c_depth: Option<f64>,
    pub eps_t: Option<f64>,
    pub phi: Option<f64>,
    pub phi_mn: Option<f64>,
    pub mcr: Option<f64>,
    pub lt: Option<f64>,
    pub ld: Option<f64>,
    pub flanged: bool,
}
/// What `prestressCheck` returns for figures that were given.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub ok: bool,
    pub rows: Vec<Row>,
    pub klass: &'static str,
    pub figures: Figures,
    pub input: Prestress,
}
/// `prestressCheck(p)`: the check, or `{ ok: false, error: 'no-figures', rows: [] }` (`Err`).
pub type CheckResult = Result<Check, &'static str>;

impl Check {
    /// The JS result object.
    pub fn to_json(&self) -> Value {
        let f = &self.figures;
        json!({
            "ok": self.ok, "rows": self.rows.iter().map(Row::json).collect::<Vec<_>>(), "klass": self.klass,
            "figures": {
                "A": js::n(f.a), "I": js::n(f.i), "St": js::n(f.st), "Sb": js::n(f.sb), "fpi": js::n(f.fpi), "fpy": js::n(f.fpy), "eMid": js::n(f.e_mid),
                "eEnd": js::n(f.e_end), "selfWeight": js::n(f.self_weight), "Pi": js::n(f.pi), "Pe": js::n(f.pe), "Msw": js::n(f.msw), "Msd": js::n(f.msd),
                "ML": js::n(f.ml), "Mu": js::n(f.mu), "dp": js::n(f.dp), "fse": js::n(f.fse), "beta1": js::n(f.beta1), "gammaP": js::n(f.gamma_p),
                "rho": opt(f.rho), "fps": opt(f.fps), "a": opt(f.a_depth), "c": opt(f.c_depth), "epsT": opt(f.eps_t), "phi": opt(f.phi),
                "phiMn": opt(f.phi_mn), "Mcr": opt(f.mcr), "lt": opt(f.lt), "ld": opt(f.ld), "flanged": f.flanged,
            },
            "input": self.input.to_json(),
        })
    }
}
/// The JS result object of a [`CheckResult`].
pub fn check_json(r: &CheckResult) -> Value {
    match r {
        Ok(c) => c.to_json(),
        Err(e) => json!({ "ok": false, "error": e, "rows": [] }),
    }
}

fn cl(n: &str) -> String {
    format!("{EDITION} {n}")
}

fn row(
    rows: &mut Vec<Row>,
    id: &str,
    clause: &str,
    value: Option<f64>,
    limit: Option<f64>,
    unit: &'static str,
    state: &'static str,
) -> usize {
    rows.push(Row { id: id.to_string(), clause: cl(clause), value, limit, op: "<=", unit, state, why: None, klass: None });
    rows.len().saturating_sub(1)
}
fn with(rows: &mut [Row], at: usize, op: &'static str, why: Option<&'static str>) {
    if let Some(r) = rows.get_mut(at) {
        r.op = op;
        r.why = why;
    }
}

/// `prestressCheck(input)`.
pub fn prestress_check(input: &Value) -> CheckResult {
    let p = clean_prestress(input).ok_or("no-figures")?;
    let (sec, strand) = (&p.section, &p.strand);
    let (a, i_, yb, h) = (sec.a, sec.i, sec.yb, sec.h);
    let fpu = strand.fpu;
    let fpi = strand.fpi.unwrap_or(0.75 * fpu);
    let e_mid = strand.e_mid;
    let e_end = strand.e_end.unwrap_or(strand.e_mid);
    let l = p.l;
    let st = i_ / (h - yb);
    let sb = i_ / yb;
    let mut rows: Vec<Row> = Vec::new();
    // strand stress at jacking
    let fpy = fpy_of(strand.kind) * fpu;
    let fpi_max = js::min(0.94 * fpy, 0.80 * fpu);
    row(&mut rows, "strand", "Table 20.3.2.5.1", Some(fpi), Some(fpi_max), "MPa", if fpi <= fpi_max + EPS { "ok" } else { "fail" });

    let w_sw = p.self_weight.unwrap_or(p.weight * a * 1e-6);
    let m = |w: f64| w * l * l / 8.0;
    let (msw, msd, ml) = (m(w_sw), m(p.w_sd), m(p.w_l));
    let stress = |pp: f64, e: f64, mx: f64| -> (f64, f64) { (-pp / a + pp * e / st - mx / st, -pp / a - pp * e / sb + mx / sb) };

    // transfer (24.5.3)
    let pi = strand.aps * fpi * (1.0 - p.at_transfer / 100.0);
    let sq = p.fci.sqrt();
    for (wh, s, kc, kt) in [("mid", stress(pi, e_mid, msw), 0.60, 0.25), ("end", stress(pi, e_end, 0.0), 0.70, 0.50)] {
        for face in ["top", "bottom"] {
            let v = if face == "top" { s.0 } else { s.1 };
            let id = format!("transfer-{wh}-{face}");
            if v > 0.0 {
                let lim = kt * sq;
                let ok = v <= lim + EPS;
                let k = row(&mut rows, &id, "24.5.3.2", Some(v), Some(lim), "MPa", if ok { "ok" } else { "look" });
                if !ok {
                    if let Some(r) = rows.get_mut(k) {
                        r.why = Some("bonded");
                    }
                }
            } else {
                let lim = -kc * p.fci;
                row(&mut rows, &id, "24.5.3.1", Some(v), Some(lim), "MPa", if v >= lim - EPS { "ok" } else { "fail" });
            }
        }
    }

    // service (24.5.2.1, Table 24.5.4.1), at midspan
    let pe = strand.aps * fpi * (1.0 - p.total / 100.0);
    let sus = stress(pe, e_mid, msw + msd);
    let tot = stress(pe, e_mid, msw + msd + ml);
    let root = p.fc.sqrt();
    let ft = tot.1;
    let klass: &'static str = if ft <= 0.62 * root + EPS {
        "U"
    } else if ft <= 1.0 * root + EPS {
        "T"
    } else {
        "C"
    };
    let compression = |rows: &mut Vec<Row>, id: &str, v: f64, k: f64| {
        let lim = -k * p.fc;
        let over = v < lim - EPS;
        let at = row(
            rows,
            id,
            "Table 24.5.4.1",
            Some(v),
            Some(lim),
            "MPa",
            if over {
                "fail"
            } else if klass == "C" {
                "look"
            } else {
                "ok"
            },
        );
        if !over && klass == "C" {
            if let Some(r) = rows.get_mut(at) {
                r.why = Some("cracked");
            }
        }
    };
    compression(&mut rows, "service-sus-top", sus.0, 0.45);
    compression(&mut rows, "service-sus-bottom", sus.1, 0.45);
    compression(&mut rows, "service-total-top", tot.0, 0.60);
    if tot.1 <= 0.0 {
        compression(&mut rows, "service-total-bottom", tot.1, 0.60);
    }
    let at = row(&mut rows, "class", "24.5.2.1", Some(ft), Some(0.62 * root), "MPa", if klass == "C" { "look" } else { "ok" });
    if let Some(r) = rows.get_mut(at) {
        r.why = if klass == "C" {
            Some("cracked")
        } else if klass == "T" {
            Some("class-t")
        } else {
            None
        };
        r.klass = Some(klass);
    }

    // bending strength (22.3, 20.3.2.3.1)
    let d = msw + msd;
    let mu = js::max(1.4 * d, 1.2 * d + 1.6 * ml);
    let dp = (h - yb) + e_mid;
    let fse = fpi * (1.0 - p.total / 100.0);
    let b1 = beta1(p.fc);
    let gp = gamma_p(strand.kind);
    let mut fg = Figures {
        a,
        i: i_,
        st,
        sb,
        fpi,
        fpy,
        e_mid,
        e_end,
        self_weight: w_sw,
        pi,
        pe,
        msw,
        msd,
        ml,
        mu,
        dp,
        fse,
        beta1: b1,
        gamma_p: gp,
        ..Figures::default()
    };
    let mut why: Option<&'static str> = None;
    if fse < 0.5 * fpu - EPS {
        why = Some("low-fse");
    } else if !(dp > 0.0) {
        why = Some("depth");
    }
    if why.is_none() {
        let rho = strand.aps / (sec.b * dp);
        let fps = fpu * (1.0 - (gp / b1) * rho * fpu / p.fc);
        let t = strand.aps * fps;
        let mut a_ = t / (0.85 * p.fc * sec.b);
        let mut mn = t * (dp - a_ / 2.0);
        let mut flanged = false;
        if sec.hf > 0.0 && a_ > sec.hf + EPS && sec.bw < sec.b {
            let cf = 0.85 * p.fc * (sec.b - sec.bw) * sec.hf;
            a_ = (t - cf) / (0.85 * p.fc * sec.bw);
            mn = (t - cf) * (dp - a_ / 2.0) + cf * (dp - sec.hf / 2.0);
            flanged = true;
        }
        let cc = a_ / b1;
        if !(fps >= fse) {
            why = Some("fps");
        } else if !(cc < dp) || a_ > h {
            why = Some("depth");
        } else {
            let eps_t = 0.003 * (dp - cc) / cc;
            let phi = phi_axial_flexure(eps_t, 0.002, false);
            fg.rho = Some(rho);
            fg.fps = Some(fps);
            fg.a_depth = Some(a_);
            fg.c_depth = Some(cc);
            fg.eps_t = Some(eps_t);
            fg.phi = Some(phi);
            fg.phi_mn = Some(phi * mn);
            fg.flanged = flanged;
        }
    }
    let fr = 0.62 * p.lambda * root;
    let mcr = sb * (fr + pe / a + pe * e_mid / sb);
    fg.mcr = Some(mcr);
    if why.is_some() {
        let k1 = row(&mut rows, "strength", "22.3 + 20.3.2.3.1", None, Some(mu / 1e6), "kN·m", "not-checked");
        with(&mut rows, k1, ">=", why);
        let k2 = row(&mut rows, "least", "9.6.2.1", None, Some(1.2 * mcr / 1e6), "kN·m", "not-checked");
        with(&mut rows, k2, ">=", why);
    } else {
        let phi_mn = fg.phi_mn.unwrap_or(f64::NAN);
        let short = phi_mn < mu - EPS;
        let k1 = row(
            &mut rows,
            "strength",
            "22.3 + 20.3.2.3.1",
            Some(phi_mn / 1e6),
            Some(mu / 1e6),
            "kN·m",
            if short {
                "fail"
            } else if fg.flanged {
                "look"
            } else {
                "ok"
            },
        );
        with(&mut rows, k1, ">=", if fg.flanged { Some("flanged") } else { None });
        let k2 = row(
            &mut rows,
            "least",
            "9.6.2.1",
            Some(phi_mn / 1e6),
            Some(1.2 * mcr / 1e6),
            "kN·m",
            if phi_mn < 1.2 * mcr - EPS { "fail" } else { "ok" },
        );
        with(&mut rows, k2, ">=", Some("no-waiver"));
    }

    // lengths (25.4.8.1), for strand
    if strand.kind == "bar" {
        let k1 = row(&mut rows, "transfer-length", "25.4.8.1", None, None, "mm", "not-checked");
        with(&mut rows, k1, "<=", Some("bar"));
        let k2 = row(&mut rows, "development-length", "25.4.8.1", None, None, "mm", "not-checked");
        with(&mut rows, k2, "<=", Some("bar"));
    } else {
        let lt = fse * strand.db / 21.0;
        fg.lt = Some(lt);
        row(&mut rows, "transfer-length", "25.4.8.1", Some(lt), None, "mm", "ok");
        match fg.fps {
            None => {
                let k = row(&mut rows, "development-length", "25.4.8.1", None, Some(l / 2.0), "mm", "not-checked");
                with(&mut rows, k, "<=", why);
            }
            Some(fps) => {
                let ld = lt + (fps - fse) * strand.db / 7.0;
                fg.ld = Some(ld);
                let long = ld > l / 2.0 + EPS;
                let k = row(&mut rows, "development-length", "25.4.8.1", Some(ld), Some(l / 2.0), "mm", if long { "look" } else { "ok" });
                with(&mut rows, k, "<=", if long { Some("development") } else { None });
            }
        }
    }
    for (id, clause) in [("shear", "22.5"), ("torsion", "22.7"), ("deflection", "24.2"), ("end-zone", "25.9")] {
        let k = row(&mut rows, id, clause, None, None, "", "not-checked");
        with(&mut rows, k, "<=", Some("not-built"));
    }
    Ok(Check { ok: !rows.iter().any(|r| r.state == "fail"), rows, klass, figures: fg, input: p })
}

/// `prestressNum(v, unit)`: a row's number as words for the table: '' when there is none. MPa to two places, kN·m to one, mm whole.
pub fn prestress_num(v: Option<f64>, unit: &str) -> String {
    let Some(v) = v.filter(|x| x.is_finite()) else { return String::new() };
    let d = if unit == "mm" {
        0
    } else if unit == "kN·m" {
        1
    } else {
        2
    };
    let s = js::to_fixed(v, d);
    let s = if js::str_to_number(&s) == 0.0 { js::to_fixed(0.0, d) } else { s };
    s.replacen('-', "\u{2212}", 1)
}
/// A length in the user's units.
pub type Len<'a> = Option<&'a dyn Fn(f64) -> String>;
/// `prestressValue(r, len)`.
pub fn prestress_value(r: &Row, len: Len<'_>) -> String {
    if let (true, Some(f), Some(v)) = (r.unit == "mm", len, r.value) {
        return f(v);
    }
    let unit = if r.value.is_none() { "" } else { r.unit };
    js::trim(&format!("{} {}", prestress_num(r.value, r.unit), unit)).to_string()
}
/// `prestressLimit(r, len)`.
pub fn prestress_limit(r: &Row, len: Len<'_>) -> String {
    let Some(limit) = r.limit else { return String::new() };
    let op = if r.op == ">=" {
        "\u{2265} "
    } else if r.id == "strand" || r.unit == "mm" {
        "\u{2264} "
    } else {
        ""
    };
    let body = match (r.unit == "mm", len) {
        (true, Some(f)) => f(limit),
        _ => format!("{} {}", prestress_num(Some(limit), r.unit), r.unit),
    };
    format!("{op}{body}")
}
/// The catalog's `t(key, vars)`.
pub type Words<'a> = &'a dyn Fn(&str, &[(&str, F)]) -> String;
/// `prestressState(r, t)`.
pub fn prestress_state(r: &Row, t: Words<'_>) -> String {
    let mut s = t(&format!("frame.ps.st.{}", r.state), &[]);
    if let Some(w) = r.why {
        s.push_str(": ");
        s.push_str(&t(&format!("frame.ps.why.{w}"), &[]));
    }
    s
}

/// `prestressProblems(res, { t })`: failed rows (errors) and rows to look at (warnings) as shared problems.
pub fn prestress_problems(res: &CheckResult, t: Words<'_>) -> Vec<Value> {
    let Ok(res) = res else { return Vec::new() };
    let mut out = Vec::new();
    for r in &res.rows {
        if r.state != "fail" && r.state != "look" {
            continue;
        }
        let note = match r.why {
            Some(w) => t(&format!("frame.ps.why.{w}"), &[]),
            None => t(&format!("frame.ps.st.{}", r.state), &[]),
        };
        let vars = [
            ("what", F::S(t(&format!("frame.ps.r.{}", r.id), &[]))),
            ("value", F::S(prestress_value(r, None))),
            ("limit", F::S(prestress_limit(r, None))),
            ("note", F::S(note)),
        ];
        let text = t("frame.ps.prob", &vars);
        let jv = |k: &str| match &vars.iter().find(|v| v.0 == k).map(|v| v.1.clone()) {
            Some(F::S(s)) => json!(s),
            _ => Value::Null,
        };
        let r2 = |x: Option<f64>| js::round(x.unwrap_or(0.0) * 100.0) / 100.0;
        out.push(json!({
            "id": format!("concrete.prestress:{}", r.id), "code": "concrete.prestress", "severity": if r.state == "fail" { "error" } else { "warning" },
            "about": [], "source": { "kind": "engine", "name": "detailcraft.frame" }, "clause": r.clause,
            "msg": { "key": "frame.ps.prob", "vars": { "what": jv("what"), "value": jv("value"), "limit": jv("limit"), "note": jv("note") } }, "text": text,
            "req": { "op": r.op, "value": js::n(r2(r.limit)), "unit": r.unit }, "found": { "value": js::n(r2(r.value)), "unit": r.unit },
        }));
    }
    out
}

/// `prestressTable(res, t, len)`: the report table.
pub fn prestress_table(res: &Check, t: Words<'_>, len: Len<'_>) -> Value {
    let mut rows: Vec<Value> = vec![
        json!([t("frame.rc.not-reviewed", &[]), "", "", "", ""]),
        json!([t("frame.ps.r.klass", &[]), res.klass, "", cl("24.5.2.1"), ""]),
    ];
    for r in &res.rows {
        rows.push(json!([
            t(&format!("frame.ps.r.{}", r.id), &[]),
            prestress_value(r, len),
            prestress_limit(r, len),
            r.clause,
            prestress_state(r, t)
        ]));
    }
    json!({
        "title": t("frame.ps.title", &[]),
        "head": [t("frame.ps.what", &[]), t("frame.rep.value", &[]), t("frame.ps.limit", &[]), t("frame.des.clause", &[]), t("frame.des.state", &[])],
        "numeric": [1, 2], "rows": rows,
    })
}
