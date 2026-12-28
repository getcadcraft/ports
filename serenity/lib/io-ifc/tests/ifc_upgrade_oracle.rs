//! JS-oracle test for `upgrade` (ifc/upgrade.js), `upgrade23` (ifc/upgrade23.js) and `conform` (ifc/conform.js) at
//! modelcraft-0.17.0, run under Node. Expected values are the Node output in `data/ifc_upgrade_oracle.json`, made with
//!   node --no-warnings oracle_up.mjs > lib/io-ifc/tests/data/ifc_upgrade_oracle.json
//! The script (clock pinned to 2026-01-02T03:04:05) runs the JS on: one line of every non-abstract class of IFC4 and IFC2X3
//! (two fill variants each: required attributes only, and everything filled with out-of-range enumerations and
//! non-integers), hand-built files that exercise each rule (style flattening, retyped classes, renamed attributes,
//! IFCCOUNTMEASURE, date entities, document references, dropped relations, USERDEFINED/NOTDEFINED enumerations), damaged
//! copies of them (as recipes), and, where present, public sample files (hashes only).

use cc_io_ifc::conform::{MAX_ERRORS, conform};
use cc_io_ifc::js_json::{J, parse};
use cc_io_ifc::model::IfcFile;
use cc_io_ifc::schema::schema_for;
use cc_io_ifc::upgrade::{self, Problem, upgrade_to_ifc43};
use cc_io_ifc::upgrade23::{self, upgrade_to_ifc4};
use cc_io_ifc::write::js_num;

const ORACLE: &str = include_str!("data/ifc_upgrade_oracle.json");
const STAMP: &str = "2026-01-02T03:04:05";

fn oracle() -> J {
    parse(ORACLE).expect("oracle json")
}
fn g<'a>(j: &'a J, k: &str) -> &'a J {
    j.get(k).unwrap_or_else(|| panic!("missing {k}"))
}
fn s(j: &J) -> &str {
    match j {
        J::Str(s) => s,
        o => panic!("not a string: {o:?}"),
    }
}
fn arr(j: &J) -> &[J] {
    match j {
        J::Arr(a) => a,
        o => panic!("not an array: {o:?}"),
    }
}
fn num(j: &J) -> f64 {
    match j {
        J::Num(n) => *n,
        o => panic!("not a number: {o:?}"),
    }
}
fn latin1(t: &str) -> Vec<u8> {
    t.chars().map(|c| u8::try_from(u32::from(c) & 255).unwrap()).collect()
}
fn fnv(b: &[u8]) -> String {
    let mut h = 0x811c_9dc5u32;
    for &x in b {
        h = (h ^ u32::from(x)).wrapping_mul(0x0100_0193);
    }
    format!("{h:08x}")
}
fn pn(p: &Problem) -> String {
    [p.code.to_string(), p.severity.to_string(), p.id.map_or(String::new(), js_num), p.cls.clone().unwrap_or_default(), p.text.clone()]
        .join("|")
}
fn psig(ps: &[Problem]) -> String {
    ps.iter().map(pn).collect::<Vec<_>>().join("\n")
}
fn opt(n: Option<usize>) -> String {
    n.map_or(String::new(), |n| n.to_string())
}
fn c43(c: &upgrade::Counts) -> String {
    format!("{},{},{},{},{},,{},,", c.retyped, c.padded, c.renamed, c.flattened, c.dropped, opt(c.counts))
}
fn c4(c: &upgrade23::Counts) -> String {
    format!("{},{},{},,{},{},,{},{}", c.retyped, c.padded, c.renamed, c.dropped, c.dates, opt(c.dropped_rel), opt(c.emptied))
}

/// What the JS `sig` returns, for the Rust result.
struct Sig {
    changed: usize,
    ok: Option<bool>,
    counts: String,
    problems: Vec<Problem>,
    bytes: Vec<u8>,
}

fn run43(b: &[u8]) -> Result<Sig, String> {
    let mut m = IfcFile::open(b).map_err(|e| e.0)?;
    let r = upgrade_to_ifc43(&mut m, Some(STAMP)).map_err(|e| e.0)?;
    Ok(Sig { changed: r.changed, ok: None, counts: c43(&r.counts), problems: r.problems, bytes: r.bytes })
}
fn run4(b: &[u8], check: bool) -> Result<Sig, String> {
    let mut m = IfcFile::open(b).map_err(|e| e.0)?;
    let r = upgrade_to_ifc4(&mut m, check, Some(STAMP)).map_err(|e| e.0)?;
    Ok(Sig { changed: r.changed, ok: Some(r.ok), counts: c4(&r.counts), problems: r.problems, bytes: r.bytes })
}

fn check_sig(what: &str, want: &J, got: &Result<Sig, String>, input: &[u8]) {
    if let Some(e) = want.get("err") {
        let Err(m) = got else { panic!("{what}: JS threw {e:?}, Rust gave a result") };
        assert_eq!(m.chars().take(200).collect::<String>(), s(e), "{what}");
        return;
    }
    let r = got.as_ref().unwrap_or_else(|e| panic!("{what}: Rust error {e}"));
    assert_eq!(r.changed as f64, num(g(want, "changed")), "{what}: changed");
    match g(want, "ok") {
        J::Null => assert_eq!(r.ok, None, "{what}: ok"),
        J::Bool(b) => assert_eq!(r.ok, Some(*b), "{what}: ok"),
        J::Num(n) => assert_eq!(r.ok.map(|b| u8::from(b) as f64), Some(*n), "{what}: ok"),
        o => panic!("{o:?}"),
    }
    assert_eq!(r.counts, s(g(want, "counts")), "{what}: counts");
    assert_eq!(r.problems.len() as f64, num(g(want, "n")), "{what}: problem count");
    assert_eq!(fnv(psig(&r.problems).as_bytes()), s(g(want, "ph")), "{what}: problems");
    assert_eq!(r.bytes.len() as f64, num(g(want, "len")), "{what}: length");
    assert_eq!(fnv(&r.bytes), s(g(want, "h")), "{what}: bytes");
    let same = matches!(g(want, "same"), J::Bool(true));
    assert_eq!(r.bytes == input, same, "{what}: same");
}

// ---- the sweep: the same lines the JS script writes
fn fill(sch: &cc_io_ifc::schema::Schema, t: &cc_io_ifc::schema::AttrCode, variant: char) -> String {
    if variant == 'A' && t.opt {
        return "$".into();
    }
    let mut v = match &*t.base {
        "r" | "n" => (if variant == 'C' { "2.5" } else { "1.5" }).to_string(),
        "i" => (if variant == 'C' { "3.5" } else { "3" }).to_string(),
        "b" | "l" => ".T.".into(),
        "s" => "'x'".into(),
        "e" => {
            if variant == 'C' {
                ".BOGUS.".into()
            } else {
                match t.tname.as_deref().and_then(|n| sch.type_members(n)) {
                    Some(m) if !m.is_empty() => format!(".{}.", m.split(';').next().unwrap()),
                    _ => "$".into(),
                }
            }
        }
        "E" | "S" => "#1".into(),
        _ => "$".into(),
    };
    if v == "$" {
        return v;
    }
    for _ in 0..t.agg {
        v = format!("({v})");
    }
    v
}
fn head(sch: &str) -> String {
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [CoordinationView]'),'2;1');\nFILE_NAME('t.ifc','2026-01-01T00:00:00',(''),(''),'x','y','');\nFILE_SCHEMA(('{sch}'));\nENDSEC;\nDATA;\n"
    )
}
const FOOT: &str = "ENDSEC;\nEND-ISO-10303-21;\n";
const PROJ: &str = "#1=IFCPROJECT('0YvctVUKr0kugbFTf53O9L',$,'P',$,$,$,$,$,$);\n";
fn sweep_line(sch: &cc_io_ifc::schema::Schema, up: &str, variant: char) -> String {
    let e = sch.entity(up).unwrap();
    let ps: Vec<String> =
        e.attrs.iter().map(|a| if e.derived.contains(&a.name) { "*".to_string() } else { fill(sch, &a.t, variant) }).collect();
    format!("#2={up}({});\n", ps.join(","))
}
fn sweep_text(sch: &cc_io_ifc::schema::Schema, file_schema: &str, up: &str, variant: char) -> Vec<u8> {
    format!("{}{PROJ}{}{FOOT}", head(file_schema), sweep_line(sch, up, variant)).into_bytes()
}

#[test]
fn plans_match() {
    let o = oracle();
    let (rt, rn) = upgrade::upgrade_plan();
    let want = g(g(&o, "plan43"), "RETYPE");
    for (a, b) in &rt {
        assert_eq!(s(g(want, a)), *b);
    }
    let J::Obj(w) = want else { panic!() };
    assert_eq!(w.len(), rt.len());
    let rename = g(g(&o, "plan43"), "RENAME");
    let mut n = 0;
    for (c, a, old) in &rn {
        assert_eq!(s(g(g(rename, c), a)), *old);
        n += 1;
    }
    let J::Obj(rw) = rename else { panic!() };
    assert_eq!(rw.iter().map(|(_, v)| if let J::Obj(x) = v { x.len() } else { 0 }).sum::<usize>(), n);
    // upgrade23
    let p23 = g(&o, "plan23");
    let (rt, al, dates) = upgrade23::upgrade23_plan();
    let J::Obj(w) = g(p23, "RETYPE") else { panic!() };
    assert_eq!(w.len(), rt.len());
    for (c, to, keep) in &rt {
        let r = g(g(p23, "RETYPE"), c);
        assert_eq!(s(g(r, "to")), *to);
        assert_eq!(r.get("keep").map(s), *keep);
    }
    let mut n = 0;
    for (c, a, old) in &al {
        assert_eq!(s(g(g(g(p23, "ALIAS"), c), a)), *old, "{c}.{a}");
        n += 1;
    }
    let J::Obj(aw) = g(p23, "ALIAS") else { panic!() };
    assert_eq!(aw.iter().map(|(_, v)| if let J::Obj(x) = v { x.len() } else { 0 }).sum::<usize>(), n);
    assert_eq!(arr(g(p23, "DATES")).iter().map(|d| s(d).to_string()).collect::<Vec<_>>(), dates);
}

#[test]
fn sweep_upgrade_every_class() {
    let o = oracle();
    for (key, sch_name, file_schema, up23) in [("ifc4", "IFC4", "IFC4", false), ("ifc23", "IFC2X3", "IFC2X3", true)] {
        let sch = schema_for(sch_name).0;
        let want = arr(g(g(&o, "sweep"), key));
        let mut at = 0usize;
        for up in sch.names().take_while(|n| sch.entity(n).is_some()).collect::<Vec<_>>() {
            if sch.entity(up).unwrap().is_abstract {
                continue;
            }
            for variant in ['A', 'C'] {
                let b = sweep_text(sch, file_schema, up, variant);
                let w = s(&want[at]);
                at += 1;
                let got = if up23 { run4(&b, true) } else { run43(&b) };
                let mine = match &got {
                    Err(e) => format!("E:{}", e.chars().take(200).collect::<String>()),
                    Ok(r) => format!(
                        "{};{};{};{};{};{}",
                        r.changed,
                        r.ok.map_or(String::new(), |b| u8::from(b).to_string()),
                        r.counts,
                        r.problems.len(),
                        fnv(psig(&r.problems).as_bytes()),
                        fnv(&r.bytes)
                    ),
                };
                assert_eq!(mine, w, "{key} {up} {variant}\n{}", String::from_utf8_lossy(&b));
            }
        }
        assert_eq!(at, want.len(), "{key}: rows");
    }
}

#[test]
fn sweep_conform_every_class() {
    let o = oracle();
    for (key, sch_name, file_schema) in [("ifc4", "IFC4", "IFC4"), ("ifc23", "IFC2X3", "IFC2X3"), ("ifc43", "IFC4X3", "IFC4X3_ADD2")] {
        let sch = schema_for(sch_name).0;
        let want = arr(g(g(&o, "sweepConform"), key));
        let mut at = 0usize;
        for up in sch.names().take_while(|n| sch.entity(n).is_some()).collect::<Vec<_>>() {
            for variant in ['A', 'C'] {
                let b = sweep_text(sch, file_schema, up, variant);
                let f = IfcFile::open(&b).unwrap();
                let r = conform(&f, 3).unwrap();
                let counts: Vec<String> = r.counts.iter().map(|(k, v)| format!("{k}={v}")).collect();
                let es: Vec<String> = r.errors.iter().map(|e| format!("{}|{}|{}|{}", js_num(e.id), e.cls, e.code, e.text)).collect();
                let mine = format!(
                    "{};{};{};{};{};{}",
                    r.schema,
                    r.lines,
                    u8::from(r.ok),
                    r.errors.len(),
                    counts.join(","),
                    fnv(es.join("\n").as_bytes())
                );
                assert_eq!(mine, s(&want[at]), "{key} {up} {variant}");
                at += 1;
            }
        }
        assert_eq!(at, want.len(), "{key}: rows");
    }
}

#[test]
fn hand_built_files_and_damaged_copies() {
    let o = oracle();
    let bases = g(&o, "bases");
    let J::Obj(rows) = bases else { panic!() };
    for (k, text) in rows {
        let b = latin1(s(text));
        let r = g(g(&o, "results"), k);
        check_sig(&format!("{k} up43"), g(r, "up43"), &run43(&b), &b);
        check_sig(&format!("{k} up4"), g(r, "up4"), &run4(&b, true), &b);
        check_sig(&format!("{k} up4 nocheck"), g(r, "up4nocheck"), &run4(&b, false), &b);
        // the full text and the full problem list where the JS kept them
        for (name, got) in [("up43", run43(&b)), ("up4", run4(&b, true))] {
            let w = g(r, name);
            if let (Some(t), Ok(got)) = (w.get("text"), got.as_ref()) {
                assert_eq!(got.bytes, latin1(s(t)), "{k} {name}: text");
                let ps: Vec<String> = arr(g(w, "problems"))
                    .iter()
                    .map(|p| {
                        let p = arr(p);
                        p.iter()
                            .map(|x| match x {
                                J::Null => String::new(),
                                J::Num(n) => js_num(*n),
                                J::Str(t) => t.clone(),
                                o => panic!("{o:?}"),
                            })
                            .collect::<Vec<_>>()
                            .join("|")
                    })
                    .collect();
                assert_eq!(got.problems.iter().map(pn).collect::<Vec<_>>(), ps, "{k} {name}: problems");
            }
        }
        // conform
        let w = g(r, "conform");
        let f = IfcFile::open(&b);
        match (w.get("err"), f) {
            (Some(e), Err(m)) => assert_eq!(m.0.chars().take(200).collect::<String>(), s(e)),
            (None, Ok(f)) => {
                let c = conform(&f, MAX_ERRORS).unwrap();
                assert_eq!(c.schema, s(g(w, "schema")), "{k}");
                assert_eq!(c.lines as f64, num(g(w, "lines")));
                assert_eq!(c.ok, matches!(g(w, "ok"), J::Bool(true)));
                let es: Vec<String> = c.errors.iter().map(|e| format!("{}|{}|{}|{}", js_num(e.id), e.cls, e.code, e.text)).collect();
                let want_es: Vec<String> = arr(g(w, "errors"))
                    .iter()
                    .map(|e| {
                        arr(e)
                            .iter()
                            .map(|x| match x {
                                J::Num(n) => js_num(*n),
                                J::Str(t) => t.clone(),
                                o => panic!("{o:?}"),
                            })
                            .collect::<Vec<_>>()
                            .join("|")
                    })
                    .collect();
                assert_eq!(es, want_es, "{k}: conform errors");
                let want_counts = g(w, "counts");
                let J::Obj(wc) = want_counts else { panic!() };
                assert_eq!(c.counts.len(), wc.len());
                for ((a, n), (wa, wn)) in c.counts.iter().zip(wc.iter()) {
                    assert_eq!(a, wa);
                    assert_eq!(*n as f64, num(wn));
                }
            }
            (a, b) => panic!("{k}: conform disagreement {a:?} / {:?}", b.is_ok()),
        }
    }
    // the 2x3 file taken on to 4.3
    let ch = g(&o, "chain");
    if matches!(g(ch, "ok"), J::Bool(true)) {
        let from = latin1(s(g(ch, "from")));
        let b23 = latin1(s(g(g(&o, "bases"), "base23")));
        let mut m = IfcFile::open(&b23).unwrap();
        let r4 = upgrade_to_ifc4(&mut m, true, Some(STAMP)).unwrap();
        assert_eq!(r4.bytes, from);
        check_sig("chain up43", g(ch, "up43"), &run43(&from), &from);
    }
    // damaged copies
    let J::Obj(dm) = g(&o, "damaged") else { panic!() };
    for (k, list) in dm {
        let base = latin1(s(g(&o, "bases").get(k).unwrap_or_else(|| panic!("{k}"))));
        for (i, rec) in arr(list).iter().enumerate() {
            let d = apply_ops(&base, g(rec, "ops"));
            check_sig(&format!("{k}#{i} up43"), g(rec, "up43"), &run43(&d), &d);
            check_sig(&format!("{k}#{i} up4"), g(rec, "up4"), &run4(&d, true), &d);
            let mine = match IfcFile::open(&d).map_err(|e| e.0).and_then(|f| conform(&f, MAX_ERRORS).map_err(|e| e.0)) {
                Err(e) => format!("E:{}", e.chars().take(100).collect::<String>()),
                Ok(r) => {
                    let counts: Vec<String> = r.counts.iter().map(|(k, v)| format!("{k}={v}")).collect();
                    let es: Vec<String> = r.errors.iter().map(|e| format!("{}|{}|{}|{}", js_num(e.id), e.cls, e.code, e.text)).collect();
                    format!("{};{};{};{};{}", r.schema, r.lines, r.errors.len(), counts.join(","), fnv(es.join("\n").as_bytes()))
                }
            };
            assert_eq!(mine, s(g(rec, "conform")), "{k}#{i} conform");
        }
    }
}

fn apply_ops(base: &[u8], ops: &J) -> Vec<u8> {
    let mut b = base.to_vec();
    for o in arr(ops) {
        if let Some(c) = o.get("cut") {
            b.truncate(num(c) as usize);
        } else if let Some(d) = o.get("del") {
            let d = arr(d);
            let (at, n) = (num(&d[0]) as usize, num(&d[1]) as usize);
            if at < b.len() {
                let end = (at + n).min(b.len());
                b.drain(at..end);
            }
        } else if let Some(i) = o.get("ins") {
            let i = arr(i);
            let at = (num(&i[0]) as usize).min(b.len());
            let ins = latin1(s(&i[1]));
            b.splice(at..at, ins);
        }
    }
    b
}

#[test]
fn public_sample_files_when_present() {
    let o = oracle();
    let J::Obj(rows) = g(&o, "corpus") else { panic!() };
    for (name, w) in rows {
        let path = ["/var/www/CADCRAFT/testfiles/samples/", "/var/www/CADCRAFT/testfiles/generated/"]
            .iter()
            .map(|d| format!("{d}{name}"))
            .find(|p| std::path::Path::new(p).exists());
        let Some(p) = path else { continue };
        let b = std::fs::read(p).unwrap();
        check_sig(&format!("{name} up43"), g(w, "up43"), &run43(&b), &b);
        check_sig(&format!("{name} up4"), g(w, "up4"), &run4(&b, true), &b);
    }
}
