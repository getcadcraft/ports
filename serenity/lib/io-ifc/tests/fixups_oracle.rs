//! JS-oracle test for `fixups` (ifc/fixups.js) at modelcraft-0.17.0, run under Node. Expected values are the Node output
//! in `data/fixups_oracle.json`, made with
//!   node --no-warnings oracle_fix.mjs > lib/io-ifc/tests/data/fixups_oracle.json
//! The script generates small IFC files (IFC4 and IFC2X3; mm, cm, m, inch and foot; storeys, elements, property and
//! quantity sets, types, materials, openings, styles, layers, spaces, parts, georeferences, duplicate GlobalIds) and
//! runs every fix-up on them with plain, odd and hostile inputs (`plan` and `run`), merges of several of them (units,
//! places, map conversions, shared project / site / building / storey GlobalIds), sets, the saved-set file, asking to
//! cancel, damaged copies (recipes of cuts, deletions and insertions), and the repository's own house model (outputs by
//! hash). It also asks the exported helpers directly: `placeRecords`, `lengthUnit`, `scaleLengths`, `guidFrom`.
//! Output files are compared by two hashes and the size; floats to 1e-9.

use cc_io_ifc::fixups::{self, Doc, File, FixError, Opts};
use cc_io_ifc::js_json::{J, parse};
use std::cell::Cell;

const ORACLE: &str = include_str!("data/fixups_oracle.json");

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
fn hashes(b: &[u8]) -> String {
    let mut f = 0x811c_9dc5u32;
    let mut sum = 0u32;
    for (i, &x) in b.iter().enumerate() {
        f = (f ^ u32::from(x)).wrapping_mul(0x0100_0193);
        sum = sum.wrapping_add(u32::from(x).wrapping_mul(u32::try_from(i % 251).unwrap() + 1));
    }
    format!("{f:08x}{sum:08x}{:x}", b.len())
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
            b.splice(at..at, latin1(s(&i[1])));
        }
    }
    b
}

/// The two values are the same JSON (floats to 1e-9; NaN is null; keys in order).
fn same(a: &J, b: &J, path: &str, ordered: bool) -> Result<(), String> {
    let fin = |j: &J| match j {
        J::Num(n) if !n.is_finite() => J::Null,
        o => o.clone(),
    };
    match (&fin(a), &fin(b)) {
        (J::Num(x), J::Num(y)) => {
            if (x - y).abs() <= 1e-9 * 1f64.max(x.abs()).max(y.abs()) {
                Ok(())
            } else {
                Err(format!("{path}: {x} != {y}"))
            }
        }
        (J::Arr(x), J::Arr(y)) => {
            if x.len() != y.len() {
                return Err(format!("{path}: array length {} != {}", x.len(), y.len()));
            }
            for (k, (p, q)) in x.iter().zip(y).enumerate() {
                same(p, q, &format!("{path}[{k}]"), ordered)?;
            }
            Ok(())
        }
        (J::Obj(x), J::Obj(y)) => {
            let kx: Vec<&String> = x.iter().map(|e| &e.0).collect();
            let ky: Vec<&String> = y.iter().map(|e| &e.0).collect();
            if ordered {
                if kx != ky {
                    return Err(format!("{path}: keys {kx:?} != {ky:?}"));
                }
            } else {
                let (mut sx, mut sy) = (kx.clone(), ky.clone());
                sx.sort();
                sy.sort();
                if sx != sy {
                    return Err(format!("{path}: keys {kx:?} != {ky:?}"));
                }
            }
            for (k, v) in x {
                let w = y.iter().find(|e| &e.0 == k).map(|e| &e.1).ok_or_else(|| format!("{path}.{k}: missing"))?;
                same(v, w, &format!("{path}.{k}"), ordered)?;
            }
            Ok(())
        }
        (p, q) => {
            if p == q {
                Ok(())
            } else {
                Err(format!("{path}: {} != {}", p.stringify(), q.stringify()))
            }
        }
    }
}
/// A Rust result as JSON the way the JS prints it (NaN as null, `undefined` keys already absent).
fn norm(j: &J) -> J {
    parse(&j.stringify()).expect("own json")
}

fn files_of(table: &J, case: &J) -> Vec<File> {
    arr(g(case, "files"))
        .iter()
        .map(|f| {
            let name = s(g(f, "name")).to_string();
            let bytes = if let Some(fx) = f.get("fixture") {
                assert_eq!(s(fx), "bimcraft-house");
                std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tests/golden/fixtures/bimcraft-house.ifc"))
                    .expect("house fixture")
            } else {
                let base = latin1(s(g(table, s(g(f, "key")))));
                match f.get("ops") {
                    Some(ops) => apply_ops(&base, ops),
                    None => base,
                }
            };
            File { name, bytes }
        })
        .collect()
}

/// Options for a case: nothing, always cancelled, or cancelled after n questions.
fn with_opts<T>(case: &J, f: impl FnOnce(&Opts<'_>) -> T) -> T {
    if case.get("cancel").is_some() {
        let c = || true;
        return f(&Opts { progress: None, cancelled: Some(&c) });
    }
    if let Some(n) = case.get("cancelAt") {
        let left = Cell::new(num(n) as i64);
        let c = || {
            left.set(left.get() - 1);
            left.get() < 0
        };
        let p = |_x: f64| {};
        return f(&Opts { progress: Some(&p), cancelled: Some(&c) });
    }
    f(&Opts::default())
}

fn check_exp_thrown(name: &str, exp: &J, err: &FixError) -> bool {
    match (exp.get("threw"), exp.get("cancelled"), err) {
        (Some(m), _, FixError::Thrown(t)) => {
            assert_eq!(s(m), t, "{name}: thrown message");
            true
        }
        (_, Some(_), FixError::Cancelled) => true,
        _ => false,
    }
}

#[test]
fn plans_and_runs_against_node() {
    let o = oracle();
    let table = g(&o, "files");
    let (mut n_plan, mut n_run, mut n_set, mut n_thrown, mut n_cancel) = (0, 0, 0, 0, 0);
    let mut fails: Vec<String> = Vec::new();
    for (ci, case) in arr(g(&o, "cases")).iter().enumerate() {
        let kind = s(g(case, "k"));
        if !matches!(kind, "plan" | "run" | "set") {
            continue;
        }
        let name = format!(
            "case {ci} {kind} {} {}",
            match case.get("id") {
                Some(J::Str(i)) => i.clone(),
                _ => String::new(),
            },
            case.get("inputs").map_or("-".to_string(), J::stringify)
        );
        let files = files_of(table, case);
        let inputs = case.get("inputs").cloned().unwrap_or(J::Null);
        let exp = g(case, "exp");
        let result: Result<(J, Vec<String>), FixError> = with_opts(case, |opts| match kind {
            "plan" => fixups::plan(s(g(case, "id")), &files, &inputs, opts).map(|p| (norm(&p.to_j()), Vec::new())),
            "run" => fixups::run(s(g(case, "id")), &files, &inputs, opts).map(|r| {
                let mut j = norm(&r.to_j());
                if let J::Obj(m) = &mut j
                    && let Some((_, J::Obj(p))) = m.iter_mut().find(|e| e.0 == "plan")
                {
                    p.retain(|e| e.0 != "lines");
                }
                (j, r.files.iter().map(|f| hashes(&f.bytes)).collect())
            }),
            _ => {
                let set = g(case, "set");
                let set = fixups::Set {
                    name: s(g(set, "name")).to_string(),
                    steps: arr(g(set, "steps"))
                        .iter()
                        .map(|st| (s(g(st, "id")).to_string(), st.get("inputs").cloned().unwrap_or(J::Obj(Vec::new()))))
                        .collect(),
                };
                fixups::run_set(&set, &files, opts).map(|r| (norm(&r.to_j()), r.files.iter().map(|f| hashes(&f.bytes)).collect()))
            }
        });
        match result {
            Err(e) => {
                if check_exp_thrown(&name, exp, &e) {
                    if matches!(e, FixError::Cancelled) {
                        n_cancel += 1;
                    } else {
                        n_thrown += 1;
                    }
                } else {
                    fails.push(format!("{name}: Rust gave {e:?}, JS {}", exp.stringify().chars().take(300).collect::<String>()));
                }
            }
            Ok((j, hs)) => {
                let (want, want_h) = if kind == "plan" { (exp, None) } else { (g(exp, "res"), Some(arr(g(exp, "h")))) };
                if exp.get("threw").is_some() || exp.get("cancelled").is_some() {
                    fails.push(format!("{name}: JS threw {}, Rust gave a result", exp.stringify().chars().take(200).collect::<String>()));
                    continue;
                }
                if let Err(m) = same(&j, want, "$", true) {
                    fails.push(format!("{name}: {m}"));
                    continue;
                }
                if let Some(wh) = want_h {
                    let got: Vec<&str> = hs.iter().map(String::as_str).collect();
                    let exp_h: Vec<&str> = wh.iter().map(s).collect();
                    if got != exp_h {
                        fails.push(format!("{name}: output files differ: {got:?} != {exp_h:?}"));
                        continue;
                    }
                }
                match kind {
                    "plan" => n_plan += 1,
                    "run" => n_run += 1,
                    _ => n_set += 1,
                }
            }
        }
    }
    eprintln!("plans {n_plan}, runs {n_run}, sets {n_set}, thrown {n_thrown}, cancelled {n_cancel}, failures {}", fails.len());
    assert!(
        fails.is_empty(),
        "{} cases differ (first 12):\n{}",
        fails.len(),
        fails.iter().take(12).cloned().collect::<Vec<_>>().join("\n")
    );
    assert!(n_plan > 200 && n_run > 200 && n_set >= 6 && n_thrown >= 3 && n_cancel >= 8);
}

#[test]
fn saved_sets_against_node() {
    let o = oracle();
    let mut n = 0;
    for case in arr(g(&o, "cases")) {
        if s(g(case, "k")) != "parseSet" {
            continue;
        }
        let text = s(g(case, "text"));
        let exp = g(case, "exp");
        match fixups::parse_set(text) {
            Err(code) => {
                assert_eq!(s(g(exp, "error")), code, "{text}");
                assert!(case.get("json").is_none());
            }
            Ok(set) => {
                let j = J::Obj(vec![
                    ("name".into(), J::Str(set.name.clone())),
                    (
                        "steps".into(),
                        J::Arr(
                            set.steps
                                .iter()
                                .map(|(id, i)| J::Obj(vec![("id".into(), J::Str(id.clone())), ("inputs".into(), i.clone())]))
                                .collect(),
                        ),
                    ),
                ]);
                same(&norm(&j), exp, "$", true).unwrap_or_else(|m| panic!("{text}: {m}"));
                assert_eq!(fixups::set_to_json(&set), s(g(case, "json")), "{text}");
            }
        }
        n += 1;
    }
    assert!(n >= 12);
}

#[test]
fn exported_helpers_against_node() {
    let o = oracle();
    let table = g(&o, "files");
    let bytes = |k: &str| latin1(s(g(table, k)));
    // guidFrom
    for c in arr(g(&o, "guid")) {
        // the seeds are lists of UTF-16 units (a lone surrogate cannot sit in a Rust string)
        let u: Vec<u16> = arr(g(c, "seed")).iter().map(|x| num(x) as u16).collect();
        assert_eq!(fixups::guid_from(&u), s(g(c, "exp")), "seed {u:?}");
    }
    // lengthUnit
    for c in arr(g(&o, "lengthUnit")) {
        let b = bytes(s(g(c, "key")));
        let d = Doc::new(&b, "x.ifc").expect("doc");
        let got = match fixups::length_unit(&d).expect("unit") {
            None => J::Null,
            Some(u) => J::Obj(vec![
                ("id".into(), J::Num(u.id)),
                ("assignment".into(), J::Num(u.assignment)),
                ("scale".into(), J::Num(u.scale)),
                ("key".into(), u.key.map_or(J::Null, |k| J::Str(k.into()))),
            ]),
        };
        same(&norm(&got), g(c, "exp"), s(g(c, "key")), true).unwrap_or_else(|m| panic!("{m}"));
    }
    // scaleLengths, then the saved file
    let mut n = 0;
    for c in arr(g(&o, "scale")) {
        let b = bytes(s(g(c, "key")));
        let mut d = Doc::new(&b, "x.ifc").expect("doc");
        let f = num(g(c, "f"));
        let changed = fixups::scale_lengths(&mut d, f, &Opts::default()).expect("scale");
        assert_eq!(changed as f64, num(g(c, "n")), "{} x {f}", s(g(c, "key")));
        assert_eq!(hashes(&d.save(&Opts::default(), None).expect("save")), s(g(c, "h")), "{} x {f}", s(g(c, "key")));
        n += 1;
    }
    assert!(n > 60);
    // placeRecords
    for c in arr(g(&o, "placeRecords")) {
        let b = bytes(s(g(c, "key")));
        let recs = fixups::place_records(&b, "x.ifc").expect("records");
        let exp = arr(g(c, "exp"));
        assert_eq!(recs.len(), exp.len(), "{}", s(g(c, "key")));
        for (r, e) in recs.iter().zip(exp) {
            let mut o = vec![
                ("file".to_string(), J::Str(r.file.clone())),
                ("kind".to_string(), J::Str(r.kind.clone())),
                ("x".to_string(), J::Num(r.x)),
                ("y".to_string(), J::Num(r.y)),
                ("z".to_string(), J::Num(r.z)),
                ("turn".to_string(), J::Num(r.turn)),
            ];
            if r.size != J::Null {
                o.push(("size".into(), r.size.clone()));
            }
            if r.hash != J::Null {
                o.push(("hash".into(), r.hash.clone()));
            }
            if !r.by.is_empty() {
                o.push(("by".into(), J::Str(r.by.clone())));
            }
            if let Some(t) = r.tilt {
                o.push(("tilt".into(), J::Arr(vec![J::Num(t[0]), J::Num(t[1])])));
            }
            if let Some(a) = r.angle {
                o.push(("angle".into(), J::Num(a)));
            }
            if let Some(a) = r.scale {
                o.push(("scale".into(), J::Num(a)));
            }
            if let Some(u) = &r.up {
                o.push(("up".into(), J::Str(u.clone())));
            }
            same(&norm(&J::Obj(o)), e, "record", false).unwrap_or_else(|m| panic!("{m}"));
        }
    }
}

/// What the JS cannot do: a pattern that would run for minutes is stopped by the engine's step limit and the fix-up
/// reports it as unreadable (the JS would hang, so there is no oracle for it).
#[test]
fn hostile_user_patterns_end_in_an_error() {
    let long = "a".repeat(40);
    let text = format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('t.ifc','',(''),(''),'','','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n#1=IFCPROJECT('0000000000000000000001',$,'P',$,$,$,$,$,$);\n#2=IFCBUILDINGSTOREY('0000000000000000000002',$,'{long}!',$,$,$,$,$,.ELEMENT.,0.);\n#3=IFCWALL('0000000000000000000003',$,'{long}!',$,$,$,$,$,.STANDARD.);\n#4=IFCPROPERTYSET('0000000000000000000004',$,'{long}!',$,$);\nENDSEC;\nEND-ISO-10303-21;\n"
    );
    let files = vec![File { name: "t.ifc".into(), bytes: text.into_bytes() }];
    for (id, key, pat) in
        [("keep-only", "name", "/(a+)+$/"), ("keep-only", "storey", "/(a+)+$/"), ("remove-sets", "pattern", "/^(a|aa)+$/")]
    {
        let inputs = J::Obj(vec![(key.into(), J::Str(pat.into()))]);
        let t = std::time::Instant::now();
        let p = fixups::plan(id, &files, &inputs, &Opts::default()).expect("plan");
        assert!(t.elapsed().as_secs() < 60, "{id} {pat}: took too long");
        assert!(!p.plan.ok, "{id} {pat}");
        let r = p.plan.refused.expect("refused");
        assert_eq!(s(g(&r, "code")), "fixup.unreadable");
        assert!(s(g(&r, "why")).contains("step limit"), "{r:?}");
        // run() says the same, and writes nothing
        let out = fixups::run(id, &files, &inputs, &Opts::default()).expect("run");
        assert!(!out.ok && out.files.is_empty());
    }
    // a pattern that is a syntax error is a glob, as in the JS
    let inputs = J::Obj(vec![("name".into(), J::Str("/(/".into()))]);
    let p = fixups::plan("keep-only", &files, &inputs, &Opts::default()).expect("plan");
    assert_eq!(s(g(&p.plan.refused.expect("refused"), "code")), "fixup.keep.none");
}
