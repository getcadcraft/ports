//! cam-sheets.js (0.17.0): the pure parts of the sheet-nest to G-code path: [`loop_to_prims`] (a closed polyline with bulges to
//! arcs and lines), [`bbox_exact`] and [`layer_texts`] (the writer's own TEXT / MTEXT of a layer). `sheetsFromDxf` needs the nest
//! module's outline reader, and `sheetPrograms` / `sheetsGcode` need `generateProgram`; neither is ported here.

use crate::cam_offset as o;
use crate::js;
use crate::jv;
use serde_json::Value;

fn nn(v: Option<&Value>) -> f64 {
    jv::as_num(v).unwrap_or(f64::NAN)
}

/// `loopToPrims(pts)`: a closed polyline with bulges (`[{x, y, b?}]`) to arcs and lines (counter-clockwise when the polyline is).
pub fn loop_to_prims(pts: &[Value]) -> Vec<Value> {
    let n = pts.len();
    let mut out = Vec::new();
    for i in 0..n {
        let (Some(a), Some(b)) = (pts.get(i), pts.get((i + 1) % n)) else { continue };
        let (ax, ay) = (nn(a.get("x")), nn(a.get("y")));
        let (bx, by) = (nn(b.get("x")), nn(b.get("y")));
        let (s, e) = ([ax, ay], [bx, by]);
        let d = js::hypot2(e[0] - s[0], e[1] - s[1]);
        if d < 1e-9 {
            continue;
        }
        let bu = if jv::truthy(a.get("b")) { nn(a.get("b")) } else { 0.0 };
        if bu.abs() < 1e-12 {
            out.push(o::line(s, e));
            continue;
        }
        let half = d / 2.0;
        let r = half * (1.0 + bu * bu) / (2.0 * bu.abs());
        let off = half * (1.0 - bu * bu) / (2.0 * bu);
        let (mx, my) = ((s[0] + e[0]) / 2.0, (s[1] + e[1]) / 2.0);
        let (nx, ny) = (-(e[1] - s[1]) / d, (e[0] - s[0]) / d);
        let c = [mx + nx * off, my + ny * off];
        out.push(o::arc(c, r, js::atan2(s[1] - c[1], s[0] - c[0]), 4.0 * js::atan(bu), Some(s), Some(e)));
    }
    out
}

/// The box of a set of loops (`{x0, y0, x1, y1}`).
#[derive(Clone, Copy, Debug)]
pub struct Box2 {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

/// `bboxExact(loops)`: a bulged segment can swing outside its end points, so the arcs are sampled for the box.
pub fn bbox_exact(loops: &[Vec<Value>]) -> Box2 {
    let mut b = Box2 { x0: f64::INFINITY, y0: f64::INFINITY, x1: f64::NEG_INFINITY, y1: f64::NEG_INFINITY };
    for l in loops {
        for p in loop_to_prims(l) {
            for q in o::sample_prim(&p, 0.05, f64::INFINITY) {
                b.x0 = js::min(b.x0, q[0]);
                b.y0 = js::min(b.y0, q[1]);
                b.x1 = js::max(b.x1, q[0]);
                b.y1 = js::max(b.y1, q[1]);
            }
        }
    }
    b
}

/// A TEXT / MTEXT entity of a layer.
#[derive(Clone, Debug, PartialEq)]
pub struct DxfText {
    /// `TEXT` or `MTEXT`.
    pub kind: String,
    /// The layer, upper-cased.
    pub layer: String,
    pub x: f64,
    pub y: f64,
    pub s: String,
}

/// `parseInt(s.trim(), 10)`: the leading integer, NaN when there is none.
fn parse_int10(s: &str) -> f64 {
    let t = js::trim(s);
    let (neg, rest) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return f64::NAN;
    }
    let v = digits.parse::<f64>().unwrap_or(f64::NAN);
    if neg { -v } else { v }
}

/// Split at `\r\n`, `\r` or `\n`.
fn split_lines(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let b = text.as_bytes();
    let (mut start, mut i) = (0usize, 0usize);
    while i < b.len() {
        match b.get(i) {
            Some(b'\r') => {
                out.push(text.get(start..i).unwrap_or(""));
                if b.get(i + 1) == Some(&b'\n') {
                    i += 1;
                }
                start = i + 1;
            }
            Some(b'\n') => {
                out.push(text.get(start..i).unwrap_or(""));
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    out.push(text.get(start..).unwrap_or(""));
    out
}

struct Cur {
    kind: Option<String>,
    layer: String,
    x: f64,
    y: f64,
    s: String,
}

/// `layerTexts(text, layer)`: TEXT / MTEXT of a layer (ASCII DXF, the writer's own text), in file order.
pub fn layer_texts(text: &str, layer: &str) -> Vec<DxfText> {
    let lines = split_lines(text);
    let mut out: Vec<Cur> = Vec::new();
    let mut cur: Option<Cur> = None;
    let mut i = 0;
    while i + 1 < lines.len() {
        let c = parse_int10(lines.get(i).copied().unwrap_or(""));
        let v = js::trim(lines.get(i + 1).copied().unwrap_or(""));
        if !c.is_finite() {
            break;
        }
        if c == 0.0 {
            if let Some(k) = cur.take() {
                if k.kind.is_some() {
                    out.push(k);
                }
            }
            cur = Some(Cur {
                kind: if v == "TEXT" || v == "MTEXT" { Some(v.to_string()) } else { None },
                layer: String::new(),
                x: 0.0,
                y: 0.0,
                s: String::new(),
            });
            i += 2;
            continue;
        }
        if let Some(k) = cur.as_mut() {
            if k.kind.is_some() {
                match c as i64 {
                    8 => k.layer = js::upper(v),
                    10 => k.x = js::str_num(v),
                    20 => k.y = js::str_num(v),
                    1 => k.s = v.to_string(),
                    _ => {}
                }
            }
        }
        i += 2;
    }
    if let Some(k) = cur {
        if k.kind.is_some() {
            out.push(k);
        }
    }
    out.into_iter()
        .filter(|e| e.layer == layer)
        .map(|e| DxfText { kind: e.kind.unwrap_or_default(), layer: e.layer, x: e.x, y: e.y, s: e.s })
        .collect()
}

// ---------------------------------------------------------------- sheets from a DXF, programs, G-code

use crate::cam::{new_op, new_setup};
use crate::cam_posts_builtin::builtin_post;
use crate::cam_program::{GenOpts, Program, generate_program};
use crate::cam_tools::new_tool;
use crate::nest::read_outlines;
use std::rc::Rc;

fn within(b: &Box2, x: f64, y: f64) -> bool {
    x >= b.x0 - 1e-6 && x <= b.x1 + 1e-6 && y >= b.y0 - 1e-6 && y <= b.y1 + 1e-6
}

/// `$MEASUREMENT\s*\r?\n\s*70\s*\r?\n\s*(\d)` → the digit.
fn measurement(text: &str) -> Option<char> {
    let mut from = 0;
    while let Some(off) = text[from..].find("$MEASUREMENT") {
        let start = from + off + "$MEASUREMENT".len();
        let rest = &text[start..];
        let ws1: usize = rest.len() - rest.trim_start_matches(|c: char| c.is_whitespace()).len();
        if rest[..ws1].contains('\n') {
            if let Some(after70) = rest[ws1..].strip_prefix("70") {
                let ws2 = after70.len() - after70.trim_start_matches(|c: char| c.is_whitespace()).len();
                if after70[..ws2].contains('\n') {
                    if let Some(d) = after70[ws2..].chars().next().filter(char::is_ascii_digit) {
                        return Some(d);
                    }
                }
            }
        }
        from = start;
    }
    None
}

fn scale_of(units: &str) -> f64 {
    match units {
        "mm" | "" => 1.0,
        "cm" => 10.0,
        "m" => 1000.0,
        "in" => 25.4,
        _ => 1.0,
    }
}

/// What `sheetsFromDxf` answers: `sheets` = `[{index, w, h, parts: [{id, label, loops, holes}]}]`, `units`, `notes` = `[{code, n?}]`.
#[derive(Clone, Debug)]
pub struct Sheets {
    pub sheets: Vec<Value>,
    pub units: String,
    pub notes: Vec<Value>,
}

fn note(code: &str) -> Value {
    jv::obj(vec![("code", code.into())])
}

/// `sheetsFromDxf(text, {scale})`: one entry per rectangle on SHEET (top to bottom), the parts of PARTS whose middle lies inside
/// it, coordinates moved so the sheet's lower left corner is (0, 0) and converted to mm.
pub fn sheets_from_dxf(text: &str, scale: Option<f64>) -> Sheets {
    let mut notes: Vec<Value> = Vec::new();
    let sh = read_outlines(text, &["PARTS", "LABELS", "REMNANTS"]);
    let pt = read_outlines(text, &["SHEET", "LABELS", "REMNANTS"]);
    let units = if !sh.units.is_empty() {
        sh.units.clone()
    } else if !pt.units.is_empty() {
        pt.units.clone()
    } else {
        match measurement(text) {
            Some('0') => "in".to_string(),
            Some(_) => "mm".to_string(),
            None => String::new(),
        }
    };
    let k = scale.unwrap_or_else(|| scale_of(&units));
    if units.is_empty() {
        notes.push(note("units_none"));
    }
    if sh.notes.iter().chain(pt.notes.iter()).any(|n| n.starts_with("open:")) {
        notes.push(note("open_loops"));
    }
    if sh.parts.is_empty() {
        notes.push(note("no_sheets"));
        return Sheets { sheets: Vec::new(), units, notes };
    }
    let mut raw: Vec<(Vec<Vec<Value>>, Box2)> = sh.parts.iter().map(|p| (p.clone(), bbox_exact(&p[..1]))).collect();
    raw.sort_by(|a, b| b.1.y1.partial_cmp(&a.1.y1).unwrap_or(std::cmp::Ordering::Equal));
    let labels = layer_texts(text, "LABELS");
    struct S {
        w: f64,
        h: f64,
        box_: Box2,
        parts: Vec<(f64, Value)>,
    }
    let mut sheets: Vec<S> =
        raw.iter().map(|(_, b)| S { w: (b.x1 - b.x0) * k, h: (b.y1 - b.y0) * k, box_: *b, parts: Vec::new() }).collect();
    let mut unplaced = 0usize;
    for p in &pt.parts {
        let outer = &p[0];
        let b = bbox_exact(std::slice::from_ref(outer));
        let (cx, cy) = ((b.x0 + b.x1) / 2.0, (b.y0 + b.y1) / 2.0);
        let Some(s) = sheets.iter_mut().find(|q| within(&q.box_, cx, cy)) else {
            unplaced += 1;
            continue;
        };
        let bx = s.box_;
        let mv = |l: &Vec<Value>| -> Value {
            Value::Array(
                l.iter()
                    .map(|q| {
                        let mut o =
                            jv::obj(vec![("x", jv::num((nn(q.get("x")) - bx.x0) * k)), ("y", jv::num((nn(q.get("y")) - bx.y0) * k))]);
                        if jv::truthy(q.get("b")) {
                            jv::set(&mut o, "b", q["b"].clone());
                        }
                        o
                    })
                    .collect(),
            )
        };
        let lab_i = labels.iter().position(|t| within(&b, t.x, t.y));
        let lab = lab_i.map(|i| labels[i].s.clone()).unwrap_or_default();
        s.parts.push((
            lab_i.map_or(f64::INFINITY, |i| i as f64),
            jv::obj(vec![
                ("id", lab.clone().into()),
                ("label", lab.into()),
                ("loops", Value::Array(vec![mv(outer)])),
                ("holes", Value::Array(p[1..].iter().map(mv).collect())),
            ]),
        ));
    }
    if unplaced > 0 {
        notes.push(jv::obj(vec![("code", "unplaced_part".into()), ("n", jv::unum(unplaced))]));
    }
    for s in sheets.iter_mut() {
        s.parts.sort_by(
            |a, b| if a.0 == b.0 { std::cmp::Ordering::Equal } else { a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal) },
        );
    }
    if !sheets.iter().any(|s| !s.parts.is_empty()) {
        notes.push(note("no_parts"));
    }
    let sheets = sheets
        .into_iter()
        .enumerate()
        .map(|(index, s)| {
            jv::obj(vec![
                ("index", jv::unum(index)),
                ("w", jv::num(s.w)),
                ("h", jv::num(s.h)),
                ("parts", Value::Array(s.parts.into_iter().map(|p| p.1).collect())),
            ])
        })
        .collect();
    Sheets { sheets, units, notes }
}

fn ccw(prims: Vec<Value>) -> Vec<Value> {
    if o::loop_area(&prims) >= 0.0 { prims } else { o::reverse_loop(&prims) }
}

/// One sheet's program.
pub struct SheetProgram {
    pub sheet: usize,
    pub program: Program,
    /// the setup the program is posted with (`program` number counting up)
    pub setup: Value,
    pub post: String,
    pub info: Value,
}

/// What `sheetPrograms` answers: the programs, the notes and the parsed post.
pub struct SheetPrograms {
    pub programs: Vec<SheetProgram>,
    pub notes: Vec<Value>,
    pub def: Value,
}

fn opt_n(o: &Value, k: &str, d: f64) -> f64 {
    match o.get(k) {
        None | Some(Value::Null) => d,
        Some(_) => nn(o.get(k)),
    }
}

/// `sheetPrograms(sheets, opts)`: one CAM program per sheet, every cut the shared contour operation over a stand-in solid.
/// The errors are the JS's own words: `thickness`, `post`.
pub fn sheet_programs(sheets: &[Value], opts: &Value) -> Result<SheetPrograms, String> {
    let thickness = nn(opts.get("thickness"));
    if !(thickness > 0.0) {
        return Err("thickness".to_string());
    }
    let mut notes: Vec<Value> = Vec::new();
    let own = opts.get("tool").filter(|t| jv::truthy(t.get("id")));
    let tool = match own {
        Some(t) => t.clone(),
        None => {
            let mut props = jv::obj(vec![
                ("id", "sheet-tool".into()),
                ("number", jv::num(1.0)),
                ("d", jv::num(6.0)),
                ("flutes", jv::num(2.0)),
                ("fluteLen", jv::num(js::max(20.0, thickness + 5.0))),
            ]);
            if let Some(Value::Object(m)) = opts.get("tool") {
                for (k, v) in m {
                    jv::set(&mut props, k, v.clone());
                }
            }
            new_tool("flat", Some(&props))
        }
    };
    let post = match opts.get("post") {
        Some(v) if jv::truthy(Some(v)) => js::str_of(Some(v)),
        _ => "grbl".to_string(),
    };
    let mut setup = new_setup();
    let or = |k: &str, d: Value| match opts.get(k) {
        Some(v) if jv::truthy(Some(v)) => v.clone(),
        _ => d,
    };
    jv::set(&mut setup, "material", or("material", "wood".into()));
    jv::set(&mut setup, "program", or("program", jv::num(1001.0)));
    jv::set(&mut setup, "coolant", or("coolant", "off".into()));
    jv::set(&mut setup, "origin", if jv::s(opts, "origin") == "stock-bottom-min" { "stock-bottom-min" } else { "stock-top-min" }.into());
    let max_rpm = match opts.get("machine").and_then(|m| m.get("maxRpm")) {
        Some(v) if jv::truthy(Some(v)) => v.clone(),
        _ => jv::num(24000.0),
    };
    jv::set(
        &mut setup,
        "machine",
        jv::obj(vec![("post", post.clone().into()), ("maxRpm", max_rpm), ("rapid", jv::num(8000.0)), ("toolChange", jv::num(15.0))]),
    );
    let tool_d = nn(tool.get("d"));
    let stepdown = opt_n(opts, "stepdown", js::max(2.0, js::min(thickness, tool_d)));
    let breakthrough = opt_n(opts, "breakthrough", 1.0);
    let base = jv::obj(vec![
        ("stepdown", jv::num(stepdown)),
        ("tabs", jv::num(opt_n(opts, "tabs", 0.0))),
        ("tabWidth", jv::num(opt_n(opts, "tabWidth", 6.0))),
        ("tabHeight", jv::num(opt_n(opts, "tabHeight", 2.0))),
        ("lead", jv::num(opt_n(opts, "lead", 0.5))),
        ("breakthrough", jv::num(breakthrough)),
        ("leave", jv::num(opt_n(opts, "leave", 0.0))),
        ("climb", Value::Bool(true)),
        ("holes", Value::Bool(false)),
    ]);
    let posts: Vec<Value> = jv::arr(opts.get("posts")).to_vec();
    let text_of = |id: &str| -> Option<String> {
        if let Some(c) = id.strip_prefix("custom:") {
            posts.iter().find(|p| js::str_of(p.get("id")) == c).map(|p| js::str_of(p.get("text")))
        } else {
            builtin_post(id).map(str::to_string)
        }
    };
    let post_text = text_of(&post).filter(|s| !s.is_empty()).ok_or_else(|| "post".to_string())?;
    let def = crate::cam_postdef::parse_post(&post_text).map_err(|e| e.message)?;
    let mut out: Vec<SheetProgram> = Vec::new();
    let mut n = 0usize;
    for s in sheets {
        let parts = jv::arr(s.get("parts"));
        if parts.is_empty() {
            continue;
        }
        let mut faces: Vec<Vec<Vec<Value>>> = Vec::new();
        let mut ops: Vec<Value> = Vec::new();
        let mut add =
            |loops: Vec<Vec<Value>>, side: &str, bottom_full: bool, name: String, faces: &mut Vec<Vec<Vec<Value>>>| -> Result<(), String> {
                faces.push(loops);
                n += 1;
                let mut params = base.clone();
                jv::set(&mut params, "side", side.into());
                if bottom_full {
                    jv::set(&mut params, "bottom", jv::num(-thickness - breakthrough));
                }
                let props = jv::obj(vec![
                    ("id", format!("op{n}").into()),
                    ("name", name.into()),
                    ("tool", tool.get("id").cloned().unwrap_or(Value::Null)),
                    ("geo", jv::obj(vec![("faces", Value::Array(vec![jv::obj(vec![("i", jv::unum(faces.len() - 1))])]))])),
                    ("params", params),
                ]);
                ops.push(new_op("contour", Some(&props))?);
                Ok(())
            };
        let to_loop = |v: &Value| -> Vec<Value> { jv::arr(Some(v)).to_vec() };
        let label_of = |p: &Value| if jv::truthy(p.get("label")) { js::str_of(p.get("label")) } else { "Part".to_string() };
        for p in parts {
            for (i, hl) in jv::arr(p.get("holes")).iter().enumerate() {
                add(vec![ccw(loop_to_prims(&to_loop(hl)))], "inside", true, format!("{} hole {}", label_of(p), i + 1), &mut faces)?;
            }
        }
        for p in parts {
            let outer = jv::arr(p.get("loops")).first().map(to_loop).unwrap_or_default();
            add(o::orient_region(&[ccw(loop_to_prims(&outer))]), "outside", false, label_of(p), &mut faces)?;
        }
        let (w, h) = (nn(s.get("w")), nn(s.get("h")));
        let model = Rc::new(crate::cam_model::Model::stand_in(w, h, thickness, faces));
        let study = jv::obj(vec![
            ("setup", setup.clone()),
            ("tools", Value::Array(vec![tool.clone()])),
            ("ops", Value::Array(ops)),
            ("posts", Value::Array(posts.clone())),
        ]);
        let prog = generate_program(&study, &Value::Null, &GenOpts { model: Some(model), ..GenOpts::default() })?;
        let bad: Vec<&Value> = prog.paths.iter().filter(|x| jv::truthy(x.get("error")) || jv::arr(x.get("moves")).is_empty()).collect();
        let sheet_no = nn(s.get("index")) + 1.0;
        if let Some(b0) = bad.first() {
            let why = if jv::truthy(b0.get("error")) {
                js::str_of(b0.get("error"))
            } else {
                jv::arr(b0.get("warnings")).first().map(|w| js::str_of(Some(w))).unwrap_or_default()
            };
            notes.push(jv::obj(vec![
                ("code", "part_not_cut".into()),
                ("sheet", jv::num(sheet_no)),
                ("n", jv::unum(bad.len())),
                ("why", why.into()),
            ]));
        }
        let big = prog.paths.iter().any(|x| {
            jv::arr(x.get("warnings")).iter().any(|w| {
                let l = js::str_of(Some(w)).to_lowercase();
                l.contains("fit") || l.contains("big") || l.contains("large")
            })
        });
        if big {
            notes.push(jv::obj(vec![("code", "tool_too_big".into()), ("sheet", jv::num(sheet_no))]));
        }
        let holes: f64 = parts.iter().map(|p| jv::arr(p.get("holes")).len() as f64).sum();
        let info = jv::obj(vec![("parts", jv::unum(parts.len())), ("holes", jv::num(holes)), ("w", jv::num(w)), ("h", jv::num(h))]);
        let mut sheet_setup = setup.clone();
        jv::set(&mut sheet_setup, "program", jv::num(nn(setup.get("program")) + out.len() as f64));
        out.push(SheetProgram { sheet: sheet_no as usize, program: prog, setup: sheet_setup, post: post.clone(), info });
    }
    Ok(SheetPrograms { programs: out, notes, def })
}

/// One G-code file of `sheetsGcode`.
pub struct SheetFile {
    pub sheet: usize,
    pub name: String,
    pub text: String,
    pub ext: String,
    pub info: Value,
}

/// `sheetsGcode(text, opts)`: the whole way, one file per sheet → `(files, notes)`.
pub fn sheets_gcode(text: &str, opts: &Value) -> Result<(Vec<SheetFile>, Vec<Value>), String> {
    let r = sheets_from_dxf(text, opts.get("scale").and_then(|v| jv::as_num(Some(v))));
    if r.sheets.is_empty() {
        return Ok((Vec::new(), r.notes));
    }
    let sp = sheet_programs(&r.sheets, opts)?;
    let name = if jv::truthy(opts.get("name")) { js::str_of(opts.get("name")) } else { "Sheet".to_string() };
    let mut files = Vec::new();
    for p in &sp.programs {
        let pv = jv::obj(vec![
            ("model", jv::obj(vec![("stock", p.program.stock.to_value())])),
            ("paths", Value::Array(p.program.paths.clone())),
            ("setup", p.setup.clone()),
            ("tools", Value::Array(p.program.tools.clone())),
        ]);
        let ro = jv::obj(vec![("name", format!("{name} {}", p.sheet).into())]);
        let o = crate::cam_postdef::render_post(&sp.def, &pv, Some(&ro))?;
        files.push(SheetFile {
            sheet: p.sheet,
            name: format!("{name}-{:02}", p.sheet),
            text: js::str_of(o.get("text")),
            ext: js::str_of(o.get("ext")),
            info: p.info.clone(),
        });
    }
    let mut notes = r.notes;
    notes.extend(sp.notes);
    Ok((files, notes))
}
