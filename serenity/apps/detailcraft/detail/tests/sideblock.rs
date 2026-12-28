//! sideblock.js (`withStrip`, `wrapText`, `safeWidth`, `fitText`, `sideBlock`) against the JS run under node. Oracle data:
//! tests/data/sideblock_oracle.json, made with `node --import ./reg.mjs o_side.mjs sideblock_oracle.json` (o_side.mjs imports
//! sideblock.js and pdf.js of DetailCraft 0.17.0; the catalog stub answers every word with its key, so the Rust side is given the
//! same words): ten sheets, twelve texts (Latin, Cyrillic, Greek, odd spaces, emoji, one 200-letter word) wrapped five ways with
//! both widths, measured, fitted six ways, and the block drawn for 21 option sets on four sheets (the JS's own lines and texts are
//! recorded as the callbacks get them). Expected values are what the JS returned.

mod common;
use cc_detail::pdf::text_width;
use cc_detail::sideblock::{Op, fit_text, safe_width, side_block, with_strip, wrap_text};
use common::{arr, close, n};
use serde_json::Value;

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/sideblock_oracle.json")).unwrap_or(Value::Null)
}

#[test]
fn strips_wraps_and_fits() {
    let o = oracle();
    for r in arr(&o["strip"]) {
        let s = with_strip(n(&r["w"]), n(&r["h"]), r["b"].as_str().unwrap_or(""));
        assert!(close(s.w, n(&r["r"]["w"])) && close(s.strip, n(&r["r"]["strip"])) && close(s.h, n(&r["r"]["h"])), "{r}");
    }
    let tw = |s: &str, h: f64, b: bool| text_width(s, h, b);
    for r in arr(&o["wrap"]) {
        let (s, h, w, bold) = (r["s"].as_str().unwrap_or(""), n(&r["h"]), n(&r["w"]), r["bold"] == Value::Bool(true));
        let got = if r["wf"] == "text" { wrap_text(s, h, w, bold, &tw) } else { wrap_text(s, h, w, bold, &safe_width) };
        let want: Vec<String> = arr(&r["r"]).iter().map(|x| x.as_str().unwrap_or("").to_string()).collect();
        // a word cut inside an emoji's two UTF-16 units: the JS has a lone surrogate (written "\ufffd" by the JSON reader), as does this port
        assert_eq!(got, want, "{} {} {} {}", s, h, w, r["wf"]);
    }
    for r in arr(&o["safe"]) {
        let got = safe_width(r["s"].as_str().unwrap_or(""), n(&r["h"]), r["bold"] == Value::Bool(true));
        assert!(close(got, n(&r["r"])), "{} {got} {}", r["s"], r["r"]);
    }
    for r in arr(&o["fit"]) {
        let (s, k) = fit_text(r["s"].as_str().unwrap_or(""), n(&r["h"]), n(&r["room"]), r["bold"] == Value::Bool(true));
        assert_eq!(s, r["r"][0].as_str().unwrap_or(""), "{} {}", r["s"], r["room"]);
        assert!(close(k, n(&r["r"][1])), "{} {} {k} {}", r["s"], r["room"], r["r"][1]);
    }
}

#[test]
fn the_block_is_drawn_as_the_js_draws_it() {
    let o = oracle();
    let (mut drawn, mut refused, mut texts) = (0, 0, 0);
    for r in arr(&o["block"]) {
        let sheet = with_strip(n(&r["w"]), n(&r["h"]), r["b"].as_str().unwrap_or(""));
        let got = side_block(&sheet, &r["o"], &|k| k.to_string(), false);
        let at = format!("{} {} {}", r["name"], r["w"], r["h"]);
        match (got, r["log"].as_array()) {
            (Ok(ops), Some(log)) => {
                assert_eq!(ops.len(), log.len(), "{at}");
                for (a, b) in ops.iter().zip(log) {
                    match a {
                        Op::P { pts, w, closed } => {
                            let want = arr(&b["P"]);
                            assert_eq!(pts.len(), want.len(), "{at}");
                            for (p, q) in pts.iter().zip(&want) {
                                assert!(close(p[0], n(&q[0])) && close(p[1], n(&q[1])), "{at}: {pts:?} vs {b}");
                            }
                            assert!(close(*w, n(&b["w"])) && *closed == (b["closed"] == Value::Bool(true)), "{at}: {b}");
                        }
                        Op::T { s, x, y, h, bold } => {
                            assert_eq!(s, b["T"].as_str().unwrap_or(""), "{at}");
                            assert!(
                                close(*x, n(&b["x"])) && close(*y, n(&b["y"])) && close(*h, n(&b["h"])),
                                "{at}: {s} {x} {y} {h} vs {b}"
                            );
                            assert_eq!(*bold, b["bold"] == Value::Bool(true), "{at}");
                            texts += 1;
                        }
                    }
                }
                drawn += 1;
            }
            (Err(_), None) => refused += 1,
            (g, _) => panic!("{at}: {g:?} vs {}", r["r"]),
        }
    }
    assert_eq!((drawn, refused), (76, 8));
    assert!(texts > 1500, "{texts}");
}
