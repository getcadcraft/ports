//! The 0.14.0 forward-port, slice T2: linetype files (lin-file.js) and what linetypes.js gained (dashes centred on each
//! run, the shapes and texts of complex linetypes).
//!
//! `tests/data/fp14_linetypes.json` is what the two 0.14.0 modules gave under node for the inputs these tests build
//! again, one key a case (numbers that are not finite written as JavaScript names them). The cases marked
//! "test-cadcraft.mjs" are the reference's own tests ("As AutoCAD draws them …" and "Linetype files (.lin), the ready
//! set and the Linetype manager engine"); the others were added to pin the edges of the file reader.

use cc_cad::Doc;
use cc_cad_geom::geom::Prim;
use cc_cad_geom::linetypes::{
    LtDef, LtItem, LtShape, Mark, MarkText, Span, SpanMark, clean_lt_shapes, dash_laid, dash_spans, lt_shape_strokes, point_on,
    shape_marks, shapes_of,
};
use cc_cad_geom::linfile::{LinFile, lt_usage, missing_shape_files, read_lin, ready_set, write_lin};
use serde_json::{Value, json};
use std::f64::consts::PI;

fn golden(key: &str) -> Value {
    let all: Value = serde_json::from_str(include_str!("data/fp14_linetypes.json")).expect("the fixture");
    all.get(key).cloned().unwrap_or_else(|| panic!("no case {key}"))
}

/// A number, or the name JavaScript (or this tree's own JSON form) gives one that is not finite.
fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => match s.as_str() {
            "Infinity" | "$Inf" => Some(f64::INFINITY),
            "-Infinity" | "$-Inf" => Some(f64::NEG_INFINITY),
            "NaN" | "$NaN" => Some(f64::NAN),
            _ => None,
        },
        _ => None,
    }
}

/// The same value: numbers to twelve digits, objects key by key (in any order), arrays item by item.
fn same(a: &Value, b: &Value) -> bool {
    if let (Some(x), Some(y)) = (number(a), number(b)) {
        return x == y || (x.is_nan() && y.is_nan()) || (x - y).abs() <= 1e-12 * x.abs().max(y.abs()).max(1.0);
    }
    match (a, b) {
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().all(|(k, p)| y.get(k).is_some_and(|q| same(p, q))),
        _ => a == b,
    }
}
#[track_caller]
fn check(got: Value, key: &str) {
    let want = golden(key);
    assert!(same(&got, &want), "{key}:\n got {got}\nwant {want}");
}

fn n(v: f64) -> Value {
    serde_json::Number::from_f64(v).map_or_else(
        || {
            json!(if v.is_nan() {
                "NaN"
            } else if v > 0.0 {
                "Infinity"
            } else {
                "-Infinity"
            })
        },
        Value::Number,
    )
}
fn defs(list: &[LtDef]) -> Value {
    Value::Array(list.iter().map(LtDef::to_value).collect())
}
fn file(f: &LinFile) -> Value {
    json!({
        "linetypes": defs(&f.linetypes),
        "errors": f.errors.iter().map(|e| json!({"line": e.line, "code": e.code.code(), "text": e.text})).collect::<Vec<_>>()
    })
}
fn spans(s: Option<Vec<Span>>) -> Value {
    s.map_or(Value::Null, |s| s.iter().map(|d| json!({"i": d.i, "f0": n(d.f0), "f1": n(d.f1)})).collect())
}
fn xs(ps: &[Prim]) -> Value {
    ps.iter().map(|q| json!([n(q.x1), n(q.x2)])).collect()
}
fn line(l: f64) -> Vec<Prim> {
    vec![Prim::l(0.0, 0.0, l, 0.0)]
}
fn shape(el: usize, x: f64, y: f64, s: f64, r: f64, item: LtItem) -> LtShape {
    LtShape { el, x, y, s, r, abs: false, up: false, item }
}
fn box_shape(file: &str) -> LtItem {
    LtItem::Shape { n: 132, file: file.into() }
}
fn text(t: &str, style: &str) -> LtItem {
    LtItem::Text { text: t.into(), style: style.into() }
}
/// The ready set with the two linetypes the reference's test adds: a shape at its own angle, and numbers only.
fn written() -> Vec<LtDef> {
    let mut list = ready_set(false);
    list.push(LtDef {
        name: "BX".into(),
        description: "box".into(),
        pattern: vec![1.0, -1.0],
        shapes: vec![LtShape { abs: true, ..shape(1, -0.5, 0.0, 0.25, PI / 2.0, box_shape("ltypeshp.shx")) }],
    });
    list.push(LtDef { name: "PLAIN".into(), description: String::new(), pattern: vec![0.5, -0.25, 0.0, -0.25], shapes: Vec::new() });
    list
}

// --------------------------------------------------------------------------------------------- linetype files (FP14.23)

/// test-cadcraft.mjs: "the ready set: 8 text linetypes, each with a gap" and "… in a metric drawing is ×25.4".
#[test]
fn the_ready_set_is_eight_text_linetypes() {
    let set = ready_set(false);
    assert_eq!(set.len(), 8);
    assert!(
        set.iter()
            .all(|l| l.pattern.iter().any(|v| *v < 0.0) && matches!(&l.shapes[0].item, LtItem::Text { text, .. } if !text.is_empty()))
    );
    check(defs(&set), "ready");
    let metric = ready_set(true);
    assert!((metric[1].pattern[0] - 15.24).abs() < 1e-9 && (metric[1].shapes[0].s - 2.54).abs() < 1e-9);
    check(defs(&metric), "readyMetric");
}

/// test-cadcraft.mjs: ".lin: written and read back, every linetype", "a shape item (name BOX, absolute angle, offset)
/// round trips", "write → read → write is the same text", "upright text, and a number-only pattern with a dot stays
/// numbers only", "a bad line is refused with its line number and the rest is kept".
#[test]
fn a_lin_file_is_written_and_read_back() {
    let txt = write_lin(&written());
    assert_eq!(Value::String(txt.clone()), golden("txt"), "the text is the reference's, character for character");
    let back = read_lin(&txt);
    assert!(back.errors.is_empty() && back.linetypes.len() == 10, "{:?}", back.errors);
    check(file(&back), "back");
    assert_eq!(
        back.linetypes[8].to_value(),
        json!({"name": "BX", "description": "box", "pattern": [1, -1],
               "shapes": [{"el": 1, "x": -0.5, "y": 0, "s": 0.25, "r": PI / 2.0, "abs": true, "n": 132, "file": "ltypeshp.shx"}]})
    );
    assert_eq!(write_lin(&back.linetypes), txt, "write, read, write is the same text");
    assert!(back.linetypes[1].shapes[0].up && back.linetypes[1].shapes[0].item == text("GAS", "Standard"));
    assert!(back.linetypes[9].shapes.is_empty() && back.linetypes[9].pattern == [0.5, -0.25, 0.0, -0.25]);
    let bad = read_lin(
        "; c\n*OK,fine\nA,1,-1\n*BADNUM\nA,1,x\n*BADPARAM\nA,1,-1,[\"T\",Standard,Q=3]\n*NOPAT\n*LAST\nA,2,-1,[\"T\",Standard,U=0,S=0.1]\n",
    );
    assert_eq!(bad.linetypes.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["OK", "LAST"]);
    assert_eq!(
        bad.errors.iter().map(|e| format!("{}:{}", e.line, e.code.code())).collect::<Vec<_>>(),
        ["5:number", "7:param", "8:nopattern"]
    );
    check(file(&bad), "bad");
}

/// The file reader's edges, each against the reference under node: a byte-order mark, the three line ends, comments,
/// spaces round every part, a comma and a bracket inside a quoted text, shapes by name and by number; every refusal
/// with its line and its text; the limits (64 elements, 64 items, 255 and 64 characters); a header at the end of the
/// file; a comment mark inside a quoted text.
#[test]
fn a_lin_file_is_outside_input() {
    let crlf = "\u{feff}*A1, first one ; note\r\n\r\n ; only a comment\r\na , 1 , -.5 ,[ \"a,b]\" , My Style , s = 2 , r=90, x=1e-1 , Y=-.25 ]\r*B2\rA,0,-1,[BOX,ltypeshp.shx,S=.1,U=45],[ 7 , other.shx , A=30 ],2\n*C3,d\nA,1,-1,[ZIG,LTYPESHP.SHP]";
    check(file(&read_lin(crlf)), "crlf");
    let errs = format!(
        "junk\n*\n*{}\nA,1,-1\n*E1\nA,[BOX,f],1\n*E2\nA,1,[BOX\n*E3\nA,1,-1,[BOX]\n*E4\nA,1,-1,[NOPE,f]\n*E5\nA,1,-1,[70000,f]\n*E6\nA,1,-1,[\"T,f]\n*E7\nA,1,-1,[\"T\",s,S=0]\n*E8\nA,1,-1,[\"T\",s,S=-1]\n*E9\nA,1,-1,[\"T\",s,R=]\n*E10\nA,1,-1,[\"T\",s,R=1 2]\n*E11\nA,,,\n*E12\nB,1,-1\n*E13\nA,1,-1,abc\n*E14\nA,1e999,-1,[\"T\",s,X=1e999,S=1e999]\n*E15\nA,1,-1,[0,f]\n*E16\nA,1,-1,[\"\",s]\n*E17,{}\nA,+1.,-1.e0,[\"{}\",{}]\n",
        "n".repeat(256),
        "d".repeat(300),
        "t".repeat(70),
        "s".repeat(300)
    );
    let got = read_lin(&errs);
    assert_eq!(got.errors.len(), 19);
    assert_eq!(got.linetypes.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["E14", "E16", "E17"]);
    assert!(got.linetypes[0].pattern[0].is_infinite(), "a number too large for one is kept as the reference keeps it");
    check(file(&got), "errs");
    let limit = format!("*L64\nA{}\n*L65\nA{},1\n*M\nA,1,-1{}\n", ",1,-1".repeat(32), ",1,-1".repeat(32), ",[\"T\",s]".repeat(70));
    let got = read_lin(&limit);
    assert_eq!(
        got.linetypes.iter().map(|l| (l.name.as_str(), l.pattern.len(), l.shapes.len())).collect::<Vec<_>>(),
        [("L64", 64, 0), ("M", 2, 64)]
    );
    check(file(&got), "limit");
    check(file(&read_lin("*X\n\n\n")), "last");
    check(file(&read_lin("*Q,a \"q\" ; gone\nA,1,-1,[\"x;y\",s]\n")), "quote");
    assert_eq!(file(&read_lin("")), json!({"linetypes": [], "errors": []}));
}

/// What the writer makes of odd values (run under node): a name's commas and line ends, a description's quotes and
/// runs of white space, 12 significant digits, a text's quote, no style and no file, a size of 0, angles that are not
/// numbers, a shape of ltypeshp by its name and any other by its number; a linetype with no name or pattern is left out.
#[test]
fn the_writer_keeps_a_file_readable() {
    let odd = LtDef {
        name: "a,b\nc".into(),
        description: " two   words\t\"x\"\n".into(),
        pattern: vec![1.0 / 3.0, -1e-7, 0.0, 123_456_789_012.5, -1e21],
        shapes: vec![
            shape(0, f64::NAN, 1.0 / 3.0, 0.0, f64::NAN, text("a\"b", "")),
            LtShape { up: true, ..shape(1, 0.0, 0.0, 2.0, 1.0, box_shape("")) },
            LtShape { abs: true, up: true, ..shape(1, 0.0, 0.0, 2.0, 1.0, box_shape("my.shx")) },
            shape(2, 0.0, 0.0, 1.0, PI, LtItem::Shape { n: 9, file: "ltypeshp.shx".into() }),
        ],
    };
    let none = LtDef { name: String::new(), description: String::new(), pattern: vec![1.0, -1.0], shapes: Vec::new() };
    let empty = LtDef { name: "E".into(), description: String::new(), pattern: Vec::new(), shapes: Vec::new() };
    assert_eq!(Value::String(write_lin(&[odd, none, empty])), golden("write2"));
    assert_eq!(write_lin(&[]), "");
}

/// test-cadcraft.mjs: "usage: an object and a layer count" and "a shape file nothing supplies is named; ltypeshp is known".
#[test]
fn what_uses_a_linetype_and_which_shape_files_are_missing() {
    let mut d = Doc::new();
    d.load(&json!({
        "layers": [{"name": "Gas", "linetype": "GAS_LINE"}],
        "entities": [{"type": "line", "layer": "Gas", "lt": "gas_line", "x1": 0, "y1": 0, "x2": 5, "y2": 0}]
    }));
    let u = lt_usage(&d, "GAS_LINE");
    assert_eq!((u.objects, u.layers, u.blocks, u.total), (1, 1, 0, 2));
    assert_eq!(lt_usage(&d, "NOPE").total, 0);
    d.load(&json!({
        "entities": [{"type": "line", "layer": "0", "lt": "Gas_Line", "x1": 0, "y1": 0, "x2": 5, "y2": 0}],
        "blocks": [{"name": "B", "base": {"x": 0, "y": 0}, "entities": [{"type": "line", "layer": "0", "lt": "GAS_LINE", "x1": 0, "y1": 0, "x2": 1, "y2": 0}]}],
        "layouts": [{"name": "S", "paper": {"w": 420, "h": 297, "unit": "mm"}, "entities": [{"type": "line", "layer": "0", "lt": "gas_line", "x1": 0, "y1": 0, "x2": 1, "y2": 0}]}]
    }));
    let u = lt_usage(&d, "gas_line");
    assert_eq!(
        (u.objects, u.layers, u.blocks, u.total),
        (3, 0, 1, 3),
        "the model, a sheet and a block (lin-file.js `ltUsage` read as source)"
    );

    let q = LtDef {
        name: "Q".into(),
        description: String::new(),
        pattern: vec![1.0, -1.0],
        shapes: vec![
            shape(1, 0.0, 0.0, 1.0, 0.0, LtItem::Shape { n: 5, file: "nofile.shx".into() }),
            shape(1, 0.0, 0.0, 1.0, 0.0, LtItem::Shape { n: 6, file: "nofile.shx".into() }),
            shape(1, 0.0, 0.0, 1.0, 0.0, LtItem::Shape { n: 7, file: String::new() }),
        ],
    };
    let bx = written().swap_remove(8);
    assert_eq!(Value::from(missing_shape_files(&[q, bx])), golden("missing"));
}

// ------------------------------------------------------------------------------- linetypes.js, what 0.14.0 added (FP14.23)

/// test-cadcraft.mjs: "the shapes linetypes usually name are built in (ltypeshp); another file's shapes are drawn once
/// it is loaded".
#[test]
fn the_shapes_of_ltypeshp_are_built_in() {
    let strokes = |file: &str, k: u32| {
        lt_shape_strokes(file, k).map_or(Value::Null, |s| s.iter().map(|l| l.iter().map(|v| n(*v)).collect::<Value>()).collect())
    };
    assert_eq!(lt_shape_strokes("ltypeshp.shx", 133).expect("the circle")[0].len(), 50);
    check(
        json!({"130": strokes("ltypeshp.shx", 130), "133": strokes("C:\\fonts\\LTYPESHP.shp", 133), "134": strokes("x/ltypeshp", 134),
               "other": strokes("other.shx", 132), "seven": strokes("ltypeshp.shx", 7), "bak": strokes("ltypeshp.shx.bak", 132)}),
        "strokes",
    );
}

/// test-cadcraft.mjs: "a linetype keeps its shapes and texts on load; what is not one is dropped", and the cleaning's
/// other rules under node: an empty text beside a shape number is the shape, a text is cut at 64 characters and a
/// file name at 255, a size that is not positive is 1, 64 items at most.
#[test]
fn a_linetype_s_shapes_and_texts_are_cleaned() {
    let list = json!([
        {"el": 1, "n": 132, "file": "ltypeshp.shx", "x": -0.1, "y": 0, "s": 0.1, "r": 0},
        {"el": 99, "n": 132}, {"el": 2, "n": 0}, "junk", null,
        {"el": 0, "text": "", "n": 5}, {"el": 0, "text": ""},
        {"el": 3, "text": "T".repeat(70), "style": 5, "abs": 1, "up": "y", "x": "1", "s": -2, "r": null},
        {"el": 1.5, "n": 3}, {"el": 63, "n": 65535, "file": "f".repeat(300)}, {"el": 0, "n": 65536}
    ]);
    let got = clean_lt_shapes(&list).expect("some stay");
    check(got.iter().map(LtShape::to_value).collect(), "clean");
    assert_eq!(clean_lt_shapes(&json!("x")), None);
    assert_eq!(clean_lt_shapes(&json!([])), None);
    assert_eq!(clean_lt_shapes(&json!([{"el": 0}])), None);
    let many: Vec<Value> = (0..70).map(|i| json!({"el": i % 64, "n": 1})).collect();
    assert_eq!(clean_lt_shapes(&Value::Array(many)).map(|l| l.len()), Some(64));
}

/// test-cadcraft.mjs, "the pattern centred on a run (the lengths are those of a real drawing, measured on AutoCAD
/// 2027's screen)".
#[test]
fn the_dashes_of_a_pattern_are_centred_on_each_run() {
    let near = |a: f64, b: f64, eps: f64| (a - b).abs() <= eps;
    let d5 = [0.5, -0.25]; // DASHED, drawn at a linetype scale of 5: dashes 2.5, gaps 1.25
    let a = dash_laid(&line(19.1595), Some(&d5), 5.0, false, &[]).0;
    assert!(a.len() == 6 && near(a[0].x1, 0.0, 1e-6) && near(a[0].x2, 1.45475, 1e-4) && near(a[1].x1, 2.70475, 1e-4));
    assert!(near(a[1].x2 - a[1].x1, 2.5, 1e-6) && near(a[5].x2, 19.1595, 1e-6) && near(a[5].x2 - a[5].x1, 1.45475, 1e-4));
    check(xs(&a), "a");
    let b = dash_laid(&line(10.4928), Some(&d5), 5.0, false, &[]).0;
    assert!(b.len() == 3 && near(b[0].x2, 2.7464, 1e-4) && near(b[1].x2 - b[1].x1, 2.5, 1e-6) && near(b[2].x1, 10.4928 - 2.7464, 1e-4));
    check(xs(&b), "b");
    let short = line(2.8557);
    assert_eq!(dash_laid(&short, Some(&d5), 5.0, false, &[]).0, short, "a line shorter than one pattern is drawn whole");
    let two = [Prim::l(0.0, 0.0, 6.0682, 0.0), Prim::l(6.0682, 0.0, 10.207, 0.0)];
    let t = [0.9, -0.08, -0.08];
    let gaps = |ps: &[Prim]| ps.windows(2).filter(|w| !near(w[1].x1, w[0].x2, 1e-9)).count();
    let run1 = dash_laid(&two, Some(&t), 1.0, false, &[]).0;
    let runs2 = dash_laid(&two, Some(&t), 1.0, true, &[]).0;
    assert!(gaps(&run1) == 9 && near(run1[0].x2, 0.7835, 1e-4) && gaps(&runs2) == 8);
    assert!(
        runs2.iter().any(|q| near(q.x2, 6.0682, 1e-6)) && runs2.iter().any(|q| near(q.x1, 6.0682, 1e-6)),
        "a dash at the vertex on both sides"
    );
    check(xs(&run1), "run1");
    check(xs(&runs2), "runs2");
    let mut none = Vec::new();
    let rep = dash_spans(&[4.0, 0.0, 4.0], Some(&[1.0, -1.0]), 1.0, false, &[], &mut none);
    assert!(rep.as_ref().is_some_and(|s| s.iter().all(|d| d.i != 1)), "a repeated vertex takes no part");
    check(spans(rep), "rep");
    assert_eq!(dash_spans(&[1e6], Some(&[0.25, -0.125]), 1.0, false, &[], &mut none), None, "a pattern too fine to see is not laid out");
    // dots, the ends of elements that are asked for, and what is not laid out at all (run under node)
    check(spans(dash_spans(&[3.0, 0.0, 2.5], Some(&[0.5, -0.25, 0.0, -0.25]), 1.0, false, &[], &mut none)), "dots");
    check(spans(dash_spans(&[2.2], Some(&[0.0, -0.5]), 1.0, false, &[], &mut none)), "dotFirst");
    let mut marks: Vec<SpanMark> = Vec::new();
    check(spans(dash_spans(&[3.0, 2.0], Some(&[1.0, -0.5, 0.25, -0.25]), 1.0, false, &[0, 1, 3], &mut marks)), "spansMarks");
    check(marks.iter().map(|m| json!({"el": m.el, "i": m.i, "f": n(m.f)})).collect(), "m1");
    check(
        json!([
            spans(dash_spans(&[5.0], None, 1.0, false, &[], &mut none)),
            spans(dash_spans(&[5.0], Some(&[1.0, -1.0]), 0.0, false, &[], &mut none)),
            spans(dash_spans(&[5.0], Some(&[0.0, 0.0]), 1.0, false, &[], &mut none)),
            spans(dash_spans(&[f64::NAN, -1.0, 5.0], Some(&[1.0, -1.0]), 1.0, false, &[], &mut none)),
            spans(dash_spans(&[], Some(&[1.0, -1.0]), 1.0, false, &[], &mut none)),
        ]),
        "none",
    );
    assert!(none.is_empty(), "no element was asked for");
    let p = |q: &Prim, f: f64| {
        let (x, y, a) = point_on(q, f);
        json!({"x": n(x), "y": n(y), "a": n(a)})
    };
    let rev = Prim { rev: Some(true), ..Prim::a(1.0, 2.0, 5.0, 0.5, 2.0) };
    check(json!([p(&Prim::l(1.0, 2.0, 4.0, 6.0), 0.25), p(&Prim::a(1.0, 2.0, 5.0, 0.5, 2.0), 0.3), p(&rev, 0.3)]), "pointOn");
}

fn marks_v(marks: &[Mark]) -> Vec<Value> {
    marks.iter().map(|m| json!({"el": m.el, "x": n(m.x), "y": n(m.y), "a": n(m.a)})).collect()
}
fn texts_v(texts: &[MarkText]) -> Value {
    texts.iter().map(|t| json!({"x": n(t.x), "y": n(t.y), "k": n(t.k), "rot": n(t.rot), "s": t.s, "style": t.style, "up": t.up})).collect()
}
/// The reference's marks carry the primitive and the fraction as well: only the place and direction are compared.
fn check_marks(got: &[Mark], want: &Value) {
    let want: Vec<Value> =
        want.as_array().expect("marks").iter().map(|m| json!({"el": m["el"], "x": m["x"], "y": m["y"], "a": m["a"]})).collect();
    assert!(same(&Value::Array(marks_v(got)), &Value::Array(want.clone())), "marks:\n got {:?}\nwant {want:?}", marks_v(got));
}

/// test-cadcraft.mjs, "placed along a line, an arc and a polyline": the ready set's GAS_LINE.
#[test]
fn a_text_in_a_pattern_is_placed_along_lines_arcs_and_polylines() {
    let gas = ready_set(false).swap_remove(1);
    let run = |prims: &[Prim], each: bool, key: &str| {
        let (ps, marks) = dash_laid(prims, Some(&gas.pattern), 1.0, each, &[1]);
        let (shapes, texts) = shape_marks(&gas.shapes, &marks, 1.0);
        let want = golden(key);
        assert!(shapes.is_empty());
        assert_eq!(json!(ps.len()), want["n"], "{key}: the dashes");
        check_marks(&marks, &want["marks"]);
        assert!(same(&texts_v(&texts), &want["r"]["texts"]), "{key}: texts\n got {}\nwant {}", texts_v(&texts), want["r"]["texts"]);
        texts
    };
    let tl = run(&line(10.0), false, "tl");
    assert_eq!(tl.len(), 10, "GAS along a 10 line: one every period (1.0)");
    assert!(tl.iter().all(|q| q.rot.abs() < 1e-9 && q.up) && (tl[1].x - tl[0].x - 1.0).abs() < 1e-9 && (tl[0].y + 0.05).abs() < 1e-9);
    let ta = run(&[Prim::a(0.0, 0.0, 5.0, 0.0, PI)], false, "ta");
    assert!(ta.len() >= 14 && ta.iter().any(|q| q.rot > 1.2 && q.rot < 1.9), "GAS along a half circle turns with the arc");
    run(&[Prim { rev: Some(true), ..Prim::a(1.0, 2.0, 5.0, 0.5, 2.0) }], false, "tr");
    let pl = [Prim::l(0.0, 0.0, 3.0, 0.0), Prim::l(3.0, 0.0, 3.0, 3.0)];
    let tg = run(&pl, false, "tg");
    let te = run(&pl, true, "te");
    assert!(tg.len() == 6 && te.len() == 6 && tg.iter().any(|q| (q.rot - PI / 2.0).abs() < 1e-9), "it runs round the corner");
}

/// test-cadcraft.mjs, "a complex linetype: a shape (the square of FENCELINE2) …": FENCELINE2 ×2 on 14.2519, four
/// patterns, the line cut 0.4 at each square, four squares of 0.4. Here through the model's own functions (the
/// reference's test goes through the display walk, which this tree has not given the new layout); the numbers are
/// those functions' under node, with a shape of a file nothing supplies (drawn as nothing) and a tick at its own angle.
#[test]
fn a_shape_in_a_pattern_is_drawn_at_each_mark() {
    let shapes = clean_lt_shapes(&json!([
        {"el": 1, "n": 132, "file": "ltypeshp.shx", "x": -0.1, "y": 0, "s": 0.1, "r": 0},
        {"el": 2, "n": 5, "file": "nofile.shx"},
        {"el": 2, "n": 130, "file": "ltypeshp.shx", "r": 0.5, "abs": true, "s": 2}
    ]))
    .expect("three items");
    let fence = LtDef { name: "FENCE".into(), description: String::new(), pattern: vec![0.25, -0.1, -0.1, 1.0], shapes };
    let at: Vec<usize> = fence.shapes.iter().map(|q| q.el).collect();
    let (ps, marks) = dash_laid(&line(14.2519), Some(&fence.pattern), 2.0, false, &at);
    let (prims, texts) = shape_marks(&fence.shapes, &marks, 2.0);
    let want = golden("fence");
    assert!(same(&xs(&ps), &want["ps"]), "the dashes: {}", xs(&ps));
    assert_eq!(ps.len(), 5, "four patterns: five pieces of line");
    assert!((ps[0].x2 - 1.57595).abs() < 1e-4 && (ps[1].x1 - 1.97595).abs() < 1e-4 && (ps[4].x2 - 14.2519).abs() < 1e-9);
    check_marks(&marks, &want["marks"]);
    assert!(texts.is_empty());
    let lines: Value = prims.iter().map(|q| json!({"k": "L", "x1": n(q.x1), "y1": n(q.y1), "x2": n(q.x2), "y2": n(q.y2)})).collect();
    assert!(same(&lines, &want["r"]["prims"]), "the shapes' lines:\n got {lines}\nwant {}", want["r"]["prims"]);
    // four squares of five lines each (0.4 wide, the line through their middle: y from -0.2 to 0.2) and four ticks of two
    assert_eq!(prims.len(), 28);
    let square: Vec<&Prim> = prims.iter().take(5).collect();
    let (lo, hi) = square.iter().fold((f64::MAX, f64::MIN), |(lo, hi), q| (lo.min(q.x1).min(q.x2), hi.max(q.x1).max(q.x2)));
    assert!((lo - 1.57595).abs() < 1e-4 && (hi - 1.97595).abs() < 1e-4, "the first square sits in its gap: {lo} to {hi}");
    assert!(
        square.iter().all(|q| q.y1.abs() <= 0.2 + 1e-9 && q.y2.abs() <= 0.2 + 1e-9) && square.iter().any(|q| (q.y1 - 0.2).abs() < 1e-9)
    );
    // shapes_of: by name in any capitals; a plain pattern and Continuous have none
    let plain = LtDef { name: "P".into(), description: String::new(), pattern: vec![1.0, -1.0], shapes: Vec::new() };
    let list = [fence, plain];
    assert_eq!(
        json!([
            shapes_of(&list, Some("fence")).map(<[LtShape]>::len),
            shapes_of(&list, Some("Continuous")).map(<[LtShape]>::len),
            shapes_of(&list, Some("P")).map(<[LtShape]>::len)
        ]),
        golden("shapesOf")
    );
    assert!(shapes_of(&list, None).is_none() && shapes_of(&list, Some("ByBlock")).is_none());
}
