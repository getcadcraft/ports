//! ifc-civil-site.js (0.17.0) `writeIfcSite` against the JS function run under Node with a recording writer context.
//! Oracle: `node --import <loader> scratch/is_oracle.mjs > tests/data/ifc_civil_site_oracle.json`. The model has fences (posts,
//! panels incl. a zero-length one, rails, pickets incl. a zero-direction one, gates with and without a name, a fence with no members),
//! parcels, landscape elements (cylinders, prism, prisms with a kind override, mesh, no body, property sets of every value kind,
//! string and layered materials, shared element types), and masses (counter-clockwise, clockwise, no id, no floors). Four runs vary
//! which classes the schema has. Every call the function makes into the context, in order, and the final counts are compared.
mod oracle_util;
use cc_civil::ifc_civil_corridors::{Attr, ElementSpec, Id, Prop, PropVal, ShapeRep};
use cc_civil::ifc_civil_site::*;
use cc_civil::js::num_to_string;
use oracle_util::assert_same;
use serde_json::{Value, json};

fn nj(x: f64) -> Value {
    if x.is_finite() { json!(x) } else { Value::Null }
}
fn aj(a: &Attr) -> Value {
    match a {
        Attr::Null => Value::Null,
        Attr::Id(s) | Attr::Raw(s) => json!(s),
    }
}
fn attrs(a: &[(&str, Attr)]) -> Value {
    Value::Array(a.iter().map(|(k, v)| json!([k, aj(v)])).collect())
}
fn list(v: &[f64]) -> Vec<String> {
    v.iter().map(|x| num_to_string(*x)).collect()
}
fn pval(v: &PropVal) -> String {
    match v {
        PropVal::Null => "null".into(),
        PropVal::Num(x) => num_to_string(*x),
        PropVal::Str(s) => s.clone(),
        PropVal::Bool(b) => b.to_string(),
    }
}

struct Rec {
    has: Vec<String>,
    ev: Vec<Value>,
    seq: usize,
    counts: [f64; 5],
}
impl SiteIfcCtx for Rec {
    fn lx(&self, x: f64) -> f64 {
        x - 1000.0
    }
    fn ly(&self, y: f64) -> f64 {
        y - 2000.0
    }
    fn lz(&self, z: f64) -> f64 {
        z - 50.0
    }
    fn origin(&self) -> (f64, f64, f64) {
        (1000.0, 2000.0, 50.0)
    }
    fn m2(&self, a: f64) -> f64 {
        a * 0.09290304
    }
    fn r(&self, x: f64) -> String {
        format!("R({})", num_to_string(x))
    }
    fn e(&self, t: &str) -> String {
        format!("E({t})")
    }
    fn words(&self, t: &str) -> String {
        format!("W({t})")
    }
    fn t_tok(&self, kind: &str, v: &PropVal) -> String {
        format!("T{kind}({})", pval(v))
    }
    fn w_has(&mut self, cls: &str) -> bool {
        self.ev.push(json!(["w_has", cls]));
        self.has.iter().any(|h| h == cls)
    }
    fn o3(&mut self) -> Id {
        "PT(0,0,0)".into()
    }
    fn ax2d0(&mut self) -> Id {
        "AX2D0".into()
    }
    fn c_body(&mut self) -> Id {
        "CBODY".into()
    }
    fn c_foot(&mut self) -> Id {
        "CFOOT".into()
    }
    fn site(&mut self) -> Id {
        "SITE".into()
    }
    fn site_lp(&mut self) -> Id {
        "LP:SITE".into()
    }
    fn site_kids_push(&mut self, el: Id) {
        self.ev.push(json!(["site_kids_push", el]));
    }
    fn put(&mut self, c: Id, el: Id) {
        self.ev.push(json!(["put", c, el]));
    }
    fn root(&mut self, cls: &str, tag: &str, a: &[(&str, Attr)]) -> Id {
        self.ev.push(json!(["root", cls, tag, attrs(a)]));
        format!("R:{tag}")
    }
    fn w_ent(&mut self, cls: &str, a: &[(&str, Attr)]) -> Id {
        self.seq += 1;
        self.ev.push(json!(["w_ent", cls, attrs(a)]));
        format!("W{}", self.seq)
    }
    fn w_pt(&mut self, p: &[f64]) -> Id {
        self.ev.push(json!(["w_pt", p.iter().map(|v| nj(*v)).collect::<Vec<_>>()]));
        format!("PT({})", list(p).join(","))
    }
    fn w_dir(&mut self, d: &[f64]) -> Id {
        self.ev.push(json!(["w_dir", d.iter().map(|v| nj(*v)).collect::<Vec<_>>()]));
        format!("DIR({})", list(d).join(","))
    }
    fn pset(&mut self, objs: &[Id], name: &str, props: &[Prop], tag: &str) {
        let rows: Vec<Value> = props
            .iter()
            .map(|p| {
                let v = match &p.value {
                    PropVal::Null => Value::Null,
                    PropVal::Num(x) => nj(*x),
                    PropVal::Str(s) => json!(s),
                    PropVal::Bool(b) => json!(b),
                };
                json!([p.name, v, p.kind])
            })
            .collect();
        self.ev.push(json!(["pset", objs, name, rows, tag]));
    }
    fn place(&mut self, rel: Option<Id>, at: Option<Id>) -> Id {
        self.ev.push(json!(["place", rel, at]));
        format!("PL:{}|{}", rel.as_deref().unwrap_or("null"), at.as_deref().unwrap_or("undefined"))
    }
    fn element(&mut self, s: ElementSpec) -> Id {
        let extra: Vec<Value> = s.extra.iter().map(|(k, v)| json!([k, aj(v)])).collect();
        self.ev.push(json!(["element", { "cls": s.cls, "pre": s.pre, "name": s.name, "label": s.label, "tag": s.tag, "rep": s.rep, "at": s.at, "extra": extra }]));
        format!("E:{}", s.tag)
    }
    fn shape(&mut self, reps: &[ShapeRep]) -> Id {
        let l: Vec<Value> =
            reps.iter().map(|r| json!({ "context": r.context, "ident": r.ident, "type": r.ty, "items": r.items })).collect();
        self.ev.push(json!(["shape", l]));
        self.seq += 1;
        format!("S{}", self.seq)
    }
    fn tess(&mut self, pos: &[f64], idx: &[f64], closed: bool) -> (String, Id) {
        self.ev.push(json!(["tess", pos.iter().map(|v| nj(*v)).collect::<Vec<_>>(), idx, closed]));
        self.seq += 1;
        ("Tessellated".into(), format!("TS{}", self.seq))
    }
    fn count(&mut self, what: SiteCount) {
        self.counts[what as usize] += 1.0;
    }
    fn count_get(&self, what: SiteCount) -> f64 {
        self.counts[what as usize]
    }
}

#[test]
fn the_site_writer_makes_the_calls_the_javascript_makes() {
    let o: Value = serde_json::from_str(include_str!("data/ifc_civil_site_oracle.json")).unwrap_or(Value::Null);
    let model = o["model"].clone();
    let runs = o["runs"].as_array().cloned().unwrap_or_default();
    assert_eq!(runs.len(), 4);
    for (i, run) in runs.iter().enumerate() {
        let m = if i == 3 {
            json!({ "fences": [], "parcels": [], "landscape": [], "masses": [{ "name": "only", "pts": [{ "x": 0, "y": 0 }, { "x": 1, "y": 0 }, { "x": 1, "y": 1 }], "floors": 1, "floorHeight": 3, "z0": 0 }] })
        } else {
            model.clone()
        };
        let has: Vec<String> =
            run["has"].as_array().cloned().unwrap_or_default().iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
        let mut rec = Rec { has, ev: Vec::new(), seq: 0, counts: [0.0; 5] };
        write_ifc_site(&mut rec, &m);
        let want = run["events"].as_array().cloned().unwrap_or_default();
        assert_eq!(rec.ev.len(), want.len(), "run {i}: number of calls");
        for (k, (w, g)) in want.iter().zip(rec.ev.iter()).enumerate() {
            assert_same(w, g, &format!("run {i} call {k}"));
        }
        let c = &run["counts"];
        assert_same(&c["fences"], &json!(rec.counts[SiteCount::Fences as usize]), "fences");
        assert_same(&c["parcels"], &json!(rec.counts[SiteCount::Parcels as usize]), "parcels");
        assert_same(&c["landscape"], &json!(rec.counts[SiteCount::Landscape as usize]), "landscape");
        assert_same(&c["psets"], &json!(rec.counts[SiteCount::Psets as usize]), "psets");
        assert_same(&c["masses"], &json!(rec.counts[SiteCount::Masses as usize]), "masses");
    }
}
