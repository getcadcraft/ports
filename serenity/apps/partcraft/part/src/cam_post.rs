//! cam-post.js (0.17.0): G-code from a PartCraft program (DOM-free): [`post`], [`post_sides`], [`resolve_post`], the plain
//! exports [`toolpath_csv`] and [`toolpath_json`], and the older code the built-in posts were written from, [`post_legacy`]
//! (kept as the reference their texts are compared with, byte for byte). A program is the JSON `generateProgram` gives.

use crate::cam::origin_label;
use crate::cam_cycle::expand_cycle;
use crate::cam_fmt::{num, q, safe_comment};
use crate::cam_paths::segments;
use crate::cam_postdef::{parse_post, render_post};
use crate::cam_posts_builtin::builtin_post;
use crate::cam_tools::describe_tool;
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use serde_json::Value;

/// `EXT[kind]`: the file extension of a built-in post.
pub fn ext_of(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "fanuc" | "grbl" | "fanuc-lathe" => "nc",
        "heidenhain" => "h",
        "linuxcnc" | "linuxcnc-lathe" => "ngc",
        _ => return None,
    })
}

fn unknown_post() -> String {
    t("xch.cam.unknown_post", &[])
}

/// `resolvePost(kind, posts)`: a post key to its parsed definition: a built-in, or `custom:<id>` from the study's own `posts`
/// `[{id, text}]`. Err is the message the JS throws.
pub fn resolve_post(kind: &str, posts: &[Value]) -> Result<Value, String> {
    let custom;
    let text: &str = match builtin_post(kind) {
        Some(t) => t,
        None => {
            let found = if kind.starts_with("custom:") {
                posts.iter().find(|p| format!("custom:{}", js::str_of(p.get("id"))) == kind)
            } else {
                None
            };
            match found {
                Some(p) => {
                    custom = js::str_of(p.get("text"));
                    &custom
                }
                None => return Err(unknown_post()),
            }
        }
    };
    parse_post(text).map_err(|e| e.message)
}

fn opt_str<'a>(opts: Option<&'a Value>, k: &str, default: &'a str) -> String {
    match opts.and_then(|o| o.get(k)) {
        None => default.to_string(),
        Some(v) => js::string_of(Some(v)),
    }
}

/// `post(program, {post, posts, name, note})` → `{text, ext, post}`; `post` is a built-in (`grbl` when not given) or
/// `custom:<id>` in `posts`.
pub fn post(program: &Value, opts: Option<&Value>) -> Result<Value, String> {
    let kind = opt_str(opts, "post", "grbl");
    let posts: Vec<Value> = match opts.and_then(|o| o.get("posts")) {
        Some(Value::Array(a)) => a.clone(),
        _ => vec![],
    };
    let def = resolve_post(&kind, &posts)?;
    let name = match opts.and_then(|o| o.get("name")) {
        None => Value::String("Part".into()),
        Some(v) => v.clone(),
    };
    let mut o = jv::obj(vec![("name", name)]);
    jv::set(&mut o, "note", opts.and_then(|x| x.get("note")).cloned().unwrap_or(Value::Null));
    render_post(&def, program, Some(&o))
}

/// `postSides(program, opts)`: a two-sided job posted once for each side → `[{side, suffix, text, ext, post}]`; side B's file
/// starts with the program stop and a comment line saying how to turn the stock over. No `setup.sides`: one file.
pub fn post_sides(program: &Value, opts: Option<&Value>) -> Result<Vec<Value>, String> {
    let sd = program.get("setup").and_then(|s| s.get("sides")).filter(|v| jv::truthy(Some(v)));
    let Some(sd) = sd else {
        let r = post(program, opts)?;
        let mut o = jv::obj(vec![("side", "a".into()), ("suffix", "".into())]);
        if let Value::Object(m) = &r {
            for (k, v) in m {
                jv::set(&mut o, k, v.clone());
            }
        }
        return Ok(vec![o]);
    };
    let mut out = Vec::new();
    for side in ["a", "b"] {
        let mut sub = program.clone();
        let paths: Vec<Value> = jv::arr(program.get("paths"))
            .iter()
            .filter(|p| (p.get("op").and_then(|o| o.get("side")).and_then(Value::as_str) == Some("b")) == (side == "b"))
            .cloned()
            .collect();
        jv::set(&mut sub, "paths", Value::Array(paths));
        let r = post(&sub, opts)?;
        let mut text = js::str_of(r.get("text"));
        if side == "b" {
            let hh = jv::s(&r, "ext") == "h";
            let axis = js::upper(&js::str_of(sd.get("about")));
            let words: String = t("mfg.sides.turn_comment", &[("axis", F::S(axis))])
                .chars()
                .flat_map(|c| {
                    // .replace(/[^\x20-\x7e]/g, '?'): one ? for each UTF-16 unit
                    if ('\u{20}'..='\u{7e}').contains(&c) { vec![c] } else { vec!['?'; c.len_utf16()] }
                })
                .map(|c| if c == '(' || c == ')' { ' ' } else { c })
                .collect();
            let head =
                [if hh { format!("; {words}") } else { format!("({words})") }, if hh { "STOP".to_string() } else { "M0".to_string() }];
            let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
            let first = lines.first().cloned().unwrap_or_default();
            let opening = first.starts_with('%')
                || first.starts_with("BEGIN PGM")
                || (first.starts_with('O') && first[1..].starts_with(|c: char| c.is_ascii_digit()));
            let at = usize::from(opening);
            for (k, h) in head.into_iter().enumerate() {
                lines.insert(at + k, h);
            }
            text = lines.join("\n");
        }
        let mut o = jv::obj(vec![("side", side.into()), ("suffix", format!("-side-{side}").into())]);
        if let Value::Object(m) = &r {
            for (k, v) in m {
                jv::set(&mut o, k, v.clone());
            }
        }
        jv::set(&mut o, "text", text.into());
        out.push(o);
    }
    Ok(out)
}

fn f6(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(x) => js::num_str(js::fixed_num(jv::as_num(Some(x)).unwrap_or(f64::NAN), 6)),
    }
}

/// `toolpathCsv(program)`: every segment as CSV: op, kind, start, end, arc centre and sweep, feed (mm, mm/min).
pub fn toolpath_csv(program: &Value) -> Result<String, String> {
    let mut rows = vec!["op,kind,x0,y0,z0,x1,y1,z1,cx,cy,sweep_deg,feed".to_string()];
    let segs = segments(jv::arr(program.get("paths")), None).map_err(|e| format!("{e:?}"))?;
    for s in &segs {
        let pt = |k: &str| -> Vec<String> {
            let a = jv::arr(s.get(k));
            (0..3).map(|i| f6(a.get(i))).collect()
        };
        let c = jv::arr(s.get("c"));
        let mut cells: Vec<String> = vec![js::str_of(s.get("op")), js::str_of(s.get("k"))];
        cells.extend(pt("a"));
        cells.extend(pt("b"));
        let has_c = jv::truthy(s.get("c"));
        cells.push(if has_c { f6(c.first()) } else { String::new() });
        cells.push(if has_c { f6(c.get(1)) } else { String::new() });
        cells.push(match s.get("sw") {
            Some(v) => f6(Some(&jv::num(jv::as_num(Some(v)).unwrap_or(f64::NAN) * 180.0 / std::f64::consts::PI))),
            None => String::new(),
        });
        cells.push(f6(s.get("f")));
        rows.push(cells.join(","));
    }
    Ok(rows.join("\n") + "\n")
}

/// `toolpathJson(program)`: the program as JSON text: setup, tools, and each operation's moves (canned cycles kept as cycles).
pub fn toolpath_json(program: &Value) -> String {
    let ops: Vec<Value> = jv::arr(program.get("paths"))
        .iter()
        .filter(|p| jv::s(p, "kind") != "manual")
        .map(|p| {
            let op = p.get("op").cloned().unwrap_or(Value::Null);
            let mut o = jv::obj(vec![
                ("id", op.get("id").cloned().unwrap_or(Value::Null)),
                ("name", op.get("name").cloned().unwrap_or(Value::Null)),
                ("type", op.get("type").cloned().unwrap_or(Value::Null)),
                ("tool", p.get("tool").filter(|v| jv::truthy(Some(v))).and_then(|t| t.get("id").cloned()).unwrap_or(Value::Null)),
                ("rpm", p.get("speeds").filter(|v| jv::truthy(Some(v))).and_then(|s| s.get("rpm").cloned()).unwrap_or(Value::Null)),
                ("error", p.get("error").filter(|v| jv::truthy(Some(v))).cloned().unwrap_or(Value::Null)),
            ]);
            if let Some(pl) = p.get("place").filter(|v| jv::truthy(Some(v))) {
                jv::set(&mut o, "place", pl.get("n").cloned().unwrap_or(Value::Null));
            }
            jv::set(&mut o, "moves", p.get("moves").cloned().unwrap_or(Value::Null));
            o
        })
        .collect();
    let v = jv::obj(vec![
        ("format", "partcraft-toolpath".into()),
        ("version", jv::num(1.0)),
        ("units", "mm".into()),
        ("setup", program.get("setup").cloned().unwrap_or(Value::Null)),
        ("stock", program.get("model").and_then(|m| m.get("stock")).cloned().unwrap_or(Value::Null)),
        ("tools", program.get("tools").cloned().unwrap_or(Value::Null)),
        ("ops", Value::Array(ops)),
    ]);
    jv::stringify(&v)
}

struct Legacy {
    out: Vec<String>,
    n: i64,
    fanuc: bool,
    grbl: bool,
    lcnc: bool,
    g: Option<f64>,
    x: Option<f64>,
    y: Option<f64>,
    z: Option<f64>,
    f: Option<f64>,
    cool: bool,
    h: Option<f64>,
}
impl Legacy {
    fn line(&mut self, s: &str) {
        if self.fanuc {
            self.n += 10;
            self.out.push(format!("N{} {s}", self.n));
        } else {
            self.out.push(s.to_string());
        }
    }
    fn comment(&mut self, s: &str) {
        self.out.push(format!("({})", safe_comment(s)));
    }
    fn fm(&self, v: f64) -> String {
        num(v, self.fanuc)
    }
    fn axes(&self, p: [f64; 3], force: bool) -> String {
        let mut w = String::new();
        for (k, cur) in [self.x, self.y, self.z].into_iter().enumerate() {
            if force || cur.is_none() || q(p[k]) != q(cur.unwrap_or(0.0)) {
                w.push_str(&format!(" {}{}", ["X", "Y", "Z"][k], self.fm(p[k])));
            }
        }
        w
    }
    fn set(&mut self, p: [f64; 3]) {
        self.x = Some(p[0]);
        self.y = Some(p[1]);
        self.z = Some(p[2]);
    }
    fn mv(&mut self, m: &Value) {
        let p = pt3(m.get("p"));
        match jv::s(m, "k") {
            "rapid" => {
                let w = self.axes(p, false);
                if w.is_empty() {
                    return;
                }
                let s = format!("{}{w}", if self.g == Some(0.0) { "" } else { "G0" });
                self.line(s.trim());
                self.g = Some(0.0);
                self.set(p);
            }
            "feed" => {
                let w = self.axes(p, false);
                if w.is_empty() {
                    return;
                }
                let f = jv::n(m, "f");
                let fw = if Some(q(f)) != self.f { format!(" F{}", self.fm(f)) } else { String::new() };
                let s = format!("{}{w}{fw}", if self.g == Some(1.0) { "" } else { "G1" });
                self.line(s.trim());
                self.g = Some(1.0);
                self.f = Some(q(f));
                self.set(p);
            }
            "arc" => {
                let g = if jv::n(m, "sw") < 0.0 { 2.0 } else { 3.0 };
                let mut w = format!(" X{} Y{}", self.fm(p[0]), self.fm(p[1]));
                if self.z.is_none() || q(p[2]) != q(self.z.unwrap_or(0.0)) {
                    w.push_str(&format!(" Z{}", self.fm(p[2])));
                }
                let c = jv::arr(m.get("c"));
                let cx = c.first().and_then(|v| jv::as_num(Some(v))).unwrap_or(f64::NAN);
                let cy = c.get(1).and_then(|v| jv::as_num(Some(v))).unwrap_or(f64::NAN);
                let (i, j) = (q(cx - q(self.x.unwrap_or(0.0))), q(cy - q(self.y.unwrap_or(0.0))));
                let f = jv::n(m, "f");
                let fw = if Some(q(f)) != self.f { format!(" F{}", self.fm(f)) } else { String::new() };
                let s = format!("G{}{w} I{} J{}{fw}", js::num_str(g), self.fm(i), self.fm(j));
                self.line(&s);
                self.g = Some(g);
                self.f = Some(q(f));
                self.set(p);
            }
            _ => {}
        }
    }
}

fn pt3(v: Option<&Value>) -> [f64; 3] {
    let a = jv::arr(v);
    let g = |i: usize| a.get(i).and_then(|x| jv::as_num(Some(x))).unwrap_or(f64::NAN);
    [g(0), g(1), g(2)]
}

fn tool_text(tool: &Value) -> String {
    // describeTool(t).replace('⌀', 'D'): the first one only
    describe_tool(tool).replacen('⌀', "D", 1)
}

/// `postLegacy(program, {post, name})` → `{text, ext, post}`: the three posts as code (fanuc, grbl, linuxcnc), the reference the
/// text posts of cam-posts-builtin.js are tested against. Err: an unknown post.
pub fn post_legacy(program: &Value, kind: Option<&str>, name: Option<&str>) -> Result<Value, String> {
    let kind = kind.unwrap_or("grbl");
    let name = name.unwrap_or("Part");
    let (fanuc, grbl, lcnc) = (kind == "fanuc", kind == "grbl", kind == "linuxcnc");
    if !fanuc && !grbl && !lcnc {
        return Err(unknown_post());
    }
    let setup = program.get("setup").cloned().unwrap_or(Value::Null);
    let mut w = Legacy { out: vec![], n: 0, fanuc, grbl, lcnc, g: None, x: None, y: None, z: None, f: None, cool: false, h: None };
    let paths: Vec<Value> = jv::arr(program.get("paths"))
        .iter()
        .filter(|p| jv::truthy(p.get("moves")) && !jv::arr(p.get("moves")).is_empty())
        .cloned()
        .collect();
    if fanuc || lcnc {
        w.out.push("%".into());
    }
    if fanuc {
        let prog = js::string_of(setup.get("program"));
        let padded = if js::len16(&prog) < 4 { format!("{}{prog}", "0".repeat(4 - js::len16(&prog))) } else { prog };
        w.out.push(format!("O{padded} ({})", js::slice16(&js::upper(&safe_comment(name)), 30)));
    }
    w.comment("Generated by PartCraft, lab build - verify before running");
    w.comment(&format!("Program {}: {name}", js::string_of(setup.get("program"))));
    let st = program.get("model").and_then(|m| m.get("stock")).cloned().unwrap_or(Value::Null);
    let (smin, smax) = (pt3(st.get("min")), pt3(st.get("max")));
    let cn = |v: f64| num(v, false);
    if jv::s(&st, "kind") == "cylinder" {
        w.comment(&format!("Stock: cylinder D{} x {} mm", cn(2.0 * jv::n(&st, "r")), cn(smax[2] - smin[2])));
    } else {
        w.comment(&format!("Stock: box {} x {} x {} mm", cn(smax[0] - smin[0]), cn(smax[1] - smin[1]), cn(smax[2] - smin[2])));
    }
    w.comment(&format!(
        "Stock min X{} Y{} Z{} max X{} Y{} Z{}",
        cn(smin[0]),
        cn(smin[1]),
        cn(smin[2]),
        cn(smax[0]),
        cn(smax[1]),
        cn(smax[2])
    ));
    let origin = js::str_of(setup.get("origin"));
    w.comment(&format!("Work offset G54: {}; tool axis {}", origin_label(&origin), js::string_of(setup.get("axis"))));
    let mut used: Vec<Value> = Vec::new();
    for p in &paths {
        if let Some(tl) = p.get("tool").filter(|v| jv::truthy(Some(v))) {
            if !used.iter().any(|u| jv::strict_eq(u.get("id"), tl.get("id"))) {
                used.push(tl.clone());
            }
        }
    }
    for tl in &used {
        let fl = num(jv::n(tl, "fluteLen"), false);
        w.comment(&format!(
            "T{} {} flutes {} flute length {fl}",
            js::string_of(tl.get("number")),
            tool_text(tl),
            js::string_of(tl.get("flutes"))
        ));
    }
    w.comment("Units mm");
    w.line(if fanuc {
        "G90 G94 G17 G21 G40 G49 G80"
    } else if lcnc {
        "G17 G21 G90 G94 G40 G49 G80"
    } else {
        "G17 G21 G90 G94"
    });
    if fanuc {
        w.line("G28 G91 Z0.");
        w.line("G90");
    }
    if lcnc {
        w.line("G53 G0 Z0");
    }
    w.line("G54");
    let cool_on = match js::str_of(setup.get("coolant")).as_str() {
        "mist" => Some("M7"),
        "flood" => Some("M8"),
        _ => None,
    };
    let mut tool: Option<Value> = None;
    let mut rpm: Option<Value> = None;
    for p in &paths {
        let op = p.get("op").cloned().unwrap_or(Value::Null);
        let ty = js::str_of(op.get("type"));
        w.comment(&format!("{}{}", js::str_of(op.get("name")), if ty.is_empty() { String::new() } else { format!(" - {ty}") }));
        let moves = jv::arr(p.get("moves"));
        let first = moves.first().cloned().unwrap_or(Value::Null);
        let Some(ptool) = p.get("tool").filter(|v| jv::truthy(Some(v))).cloned() else {
            return Err("Cannot read properties of null (reading 'id')".to_string());
        };
        if !tool.as_ref().is_some_and(|t0| jv::strict_eq(t0.get("id"), ptool.get("id"))) {
            if tool.is_some() {
                if w.cool {
                    w.line("M9");
                }
                w.cool = false;
                w.line("M5");
            }
            let change = tool.is_some();
            tool = Some(ptool.clone());
            rpm = None;
            let tn = js::string_of(ptool.get("number"));
            if grbl {
                w.comment(&format!("Tool change: T{tn} {}", tool_text(&ptool)));
                if change {
                    w.line("M0");
                }
                w.line(&format!("T{tn}"));
            } else {
                w.line(&format!("T{tn} M6"));
            }
        }
        let speeds_rpm = p.get("speeds").and_then(|s| s.get("rpm")).cloned();
        if !jv::strict_eq(speeds_rpm.as_ref(), rpm.as_ref()) {
            rpm = speeds_rpm.clone();
            w.line(&format!("S{} M3", js::string_of(rpm.as_ref())));
        }
        let fp = pt3(first.get("p"));
        let tnum = ptool.get("number").and_then(|v| jv::as_num(Some(v)));
        if fanuc || lcnc {
            if w.h != tnum || tnum.is_none() {
                let s = format!("G0 G43 Z{} H{}", w.fm(fp[2]), js::string_of(ptool.get("number")));
                w.line(&s);
                w.h = tnum;
                w.g = Some(0.0);
                w.z = Some(fp[2]);
            } else {
                let m = jv::obj(vec![("k", "rapid".into()), ("p", jv::pt3([w.x.unwrap_or(fp[0]), w.y.unwrap_or(fp[1]), fp[2]]))]);
                w.mv(&m);
            }
        } else if w.z.is_none() || q(w.z.unwrap_or(0.0)) != q(fp[2]) {
            let s = format!("G0 Z{}", w.fm(fp[2]));
            w.line(&s);
            w.g = Some(0.0);
            w.z = Some(fp[2]);
        }
        let m = jv::obj(vec![("k", "rapid".into()), ("p", jv::pt3(fp))]);
        w.mv(&m);
        if let Some(c) = cool_on {
            if !w.cool {
                w.line(c);
                w.cool = true;
            }
        }
        for m in moves.iter().skip(1) {
            if jv::s(m, "k") != "cycle" {
                w.mv(m);
                continue;
            }
            if grbl {
                for e in expand_cycle(m) {
                    w.mv(&e);
                }
                continue;
            }
            let mk = jv::s(m, "kind");
            let code = if mk == "drill" {
                "G81"
            } else if mk == "peck" {
                "G83"
            } else {
                "G73"
            };
            let mut ret: Option<&str> = None;
            let holes = jv::arr(m.get("holes"));
            for (k, hl) in holes.iter().enumerate() {
                let r = if jv::s(hl, "ret") == "r" { "G99" } else { "G98" };
                let rw = if ret != Some(r) { format!("{r} ") } else { String::new() };
                ret = Some(r);
                let at = pt3(hl.get("at"));
                if k == 0 {
                    let mut s = format!("{rw}{code} X{} Y{} Z{} R{}", w.fm(at[0]), w.fm(at[1]), w.fm(jv::n(hl, "z")), w.fm(jv::n(hl, "r")));
                    if code != "G81" {
                        s.push_str(&format!(" Q{}", w.fm(jv::n(hl, "q"))));
                    }
                    s.push_str(&format!(" F{}", w.fm(jv::n(m, "f"))));
                    w.line(&s);
                } else {
                    let prev = &holes[k - 1];
                    let mut s = format!("{rw}X{} Y{}", w.fm(at[0]), w.fm(at[1]));
                    if q(jv::n(hl, "z")) != q(jv::n(prev, "z")) {
                        s.push_str(&format!(" Z{}", w.fm(jv::n(hl, "z"))));
                    }
                    if q(jv::n(hl, "r")) != q(jv::n(prev, "r")) {
                        s.push_str(&format!(" R{}", w.fm(jv::n(hl, "r"))));
                    }
                    if code != "G81" && q(jv::n(hl, "q")) != q(jv::n(prev, "q")) {
                        s.push_str(&format!(" Q{}", w.fm(jv::n(hl, "q"))));
                    }
                    w.line(&s);
                }
            }
            w.line("G80");
            let last = holes.last().cloned().unwrap_or(Value::Null);
            let la = pt3(last.get("at"));
            w.g = None;
            w.f = Some(q(jv::n(m, "f")));
            let z = if jv::s(&last, "ret") == "r" { jv::n(&last, "r") } else { jv::n(m, "init") };
            w.set([la[0], la[1], z]);
        }
    }
    if w.cool {
        w.line("M9");
    }
    w.line("M5");
    if fanuc {
        w.line("G28 G91 Z0.");
        w.line("G90");
        w.line("M30");
        w.out.push("%".into());
    } else if lcnc {
        w.line("G53 G0 Z0");
        w.line("M2");
        w.out.push("%".into());
    } else {
        w.line("M30");
    }
    Ok(jv::obj(vec![("text", (w.out.join("\n") + "\n").into()), ("ext", ext_of(kind).unwrap_or("").into()), ("post", kind.into())]))
}
