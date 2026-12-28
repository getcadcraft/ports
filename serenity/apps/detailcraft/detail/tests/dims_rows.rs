//! dimrows.js and dim-adjust.js against the JS run under node. Oracle data: tests/data/dims_oracle.json, made with
//! `node --import ./reg.mjs o_dims.mjs dims_oracle.json` (o_dims.mjs imports app/dimrows.js, dim-adjust.js, dim-style.js and
//! sheet-units.js of DetailCraft 0.17.0, draws rows with a recording `draw` on chosen and pseudo-random stations under several
//! dimension styles and both units, and replays one sheet scenario (the `ops`) through the tracker and `applyEdits`).
//! NaN and infinities are the strings "@nan", "@inf", "@-inf".

use cc_detail::dim_adjust::{self, AddDim, ConnRef, DimEdit, Sheet, Tracker};
use cc_detail::dim_style;
use cc_detail::dimrows::{self, Draw, Row};
use cc_detail::sheet_units;
use serde_json::{Map, Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/dims_oracle.json")).unwrap_or(Value::Null)
}
fn n(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "@nan" => f64::NAN,
        Value::String(s) if s == "@inf" => f64::INFINITY,
        Value::String(s) if s == "@-inf" => f64::NEG_INFINITY,
        Value::Null => f64::NAN,
        x => x.as_f64().unwrap_or(f64::NAN),
    }
}
fn close(a: f64, b: f64) -> bool {
    (a.is_nan() && b.is_nan()) || a == b || (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}
fn arr(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}
/// Deep equality, numbers to 1e-9, a NaN written null on the Rust side and "@nan" on the JS side.
fn deq(got: &Value, want: &Value, at: &str) {
    match (got, want) {
        (Value::Number(a), w) => assert!(close(a.as_f64().unwrap_or(f64::NAN), n(w)), "{at}: {got} vs {want}"),
        (Value::Null, Value::String(s)) if s.starts_with('@') => {}
        (Value::Array(a), Value::Array(b)) => {
            assert_eq!(a.len(), b.len(), "{at}: length {got} vs {want}");
            for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() {
                deq(x, y, &format!("{at}/{i}"));
            }
        }
        (Value::Object(a), Value::Object(b)) => {
            let ka: Vec<&String> = a.keys().filter(|k| !a[*k].is_null() || b.contains_key(*k)).collect();
            let kb: Vec<&String> = b.keys().collect();
            assert_eq!(ka.len(), kb.len(), "{at}: keys {ka:?} vs {kb:?}");
            for k in kb {
                deq(a.get(k).unwrap_or(&Value::Null), &b[k], &format!("{at}/{k}"));
            }
        }
        (a, b) => assert_eq!(a, b, "{at}"),
    }
}

#[test]
fn spacings_and_spread() {
    let o = oracle();
    for u in ["mm", "ftin"] {
        sheet_units::set_sheet_units(u);
        for c in arr(&o["spacings"]).iter().filter(|c| c["u"] == u) {
            let vals: Vec<f64> = arr(&c["vals"]).iter().map(n).collect();
            for (g, want) in [(c["g"].as_bool().unwrap_or(false), &c["out"]), (true, &c["dflt"])] {
                if !g && std::ptr::eq(want, &c["dflt"]) {
                    continue;
                }
                let got = dimrows::spacings(&vals, g);
                let w = arr(want);
                if want == &c["dflt"] && !c["g"].as_bool().unwrap_or(false) {
                    continue; // the JS default `group` is the style's, true
                }
                assert_eq!(got.len(), w.len(), "{vals:?}");
                for (s, x) in got.iter().zip(w.iter()) {
                    assert!(
                        close(s.a, n(&x["a"])) && close(s.b, n(&x["b"])) && close(s.n, n(&x["n"])) && close(s.each, n(&x["each"])),
                        "{vals:?}"
                    );
                    assert_eq!(s.label, x["label"].as_str().unwrap_or(""), "{u} {vals:?}");
                    match (s.v, x.get("v")) {
                        (Some(v), Some(w)) => assert!(close(v, n(w))),
                        (None, None) => {}
                        (a, b) => panic!("v {a:?} vs {b:?}"),
                    }
                }
            }
        }
    }
    sheet_units::set_sheet_units("mm");
    let mut moved = 0;
    for c in arr(&o["spread"]) {
        let at: Vec<f64> = arr(&c["at"]).iter().map(n).collect();
        let got = dimrows::spread(&at, n(&c["g"]), n(&c["lo"]), n(&c["hi"]));
        let w = arr(&c["out"]);
        assert_eq!(got.len(), w.len());
        for (a, b) in got.iter().zip(w.iter()) {
            assert!(close(*a, n(b)), "{at:?}: {a} vs {b}");
        }
        if got.iter().zip(at.iter()).any(|(a, b)| (a - b).abs() > 1e-6) {
            moved += 1;
        }
    }
    assert!(moved > 10, "{moved}");
}

struct Rec {
    log: Vec<Value>,
    has_dim: bool,
    has_begin: bool,
    count: usize,
}
impl Draw for Rec {
    fn p(&mut self, pts: Vec<[f64; 2]>, w: f64) {
        self.log.push(json!(["P", pts, w]));
    }
    fn t(&mut self, s: &str, x: f64, y: f64, h: f64, align: &str, rot: f64, extra: Option<Map<String, Value>>) {
        let mut o = Map::new();
        o.insert("align".into(), json!(align));
        if rot != 0.0 {
            o.insert("rot".into(), json!(rot));
        }
        for (k, v) in extra.unwrap_or_default() {
            o.insert(k, v);
        }
        self.log.push(json!(["T", s, x, y, h, o]));
    }
    fn rec(&mut self, value: f64, extra: Map<String, Value>) {
        self.log.push(json!(["rec", value, extra]));
    }
    fn dim(&mut self, dir: &str, from: f64, line: f64, a: f64, b: f64, value: f64) -> Option<Map<String, Value>> {
        if !self.has_dim {
            return None;
        }
        self.log.push(json!(["dim", dir, from, line, a, b, value]));
        self.count += 1;
        let mut m = Map::new();
        m.insert("dim".into(), json!(format!("d{}", self.count)));
        Some(m)
    }
    fn begin(&mut self, dir: &str, from: f64, sig: &str) {
        if self.has_begin {
            self.log.push(json!(["begin", dir, from, sig]));
        }
    }
    fn end(&mut self) {
        if self.has_begin {
            self.log.push(json!(["end"]));
        }
    }
}

#[test]
fn rows_draw_as_the_js_does() {
    let o = oracle();
    let rows = arr(&o["rows"]);
    assert!(rows.len() > 100);
    let (mut with_t, mut running, mut dims) = (0, 0, 0);
    for r in &rows {
        sheet_units::set_sheet_units(r["u"].as_str().unwrap_or("mm"));
        let vals: Vec<f64> = arr(&r["vals"]).iter().map(n).collect();
        let k = n(&r["k"]);
        let at = move |v: f64| 20.0 + v * k;
        let row = Row {
            vals: &vals,
            at: &at,
            line: n(&r["line"]),
            from: n(&r["from"]),
            ord: r["ord"].as_str().unwrap_or("need"),
            lo: if r["lo"].is_null() { f64::NEG_INFINITY } else { n(&r["lo"]) },
            hi: if r["hi"].is_null() { f64::INFINITY } else { n(&r["hi"]) },
        };
        let mut d = Rec {
            log: vec![],
            has_dim: r["hasDim"].as_bool().unwrap_or(false),
            has_begin: r["hasBegin"].as_bool().unwrap_or(false),
            count: 0,
        };
        let cfg = if r["cfg"].is_null() { json!({}) } else { r["cfg"].clone() };
        let ret = dim_style::with_dims(&cfg, || if r["dir"] == "h" { dimrows::row_h(&mut d, &row) } else { dimrows::row_v(&mut d, &row) });
        let what = format!("{} {:?} {} k={} ord={} cfg={}", r["u"], vals, r["dir"], k, r["ord"], r["cfg"]);
        assert!(close(ret, n(&r["ret"])), "{what}: ret {ret} vs {}", r["ret"]);
        deq(&Value::Array(d.log.clone()), &r["log"], &what);
        with_t += d.log.iter().filter(|e| e[0] == "T").count();
        running += d.log.iter().filter(|e| e[0] == "T" && e[5]["rot"].is_number() && e[5]["align"] != "center").count();
        dims += d.log.iter().filter(|e| e[0] == "dim").count();
    }
    sheet_units::set_sheet_units("mm");
    assert!(with_t > 300 && running > 10 && dims > 20, "{with_t} {running} {dims}");
}

fn edit_of(v: &Value) -> DimEdit {
    DimEdit {
        id: v["id"].as_str().unwrap_or("").to_string(),
        sheet: v["sheet"].as_str().unwrap_or("").to_string(),
        key: v["key"].as_str().unwrap_or("").to_string(),
        hide: v["hide"].as_bool().unwrap_or(false),
        shift: v.get("shift").map(n),
        add: v.get("add").map(|a| AddDim {
            view: a["view"].as_str().unwrap_or("").to_string(),
            dir: a["dir"].as_str().unwrap_or("").to_string(),
            a: [n(&a["a"][0]), n(&a["a"][1])],
            b: [n(&a["b"][0]), n(&a["b"][1])],
            off: n(&a["off"]),
        }),
    }
}
fn edit_json(e: &DimEdit) -> Value {
    let mut m = Map::new();
    m.insert("id".into(), json!(e.id));
    m.insert("sheet".into(), json!(e.sheet));
    m.insert("key".into(), json!(e.key));
    if e.hide {
        m.insert("hide".into(), json!(true));
    }
    if let Some(s) = e.shift {
        m.insert("shift".into(), json!(s));
    }
    if let Some(a) = &e.add {
        m.insert("add".into(), json!({ "view": a.view, "dir": a.dir, "a": a.a, "b": a.b, "off": a.off }));
    }
    Value::Object(m)
}
fn bx(b: &dim_adjust::Bx) -> Value {
    json!({ "x0": b.x0, "y0": b.y0, "x1": b.x1, "y1": b.y1 })
}
fn adjust_json(a: &dim_adjust::Adjust) -> Value {
    let groups: Vec<Value> = a
        .groups
        .iter()
        .map(|g| {
            let mut m = Map::new();
            m.insert("key".into(), json!(g.key));
            m.insert("dir".into(), json!(g.dir));
            m.insert("shift".into(), json!(g.shift));
            m.insert("hidden".into(), json!(g.hidden));
            m.insert("box".into(), bx(&g.bbox));
            m.insert("label".into(), json!(g.label));
            if g.add.is_none() {
                m.insert("figs".into(), json!(g.figs));
                m.insert("conns".into(), json!(g.conns));
                m.insert("by".into(), json!(g.by.iter().map(|(s, id)| json!([s, id])).collect::<Vec<_>>()));
            }
            if let Some((s, at)) = &g.stations {
                m.insert("stations".into(), json!(s));
                m.insert("at".into(), json!(at));
            }
            if let Some(ad) = &g.add {
                m.insert("add".into(), json!({ "view": ad.view, "dir": ad.dir, "a": ad.a, "b": ad.b, "off": ad.off }));
            }
            Value::Object(m)
        })
        .collect();
    json!({
        "groups": groups,
        "lost": a.lost,
        "snaps": a.snaps.iter().map(|s| json!({ "view": s.view, "p": s.p, "m": s.m, "kind": s.kind })).collect::<Vec<_>>(),
    })
}

#[test]
fn tracker_edits_and_cleaning() {
    let o = oracle();
    // the sheet scenario, replayed
    let mut tk = Tracker::new();
    let mut sheet = Sheet::default();
    for op in arr(&o["ops"]) {
        match op[0].as_str().unwrap_or("") {
            "item" => sheet.items.push(op[1].clone()),
            "dim" => sheet.dims.push(op[1].clone()),
            "begin" => tk.begin(
                op[1].as_str().unwrap_or(""),
                op[2].as_str().unwrap_or(""),
                n(&op[3]),
                op[4].as_str().unwrap_or(""),
                sheet.items.len(),
                sheet.dims.len(),
            ),
            "end" => tk.end(sheet.items.len(), sheet.dims.len()),
            "frame" => {
                let (ax, bxx, ay, byy) = (n(&op[2]), n(&op[3]), n(&op[4]), n(&op[5]));
                let b = [n(&op[6][0]), n(&op[6][1]), n(&op[6][2]), n(&op[6][3])];
                tk.frame(op[1].as_str().unwrap_or(""), &move |v| ax + bxx * v, &move |v| ay + byy * v, b);
            }
            "using" => {
                let list: Vec<ConnRef> = arr(&op[1])
                    .iter()
                    .filter_map(|c| match c {
                        Value::String(s) => Some(ConnRef::Id(s.clone())),
                        Value::Array(p) if p.len() >= 2 => Some(ConnRef::At(n(&p[0]), p[1].as_str().unwrap_or("").to_string())),
                        _ => None, // null: the JS filter drops it
                    })
                    .collect();
                tk.using(&list);
            }
            other => panic!("op {other}"),
        }
    }
    let wg = arr(&o["groups"]);
    assert_eq!(tk.groups.len(), wg.len());
    for (g, w) in tk.groups.iter().zip(wg.iter()) {
        assert_eq!(g.view, w["view"].as_str().unwrap_or(""));
        assert_eq!(g.dir, w["dir"].as_str().unwrap_or(""));
        assert_eq!(g.sig, w["sig"].as_str().unwrap_or(""));
        assert_eq!(
            (g.i0, g.i1, g.d0, g.d1),
            (
                w["i0"].as_u64().unwrap_or(0) as usize,
                w["i1"].as_u64().unwrap_or(0) as usize,
                w["d0"].as_u64().unwrap_or(0) as usize,
                w["d1"].as_u64().unwrap_or(0) as usize
            )
        );
        assert_eq!(g.conns, arr(&w["conns"]).iter().map(|v| v.as_str().unwrap_or("").to_string()).collect::<Vec<_>>());
        let by: Vec<Value> = g.by.iter().map(|(s, id)| json!([s, id])).collect();
        deq(&Value::Array(by), &w["by"], "by");
    }
    assert_eq!(tk.conns().len(), 0);
    // the keys, the signatures
    let keys: Vec<String> = tk.groups.iter().map(|g| dim_adjust::dim_key(g, 0)).collect();
    assert_eq!(keys[0], "e|h|r0,100,200,300");
    for (i, s) in arr(&o["sig"]).iter().enumerate().take(13) {
        let sets: Vec<Vec<f64>> = vec![
            vec![],
            vec![0.0],
            vec![0.0, 100.0],
            vec![0.0, 75.0, 150.0, 225.0],
            vec![0.0, 75.0, 150.0, 225.0, 400.0],
            vec![0.0, 63.5, 127.0, 190.5],
        ];
        if let Some(v) = sets.get(i) {
            assert_eq!(dim_adjust::sig_of(v), s.as_str().unwrap_or(""));
        }
    }
    assert_eq!(dim_adjust::sig_of(&[-0.2, 0.26, 1.24, -0.5, 1e21]), arr(&o["sig"]).last().and_then(|v| v.as_str()).unwrap_or(""));
    for (name, e) in o["edits"].as_object().cloned().unwrap_or_default() {
        let clean: Vec<DimEdit> = arr(&e["list"]).iter().filter_map(dim_adjust::clean_dim_edit).collect();
        deq(&Value::Array(clean.iter().map(edit_json).collect()), &e["clean"], &name);
        let want_edits: Vec<DimEdit> = arr(&e["clean"]).iter().map(edit_of).collect();
        let r = dim_adjust::apply_edits(&sheet, &tk.groups, &want_edits, &tk.frames);
        let w = &e["res"];
        deq(&Value::Array(r.items.clone()), &w["items"], &format!("{name} items"));
        deq(&Value::Array(r.dims.clone()), &w["dims"], &format!("{name} dims"));
        deq(&adjust_json(&r.adjust), &w["adjust"], &format!("{name} adjust"));
    }
    // the clean-up of untrusted edits
    let mut kept = 0;
    for c in arr(&o["cleanEdit"]) {
        match (dim_adjust::clean_dim_edit(&c["in"]), &c["out"]) {
            (None, Value::Null) => {}
            (Some(g), w) => {
                kept += 1;
                deq(&edit_json(&g), w, &c["in"].to_string());
            }
            (None, w) => panic!("{} vs {w}", c["in"]),
        }
    }
    assert!(kept >= 8, "{kept}");
}

#[test]
fn space_params_and_figures() {
    let o = oracle();
    // paramsFor, in both units
    for u in ["mm", "ftin"] {
        sheet_units::set_sheet_units(u);
        let row = arr(&o["params"]).into_iter().find(|r| r["u"] == u).unwrap_or(Value::Null);
        let params: Vec<(String, Option<f64>)> = [
            ("a", Some(75.0)),
            ("b", Some(75.4)),
            ("c", Some(0.0)),
            ("d", Some(-5.0)),
            ("e", None),
            ("f", Some(100.6)),
            ("g", Some(76.3)),
            ("h", Some(3.5)),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), *v))
        .collect();
        let got = dim_adjust::params_for(&params, &[75.0, 100.0], &["b"]);
        let want: Vec<String> = arr(&row["out"]).iter().map(|v| v.as_str().unwrap_or("").to_string()).collect();
        assert_eq!(got, want, "{u}");
        assert!(dim_adjust::params_for(&[], &[75.0], &[]).is_empty() && arr(&row["none"]).is_empty());
    }
    sheet_units::set_sheet_units("mm");
    // figures of the texts of a dimension
    let texts: Vec<String> =
        ["3 @ 100 = 300", "1 000", "  4 @ 12.5 = 50 ", "5 @ = 3", "2 @ 1 @ 3 = 4", "240"].iter().map(|s| s.to_string()).collect();
    assert_eq!(dim_adjust::figures(&texts), vec![100.0, 300.0, 1000.0, 12.5, 50.0, 240.0]);
    assert_eq!(dim_adjust::gaps("d240"), vec!["240".to_string()]);
    assert_eq!(dim_adjust::gaps("r0,100,150.5"), vec!["100".to_string(), "50.5".to_string()]);
    assert!(dim_adjust::gaps("x1,2").is_empty());
    // the space under a click
    let base = &o["baseAdjust"]["groups"][0];
    let g = dim_adjust::AdjGroup {
        key: String::new(),
        dir: "h".into(),
        shift: 0.0,
        hidden: false,
        bbox: dim_adjust::Bx { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0 },
        label: String::new(),
        figs: vec![],
        conns: arr(&base["conns"]).iter().map(|v| v.as_str().unwrap_or("").to_string()).collect(),
        by: arr(&base["by"]).iter().map(|p| (n(&p[0]), p[1].as_str().unwrap_or("").to_string())).collect(),
        stations: Some((arr(&base["stations"]).iter().map(n).collect(), arr(&base["at"]).iter().map(n).collect())),
        add: None,
    };
    let rows = arr(&o["spaceAt"]);
    assert_eq!(rows.len(), 10);
    let mut hit = 0;
    for r in rows {
        match (dim_adjust::space_at(&g, n(&r["c"])), &r["out"]) {
            (None, Value::Null) => {}
            (Some((len, conns)), w) => {
                hit += 1;
                assert!(close(len, n(&w["len"])), "{len} vs {w}");
                assert_eq!(conns, arr(&w["conns"]).iter().map(|v| v.as_str().unwrap_or("").to_string()).collect::<Vec<_>>());
            }
            (None, w) => panic!("space none vs {w}"),
        }
    }
    assert!(hit >= 3);
}
