//! The LISP side of `vlax-curve-…` (vla.js `installCurves`), `XDROOM` and `GRREAD` (cadfns.js; CadCraft 0.17.0) against the JavaScript.
//! `tests/data/curve_grread_oracle.json` was made by `node curve_grread_oracle.mjs <0.17.0 app dir> > data/curve_grread_oracle.json`:
//! a stand-in drawing side answers from fixed tables (the same ones here) and records what it was asked; each program's value, output,
//! error and the recorded calls are compared.

use std::cell::RefCell;
use std::rc::Rc;

use cc_lisp::host::{EntselAns, GetAns, GetKind, GetOpts, HR, Host, HostErr, MakeAns, Pairs, Pv, VlaOp};
use cc_lisp::interp::LFut;
use cc_lisp::value::{EId, lstr};
use serde_json::{Value, json};

#[derive(Default)]
struct Stub {
    calls: RefCell<Vec<Value>>,
}
fn json_of(p: &Pv) -> Value {
    match p {
        Pv::Num(n) => json!(n),
        Pv::T => json!(true),
        Pv::Nil => json!(false),
        Pv::List(l) => Value::Array(l.iter().map(json_of).collect()),
        Pv::E(EId::N(n)) => json!({ "e": n }),
        _ => Value::Null,
    }
}
fn miss<T>() -> HR<T> {
    Err(HostErr::Missing)
}
impl Host for Stub {
    fn get(&self, _: GetKind, _: GetOpts) -> LFut<HR<GetAns>> {
        Box::pin(async { miss() })
    }
    fn entsel(&self, _: Option<String>, _: Option<String>, _: bool) -> LFut<HR<EntselAns>> {
        Box::pin(async { miss() })
    }
    fn ssget(&self, _: Option<String>, _: Vec<Vec<f64>>, _: Option<Pairs>) -> LFut<HR<Option<Vec<EId>>>> {
        Box::pin(async { miss() })
    }
    fn sssetfirst(&self, _: &[EId]) -> HR<()> {
        miss()
    }
    fn ssgetfirst(&self) -> HR<Option<Vec<EId>>> {
        miss()
    }
    fn command(&self, _: Vec<Pv>, _: bool) -> LFut<HR<()>> {
        Box::pin(async { miss() })
    }
    fn getcname(&self, _: &str) -> HR<Option<String>> {
        miss()
    }
    fn getvar(&self, _: &str) -> HR<Pv> {
        miss()
    }
    fn setvar(&self, _: &str, _: Pv) -> HR<bool> {
        miss()
    }
    fn trans(&self, _: &[f64], _: i32, _: i32, _: bool) -> HR<Vec<f64>> {
        miss()
    }
    fn entget(&self, _: &EId) -> HR<Option<Pairs>> {
        miss()
    }
    fn entmod(&self, _: Pairs) -> HR<bool> {
        miss()
    }
    fn entmake(&self, _: Pairs) -> HR<MakeAns> {
        miss()
    }
    fn entdel(&self, _: &EId) -> HR<bool> {
        miss()
    }
    fn entlast(&self) -> HR<Option<EId>> {
        Ok(Some(EId::N(7)))
    }
    fn entnext(&self, _: Option<&EId>) -> HR<Option<EId>> {
        miss()
    }
    fn handent(&self, _: &str) -> HR<Option<EId>> {
        miss()
    }
    fn tblnext(&self, _: &str, _: bool) -> HR<Option<Pairs>> {
        miss()
    }
    fn tblsearch(&self, _: &str, _: &str, _: bool) -> HR<Option<Pairs>> {
        miss()
    }
    fn tblobjname(&self, _: &str, _: &str) -> HR<Option<EId>> {
        miss()
    }
    fn textbox(&self, _: Pairs) -> HR<Option<[[f64; 3]; 2]>> {
        miss()
    }
    fn osnap(&self, _: &[f64], _: &str) -> HR<Option<Vec<f64>>> {
        miss()
    }
    fn alert(&self, _: &str) -> LFut<HR<()>> {
        Box::pin(async { miss() })
    }
    fn redraw(&self) -> HR<()> {
        miss()
    }
    fn layout_names(&self) -> HR<Vec<String>> {
        miss()
    }
    fn vla(&self, _: VlaOp) -> HR<Pv> {
        miss()
    }
    fn curve(&self, op: &str, obj: &Pv, args: &[Pv]) -> HR<Pv> {
        self.calls
            .borrow_mut()
            .push(json!({ "what": "curve", "op": op, "ref": json_of(obj), "args": args.iter().map(json_of).collect::<Vec<_>>() }));
        let pt = |v: &[f64]| Pv::pt(v);
        match op {
            "GETPOINTATPARAM" => Err(HostErr::Cancel),
            "GETSTARTPOINT" => Ok(pt(&[1.0, 2.0, 3.0])),
            "GETENDPOINT" => Ok(pt(&[4.5, 6.0, 0.0])),
            "GETAREA" => Ok(Pv::Num(12.5)),
            "ISCLOSED" => Ok(Pv::T),
            "ISPLANAR" => Ok(Pv::Nil),
            "GETPARAMATDIST" => Ok(Pv::Num(3.0)),
            "GETFIRSTDERIV" => Ok(pt(&[1.0, 0.0, 0.0])),
            "GETPOINTATDIST" => Err(HostErr::Msg("Automation Error. Not applicable".into())),
            "GETCLOSESTPOINTTO" => Ok(pt(&[0.5, 0.25, 0.0])),
            "GETCLOSESTPOINTTOPROJECTION" => Ok(pt(&[7.0, 8.0, 9.0])),
            "GETPARAMATPOINT" => Ok(Pv::Num(0.0)),
            _ => Ok(Pv::Nil),
        }
    }
    fn xdroom(&self, id: &EId) -> HR<Option<i64>> {
        let n = if let EId::N(n) = id { *n } else { 0 };
        self.calls.borrow_mut().push(json!({ "what": "xdroom", "id": n }));
        Ok(if n == 7 { Some(100) } else { None })
    }
    fn grread(&self, track: bool, bits: i32) -> LFut<HR<Pv>> {
        self.calls.borrow_mut().push(json!({ "what": "grread", "o": { "track": track, "bits": bits } }));
        Box::pin(async move {
            Ok(if track {
                Pv::List(vec![Pv::Int(5), Pv::pt(&[1.0, 2.0, 0.0])])
            } else {
                Pv::List(vec![Pv::Int(3), Pv::pt(&[3.0, 4.0, 0.0])])
            })
        })
    }
}

fn same(a: &Value, b: &Value, path: &str) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap(), y.as_f64().unwrap());
            assert!(x == y || (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{path}: {x} vs {y}");
        }
        (Value::Array(x), Value::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{i}]"));
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: keys");
            for (k, v) in x {
                same(v, y.get(k).unwrap_or(&Value::Null), &format!("{path}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}

#[test]
fn lisp_side_matches() {
    let o: Value = serde_json::from_str(include_str!("data/curve_grread_oracle.json")).unwrap();
    for c in o["cases"].as_array().unwrap() {
        let src = c["src"].as_str().unwrap();
        let stub = Rc::new(Stub::default());
        let out = Rc::new(RefCell::new(String::new()));
        let o2 = Rc::clone(&out);
        let host: Rc<dyn Host> = stub.clone();
        let mut l = cc_lisp::new_lisp(Some(host), Rc::new(move |s: &str| o2.borrow_mut().push_str(s)));
        let r = cc_lisp::block_on(l.eval_text(&lstr(src))).expect("the stand-in answers at once");
        assert_eq!(r.ok, c["ok"].as_bool().unwrap(), "{src}");
        if r.ok {
            assert_eq!(l.show(&r.value, true), c["value"].as_str().unwrap(), "{src}: value");
        } else {
            assert_eq!(r.error.as_deref(), c["error"].as_str(), "{src}: error");
        }
        assert_eq!(out.borrow().trim_end_matches('\n'), c["out"].as_str().unwrap().trim_end_matches('\n'), "{src}: output");
        same(&Value::Array(stub.calls.borrow().clone()), &c["calls"], src);
    }
}
