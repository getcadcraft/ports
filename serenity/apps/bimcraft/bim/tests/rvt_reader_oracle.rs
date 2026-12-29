//! rvt-reader.js against the JavaScript: `tests/data/rvt_reader_oracle.json` (made by `tests/rvt_reader_oracle.mjs`, which
//! runs the 0.17.0 JavaScript under node on synthetic OLE compound files built from the reader's own expectations: whole
//! files, every cut-off length of three of them (read whole and read partial), and the parsers on their own). The files
//! are stored as hex in the JSON; every result (or error text and code) is compared, floats to 1e-9 (relative above 1).

use cc_bim::draw::tr::t as words;
use cc_bim::rvt_reader as rvt;
use serde_json::{Value as J, json};

fn load() -> J {
    let p = format!("{}/tests/data/rvt_reader_oracle.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p}: {e}"))).unwrap_or_else(|e| panic!("{p}: {e}"))
}
fn unhex(s: &str) -> Vec<u8> {
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap_or(0)).collect()
}
fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn close(a: &J, b: &J, path: &str) {
    match (a, b) {
        (J::Number(_), J::Number(_)) => {
            let (x, y) = (a.as_f64().unwrap_or(f64::NAN), b.as_f64().unwrap_or(f64::NAN));
            assert!((x - y).abs() <= 1e-9 * y.abs().max(1.0), "{path}: {a} vs {b}");
        }
        (J::Array(x), J::Array(y)) => {
            assert_eq!(x.len(), y.len(), "{path}: length {a} vs {b}");
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                close(p, q, &format!("{path}[{i}]"));
            }
        }
        (J::Object(x), J::Object(y)) => {
            let mut kx: Vec<_> = x.keys().collect();
            let mut ky: Vec<_> = y.keys().collect();
            kx.sort();
            ky.sort();
            assert_eq!(kx, ky, "{path}: keys");
            for k in x.keys() {
                close(&x[k], &y[k], &format!("{path}.{k}"));
            }
        }
        _ => assert_eq!(a, b, "{path}"),
    }
}
/// What the JS script keeps of a PNG: length, the first 24 bytes, the byte sum.
fn brief(hexed: &str) -> J {
    let b = unhex(hexed);
    json!({ "len": b.len(), "head": hex(&b[..b.len().min(24)]), "sum": b.iter().map(|x| u64::from(*x)).sum::<u64>() })
}
fn fix_png(v: &mut J) {
    if let Some(p) = v.get_mut("png") {
        if let Some(h) = p.as_str() {
            *p = brief(h);
        }
    }
}
fn err_json(e: &rvt::RvtError) -> J {
    json!({ "error": { "message": e.message, "code": e.code, "expectedAtLeast": e.expected_at_least, "sizeText": e.size_text, "needText": e.need_text, "unreadable": e.unreadable } })
}
fn res(r: Result<J, rvt::RvtError>) -> J {
    match r {
        Ok(mut v) => {
            if let Some(p) = v.get_mut("preview") {
                fix_png(p);
            }
            v
        }
        Err(e) => err_json(&e),
    }
}
fn check_json(c: &rvt::Check) -> J {
    if c.ok {
        return json!({ "ok": true });
    }
    if c.code.as_deref() == Some("not_ole") {
        return json!({ "ok": false, "code": c.code, "message": c.message });
    }
    json!({ "ok": false, "code": c.code, "message": c.message, "expectedAtLeast": c.expected_at_least })
}

#[test]
fn whole_and_cut_off_compound_files_match_the_js() {
    let d = load();
    let (mut n, mut errors, mut partials) = (0, 0, 0);
    for c in d["cases"].as_array().unwrap_or(&vec![]) {
        let file = unhex(c["file"].as_str().and_then(|f| d["files"][f].as_str()).unwrap_or(""));
        let cut = c.get("cut").and_then(J::as_u64).map(|k| k as usize);
        let bytes = &file[..cut.map_or(file.len(), |k| k.min(file.len()))];
        let name = c["name"].as_str().unwrap_or("");
        let partial = c["partial"].as_bool().unwrap_or(false);
        let tag = format!("{} cut={:?} partial={partial} name={name}", c["file"], cut);
        let got = res(rvt::read_revit(bytes, name, partial, &words));
        close(&got, &c["read"], &format!("read {tag}"));
        close(&check_json(&rvt::check_compound_file(bytes, &words)), &c["check"], &format!("check {tag}"));
        n += 1;
        errors += usize::from(got.get("error").is_some());
        partials += usize::from(got.get("partial") == Some(&J::Bool(true)));
    }
    eprintln!("{n} cases: {errors} errors, {partials} partial reads");
    assert!(n > 100 && errors > 20 && partials > 40);
}

#[test]
fn the_parsers_on_their_own_match_the_js() {
    let d = load();
    let mut n = 0;
    for u in d["units"].as_array().unwrap_or(&vec![]) {
        let kind = u["kind"].as_str().unwrap_or("");
        let inp = &u["input"];
        let b = unhex(inp["hex"].as_str().unwrap_or(""));
        let got = match kind {
            "basic" => rvt::parse_basic_file_info(&b),
            "atom" => res(rvt::parse_atom(inp["xml"].as_str().unwrap_or(""))),
            "trans" => res(rvt::parse_transmission(&b)),
            "png" => res(rvt::extract_png(&b)),
            "isole" => J::Bool(rvt::is_ole_file(&b)),
            _ => panic!("kind {kind}"),
        };
        let got = if kind == "png" {
            let mut g = got;
            fix_png(&mut g);
            g
        } else {
            got
        };
        close(&got, &u["out"], &format!("{kind} {}", inp["name"]));
        n += 1;
    }
    assert!(n >= 26);
}
