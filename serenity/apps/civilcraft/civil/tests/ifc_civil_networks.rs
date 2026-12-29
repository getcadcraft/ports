//! ifc-civil-networks.js (0.17.0) `writeIfcNetworks` against the JS function run under Node with a recording writer context.
//! Oracle: `APP=<0.17.0 app folder> node --import ./loader.mjs nw_oracle.mjs > ../data/ifc_civil_networks_oracle.json` from
//! `tests/oracle_js_w4_v4`. The model has a storm network (pipes incl. a vertical one, a zero-length one and one without inverts; round,
//! rectangular and zero-width structures), water mains (every fixture kind and an unknown one, angles of null / 0 / 90, placed and implied),
//! utilities (pipes, a cable, an OpenStreetMap source, a service with no system type, nodes of every kind and an unknown one, an attribution).
//! Four runs vary the unit, the schema's classes, the network type and a model with no members. Every call the function makes into the
//! context, in order, and the final counts are compared.
mod oracle_util;
use cc_civil::ifc_civil_corridors::{Attr, ElementSpec, Id, Prop, PropVal, Qty, ShapeRep};
use cc_civil::ifc_civil_networks::*;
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

struct Rec {
    unit: String,
    has: Vec<String>,
    ev: Vec<Value>,
    seq: usize,
    counts: [f64; 2],
}
impl NetworksIfcCtx for Rec {
    fn lx(&self, x: f64) -> f64 {
        x - 1000.0
    }
    fn ly(&self, y: f64) -> f64 {
        y - 2000.0
    }
    fn lz(&self, z: f64) -> f64 {
        z - 50.0
    }
    fn unit(&self) -> String {
        self.unit.clone()
    }
    fn r(&self, x: f64) -> String {
        format!("R({})", num_to_string(x))
    }
    fn words(&self, t: &str) -> String {
        format!("W({t})")
    }
    fn w_has(&mut self, cls: &str) -> bool {
        self.ev.push(json!(["w_has", cls]));
        self.has.iter().any(|h| h == cls)
    }
    fn o2(&mut self) -> Id {
        "O2".into()
    }
    fn ax2d0(&mut self) -> Id {
        "AX2D0".into()
    }
    fn c_body(&mut self) -> Id {
        "CBODY".into()
    }
    fn site(&mut self) -> Id {
        "SITE".into()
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
    fn qto(&mut self, objs: &[Id], name: &str, qs: &[Qty], tag: &str) {
        let rows: Vec<Value> = qs.iter().map(|q| json!([q.key, q.kind, nj(q.value)])).collect();
        self.ev.push(json!(["qto", objs, name, rows, tag]));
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
    fn count(&mut self, what: NetCount) {
        self.counts[what as usize] += 1.0;
    }
}

#[test]
fn the_networks_writer_makes_the_calls_the_javascript_makes() {
    let o: Value = serde_json::from_str(include_str!("data/ifc_civil_networks_oracle.json")).unwrap_or(Value::Null);
    let runs = o["runs"].as_array().cloned().unwrap_or_default();
    assert_eq!(runs.len(), 4);
    for (i, run) in runs.iter().enumerate() {
        let m = match i {
            2 => o["sanitary"].clone(),
            3 => o["nomembers"].clone(),
            _ => o["model"].clone(),
        };
        let has: Vec<String> =
            run["has"].as_array().cloned().unwrap_or_default().iter().filter_map(|v| v.as_str().map(str::to_string)).collect();
        let mut rec = Rec { unit: run["unit"].as_str().unwrap_or("").into(), has, ev: Vec::new(), seq: 0, counts: [0.0; 2] };
        write_ifc_networks(&mut rec, &m);
        let want = run["events"].as_array().cloned().unwrap_or_default();
        assert_eq!(rec.ev.len(), want.len(), "run {i}: number of calls");
        for (k, (w, g)) in want.iter().zip(rec.ev.iter()).enumerate() {
            assert_same(w, g, &format!("run {i} call {k}"));
        }
        assert_same(&run["counts"]["pipes"], &json!(rec.counts[NetCount::Pipes as usize]), "pipes");
        assert_same(&run["counts"]["structures"], &json!(rec.counts[NetCount::Structures as usize]), "structures");
    }
}
