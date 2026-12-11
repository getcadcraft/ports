//! The 0.14.0 forward-port, slice T6 (files), driven end to end: a stub host, typed lines and clicks. The words are
//! the real catalog files, merged in the order the window lays them (0.5's `en.json`, then `0.12.1/en.json`, then
//! `0.14.0/en.json`).
//!
//! The reference has no test of SVGIN. The expected lines and objects here are 0.14.0's `svgin-cmd.js` (`bringInSvg`)
//! run under node with a stub command api (`host.headless`, a point given) on the same files; where this port
//! departs from it (no spline object in this tree: Bezier curves are left out and said), the test says so.

#![recursion_limit = "1024"]

use std::cell::RefCell;
use std::rc::Rc;

use cc_cad::Doc;
use cc_cad::entity::Entity;
use cc_cad_geom::geom::Bounds;
use cc_engine::{Engine, Host, Lang, Pick, PickedFile};
use cc_geom::P2;
use serde_json::{Value, json};

/// How the stub's file picker answers.
#[derive(Clone, Copy, Default, PartialEq)]
enum Picker {
    /// the host has none
    #[default]
    Absent,
    /// at once
    Now,
    /// later, through `Engine::deliver_files`
    Later,
}

#[derive(Default)]
struct Log {
    printed: Vec<String>,
    last_prompt: String,
    cursor: Option<P2>,
    preview: Vec<Entity>,
    picker: Picker,
    file: Option<PickedFile>,
    /// what the picker was asked for: (title, accept)
    asked: Vec<(String, String)>,
}

struct Stub(Rc<RefCell<Log>>);

impl Host for Stub {
    fn print(&mut self, s: &str) {
        self.0.borrow_mut().printed.push(s.into());
    }
    fn prompt(&mut self, s: &str) {
        self.0.borrow_mut().last_prompt = s.into();
    }
    fn cursor(&self) -> Option<P2> {
        self.0.borrow().cursor
    }
    fn selection(&self) -> Vec<u64> {
        Vec::new()
    }
    fn set_selection(&mut self, _ids: &[u64]) {}
    fn pick_at(&self, _doc: &Doc, _p: P2) -> Option<u64> {
        None
    }
    fn pick_window(&self, _doc: &Doc, _w: &Bounds, _crossing: bool) -> Vec<u64> {
        Vec::new()
    }
    fn preview(&mut self, ents: Vec<Entity>) {
        self.0.borrow_mut().preview = ents;
    }
    fn zoom_extents(&mut self) {}
    fn zoom_window(&mut self, _a: P2, _b: P2, _exact: bool) {}
    fn pick_text_file(&mut self, title: &str, accept: &str) -> Pick<Option<PickedFile>> {
        let mut l = self.0.borrow_mut();
        l.asked.push((title.into(), accept.into()));
        match l.picker {
            Picker::Absent => Pick::Unsupported,
            Picker::Now => Pick::Now(l.file.take()),
            Picker::Later => Pick::Later,
        }
    }
}

/// The catalog the window prints from: the three real files, each laid over the one before.
fn lang() -> Lang {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../assets/lang/cadcraft/");
    let mut all = serde_json::Map::new();
    for f in ["en.json", "0.12.1/en.json", "0.14.0/en.json"] {
        let text = std::fs::read_to_string(format!("{dir}{f}")).unwrap_or_else(|e| panic!("{f}: {e}"));
        let v: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{f}: {e}"));
        for (k, s) in v.as_object().unwrap_or_else(|| panic!("{f}: not an object")) {
            all.insert(k.clone(), s.clone());
        }
    }
    Lang::new(&Value::Object(all))
}

struct H {
    eng: Engine,
    log: Rc<RefCell<Log>>,
}

impl H {
    /// A new drawing whose host hands over `bytes` as the file `name` when asked.
    fn with_file(name: &str, bytes: &[u8]) -> H {
        H::make(Doc::new(), Picker::Now, Some(PickedFile { name: name.into(), bytes: bytes.to_vec() }))
    }
    fn make(doc: Doc, picker: Picker, file: Option<PickedFile>) -> H {
        let log = Rc::new(RefCell::new(Log { cursor: Some(P2::new(5.0, 7.0)), picker, file, ..Log::default() }));
        let eng = Engine::new(doc, Box::new(Stub(Rc::clone(&log))), lang());
        H { eng, log }
    }
    fn ty(&mut self, lines: &[&str]) {
        for l in lines {
            self.eng.text(l);
        }
    }
    fn click(&mut self, x: f64, y: f64) -> bool {
        self.eng.click(P2::new(x, y), None, P2::new(x, y))
    }
    fn all(&self) -> Vec<Value> {
        self.eng.doc().all().iter().map(Entity::to_value).collect()
    }
    /// What the command said: the lines printed, without the command line's own echo of what was typed.
    fn printed(&self) -> Vec<String> {
        self.log.borrow().printed.iter().filter(|l| !l.starts_with("Command: ")).cloned().collect()
    }
    fn prompt(&self) -> String {
        self.log.borrow().last_prompt.clone()
    }
    fn preview(&self) -> Vec<Value> {
        self.log.borrow().preview.iter().map(Entity::to_value).collect()
    }
    fn undo_labels(&self) -> Vec<String> {
        self.eng.doc().undo_stack.iter().map(|s| s.label.clone()).collect()
    }
    /// (type, layer, color) of every object.
    fn kinds(&self) -> Vec<Value> {
        self.all().iter().map(|e| json!([e["type"], e["layer"], e["color"]])).collect()
    }
}

/// `svgin.prompt.point`, as the command line shows a question.
const POINT: &str = "Specify where the lower-left corner of the drawing goes:";

const PLAN: &str = r##"<svg width="100mm" height="50mm" viewBox="0 0 200 100">
  <g id="Walls"><path d="M0 0 H200 V100 H0 Z" fill="none" stroke="#000"/><line x1="0" y1="50" x2="200" y2="50" stroke="#f00"/></g>
  <g id="doors"><circle cx="50" cy="50" r="10" fill="#00f"/><path d="M100 50 A 20 20 0 0 1 120 70" fill="none" stroke="green"/></g>
  <ellipse cx="150" cy="25" rx="20" ry="10" fill="none" stroke="#123456"/>
  <path d="M10 90 C 20 80 30 80 40 90" fill="none" stroke="#f00"/>
</svg>"##;

fn box_at(x: f64, y: f64, w: f64, h: f64) -> Value {
    json!({ "type": "poly", "closed": true, "pts": [
        { "x": x, "y": y, "b": 0.0 }, { "x": x + w, "y": y, "b": 0.0 }, { "x": x + w, "y": y + h, "b": 0.0 }, { "x": x, "y": y + h, "b": 0.0 }
    ] })
}
fn same_box(got: &[Value], want: &Value) {
    assert_eq!(got.len(), 1, "one outline");
    assert_eq!(got[0]["type"], want["type"]);
    assert_eq!(got[0]["closed"], want["closed"]);
    for (g, w) in got[0]["pts"].as_array().expect("pts").iter().zip(want["pts"].as_array().expect("pts")) {
        assert_eq!((g["x"].as_f64(), g["y"].as_f64(), g["b"].as_f64()), (w["x"].as_f64(), w["y"].as_f64(), w["b"].as_f64()));
    }
}

// ---------------------------------------------------------------------------------------------------- SVGIN

/// SVGIN on a plan. Expected (0.14.0 `bringInSvg` under node, case "plan": the current layer "A", the point 1000,500):
/// the prompt, the outline 100 by 50 at the cursor, objects 1 to 6 as below and a spline as the seventh, the lines
/// "Placed 7 objects from plan.svg." and "Made: 1 polyline, 1 line, 1 circle, 1 arc, 1 ellipse, 1 spline, 1 fill.",
/// one undo step. Here the spline is not made (this tree has no spline object): six objects, and the left-out line.
#[test]
fn svgin_places_a_file_as_objects_in_one_undo_step() {
    let mut doc = Doc::new();
    doc.add_layer(&json!({ "name": "A" }));
    doc.current.layer = "A".into();
    let mut h = H::make(doc, Picker::Now, Some(PickedFile { name: "plan.svg".into(), bytes: PLAN.as_bytes().to_vec() }));
    h.ty(&["SVGIN"]);
    assert_eq!(h.log.borrow().asked, [("Bring in an SVG drawing".to_string(), ".svg,.svgz,image/svg+xml".to_string())]);
    assert_eq!(h.prompt(), POINT);
    same_box(&h.preview(), &box_at(5.0, 7.0, 100.0, 50.0));
    assert!(h.printed().is_empty() && h.eng.doc().count() == 0);
    assert!(h.click(1000.0, 500.0));
    assert!(!h.eng.busy());
    assert!(h.preview().is_empty(), "the outline goes when the point is given");
    assert_eq!(
        h.printed(),
        [
            "Placed 6 objects from plan.svg.",
            "Made: 1 polyline, 1 line, 1 circle, 1 arc, 1 ellipse, 1 fill.",
            // this port's line: the Bezier curve of the file
            "Left out of the file: 1 other shapes.",
        ]
    );
    assert_eq!(
        h.kinds(),
        [
            json!(["poly", "A", 7]),
            json!(["line", "A", "#ff0000"]),
            json!(["circle", "A", "#0000ff"]),
            json!(["hatch", "A", "#0000ff"]),
            json!(["arc", "A", "#008000"]),
            json!(["ellipse", "A", "#123456"]),
        ]
    );
    let all = h.all();
    assert_eq!(
        all[0]["pts"],
        json!([{ "x": 1000, "y": 550, "b": 0 }, { "x": 1100, "y": 550, "b": 0 }, { "x": 1100, "y": 500, "b": 0 }, { "x": 1000, "y": 500, "b": 0 }])
    );
    assert_eq!(all[0]["closed"], json!(true));
    assert_eq!((&all[1]["x1"], &all[1]["y1"], &all[1]["x2"], &all[1]["y2"]), (&json!(1000), &json!(525), &json!(1100), &json!(525)));
    assert_eq!((&all[2]["cx"], &all[2]["cy"], &all[2]["r"]), (&json!(1025), &json!(525), &json!(5)));
    assert_eq!((&all[4]["cx"], &all[4]["cy"], &all[4]["r"], &all[4]["a0"]), (&json!(1050), &json!(515), &json!(10), &json!(0)));
    assert_eq!(all[4]["a1"].as_f64(), Some(std::f64::consts::FRAC_PI_2));
    assert_eq!(
        (&all[5]["cx"], &all[5]["cy"], &all[5]["mx"], &all[5]["my"], &all[5]["ratio"]),
        (&json!(1075), &json!(537.5), &json!(10), &json!(0), &json!(0.5))
    );
    assert_eq!(h.undo_labels(), ["SVGIN"]);
    // { noRepeat: true }: Enter does not start it again
    h.ty(&[""]);
    assert!(!h.eng.busy());
    h.ty(&["U"]);
    assert_eq!(h.eng.doc().count(), 0);
}

/// The size of the file in the drawing's units: a drawing in inches takes the 100 mm wide file 3.937 inches wide, and
/// so does a drawing in feet and inches that names no unit. Expected: the cases "plan-inches" and "plan-arch" under
/// node (the outline at the cursor 5,7 runs to 8.937007874015748, 8.968503937007874). SVGIMPORT is the same command.
#[test]
fn svgin_scales_the_file_to_the_drawing_s_units() {
    for meta in [json!({ "units": "inches" }), json!({ "lunits": 4 })] {
        let mut h = H::with_file("plan.svg", PLAN.as_bytes());
        h.eng.doc_mut().meta.extend(meta.as_object().expect("meta").clone());
        h.ty(&["SVGIMPORT"]);
        assert_eq!(h.prompt(), POINT, "{meta}");
        let got = h.preview();
        assert_eq!(got[0]["pts"][2]["x"].as_f64(), Some(8.937007874015748));
        assert_eq!(got[0]["pts"][2]["y"].as_f64(), Some(8.968503937007874));
        h.ty(&["0,0"]);
        assert_eq!(h.printed()[0], "Placed 6 objects from plan.svg.");
        let all = h.all();
        // the circle of the file (centre 25 mm, radius 5 mm), as `buildObjects` answers under node at 1 / 25.4
        assert_eq!((all[2]["cx"].as_f64(), all[2]["r"].as_f64()), (Some(0.984251968503937), Some(0.19685039370078738)));
        assert_eq!(h.kinds()[0], json!(["poly", "0", 7]));
    }
}

/// One object, one of a kind: the singular forms. Expected: the case "one" under node ("Placed 1 object from
/// one.svg.", "Made: 1 line.").
#[test]
fn svgin_counts_in_the_singular() {
    let mut h =
        H::with_file("one.svg", br#"<svg width="10mm" height="10mm" viewBox="0 0 10 10"><line x2="10" y2="10" stroke="red"/></svg>"#);
    h.ty(&["SVGIN", "2,3"]);
    assert_eq!(h.printed(), ["Placed 1 object from one.svg.", "Made: 1 line."]);
    let all = h.all();
    assert_eq!(h.kinds(), [json!(["line", "0", "#ff0000"])]);
    assert_eq!((&all[0]["x1"], &all[0]["y1"], &all[0]["x2"], &all[0]["y2"]), (&json!(2), &json!(13), &json!(12), &json!(3)));
}

/// What a file has that is not brought in is counted and said. Expected: the case "left-out" under node, word for word
/// (the reference's catalog has no singular for these but the one picture).
#[test]
fn svgin_says_what_it_left_out() {
    let text = r##"<svg width="10mm" height="10mm" viewBox="0 0 10 10"><rect width="10" height="10" fill="none" stroke="blue"/><text>hi</text><text>ho</text><image href="a.png"/><rect width="2" height="2" fill="url(#g)"/><g clip-path="url(#c)"><line x2="3" stroke="red"/></g><use href="#no"/><path d="L"/></svg>"##;
    let mut h = H::with_file("left-out.svg", text.as_bytes());
    h.ty(&["SVGIN", "0,0"]);
    assert_eq!(
        h.printed(),
        [
            "Placed 3 objects from left-out.svg.",
            "Made: 2 polylines, 1 line.",
            "Left out of the file: 2 text, 1 picture, 1 gradient fills, 1 clipping paths, 1 links to shapes that are not there, 1 other shapes.",
        ]
    );
    assert_eq!(h.kinds(), [json!(["poly", "0", "#0000ff"]), json!(["poly", "0", null]), json!(["line", "0", "#ff0000"])]);
}

/// Bezier curves. The reference (cases "curves" and "curves-filled" under node) makes splines: "Placed 2 objects …
/// Made: 2 splines." and "Placed 4 objects … Made: 2 lines, 1 spline, 1 fill.". This tree has no spline object, so the
/// curves are left out and said; a file of nothing else asks for no point and changes nothing; the fill of a curved
/// shape still comes in (its outline flattened, as the reference flattens it).
#[test]
fn svgin_leaves_bezier_curves_out_and_says_so() {
    let curves =
        br#"<svg width="10mm" height="10mm" viewBox="0 0 10 10"><path d="M0 0 C 1 2 3 4 5 0 Q 7 3 9 0" fill="none" stroke="red"/></svg>"#;
    let mut h = H::with_file("curves.svg", curves);
    h.ty(&["SVGIN"]);
    assert!(!h.eng.busy(), "no point is asked for");
    assert_eq!(h.printed(), ["Placed 0 objects from curves.svg.", "Left out of the file: 2 other shapes."]);
    assert!(h.eng.doc().count() == 0 && h.undo_labels().is_empty() && h.preview().is_empty());

    let filled = br#"<svg width="10mm" height="10mm" viewBox="0 0 10 10"><path d="M0 0 C 1 2 3 4 5 0 Z" fill="red"/><line x2="5" stroke="blue"/></svg>"#;
    let mut h = H::with_file("curves-filled.svg", filled);
    h.ty(&["SVGIN", "0,0"]);
    assert_eq!(
        h.printed(),
        ["Placed 3 objects from curves-filled.svg.", "Made: 2 lines, 1 fill.", "Left out of the file: 1 other shapes."]
    );
    assert_eq!(h.kinds(), [json!(["line", "0", "#ff0000"]), json!(["hatch", "0", "#ff0000"]), json!(["line", "0", "#0000ff"])]);
    assert_eq!(h.undo_labels(), ["SVGIN"]);
}

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255];
    out.extend(cc_io_cad::plot::deflate_raw(data));
    out.extend(cc_io_cad::zip::crc32(data).to_le_bytes());
    out.extend((data.len() as u32).to_le_bytes());
    out
}

/// A file that cannot be read is said in the reference's words and nothing is asked or changed. Expected: the cases
/// "not-svg", "empty", "too-many", "big" and "bad-zip" under node.
#[test]
fn svgin_refuses_what_it_cannot_read() {
    let many = format!("<svg><path d=\"M0 0{}\"/></svg>", " l1 0 0 1".repeat(25001));
    let cases: [(&[u8], &str); 5] = [
        (b"<html/>", "That file is not an SVG drawing."),
        (b"<svg><text>x</text></svg>", "That SVG has no lines, curves or shapes to bring in."),
        (many.as_bytes(), "That SVG has too many shapes to bring in (the limit is 50,000)."),
        (&vec![0u8; 20 * 1024 * 1024 + 1], "That file is larger than 20 MB."),
        (&[0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255, 1, 2, 3], "That file could not be read as an SVG."),
    ];
    for (bytes, said) in cases {
        let mut h = H::with_file("x.svg", bytes);
        h.ty(&["SVGIN"]);
        assert_eq!(h.printed(), [said]);
        assert!(!h.eng.busy() && h.eng.doc().count() == 0 && h.undo_labels().is_empty());
    }
    // this port's bounds end the same way: nesting past 1,024 levels, a zip that unpacks past 20 MB
    let deep = format!("<svg>{}<line x2=\"1\"/>", "<g>".repeat(5000));
    let mut h = H::with_file("deep.svg", deep.as_bytes());
    h.ty(&["SVGIN"]);
    assert_eq!(h.printed(), ["That file could not be read as an SVG."]);
    let bomb = gzip(&vec![b' '; 21 * 1024 * 1024]);
    let mut h = H::with_file("bomb.svgz", &bomb);
    h.ty(&["SVGIN"]);
    assert_eq!(h.printed(), ["That file is larger than 20 MB."]);
}

/// A zipped file (.svgz) opens the same way. Expected: the case "zipped" under node (the plan again).
#[test]
fn svgin_opens_a_zipped_file() {
    let mut h = H::with_file("zipped.svgz", &gzip(PLAN.as_bytes()));
    h.ty(&["SVGIN", "1000,500"]);
    assert_eq!(h.printed()[0], "Placed 6 objects from zipped.svgz.");
    assert_eq!(h.eng.doc().count(), 6);
}

/// The file: a host without a picker hears what the command is for (the reference prints its help where there is no
/// page); a picker that answers later is waited for; no file picked ends the command without a word; Esc at the point
/// places nothing and takes the outline away.
#[test]
fn svgin_and_the_host_s_file_picker() {
    let mut h = H::make(Doc::new(), Picker::Absent, None);
    h.ty(&["SVGIN"]);
    assert_eq!(h.printed(), ["Bring in an SVG file as lines, arcs, circles, polylines and splines you can edit, loose or as one block"]);
    assert!(!h.eng.busy());

    let mut h = H::make(Doc::new(), Picker::Later, None);
    h.ty(&["SVGIN"]);
    assert!(h.eng.busy());
    assert_eq!(h.prompt(), "Bring in an SVG drawing:");
    h.eng.deliver_files(vec![PickedFile { name: "plan.svg".into(), bytes: PLAN.as_bytes().to_vec() }]);
    assert_eq!(h.prompt(), POINT);
    h.ty(&["0,0"]);
    assert_eq!(h.eng.doc().count(), 6);

    let mut h = H::make(Doc::new(), Picker::Later, None);
    h.ty(&["SVGIN"]);
    h.eng.deliver_files(Vec::new());
    assert!(!h.eng.busy() && h.printed().is_empty());

    let mut h = H::make(Doc::new(), Picker::Now, None);
    h.ty(&["SVGIN"]);
    assert!(!h.eng.busy() && h.printed().is_empty());

    let mut h = H::with_file("plan.svg", PLAN.as_bytes());
    h.ty(&["SVGIN"]);
    assert_eq!(h.preview().len(), 1);
    assert!(h.eng.escape());
    assert!(!h.eng.busy() && h.eng.doc().count() == 0 && h.undo_labels().is_empty());
    assert!(h.preview().is_empty());
}
