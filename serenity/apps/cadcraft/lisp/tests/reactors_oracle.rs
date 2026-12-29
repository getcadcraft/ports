//! The nine `VLR-*` reactor functions and `L.react` (lisp/reactors.js; CadCraft 0.17.0) against the JavaScript.
//! `tests/data/reactors_oracle.json` was made by `node reactors_oracle.mjs <0.17.0 app dir> > data/reactors_oracle.json`: each
//! script runs on one interpreter; every step's result, output and the reactor counts the drawing side was told are compared.

use std::cell::RefCell;
use std::rc::Rc;

use cc_lisp::host::{EntselAns, GetAns, GetKind, GetOpts, HR, Host, HostErr, MakeAns, Pairs, Pv, VlaOp};
use cc_lisp::interp::LFut;
use cc_lisp::reactors::ReactEvent;
use cc_lisp::value::{EId, lstr};
use serde_json::{Value, json};

#[derive(Default)]
struct Stub {
    changed: RefCell<Vec<Value>>,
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
    fn reactors_changed(&self, c: usize, d: usize, o: usize) {
        self.changed.borrow_mut().push(json!({ "cmd": c, "db": d, "obj": o }));
    }
    fn drawing_key(&self) -> HR<Option<u64>> {
        Ok(Some(5))
    }
}

#[test]
fn reactors_match_javascript() {
    let o: Value = serde_json::from_str(include_str!("data/reactors_oracle.json")).unwrap();
    for (name, steps) in o["scripts"].as_object().unwrap() {
        let stub = Rc::new(Stub::default());
        let out = Rc::new(RefCell::new(String::new()));
        let o2 = Rc::clone(&out);
        let host: Rc<dyn Host> = stub.clone();
        let mut l = cc_lisp::new_lisp(Some(host), Rc::new(move |s: &str| o2.borrow_mut().push_str(s)));
        for (i, st) in steps.as_array().unwrap().iter().enumerate() {
            let at = format!("{name} step {i} {}", st["step"]);
            out.borrow_mut().clear();
            stub.changed.borrow_mut().clear();
            let r = &st["r"];
            let res = if let Some(src) = st["step"]["eval"].as_str() {
                cc_lisp::block_on(l.eval_text(&lstr(src))).expect("the stand-in answers at once")
            } else {
                let evs: Vec<ReactEvent> = st["step"]["react"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|e| {
                        if e["kind"] == "cmd" {
                            ReactEvent::Cmd { event: e["event"].as_str().unwrap().into(), name: e["name"].as_str().unwrap().into() }
                        } else {
                            ReactEvent::Db {
                                event: e["event"].as_str().unwrap().into(),
                                id: e["id"].as_u64().unwrap(),
                                dwg: e["dwg"].as_u64(),
                            }
                        }
                    })
                    .collect();
                cc_lisp::block_on(l.react(&evs)).expect("the stand-in answers at once")
            };
            assert_eq!(res.ok, r["ok"].as_bool().unwrap(), "{at}");
            if st["step"]["eval"].is_string() {
                if res.ok {
                    assert_eq!(Value::String(l.show(&res.value, true)), r["value"], "{at}: value");
                } else {
                    assert_eq!(res.error.as_deref(), r["error"].as_str(), "{at}: error");
                }
            } else {
                assert_eq!(res.cancel, r["cancel"].as_bool().unwrap(), "{at}: cancel");
            }
            assert_eq!(out.borrow().trim_end_matches('\n'), st["out"].as_str().unwrap().trim_end_matches('\n'), "{at}: output");
            assert_eq!(Value::Array(stub.changed.borrow().clone()), st["changed"], "{at}: reactorsChanged");
        }
    }
}
