//! `installVla` (lisp/vla.js; CadCraft 0.17.0: `cc_lisp::vla::install`) against the JavaScript: variants, safe arrays, constants,
//! `vlax-*` and `vla-*` through a stand-in drawing. `tests/data/vla_oracle.json` was made by
//! `node vla_oracle.mjs <0.17.0 app dir> > data/vla_oracle.json`; each script runs on one interpreter, every step's result and output compared.

use std::cell::RefCell;
use std::rc::Rc;

use cc_lisp::host::{EntselAns, GetAns, GetKind, GetOpts, HR, Host, HostErr, MakeAns, Pairs, Pv, VlaOp};
use cc_lisp::interp::LFut;
use cc_lisp::value::{EId, VKey, VlaH, lstr};
use serde_json::{Value, json};

#[derive(Default)]
struct Stub;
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
    fn vla(&self, op: VlaOp) -> HR<Pv> {
        let h = |kind: &str, key: Option<VKey>| Pv::Vla(VlaH { kind: kind.into(), key, tag: None });
        Ok(match op {
            VlaOp::Get(_, p) => match p.as_str() {
                "BAD" => return Err(HostErr::Msg("boom".into())),
                "COUNT" => Pv::Int(3),
                "NAME" => Pv::Str("Layer1".into()),
                "CENTER" => Pv::Arr(vec![Pv::Num(1.0), Pv::Num(2.0), Pv::Num(3.0)], Some(5)),
                "VISIBLE" => Pv::Bool(true),
                "HIDDEN" => Pv::Bool(false),
                "PARENT" => h("Doc", Some(VKey::Str("d".into()))),
                "HANDLE" => Pv::E(EId::N(7)),
                "WIDTH" => Pv::Num(2.5),
                "LAYERS" => h("Layers", None),
                _ => Pv::Nil,
            },
            VlaOp::Put(_, p, _) => {
                if p == "BAD" {
                    return Err(HostErr::Msg("cannot put".into()));
                }
                Pv::Nil
            }
            VlaOp::Call(_, m, args) => match m.as_str() {
                "GETBOUNDINGBOX" => Pv::Bbox([0.0, 0.0, 0.0], [1.0, 2.0, 3.0]),
                "ADDLINE" => h("Ent", Some(VKey::Num(9.0))),
                "COUNTARGS" => Pv::Int(i32::try_from(args.len()).unwrap_or(0)),
                "ECHO" => args.into_iter().next().unwrap_or(Pv::Nil),
                _ => Pv::Nil,
            },
            VlaOp::Items(_) => Pv::List(vec![h("Layer", Some(VKey::Str("0".into()))), h("Layer", Some(VKey::Str("A".into())))]),
            VlaOp::Has(_, p, _) => Pv::Bool(p == "NAME" || p == "COUNT"),
            VlaOp::Can(_, m) => Pv::Bool(m == "ADDLINE"),
            VlaOp::FromEname(id) => h(
                "Ent",
                Some(match id {
                    EId::N(n) => VKey::Num(n as f64),
                    EId::S(s) => VKey::Str(s.to_string()),
                }),
            ),
            VlaOp::ToEname(v) => match v.key {
                Some(VKey::Num(n)) => Pv::E(EId::N(n as u64)),
                _ => Pv::Nil,
            },
            VlaOp::Erased(_) => Pv::Bool(false),
        })
    }
}

#[test]
fn vla_matches_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/vla_oracle.json")).unwrap();
    let mut steps_run = 0;
    for (name, steps) in o["scripts"].as_object().unwrap() {
        let out = Rc::new(RefCell::new(String::new()));
        let o2 = Rc::clone(&out);
        let host: Rc<dyn Host> = Rc::new(Stub);
        let mut l = cc_lisp::new_lisp(Some(host), Rc::new(move |s: &str| o2.borrow_mut().push_str(s)));
        for (i, st) in steps.as_array().unwrap().iter().enumerate() {
            let at = format!("{name} step {i} {}", st["step"]);
            out.borrow_mut().clear();
            let res = cc_lisp::block_on(l.eval_text(&lstr(st["step"].as_str().unwrap()))).expect("the stand-in answers at once");
            assert_eq!(res.ok, st["ok"].as_bool().unwrap(), "{at}");
            if res.ok {
                assert_eq!(Value::String(l.show(&res.value, true)), st["value"], "{at}: value");
            } else {
                assert_eq!(res.error.as_deref(), st["error"].as_str(), "{at}: error");
            }
            assert_eq!(out.borrow().trim_end_matches('\n'), st["out"].as_str().unwrap().trim_end_matches('\n'), "{at}: output");
            steps_run += 1;
        }
    }
    assert!(steps_run > 150);
    let _ = json!(null);
}
