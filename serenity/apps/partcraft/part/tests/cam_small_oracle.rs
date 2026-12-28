//! cam-pattern.js, cam-relief.js, cam-holes.js and cam-fixes.js (0.17.0) against the JS: `tests/cam_small_oracle.mjs`
//! ran the modules under node and saved what they answered (`tests/data/cam_small_oracle.json`); every case is
//! replayed here and compared, numbers at 1e-9 (relative). A JS throw is expected as `Err` here.

use cc_part::cam_fixes as fx;
use cc_part::cam_holes as ho;
use cc_part::cam_offset as o;
use cc_part::cam_pattern as pa;
use cc_part::cam_relief as re;
use cc_part::jv;
use serde_json::Value;

const DATA: &str = include_str!("data/cam_small_oracle.json");

fn close(a: &Value, b: &Value, path: &str, bad: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            if x == y || (x.is_nan() && y.is_nan()) {
                return;
            }
            if (x - y).abs() > 1e-9 * 1.0_f64.max(x.abs()).max(y.abs()) || x.is_nan() != y.is_nan() {
                bad.push(format!("{path}: {x} != {y}"));
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                bad.push(format!("{path}: length {} != {}", x.len(), y.len()));
                return;
            }
            for (i, (p, q)) in x.iter().zip(y).enumerate() {
                close(p, q, &format!("{path}[{i}]"), bad);
            }
        }
        (Value::Object(x), Value::Object(y)) => {
            let mut kx: Vec<&String> = x.keys().collect();
            let mut ky: Vec<&String> = y.keys().collect();
            kx.sort();
            ky.sort();
            if kx != ky {
                bad.push(format!("{path}: keys {kx:?} != {ky:?}"));
                return;
            }
            for (k, v) in x {
                if let Some(w) = y.get(k) {
                    close(v, w, &format!("{path}.{k}"), bad);
                }
            }
        }
        _ => {
            if a != b {
                bad.push(format!("{path}: {a} != {b}"));
            }
        }
    }
}

/// The oracle's spelling back to values: "$NaN" … to numbers.
fn dec(v: &Value) -> Value {
    match v {
        Value::String(s) if s == "$NaN" => jv::num(f64::NAN),
        Value::String(s) if s == "$Inf" => jv::num(f64::INFINITY),
        Value::String(s) if s == "$-Inf" => jv::num(f64::NEG_INFINITY),
        Value::Array(a) => Value::Array(a.iter().map(|x| if x.as_str() == Some("$undef") { Value::Null } else { dec(x) }).collect()),
        Value::Object(m) => {
            Value::Object(m.iter().filter(|(_, x)| x.as_str() != Some("$undef")).map(|(k, x)| (k.clone(), dec(x))).collect())
        }
        _ => v.clone(),
    }
}
fn n(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn pt(v: Option<&Value>) -> [f64; 2] {
    let a = jv::arr(v);
    [a.first().and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN), a.get(1).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN)]
}
fn lp(v: Option<&Value>) -> Vec<Value> {
    jv::arr(v).to_vec()
}
fn lps(v: Option<&Value>) -> Vec<Vec<Value>> {
    jv::arr(v).iter().map(|l| lp(Some(l))).collect()
}
fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Value> {
    vec![o::line([x0, y0], [x1, y0]), o::line([x1, y0], [x1, y1]), o::line([x1, y1], [x0, y1]), o::line([x0, y1], [x0, y0])]
}
fn shape(name: &str) -> Vec<Vec<Value>> {
    let pi = std::f64::consts::PI;
    match name {
        "rect" => vec![rect(0.0, 0.0, 30.0, 20.0)],
        "lsh" => vec![vec![
            o::line([0.0, 0.0], [20.0, 0.0]),
            o::line([20.0, 0.0], [20.0, 8.0]),
            o::line([20.0, 8.0], [8.0, 8.0]),
            o::line([8.0, 8.0], [8.0, 20.0]),
            o::line([8.0, 20.0], [0.0, 20.0]),
            o::line([0.0, 20.0], [0.0, 0.0]),
        ]],
        "rnd" => vec![vec![
            o::line([4.0, 0.0], [16.0, 0.0]),
            o::arc([16.0, 4.0], 4.0, -pi / 2.0, pi / 2.0, None, None),
            o::line([20.0, 4.0], [20.0, 16.0]),
            o::arc([16.0, 16.0], 4.0, 0.0, pi / 2.0, None, None),
            o::line([16.0, 20.0], [4.0, 20.0]),
            o::arc([4.0, 16.0], 4.0, pi / 2.0, pi / 2.0, None, None),
            o::line([0.0, 16.0], [0.0, 4.0]),
            o::arc([4.0, 4.0], 4.0, pi, pi / 2.0, None, None),
        ]],
        "tri" => vec![vec![o::line([0.0, 0.0], [20.0, 0.0]), o::line([20.0, 0.0], [0.0, 15.0]), o::line([0.0, 15.0], [0.0, 0.0])]],
        _ => vec![rect(0.0, 0.0, 40.0, 30.0), o::reverse_loop(&rect(10.0, 8.0, 30.0, 22.0))],
    }
}
fn with_outline(opts: &Value, outline: &Value) -> Value {
    let mut v = opts.clone();
    jv::set(&mut v, "outline", outline.clone());
    v
}
fn loops_val(ls: &[Vec<Value>]) -> Value {
    Value::Array(ls.iter().map(|l| Value::Array(l.clone())).collect())
}
fn names(v: Vec<String>) -> Value {
    jv::strs(&v)
}
fn hits_of(v: &Value) -> Vec<Value> {
    jv::arr(v.get("holes")).to_vec()
}
fn ids(v: Vec<Value>) -> Value {
    Value::Array(v.iter().map(|h| h.get("id").cloned().unwrap_or(Value::Null)).collect())
}
fn study_of(i: &Value) -> Value {
    i.get("study").cloned().unwrap_or(Value::Null)
}
fn base_study() -> Value {
    jv::parse(
        r#"{"tools":[{"id":"t1","number":1,"d":6,"fluteLen":20,"holder":{"stickout":30},"feed":800},{"id":"t2","number":2,"d":3,"fluteLen":8,"feed":null},{"id":"t3","number":3,"d":10,"fluteLen":30,"holder":{"stickout":40}},{"id":"t4","number":5,"d":4,"fluteLen":12}],
"ops":[{"id":"o1","name":"Rough","tool":"t1"},{"id":"o2","tool":"t1"},{"id":"o3","name":"Finish","tool":"t2"}],
"setup":{"pattern":{"kind":"grid","nx":2,"ny":2,"dx":12,"dy":12,"list":[],"order":"op","off":[]},"sides":{"overlap":0.5},"machine":{"def":{"feedMax":2000,"pockets":4}}}}"#,
    )
    .unwrap_or(Value::Null)
}
fn opt_v(v: Option<&Value>) -> Value {
    match v {
        Some(Value::String(s)) if s == "$undef" => Value::Null,
        Some(x) => x.clone(),
        None => Value::Null,
    }
}
fn opt_ref(v: Option<&Value>) -> Option<&Value> {
    v.filter(|x| x.as_str() != Some("$undef"))
}
fn some_v(v: Option<Value>) -> Value {
    v.unwrap_or(Value::Null)
}
fn qgrid() -> Vec<[f64; 2]> {
    let mut qs = Vec::new();
    let mut x = -3.0_f64;
    while x <= 35.0 {
        let mut y = -3.0_f64;
        while y <= 45.0 {
            qs.push([x, y]);
            y += 3.5;
        }
        x += 2.5;
    }
    qs
}

fn answer(c: &Value, ctx: &Value) -> Result<Value, String> {
    let f = c.get("fn").and_then(Value::as_str).unwrap_or("");
    let i = dec(c.get("input").unwrap_or(&Value::Null));
    let name = i.get("name").and_then(Value::as_str).unwrap_or("");
    Ok(match f {
        "parsePlaces" => match pa::parse_places(i.get("text").and_then(Value::as_str).unwrap_or("")) {
            Ok(l) => jv::obj(vec![("list", Value::Array(l.iter().map(|p| jv::pt2(*p)).collect()))]),
            Err(line) => jv::obj(vec![("line", jv::unum(line))]),
        },
        "shiftMove" => pa::shift_move(i.get("m").unwrap_or(&Value::Null), n(&i, "x"), n(&i, "y")),
        "placeSections" => {
            let order = i.get("order").and_then(Value::as_str).unwrap_or("op");
            Value::Array(pa::place_sections(&lp(i.get("secs")), &lp(i.get("places")), order))
        }
        "placeProblems" => {
            let pl = ctx.get("places3").cloned().unwrap_or(Value::Null);
            let places = if i.get("pl").and_then(Value::as_str) == Some("nan") { lp(Some(&pl)) } else { lp(i.get("pl")) };
            let (bx, st) = (ctx.get("box").unwrap_or(&Value::Null), ctx.get("stock").unwrap_or(&Value::Null));
            let bx2 = if i.get("pl").and_then(Value::as_str) == Some("nan") {
                jv::obj(vec![("min", jv::nums(&[f64::NAN, 0.0, 0.0])), ("max", jv::nums(&[1.0, 1.0, 1.0]))])
            } else {
                bx.clone()
            };
            let (out, ov) = pa::place_problems(&bx2, st, &places);
            jv::obj(vec![("outside", jv::nums(&out)), ("overlap", Value::Bool(ov))])
        }
        "placedModel" => {
            let mut m = ctx.get("model").cloned().unwrap_or(Value::Null);
            if i.get("box").is_none() {
                jv::set(&mut m, "places", Value::Array(Vec::new()));
            }
            let r = pa::placed_model(&m);
            let mut pairs = vec![("stock", r["stock"].clone()), ("box", r["box"].clone())];
            if i.get("box").is_some() {
                pairs.push(("places", r["places"].clone()));
            }
            jv::obj(pairs)
        }
        "placedHeightAt" => {
            let m = ctx.get("model").cloned().unwrap_or(Value::Null);
            let hf = |x: f64, y: f64| if x > 5.0 && y > 5.0 { 3.0 } else { x * 0.1 + y * 0.01 };
            Value::Array(qgrid().iter().map(|q| jv::num(pa::placed_height_at(&m, &hf, q[0], q[1]))).collect())
        }
        "placedCell" => jv::num(pa::placed_cell(i.get("s").unwrap_or(&Value::Null), n(&i, "one"))),
        "relieveLoop" if name == "nullopts" || name == "nostyle" => {
            let o_ = if name == "nostyle" { Some(jv::obj(vec![("R", jv::num(1.0))])) } else { None };
            let (l, cnt) = re::relieve_loop(&rect(0.0, 0.0, 3.0, 3.0), o_.as_ref(), true);
            jv::obj(vec![("loop", Value::Array(l)), ("count", jv::unum(cnt))])
        }
        "relieveLoop" | "relieveLoopOpen" => {
            let region = shape(name);
            let (r, d) = (n(&i, "R"), n(&i, "d"));
            let paths = o::offset_region(&region, d, o::TOL);
            let opts = jv::obj(vec![
                ("style", i["style"].clone()),
                ("side", i["side"].clone()),
                ("R", jv::num(r)),
                ("d", jv::num(d)),
                ("outline", loops_val(&region)),
            ]);
            Value::Array(
                paths
                    .iter()
                    .map(|l| {
                        let (lo, cnt) = re::relieve_loop(l, Some(&opts), f != "relieveLoopOpen");
                        jv::obj(vec![("loop", Value::Array(lo)), ("count", jv::unum(cnt))])
                    })
                    .collect(),
            )
        }
        "reliefAt" => {
            let nm = i["opts"]["outline"].as_str().unwrap_or("rect");
            let opts = with_outline(&i["opts"], &loops_val(&shape(nm)));
            some_v(re::relief_at(&i["a"], &i["b"], &opts))
        }
        _ => return answer2(f, &i, name, ctx),
    })
}

fn answer2(f: &str, i: &Value, name: &str, _ctx: &Value) -> Result<Value, String> {
    Ok(match f {
        "orderHoles" => {
            let holes = lp(i.get("holes"));
            let holes = if holes.is_empty() && i.get("holes").and_then(Value::as_array).is_none() { base_holes() } else { holes };
            let how = i.get("how").and_then(Value::as_str).unwrap_or("near");
            let how = if i.get("how").is_none() { "near" } else { how };
            if name.is_empty() && i.get("one").is_some() {
                return Ok(Value::Array(ho::order_holes(&holes[..1], "near", [0.0, 0.0])));
            }
            if i.get("dup").is_some() {
                let l: Vec<Value> = [("a", 1.0, 1.0), ("b", 1.0, 1.0), ("c", 0.0, 1.0), ("d", 2.0, 1.5), ("e", 3.0, 1.5)]
                    .iter()
                    .map(|(id, x, y)| jv::obj(vec![("c", jv::nums(&[*x, *y])), ("id", (*id).into())]))
                    .collect();
                return Ok(ids(ho::order_holes(&l, "x", [0.0, 0.0])));
            }
            let start = if i.get("start").is_some() { pt(i.get("start")) } else { [0.0, 0.0] };
            ids(ho::order_holes(&holes, how, start))
        }
        "travelOf" => {
            let k = i["n"].as_f64().unwrap_or(0.0) as usize;
            let h = base_holes();
            jv::num(ho::travel_of(&h[..k.min(h.len())]))
        }
        "inDiameterRange" => Value::Bool(ho::in_diameter_range(n(i, "d"), n(i, "lo"), n(i, "hi"))),
        "threadsForDrill" => {
            let table = table_of(i.get("table"));
            names(ho::threads_for_drill(n(i, "d"), &table))
        }
        "holeSizesTable" => {
            let table = table_of(i.get("table"));
            Value::Array(ho::hole_sizes(&lp(i.get("hs")), n(i, "lo"), n(i, "hi"), &table).into_iter().collect())
        }
        "holeSizesGroups" => Value::Array(
            ho::hole_sizes(&lp(i.get("hs")), 0.0, 0.0, &ho::tap_drills()).iter().map(|g| jv::nums(&[n(g, "d"), n(g, "n")])).collect(),
        ),
        "holeSizesFull" => Value::Array(ho::hole_sizes(&lp(i.get("hs")), 3.0, 6.0, &ho::tap_drills())),
        "tapDrills" => {
            let t = ho::tap_drills();
            let tv = |x: &ho::TapDrill| jv::obj(vec![("name", x.name.clone().into()), ("drill", jv::num(x.drill))]);
            jv::obj(vec![
                ("n", jv::unum(t.len())),
                ("sum", jv::num(t.iter().map(|x| x.drill).sum())),
                ("first", t.first().map_or(Value::Null, tv)),
                ("last", t.last().map_or(Value::Null, tv)),
                ("names", names(t.iter().map(|x| x.name.clone()).collect())),
            ])
        }
        _ => return answer3(f, i),
    })
}
fn table_of(v: Option<&Value>) -> Vec<ho::TapDrill> {
    jv::arr(v).iter().map(|x| ho::TapDrill { name: jv::s(x, "name").to_string(), drill: jv::n(x, "drill") }).collect()
}
fn base_holes() -> Vec<Value> {
    [
        (10.0, 5.0),
        (0.0, 0.0),
        (10.0, 0.3),
        (5.0, 5.0),
        (5.0, 5.4),
        (20.0, 10.0),
        (0.0, 10.2),
        (15.0, 2.0),
        (3.0, 9.0),
        (12.0, 12.0),
        (5.0, 5.0),
    ]
    .iter()
    .enumerate()
    .map(|(k, (x, y))| jv::obj(vec![("c", jv::nums(&[*x, *y])), ("id", jv::unum(k))]))
    .collect()
}

fn answer3(f: &str, i: &Value) -> Result<Value, String> {
    let _ = hits_of;
    let fix = i.get("fix").cloned().unwrap_or(Value::Null);
    let tools: Vec<Value> = jv::arr(base_study().get("tools")).to_vec();
    let tool_of = |v: Option<&Value>| opt_ref(v).filter(|x| !x.is_null()).cloned();
    Ok(match f {
        "stickoutFix" => some_v(fx::stickout_fix(tool_of(i.get("tool")).as_ref(), &i["r"])),
        "fluteFix" => some_v(fx::flute_fix(tool_of(i.get("tool")).as_ref(), n(i, "depth"))),
        "overlapFix" => some_v(fx::overlap_fix(&i["tool"], n(i, "overlap"))),
        "spacingFix" => some_v(fx::spacing_fix(tool_of(i.get("pattern")).as_ref(), tool_of(i.get("bx")).as_ref(), n(i, "cutterD"))),
        "feedFix" => some_v(fx::feed_fix(&i["path"], n(i, "max"))),
        "pocketFix" => some_v(fx::pocket_fix(&i["path"], n(i, "pockets"))),
        "fixLabel" => some_v(fx::fix_label(&fix, &base_study())),
        "fixWho" => names(fx::fix_who(&base_study(), &fix)),
        "applyFix" => {
            if i.get("name").and_then(Value::as_str) == Some("nullstudy") {
                return Ok(fx::apply_fix(&mut Value::Null, &jv::obj(vec![("kind", "flute".into())])));
            }
            let nm = i["name"].as_str().unwrap_or("");
            let mut s = base_study();
            match nm {
                "overlap none" => jv::del(&mut s["setup"], "sides"),
                "spacing list" => jv::set(&mut s["setup"]["pattern"], "kind", "list".into()),
                "spacing nopattern" => jv::del(&mut s["setup"], "pattern"),
                "feed nodef" => jv::del(&mut s["setup"], "machine"),
                "pocket full" => jv::set(&mut s["setup"]["machine"]["def"], "pockets", jv::num(3.0)),
                "pocket nofree" => jv::set(&mut s["setup"]["machine"]["def"], "pockets", jv::num(2.0)),
                _ => {}
            }
            let r = fx::apply_fix(&mut s, &fix);
            jv::obj(vec![("r", r), ("tools", s["tools"].clone()), ("setup", s["setup"].clone())])
        }
        _ => {
            let _ = &tools;
            return Err(format!("unknown fn {f}"));
        }
    })
}

fn run_case(c: &Value, ctx: &Value, bad: &mut Vec<String>, k: usize) {
    let expect = dec(c.get("out").unwrap_or(&Value::Null));
    let got = answer(c, ctx);
    match (expect.get("error"), got) {
        (Some(_), Err(_)) => {}
        (Some(e), Ok(v)) => bad.push(format!("case {k} {}: JS threw {e}, Rust gave {v}", c["fn"])),
        (None, Err(e)) => bad.push(format!("case {k} {}: Rust error {e}", c["fn"])),
        (None, Ok(v)) => close(&v, expect.get("ok").unwrap_or(&Value::Null), &format!("case {k} {}", c["fn"]), bad),
    }
}

#[test]
fn small_cam_modules_match_the_js() {
    let cases: Vec<Value> = serde_json::from_str(DATA).expect("oracle json");
    let places3 = jv::parse(
        r#"[{"n":1,"x":0,"y":0,"on":true},{"n":2,"x":20,"y":0,"on":true},{"n":3,"x":0,"y":30,"on":false},{"n":4,"x":20,"y":30,"on":true}]"#,
    )
    .unwrap_or(Value::Null);
    let bx = jv::parse(r#"{"min":[0,0,0],"max":[10,10,5]}"#).unwrap_or(Value::Null);
    let stock = jv::parse(r#"{"min":[-1,-1,0],"max":[31,41,6]}"#).unwrap_or(Value::Null);
    let model = jv::obj(vec![
        ("box", bx.clone()),
        ("plate", stock.clone()),
        ("places", places3.clone()),
        ("name", "m".into()),
        ("stock", jv::parse(r#"{"min":[0,0,0],"max":[1,1,1]}"#).unwrap_or(Value::Null)),
    ]);
    let ctx = jv::obj(vec![("places3", places3), ("box", bx), ("stock", stock), ("model", model)]);
    let mut bad = Vec::new();
    for (k, c) in cases.iter().enumerate() {
        run_case(c, &ctx, &mut bad, k);
    }
    assert!(cases.len() > 500, "only {} cases", cases.len());
    bad.truncate(25);
    assert!(bad.is_empty(), "{} mismatches:\n{}", bad.len(), bad.join("\n"));
}
