//! text_layout.rs (geom.js `textLayout`, `richRuns`, `richMeasure`, `wrapLine`, `wrapFit`, `lineCell`, `lineEnds`, `plainEnds`, `fontEm`,
//! and the hooks `setTextMeasure` / `setRunFace` / `setTextDecode` / `resetTextLayouts`, 0.17.0) against the JavaScript:
//! `tests/data/text_layout_oracle.json` came from `text_layout_oracle.mjs`.

use cc_cad_geom::mtext::MStyle;
use cc_cad_geom::text_layout::*;
use serde_json::Value;
use std::rc::Rc;

struct Face;
impl StrokeFace for Face {
    fn adv(&self, s: &str) -> f64 {
        0.6 * s.chars().count() as f64
    }
    fn ends(&self, s: &str) -> [f64; 2] {
        match s.chars().next() {
            Some(c) => [if c == ' ' { 0.0 } else { 0.05 }, 0.1],
            None => [0.0, 0.0],
        }
    }
    fn rise(&self, s: &str) -> f64 {
        if s.contains(['(', '[']) { 1.19 } else { 1.0 }
    }
}

fn num(v: &Value) -> f64 {
    match v {
        Value::String(s) => match s.as_str() {
            "NaN" => f64::NAN,
            "Infinity" => f64::INFINITY,
            "-Infinity" => f64::NEG_INFINITY,
            _ => f64::NAN,
        },
        _ => v.as_f64().unwrap(),
    }
}
fn close(a: f64, b: f64, what: &str) {
    assert!((a.is_nan() && b.is_nan()) || a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs()), "{what}: {a} vs {b}");
}
fn text_in(e: &Value) -> TextIn {
    let o = |k: &str| e.get(k).and_then(Value::as_f64);
    let st = |k: &str| e.get(k).and_then(Value::as_str).map(str::to_string);
    TextIn {
        s: st("s").unwrap(),
        h: o("h").unwrap(),
        wf: o("wf"),
        ww: o("ww"),
        ls: o("ls"),
        ha: st("ha"),
        va: st("va"),
        font: st("font"),
        mt: st("mt"),
        style: st("style"),
    }
}

#[test]
fn text_layout_matches() {
    let w: Value = serde_json::from_str(include_str!("data/text_layout_oracle.json")).unwrap();
    let cases = w["cases"].as_array().unwrap();
    let face_hook = |e: &TextIn, st: Option<&MStyle>| -> Option<Rc<dyn StrokeFace>> {
        let hit = match st {
            Some(s) => s.font.as_deref() == Some("FACE"),
            None => e.font.as_deref() == Some("FACE"),
        };
        if hit { Some(Rc::new(Face)) } else { None }
    };
    let measure_hook = |s: &str, e: &TextIn| -> Option<f64> {
        (e.style.as_deref() == Some("M")).then(|| s.chars().count() as f64 * 0.5 * e.h * cc_cad::js::or(e.wf, 1.0))
    };
    let decode_hook = |e: &TextIn, _r: Option<&cc_cad_geom::mtext::Rich>| -> Option<Decoded> {
        (e.style.as_deref() == Some("D")).then(|| Decoded { s: format!("{}!", e.s.to_uppercase()), rich: None })
    };
    let mut checked = 0;
    for mode in w["modes"].as_array().unwrap() {
        let mode = mode.as_str().unwrap();
        let hk = match mode {
            "face" => TextHooks { face: Some(&face_hook), ..Default::default() },
            "measure" => TextHooks { measure: Some(&measure_hook), ..Default::default() },
            "decode" => TextHooks { decode: Some(&decode_hook), ..Default::default() },
            _ => TextHooks::default(),
        };
        for (i, want) in w["results"][mode].as_array().unwrap().iter().enumerate() {
            if want.is_null() {
                continue;
            }
            let mut e = text_in(&cases[i]);
            if mode == "measure" || mode == "decode" {
                e.style = Some(if mode == "measure" { "M" } else { "D" }.to_string());
            }
            let l = text_layout_in(&e, &hk);
            let tag = format!("{mode} case {i} {}", cases[i]);
            let lines: Vec<&str> = want["lines"].as_array().unwrap().iter().map(|x| x.as_str().unwrap()).collect();
            assert_eq!(l.lines.iter().map(String::as_str).collect::<Vec<_>>(), lines, "lines {tag}");
            let ws: Vec<f64> = want["widths"].as_array().unwrap().iter().map(num).collect();
            assert_eq!(l.widths.len(), ws.len(), "{tag}");
            for (a, b) in l.widths.iter().zip(&ws) {
                close(*a, *b, &format!("widths {tag}"));
            }
            for (k, v) in want["box"].as_array().unwrap().iter().enumerate() {
                close(l.bx[k], num(v), &format!("box[{k}] {tag}"));
            }
            let bl: Vec<f64> = want["baselines"].as_array().unwrap().iter().map(num).collect();
            assert_eq!(l.baselines.len(), bl.len(), "{tag}");
            for (a, b) in l.baselines.iter().zip(&bl) {
                close(*a, *b, &format!("baselines {tag}"));
            }
            match (&l.rtl, want["rtl"].as_array()) {
                (None, None) => {}
                (Some(a), Some(b)) => assert_eq!(a, &b.iter().map(|x| x.as_bool().unwrap()).collect::<Vec<_>>(), "rtl {tag}"),
                (a, b) => panic!("rtl {tag}: {a:?} vs {b:?}"),
            }
            match (&l.dx, want["dx"].as_array()) {
                (None, None) => {}
                (Some(a), Some(b)) => {
                    assert_eq!(a.len(), b.len(), "dx {tag}");
                    for (x, y) in a.iter().zip(b) {
                        close(*x, num(y), &format!("dx {tag}"));
                    }
                }
                (a, b) => panic!("dx {tag}: {a:?} vs {b:?}"),
            }
            match (&l.runs, want["runs"].as_array()) {
                (None, None) => {}
                (Some(a), Some(b)) => {
                    assert_eq!(a.len(), b.len(), "runs lines {tag}");
                    for (ra, rb) in a.iter().zip(b) {
                        let rb = rb.as_array().unwrap();
                        assert_eq!(ra.len(), rb.len(), "runs {tag}");
                        for (r, j) in ra.iter().zip(rb) {
                            assert_eq!(r.text, j[0].as_str().unwrap(), "run text {tag}");
                            close(r.x, num(&j[1]), &format!("run x {tag} {r:?}"));
                            close(r.w, num(&j[2]), &format!("run w {tag} {r:?}"));
                            close(r.hf, num(&j[3]), &format!("run hf {tag}"));
                            assert_eq!(r.tab, j[4].as_u64() == Some(1), "run tab {tag}");
                            match (&r.stack, j[5].as_array()) {
                                (None, None) => {}
                                (Some(s), Some(t)) => assert_eq!(
                                    (s.num.as_str(), s.den.as_str(), s.sep.as_str()),
                                    (t[0].as_str().unwrap(), t[1].as_str().unwrap(), t[2].as_str().unwrap()),
                                    "stack {tag}"
                                ),
                                _ => panic!("stack {tag}"),
                            }
                            close(r.sp, num(&j[6]), &format!("run sp {tag}"));
                            assert_eq!(r.level.map(u64::from), j[7].as_u64(), "run level {tag}");
                            assert_eq!(r.draw.as_deref(), j[8].as_str(), "run draw {tag}");
                            match (&r.bidi, j[9].as_array()) {
                                (None, None) => {}
                                (Some(b), Some(t)) => assert_eq!(
                                    (b.before.as_str(), b.after.as_str()),
                                    (t[0].as_str().unwrap(), t[1].as_str().unwrap()),
                                    "bidi {tag}"
                                ),
                                _ => panic!("bidi {tag}"),
                            }
                            assert_eq!(r.shx.is_some(), j[10].as_u64() == Some(1), "run shx {tag}");
                            match (&r.st, j[11].as_array()) {
                                (None, None) => {}
                                (Some(s), Some(t)) => {
                                    assert_eq!((s.b, s.font.as_deref()), (t[0].as_bool().unwrap(), t[1].as_str()), "run st {tag}")
                                }
                                _ => panic!("run st {tag}"),
                            }
                        }
                    }
                }
                (a, b) => panic!("runs {tag}: {} vs {}", a.is_some(), b.is_some()),
            }
            checked += 1;
        }
    }
    assert!(checked > 300, "{checked}");
}

#[test]
fn engine_hooks_and_cache() {
    let mut eng = TextEngine::new();
    let e = TextIn { s: "abc".into(), h: 2.0, style: Some("M".into()), ..Default::default() };
    let plain = eng.text_layout(&e);
    eng.set_text_measure(Some(Box::new(|s, e| (e.style.as_deref() == Some("M")).then(|| s.chars().count() as f64 * 0.5 * e.h))));
    let measured = eng.text_layout(&e);
    assert!((measured.widths[0] - 3.0).abs() < 1e-12 && (plain.widths[0] - 3.0).abs() > 1e-6);
    let a = eng.text_layout_cached(7, &e);
    let b = eng.text_layout_cached(7, &TextIn { s: "other".into(), ..e.clone() });
    assert!(Rc::ptr_eq(&a, &b) && eng.cached() == 1);
    eng.reset_text_layouts();
    assert_eq!(eng.cached(), 0);
    eng.set_run_face(Some(Box::new(|_, _| Some(Rc::new(Face) as Rc<dyn StrokeFace>))));
    let c = eng.text_layout(&TextIn { s: "ab".into(), h: 1.0, ..Default::default() });
    assert!(c.dx.is_some(), "a stroke face sets the line by its ink: the layout has line shifts");
}
