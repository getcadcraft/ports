//! wallmount.js (0.17.0): the Printed hardware kinds that hang a part or tie to it, DOM-free: the tables and defaults, the refusals of every kind's
//! sizes, the sizes each kind derives from its fields (keyhole, cleat, zip ties, board pegs and tongues, the lock tongue, the wire hook, the board
//! joiner's plate, slot plate and clip), the grid of peg places and the closed-form volumes. The keyhole's, slot back's and wall peg's own sizes and
//! refusals are in `slotback`, the slot peg's in `slotpeg`. The solids are `wallmount-mesh.js`.
//! `wallmountProblem` for the `boardpanel` kind asks `boardpanel::board_plan` when the caller has a `holeOf` (`with_hole_of`).
//! Messages are `[key, values?]` arrays. `registerParamField`-style Properties lists are not ported.

use crate::hardware::screw;
use crate::js;
use crate::jv;
use crate::slotback;
use crate::slotpeg;
use serde_json::{Value, json};

pub const WALLMOUNT_KINDS: [&str; 11] =
    ["keyhole", "cleat", "adhesive", "zipslot", "zipanchor", "boardpegs", "boardjoiner", "boardpanel", "slotback", "wallpeg", "slotpeg"];
pub const SLOT_MAX: f64 = 12.0;
pub const CLEAT_SIDES: [&str; 3] = ["both", "wall", "part"];
pub const ZIP_STYLES: [&str; 2] = ["slots", "bridge"];
pub const BEVEL_MIN: f64 = 30.0;
pub const BEVEL_MAX: f64 = 60.0;
pub const PEG_STYLES: [&str; 3] = ["pegs", "wire", "slots"];
pub const PEG_MIN_D: f64 = 2.0;
pub const WIRE_MIN_WALL: f64 = 0.8;
pub const PEG_MAX_COLUMNS: f64 = 6.0;
pub const JOIN_FOR: [&str; 2] = ["round", "slots"];
pub const JOIN_STYLES: [&str; 2] = ["plate", "clip"];
pub const JOIN_MIN_WALL: f64 = 0.8;
pub const JOIN_MAX_ROWS: f64 = 6.0;
pub const JOIN_PEG_SHARE: f64 = 0.8;
pub const JOIN_LEAD_IN: f64 = 0.6;
pub const PEG_MAX_ROWS: f64 = 4.0;
pub const PLACE_KINDS: [char; 3] = ['h', 'p', '-'];
pub const TURN_DIRS: [&str; 2] = ["down", "up"];
pub const PEG_PLACE_EN: [(&str, &str); 14] = [
    ("hardware.ui.pegrows", "Rows"),
    ("hardware.ui.pegplaces_front", "Seen from the front"),
    ("hardware.ui.pegplaces_hint", "Click a place: hook, peg, nothing. Arrow keys move, Space steps."),
    ("hardware.ui.pegplaces_name", "row {row}, column {col}: {kind}"),
    ("hardware.ui.pegplace.h", "hook"),
    ("hardware.ui.pegplace.p", "peg"),
    ("hardware.ui.pegplace.none", "nothing"),
    ("hardware.ui.pegplaces_group", "Places of the pegs"),
    (
        "hardware.err.peg_no_hook",
        "At least one hook is needed: with none, nothing holds the part on the board. Click a place to set it to a hook.",
    ),
    (
        "hardware.err.peg_hooks_clash",
        "The hooks in column {col}, rows {a} and {b}, would meet: a bent end takes {need} mm and the rows are {have} mm apart. Make one of them a peg or nothing, or make the tip shorter.",
    ),
    (
        "hardware.err.peg_rows_short",
        "This face is too short for row {row} of the places: they need {need} mm of height. Move the point up, or set that row to nothing.",
    ),
    ("hardware.ui.facts.hooks_at", "Hooks, mm from the point (across, up): {list}."),
    ("hardware.ui.facts.pegs_at", "Straight pegs, mm from the point (across, up): {list}. Each is {len} mm long."),
    ("hardware.ui.facts.lock_count", "Lock tongues made: {n}."),
];
/// The rest of `PEG_PLACE_EN` (the JS table has 16 entries; Rust arrays of that size are kept short here).
pub const PEG_PLACE_EN_MORE: [(&str, &str); 2] = [
    (
        "hardware.ui.facts.lock_at_places",
        "Lock tongues, each one spacing above its hook, mm from the point (across, up): {list}. Each is {t} mm thick, {w} mm wide and {len} mm long.",
    ),
    (
        "hardware.ui.facts.hook_rows",
        "Hooks stand in more than one row. How the part gets onto the board then has not been worked out: print one and try it.",
    ),
];

/// `pegPlaceStrings()`: the English entries a catalog lacks (`has(key)` says whether it has one), as `(key, text)`.
pub fn peg_place_strings(has: &dyn Fn(&str) -> bool) -> Vec<(&'static str, &'static str)> {
    PEG_PLACE_EN.iter().chain(PEG_PLACE_EN_MORE.iter()).filter(|(k, _)| !has(k)).copied().collect()
}

/// `JOIN_SLOT_DEFAULTS`.
pub fn join_slot_defaults() -> Value {
    json!({"joinFor": "slots", "slotW": 5, "slotH": 15, "spacing": 40, "spacingUp": 40, "holeEdge": 20})
}
/// `SLOT_BOARD_DEFAULTS`.
pub fn slot_board_defaults() -> Value {
    json!({"slotW": 5, "slotH": 15, "spacing": 40, "spacingUp": 40})
}
/// `TONGUE_DEFAULTS`.
pub fn tongue_defaults() -> Value {
    json!({"slotW": 5, "slotH": 15, "tongueT": 4.6, "tongueW": 8, "turnL": 6, "turnDir": "down", "spacing": 40, "spacingUp": 40})
}
/// `LOCK_DEFAULTS`.
pub fn lock_defaults() -> Value {
    json!({"lock": true, "lockCatch": 0.6, "lockT": 1.6, "allow": 0})
}
/// `WALLMOUNT_NUMBERS`.
pub fn wallmount_numbers() -> Vec<&'static str> {
    let mut v = vec![
        "keyD",
        "keyS",
        "travel",
        "lip",
        "pocket",
        "bevel",
        "tieW",
        "tieT",
        "spacing",
        "boardT",
        "wireD",
        "holeEdge",
        "seam",
        "margin",
        "screwSpacing",
        "bossD",
        "standoff",
        "bedW",
        "bedD",
        "slotW",
        "slotH",
        "spacingUp",
        "tongueT",
        "tongueW",
        "turnL",
        "headD",
        "neckD",
        "baseD",
    ];
    v.extend(slotpeg::SLOTPEG_NUMBERS);
    v
}
/// `WALLMOUNT_FIELDS[kind]`.
pub fn wallmount_fields(kind: &str) -> Option<Vec<&'static str>> {
    Some(match kind {
        "keyhole" => vec!["keyD", "keyS", "travel", "lip", "pocket", "clearance", "wall"],
        "cleat" => vec!["length", "height", "thick", "bevel", "holes", "gap", "wall"],
        "adhesive" => vec!["length", "width", "depth", "wall"],
        "zipslot" => vec!["tieW", "tieT", "clearance", "spacing", "length", "wall"],
        "zipanchor" => vec!["tieW", "tieT", "clearance", "length", "wall"],
        "boardpegs" => vec![
            "holeD",
            "wireD",
            "slotW",
            "slotH",
            "tongueT",
            "tongueW",
            "spacing",
            "spacingUp",
            "boardT",
            "clearance",
            "columns",
            "tipH",
            "lockCatch",
            "lockT",
            "allow",
            "turnL",
            "width",
            "wall",
        ],
        "boardjoiner" => vec![
            "holeD",
            "slotW",
            "slotH",
            "spacing",
            "spacingUp",
            "boardT",
            "clearance",
            "holeEdge",
            "seam",
            "rows",
            "thick",
            "reach",
            "length",
            "wall",
        ],
        "boardpanel" => vec![
            "width",
            "height",
            "boardT",
            "holeD",
            "slotW",
            "slotH",
            "spacing",
            "spacingUp",
            "wall",
            "margin",
            "radius",
            "hole",
            "screwSpacing",
            "bossD",
            "standoff",
            "bedW",
            "bedD",
        ],
        "slotback" => slotback::SLOTBACK_FIELDS.to_vec(),
        "wallpeg" => slotback::WALLPEG_FIELDS.to_vec(),
        "slotpeg" => slotpeg::SLOTPEG_FIELDS.to_vec(),
        _ => return None,
    })
}
/// `WALLMOUNT_DEFAULTS[kind]`.
pub fn wallmount_defaults(kind: &str) -> Option<Value> {
    Some(match kind {
        "keyhole" => {
            json!({"op": "cut", "screw": "M4", "keyD": 0, "keyS": 0, "travel": 10, "lip": 1, "pocket": 0, "clearance": 0.4, "wall": 0.6})
        }
        "cleat" => {
            json!({"op": "new", "side": "both", "length": 100, "height": 25, "thick": 6, "bevel": 45, "screw": "M4", "holes": 2, "gap": 8, "wall": 1.2})
        }
        "adhesive" => json!({"op": "cut", "length": 40, "width": 20, "depth": 0.8, "wall": 1.2}),
        "zipslot" => {
            json!({"op": "cut", "zipStyle": "slots", "tieW": 3.6, "tieT": 1.2, "clearance": 0.4, "spacing": 6, "length": 6, "wall": 1.2})
        }
        "zipanchor" => json!({"op": "add", "tieW": 3.6, "tieT": 1.2, "clearance": 0.4, "length": 8, "wall": 1.2}),
        "boardpegs" => {
            json!({"op": "add", "pegStyle": "pegs", "holeD": 6.35, "spacing": 25.4, "boardT": 5, "clearance": 0.35, "columns": 2, "tipH": 4, "lower": true, "wireD": 4, "width": 10, "wall": 1.6})
        }
        "boardjoiner" => {
            json!({"op": "new", "joinStyle": "plate", "holeD": 6.35, "spacing": 25.4, "boardT": 5, "clearance": 0.35, "holeEdge": 12.7, "seam": 0, "rows": 2, "thick": 3, "reach": 12, "length": 40, "wall": 2.4})
        }
        "boardpanel" => {
            json!({"op": "new", "width": 200, "height": 150, "boardT": 5, "holeD": 6.35, "spacing": 25.4, "margin": 8, "radius": 3, "screwHoles": false, "holeMode": "clear", "screw": "M4",
            "hole": 4.5, "holeShape": "countersunk", "screwSpacing": 0, "bossD": 0, "standoff": 10, "bedW": 0, "bedD": 0})
        }
        "slotback" => slotback::slotback_defaults(),
        "wallpeg" => slotback::wallpeg_defaults(),
        "slotpeg" => slotpeg::slotpeg_defaults(),
        _ => return None,
    })
}

fn n(v: &Value, k: &str) -> f64 {
    jv::n(v, k)
}
fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    jv::s(v, k)
}
fn nv(x: f64) -> Value {
    jv::num(x)
}
fn r6(x: f64) -> Value {
    jv::num(js::prec_num(x, 6))
}
fn r6f(x: f64) -> f64 {
    js::prec_num(x, 6)
}
fn pos(x: f64) -> bool {
    x.is_finite() && x > 0.0
}
fn nn(x: f64) -> bool {
    x.is_finite() && x >= 0.0
}
fn pair(key: &str, vals: Option<Value>) -> Option<Value> {
    Some(match vals {
        Some(v) => json!([key, v]),
        None => json!([key]),
    })
}
fn conv(p: Option<(&'static str, Value)>) -> Option<Value> {
    p.map(|(k, v)| if v.is_null() { json!([k]) } else { json!([k, v]) })
}
fn is_int_in(x: f64, lo: f64, hi: f64) -> bool {
    js::is_integer(x) && x >= lo && x <= hi
}

/// `wallmountOps(f)`: the operations a wall-mount kind can have.
pub fn wallmount_ops(f: &Value) -> Vec<&'static str> {
    let kind = s(f, "kind");
    if kind == "boardjoiner" || kind == "boardpanel" {
        return vec!["new"];
    }
    if kind == "keyhole" || kind == "slotback" || kind == "adhesive" || (kind == "zipslot" && s(f, "zipStyle") != "bridge") {
        return vec!["cut"];
    }
    vec!["add", "new"]
}

/// `pegLocked(f)`.
pub fn peg_locked(f: &Value) -> bool {
    s(f, "kind") == "boardpegs" && s(f, "pegStyle") == "pegs" && jv::is_true(f.get("lock"))
}

/// `wallmountShows(f, k)`: whether Properties lists a wall-mount field now.
pub fn wallmount_shows(f: &Value, k: &str) -> bool {
    let kind = s(f, "kind");
    if kind == "slotpeg" {
        return slotpeg::slot_peg_shows(f, k);
    }
    if kind == "boardpanel" && ["holeD", "slotW", "slotH", "spacingUp", "wall"].contains(&k) {
        return if s(f, "boardHoles") == "slot" { k != "holeD" } else { k == "holeD" };
    }
    if kind == "boardpegs" && s(f, "pegStyle") == "slots" {
        return ["slotW", "slotH", "tongueT", "tongueW", "spacing", "spacingUp", "boardT", "clearance", "columns", "turnL"].contains(&k);
    }
    if kind == "boardpanel" {
        return if k == "hole" {
            jv::is_true(f.get("screwHoles")) && s(f, "holeMode") == "typed"
        } else if ["screwSpacing", "bossD", "standoff"].contains(&k) {
            jv::is_true(f.get("screwHoles"))
        } else {
            wallmount_fields("boardpanel").is_some_and(|l| l.contains(&k))
        };
    }
    if kind == "boardjoiner" && s(f, "joinStyle") != "clip" && s(f, "joinFor") == "slots" {
        return ["slotW", "slotH", "spacing", "spacingUp", "boardT", "clearance", "holeEdge", "seam", "rows", "thick", "wall"].contains(&k);
    }
    if kind == "boardjoiner" {
        let l: &[&str] = if s(f, "joinStyle") == "clip" {
            &["boardT", "clearance", "reach", "length", "wall"]
        } else {
            &["holeD", "spacing", "boardT", "clearance", "holeEdge", "seam", "rows", "thick", "wall"]
        };
        return l.contains(&k);
    }
    if kind == "boardpegs" {
        if s(f, "pegStyle") == "wire" {
            return ["wireD", "spacing", "clearance", "width", "wall"].contains(&k);
        }
        let mut l = vec!["holeD", "spacing", "boardT", "clearance", "columns", "tipH"];
        if peg_locked(f) {
            l.extend(["lockCatch", "lockT", "allow"]);
        }
        return l.contains(&k);
    }
    if kind == "zipslot" {
        return if s(f, "zipStyle") == "bridge" { k != "spacing" } else { k != "length" };
    }
    if kind == "cleat" {
        return if k == "holes" {
            s(f, "side") != "part"
        } else if k == "gap" {
            s(f, "side") == "both"
        } else {
            true
        };
    }
    true
}

/// A place of the pegs: `{ row, col, kind, u, v }`.
#[derive(Clone, Debug)]
pub struct Place {
    pub row: f64,
    pub col: f64,
    pub kind: char,
    pub u: f64,
    pub v: f64,
}
impl Place {
    pub fn value(&self) -> Value {
        json!({"row": self.row, "col": self.col, "kind": self.kind.to_string(), "u": nv(self.u), "v": nv(self.v)})
    }
}
/// `tidyPlaces(places, rows, columns, wasColumns = columns)`: cut or pad a place string read as `wasColumns` wide to rows x columns.
pub fn tidy_places(places: Option<&Value>, rows: f64, columns: f64, was_columns: Option<f64>) -> String {
    let was = was_columns.unwrap_or(columns);
    let src: Vec<u16> = places.and_then(Value::as_str).map(|x| x.encode_utf16().collect()).unwrap_or_default();
    let at = |i: f64| -> Option<char> {
        if i >= 0.0 && i.fract() == 0.0 { src.get(i as usize).and_then(|u| char::from_u32(u32::from(*u))) } else { None }
    };
    let mut out = String::new();
    let mut r = 0.0;
    while r < rows && out.len() < 100_000 {
        let first = at(r * was);
        let def = match first {
            Some(c) if PLACE_KINDS.contains(&c) => c,
            _ => {
                if r == 0.0 {
                    'h'
                } else {
                    'p'
                }
            }
        };
        let mut c = 0.0;
        while c < columns && out.len() < 100_000 {
            let ch = if c < was { at(r * was + c) } else { None };
            out.push(match ch {
                Some(x) if PLACE_KINDS.contains(&x) => x,
                _ => def,
            });
            c += 1.0;
        }
        r += 1.0;
    }
    out
}

/// `placesOf(f)`'s answer.
#[derive(Clone, Debug)]
pub struct Grid {
    pub rows: f64,
    pub columns: f64,
    pub places: String,
}
impl Grid {
    pub fn value(&self) -> Value {
        json!({"rows": self.rows, "columns": self.columns, "places": self.places})
    }
}
/// `placesOf(f)`: the grid of places for the old shape (`lower` alone) and the new one (`rows`, `places`).
pub fn places_of(f: &Value) -> Grid {
    let c = n(f, "columns");
    let columns = if js::is_integer(c) && c >= 1.0 { js::min(c, PEG_MAX_COLUMNS) } else { 0.0 };
    let by_lower = if jv::truthy(f.get("lower")) { 2.0 } else { 1.0 };
    let Some(pl) = f.get("places").and_then(Value::as_str) else {
        return Grid { rows: by_lower, columns, places: tidy_places(None, by_lower, columns, Some(0.0)) };
    };
    let len = js::len16(pl) as f64;
    let whole = |w: f64, max: f64| js::is_integer(w) && w >= 1.0 && w <= max;
    let mut rows = if n(f, "rows").is_finite() { js::max(1.0, js::min(PEG_MAX_ROWS, js::round(n(f, "rows")))) } else { by_lower };
    if !whole(len / rows, PEG_MAX_COLUMNS) && columns != 0.0 && whole(len / columns, PEG_MAX_ROWS) {
        rows = len / columns;
    }
    let was = if whole(len / rows, PEG_MAX_COLUMNS) { len / rows } else { columns };
    Grid { rows, columns, places: tidy_places(f.get("places"), rows, columns, Some(was)) }
}
/// `pegPlaceList(f, step)`: the places that carry something.
pub fn peg_place_list(f: &Value, step: f64) -> Vec<Place> {
    let g = places_of(f);
    let chars: Vec<char> = g.places.chars().collect();
    let mut out = Vec::new();
    let mut row = 0.0;
    while row < g.rows {
        let mut col = 0.0;
        while col < g.columns {
            let kind = chars.get((row * g.columns + col) as usize).copied();
            if let Some(k) = kind {
                if k != '-' {
                    out.push(Place {
                        row,
                        col,
                        kind: k,
                        u: ((g.columns - 1.0) / 2.0 - col) * n(f, "spacing"),
                        v: if row != 0.0 { -row * step } else { 0.0 },
                    });
                }
            }
            col += 1.0;
        }
        row += 1.0;
    }
    out
}
/// `placeLists(f, step)` as `(places, JSON)`: places sorted row by row, u ascending, with `hooks`, `pegs`, `upper` and `lowerAt`.
pub fn place_lists(f: &Value, step: f64) -> (Vec<Place>, Value) {
    let mut list = peg_place_list(f, step);
    list.sort_by(|a, b| {
        a.row.partial_cmp(&b.row).unwrap_or(std::cmp::Ordering::Equal).then(a.u.partial_cmp(&b.u).unwrap_or(std::cmp::Ordering::Equal))
    });
    let at = |q: &Place| json!([nv(q.u), nv(q.v)]);
    let v = json!({"places": list.iter().map(Place::value).collect::<Vec<_>>(),
        "hooks": list.iter().filter(|q| q.kind == 'h').map(at).collect::<Vec<_>>(),
        "pegs": list.iter().filter(|q| q.kind == 'p').map(at).collect::<Vec<_>>(),
        "upper": list.iter().filter(|q| q.row == 0.0 && q.kind == 'h').map(at).collect::<Vec<_>>(),
        "lowerAt": list.iter().filter(|q| q.row > 0.0 && q.kind == 'p').map(at).collect::<Vec<_>>()});
    (list, v)
}
fn merge(o: &mut Value, extra: &Value) {
    if let Some(m) = extra.as_object() {
        for (k, v) in m {
            jv::set(o, k, v.clone());
        }
    }
}

/// `hookClash(f, list, step, reach, half)`: a hook's bent end reaching into another hook of the same column.
pub fn hook_clash(list: &[Place], step: f64, reach: f64, half: f64) -> Option<Value> {
    let hooks: Vec<&Place> = list.iter().filter(|q| q.kind == 'h').collect();
    for a in &hooks {
        for b in &hooks {
            if a.col != b.col || !(b.row > a.row) {
                continue;
            }
            let have = (b.row - a.row) * step;
            if reach + half >= have - 1e-9 {
                return pair(
                    "hardware.err.peg_hooks_clash",
                    Some(
                        json!({"col": a.col + 1.0, "a": a.row + 1.0, "b": b.row + 1.0, "need": r6(js::fixed_num(reach + half, 2)), "have": r6(have)}),
                    ),
                );
            }
        }
    }
    None
}

/// `keyholeGeometry(f, SCREWS)` as the JS object.
pub fn keyhole_value(g: &slotback::Keyhole) -> Value {
    json!({"d": nv(g.d), "head": nv(g.head), "entry": nv(g.entry), "slot": nv(g.slot), "travel": nv(g.travel), "lip": nv(g.lip), "pocket": nv(g.pocket), "depth": nv(g.depth)})
}

/// `cleatGeometry(f, SCREWS)`.
pub fn cleat_geometry(f: &Value) -> Value {
    let set = n(f, "thick") / js::tan(n(f, "bevel") * std::f64::consts::PI / 180.0);
    let sc = jv::as_str(f.get("screw")).and_then(screw);
    let d = sc.map_or(f64::NAN, |x| x.d);
    let hd = sc.map_or(f64::NAN, |x| x.clear);
    let dk = 2.0 * d;
    let depth = (dk - hd) / 2.0;
    let back = n(f, "height") - set;
    let holes = n(f, "holes");
    let cnt = if holes > 0.0 { holes } else { 0.0 };
    let len = n(f, "length");
    let mut holes_at = Vec::new();
    let mut i = 0.0;
    while i < cnt && holes_at.len() < 100_000 {
        holes_at.push(nv(-len / 2.0 + len * (i + 0.5) / holes));
        i += 1.0;
    }
    json!({"set": nv(set), "back": nv(back), "hd": nv(hd), "dk": nv(dk), "depth": nv(depth), "holesAt": holes_at, "holeY": nv(-n(f, "height") / 2.0 + back / 2.0)})
}
/// `zipGeometry(f)`.
pub fn zip_geometry(f: &Value) -> Value {
    let ow = n(f, "tieW") + n(f, "clearance");
    let oh = n(f, "tieT") + n(f, "clearance");
    let wl = n(f, "wall");
    json!({"ow": nv(ow), "oh": nv(oh), "web": nv(n(f, "spacing") - oh), "bridgeW": nv(ow + 2.0 * wl), "bridgeH": nv(oh + wl), "anchorW": nv(ow + 2.0 * wl), "anchorH": nv(oh + 2.0 * wl)})
}

/// `pegGeometry(f)`: the pegs' sizes (mm, degrees).
pub fn peg_geometry(f: &Value) -> Value {
    let d = n(f, "holeD") - n(f, "clearance");
    let g = n(f, "clearance");
    let t = n(f, "boardT");
    let r = d / 2.0;
    let radius = if g > 0.0 { r + t * t / (8.0 * g) + g / 2.0 } else { f64::INFINITY };
    let tip = if peg_locked(f) { js::min(n(f, "tipH"), g) } else { n(f, "tipH") };
    let turn = if tip <= radius * (1.0 + 1e-9) { js::acos(js::max(0.0, js::min(1.0, 1.0 - tip / radius))) } else { f64::NAN };
    let straight = t + g;
    let reach = straight + (radius + r) * js::sin(turn);
    let enter = turn + js::asin(js::min(1.0, t / 2.0 / radius));
    let above = radius + ((t + g) * js::cos(enter) - t / 2.0) / js::sin(enter);
    let mut o = json!({"d": nv(d), "tip": nv(tip), "radius": nv(radius), "maxTip": nv(radius), "turn": nv(turn), "straight": nv(straight), "reach": nv(reach), "lowerL": nv(0.8 * t)});
    merge(&mut o, &place_lists(f, n(f, "spacing")).1);
    jv::set(&mut o, "tilt", nv(enter * 180.0 / std::f64::consts::PI));
    jv::set(&mut o, "above", nv(above));
    o
}

/// `lockGeometry(f)`: the lock tongues of round-hole pegs.
pub fn lock_geometry(f: &Value) -> Value {
    let rr = n(f, "holeD") / 2.0;
    let g = n(f, "clearance");
    let t = n(f, "lockT");
    let c = n(f, "lockCatch");
    let tb = n(f, "boardT");
    let corner = rr - g / 4.0;
    let mut top = rr - g / 2.0;
    let mut w = 2.0 * js::sqrt(js::max(0.0, corner * corner - top * top));
    if w < PEG_MIN_D {
        w = PEG_MIN_D;
        top = js::min(top, js::sqrt(js::max(0.0, corner * corner - w * w / 4.0)));
    }
    let length = tb + g + 2.0 * c;
    let peak = tb + g + c;
    let bottom = top - t;
    let engage = c + top - rr;
    let hang = engage - g / 2.0;
    let limit = js::min(n(f, "holeD") - g, top + js::sqrt(js::max(0.0, rr * rr - w * w / 4.0)));
    let strain = 100.0 * 1.5 * t * c / (length * length);
    let al = n(f, "allow");
    let allow = if al > 0.0 { al } else { 0.0 };
    let over = allow > 0.0 && strain > allow + 1e-9;
    let (mut max_catch, mut max_t) = (f64::NAN, f64::NAN);
    if allow > 0.0 {
        let a = tb + g;
        let b = 4.0 * allow * a - 150.0 * t;
        let disc = b * b - 16.0 * allow * allow * a * a;
        if disc >= 0.0 {
            max_catch = (-b - js::sqrt(disc)) / (8.0 * allow);
        }
        max_t = allow * length * length / (150.0 * c);
    }
    let grid = places_of(f);
    let gp: Vec<char> = grid.places.chars().collect();
    let mut list: Vec<Place> = peg_place_list(f, n(f, "spacing"))
        .into_iter()
        .filter(|q| q.kind == 'h' && (q.row == 0.0 || gp.get(((q.row - 1.0) * grid.columns + q.col) as usize) == Some(&'-')))
        .collect();
    list.sort_by(|a, b| {
        a.row.partial_cmp(&b.row).unwrap_or(std::cmp::Ordering::Equal).then(a.u.partial_cmp(&b.u).unwrap_or(std::cmp::Ordering::Equal))
    });
    let at: Vec<Value> = list.iter().map(|q| json!([nv(q.u), nv(q.v + n(f, "spacing"))])).collect();
    json!({"t": nv(t), "c": nv(c), "w": nv(w), "top": nv(top), "bottom": nv(bottom), "length": nv(length), "peak": nv(peak), "deflection": nv(c), "engage": nv(engage), "hang": nv(hang),
        "limit": nv(limit), "minCatch": nv(rr - top + g / 2.0), "strain": nv(strain), "allow": nv(allow), "over": over, "maxCatch": nv(max_catch), "maxT": nv(max_t), "at": at})
}

fn lock_problem(f: &Value) -> Option<Value> {
    if !(pos(n(f, "lockCatch")) && pos(n(f, "lockT")) && n(f, "allow").is_finite() && n(f, "allow") >= 0.0) {
        return pair("hardware.err.positive", None);
    }
    if n(f, "lockT") < WIRE_MIN_WALL - 1e-9 {
        return pair("hardware.err.peg_lock_thin", Some(json!({"t": r6(n(f, "lockT")), "min": WIRE_MIN_WALL})));
    }
    let k = lock_geometry(f);
    let down = |x: f64| r6((x * 100.0 + 1e-6).floor() / 100.0);
    let up = |x: f64| r6((x * 100.0 - 1e-6).ceil() / 100.0);
    let (kt, kc) = (n(&k, "t"), n(&k, "c"));
    if kt + kc > n(&k, "limit") + 1e-9 {
        return pair(
            "hardware.err.peg_lock_pass",
            Some(json!({"t": r6(kt), "c": r6(kc), "hole": r6(n(f, "holeD")), "max": down(js::max(0.0, n(&k, "limit") - kt))})),
        );
    }
    if !(n(&k, "hang") > 1e-9) {
        return pair("hardware.err.peg_lock_shallow", Some(json!({"c": r6(kc), "min": up(n(&k, "minCatch") + 0.01)})));
    }
    let d = n(f, "holeD") - n(f, "clearance");
    if n(f, "spacing") + n(&k, "bottom") <= d / 2.0 + 1e-9 {
        return pair("hardware.err.peg_lock_close", Some(json!({"min": up(d / 2.0 - n(&k, "bottom") + 0.01)})));
    }
    if jv::is_true(k.get("over")) {
        let vals = json!({"e": r6(js::fixed_num(n(&k, "strain"), 2)), "a": r6(n(f, "allow")), "c": down(n(&k, "maxCatch")), "t": down(n(&k, "maxT"))});
        let catch_ok = n(&k, "maxCatch") > n(&k, "minCatch") + 0.01;
        let t_ok = n(&k, "maxT") >= WIRE_MIN_WALL;
        let suffix = if catch_ok && t_ok {
            ""
        } else if catch_ok {
            "_catch"
        } else if t_ok {
            "_t"
        } else {
            "_none"
        };
        let key = match suffix {
            "" => "hardware.err.peg_lock_strain",
            "_catch" => "hardware.err.peg_lock_strain_catch",
            "_t" => "hardware.err.peg_lock_strain_t",
            _ => "hardware.err.peg_lock_strain_none",
        };
        return pair(key, Some(vals));
    }
    None
}

/// `tongueGeometry(f)`: the tongues for a board with slots.
pub fn tongue_geometry(f: &Value) -> Value {
    let (w, th, tb, g) = (n(f, "tongueW"), n(f, "tongueT"), n(f, "boardT"), n(f, "clearance"));
    let (sw, sh) = (n(f, "slotW"), n(f, "slotH"));
    let short = js::min(sw, sh);
    let rs = short / 2.0;
    let over = js::max(0.0, th - js::max(0.0, sw - sh)) / 2.0;
    let room = js::max(0.0, sh - sw) + 2.0 * js::sqrt(js::max(0.0, rs * rs - over * over));
    let play = room - w;
    let least = if play > 0.0 { w / 2.0 + tb * tb / (8.0 * play) + play / 2.0 } else { f64::INFINITY };
    let turn_l = n(f, "turnL");
    let radius = js::max(least, turn_l);
    let turn = js::acos(js::max(0.0, js::min(1.0, 1.0 - turn_l / radius)));
    let straight = tb + g;
    let reach = straight + radius * js::sin(turn) + (w / 2.0) * js::sin(turn);
    let up = s(f, "turnDir") == "up";
    let catches = if up { turn_l + (w / 2.0) * js::cos(turn) - (room - w / 2.0) } else { turn_l - (w / 2.0) * (1.0 - js::cos(turn)) };
    let min_up = if play >= tb / 2.0 { room - w / 2.0 } else { play * least / (least - w / 2.0) };
    let height = w / 2.0 + turn_l + (w / 2.0) * js::cos(turn);
    let tilt = (turn + js::asin(js::min(1.0, tb / 2.0 / radius))) * 180.0 / std::f64::consts::PI;
    let mut o = json!({"w": nv(w), "th": nv(th), "room": nv(room), "play": nv(play), "least": nv(least), "radius": nv(radius), "turn": nv(turn), "straight": nv(straight), "reach": nv(reach),
        "catches": nv(catches), "minUp": nv(min_up), "through": height <= room - g + 1e-9, "lowerL": nv(0.8 * tb), "bendOut": nv(turn_l + (w / 2.0) * js::cos(turn))});
    merge(&mut o, &place_lists(f, n(f, "spacingUp")).1);
    jv::set(&mut o, "tilt", nv(tilt));
    o
}
fn tongue_problem(f: &Value) -> Option<Value> {
    if !TURN_DIRS.contains(&s(f, "turnDir")) {
        return pair("hardware.err.kind", None);
    }
    if !(pos(n(f, "slotW"))
        && pos(n(f, "slotH"))
        && pos(n(f, "tongueT"))
        && pos(n(f, "tongueW"))
        && pos(n(f, "spacing"))
        && pos(n(f, "spacingUp"))
        && pos(n(f, "boardT"))
        && pos(n(f, "turnL"))
        && n(f, "clearance").is_finite())
    {
        return pair("hardware.err.positive", None);
    }
    if !is_int_in(n(f, "columns"), 1.0, PEG_MAX_COLUMNS) {
        return pair("hardware.err.peg_columns", Some(json!({"max": PEG_MAX_COLUMNS})));
    }
    if !(n(f, "clearance") > 0.0) {
        return pair("hardware.err.tongue_fit", None);
    }
    let thin = js::min(n(f, "tongueT"), n(f, "tongueW"));
    if thin < PEG_MIN_D - 1e-9 {
        return pair("hardware.err.tongue_thin", Some(json!({"d": r6(thin), "min": PEG_MIN_D})));
    }
    if n(f, "tongueT") + n(f, "clearance") > n(f, "slotW") + 1e-9 {
        return pair(
            "hardware.err.tongue_thick",
            Some(json!({"t": r6(n(f, "tongueT")), "max": r6(js::max(0.0, n(f, "slotW") - n(f, "clearance"))), "slot": r6(n(f, "slotW"))})),
        );
    }
    let g = tongue_geometry(f);
    if n(&g, "play") < n(f, "clearance") - 1e-9 {
        return pair(
            "hardware.err.tongue_wide",
            Some(
                json!({"w": r6(n(f, "tongueW")), "max": r6((js::max(0.0, n(&g, "room") - n(f, "clearance")) * 100.0).floor() / 100.0), "room": r6((n(&g, "room") * 100.0).floor() / 100.0)}),
            ),
        );
    }
    if n(f, "columns") > 1.0 && n(f, "spacing") <= n(f, "tongueT") + 1e-9 {
        return pair("hardware.err.tongue_close", Some(json!({"min": r6(n(f, "tongueT"))})));
    }
    let grid = places_of(f);
    if grid.rows > 1.0 && n(f, "spacingUp") <= n(f, "tongueW") + 1e-9 {
        return pair("hardware.err.tongue_close", Some(json!({"min": r6(n(f, "tongueW"))})));
    }
    if !grid.places.contains('h') {
        return pair("hardware.err.peg_no_hook", None);
    }
    if s(f, "turnDir") == "up" && !(n(&g, "catches") > 1e-9) {
        return pair("hardware.err.tongue_short", Some(json!({"min": r6((n(&g, "minUp") * 100.0).ceil() / 100.0)})));
    }
    let list = place_lists(f, n(f, "spacingUp")).0;
    hook_clash(&list, n(f, "spacingUp"), n(&g, "bendOut"), n(&g, "w") / 2.0)
}

/// `wireGeometry(f)`.
pub fn wire_geometry(f: &Value) -> Value {
    let slot = n(f, "wireD") + n(f, "clearance");
    let lip = n(f, "wireD");
    json!({"slot": nv(slot), "lip": nv(lip), "top": nv(slot / 2.0 + n(f, "wall")), "depth": nv(2.0 * n(f, "wall") + slot), "restH": nv(n(f, "wall") + n(f, "clearance") / 2.0), "restAt": nv(-n(f, "spacing"))})
}
fn rows_clamped(f: &Value) -> f64 {
    let r = n(f, "rows");
    if js::is_integer(r) && r > 0.0 { js::min(r, JOIN_MAX_ROWS) } else { 0.0 }
}
fn rows_at(nrows: f64, pitch: f64) -> Vec<f64> {
    (0..nrows as usize).map(|i| (i as f64 - (nrows - 1.0) / 2.0) * pitch).collect()
}
fn pairs(v: &[f64], apart: f64) -> Value {
    Value::Array(v.iter().flat_map(|&y| [json!([nv(-apart / 2.0), nv(y)]), json!([nv(apart / 2.0), nv(y)])]).collect())
}
/// `joinPlateGeometry(f)`.
pub fn join_plate_geometry(f: &Value) -> Value {
    let d = n(f, "holeD") - n(f, "clearance");
    let apart = 2.0 * n(f, "holeEdge") + n(f, "seam");
    let nr = rows_clamped(f);
    let rows = rows_at(nr, n(f, "spacing"));
    json!({"d": nv(d), "apart": nv(apart), "pegL": nv(JOIN_PEG_SHARE * n(f, "boardT")), "width": nv(apart + d + 2.0 * n(f, "wall")), "height": nv((nr - 1.0) * n(f, "spacing") + d + 2.0 * n(f, "wall")),
        "thick": nv(n(f, "thick")), "pegs": pairs(&rows, apart)})
}
/// `joinSlotGeometry(f)`.
pub fn join_slot_geometry(f: &Value) -> Value {
    let w = n(f, "slotW") - n(f, "clearance");
    let h = n(f, "slotH") - n(f, "clearance");
    let apart = 2.0 * n(f, "holeEdge") + n(f, "seam");
    let nr = rows_clamped(f);
    let tongue_l = JOIN_PEG_SHARE * n(f, "boardT");
    let lead = js::max(0.0, js::min(js::min(JOIN_LEAD_IN, tongue_l / 2.0), js::min(w / 4.0, h / 4.0)));
    let rows = rows_at(nr, n(f, "spacingUp"));
    json!({"w": nv(w), "h": nv(h), "apart": nv(apart), "tongueL": nv(tongue_l), "lead": nv(lead), "width": nv(apart + w + 2.0 * n(f, "wall")),
        "height": nv((nr - 1.0) * n(f, "spacingUp") + h + 2.0 * n(f, "wall")), "thick": nv(n(f, "thick")), "tongues": pairs(&rows, apart),
        "grid": nv(if n(f, "spacing") > 0.0 { apart / n(f, "spacing") } else { f64::NAN })})
}
/// `joinClipGeometry(f)`.
pub fn join_clip_geometry(f: &Value) -> Value {
    let inside = n(f, "boardT") + n(f, "clearance");
    json!({"inside": nv(inside), "reach": nv(n(f, "reach")), "outW": nv(inside + 2.0 * n(f, "wall")), "outH": nv(n(f, "reach") + n(f, "wall")), "length": nv(n(f, "length"))})
}

fn joiner_problem(f: &Value) -> Option<Value> {
    if !JOIN_STYLES.contains(&s(f, "joinStyle")) {
        return pair("hardware.err.kind", None);
    }
    let wall = n(f, "wall");
    if s(f, "joinStyle") == "clip" {
        if !(pos(n(f, "boardT")) && pos(n(f, "length")) && n(f, "clearance").is_finite() && n(f, "reach").is_finite()) {
            return pair("hardware.err.positive", None);
        }
        if !nn(n(f, "clearance")) {
            return pair("hardware.err.join_fit", Some(json!({"board": r6(n(f, "boardT"))})));
        }
        if !(n(f, "reach") > 0.0) {
            return pair("hardware.err.join_reach", None);
        }
        if !(wall >= JOIN_MIN_WALL - 1e-9) {
            return pair("hardware.err.join_wall", Some(json!({"min": JOIN_MIN_WALL})));
        }
        return None;
    }
    if f.get("joinFor").is_some() && s(f, "joinFor") != "slots" {
        return pair("hardware.err.kind", None);
    }
    let rows = n(f, "rows");
    if s(f, "joinFor") == "slots" {
        if !(pos(n(f, "slotW"))
            && pos(n(f, "slotH"))
            && pos(n(f, "spacing"))
            && pos(n(f, "spacingUp"))
            && pos(n(f, "boardT"))
            && pos(n(f, "holeEdge"))
            && pos(n(f, "thick"))
            && nn(n(f, "seam"))
            && n(f, "clearance").is_finite())
        {
            return pair("hardware.err.positive", None);
        }
        if !is_int_in(rows, 1.0, JOIN_MAX_ROWS) {
            return pair("hardware.err.join_rows", Some(json!({"max": JOIN_MAX_ROWS})));
        }
        if !(n(f, "clearance") > 0.0) {
            return pair("hardware.err.tongue_fit", None);
        }
        let sg = join_slot_geometry(f);
        let thin = js::min(n(&sg, "w"), n(&sg, "h"));
        if thin < PEG_MIN_D - 1e-9 {
            return pair("hardware.err.tongue_thin", Some(json!({"d": r6(js::max(0.0, thin)), "min": PEG_MIN_D})));
        }
        if !(n(f, "thick") >= JOIN_MIN_WALL - 1e-9) {
            return pair("hardware.err.join_thin", Some(json!({"min": JOIN_MIN_WALL})));
        }
        if !(wall >= JOIN_MIN_WALL - 1e-9) {
            return pair("hardware.err.join_margin", Some(json!({"min": JOIN_MIN_WALL})));
        }
        let edge = r6(n(f, "slotW") / 2.0 + JOIN_MIN_WALL);
        if n(f, "holeEdge") < n(f, "slotW") / 2.0 + JOIN_MIN_WALL - 1e-9 {
            return pair(
                "hardware.err.join_slot_edge",
                Some(json!({"edge": r6(n(f, "holeEdge")), "min": edge, "slot": r6(n(f, "slotW")), "wall": JOIN_MIN_WALL})),
            );
        }
        if n(&sg, "apart") <= n(&sg, "w") + 1e-9 {
            return pair("hardware.err.join_slot_touch", Some(json!({"apart": r6(n(&sg, "apart")), "w": r6(n(&sg, "w"))})));
        }
        if rows > 1.0 && n(f, "spacingUp") <= n(&sg, "h") + 1e-9 {
            return pair("hardware.err.tongue_close", Some(json!({"min": r6(n(&sg, "h"))})));
        }
        return None;
    }
    if !(pos(n(f, "holeD"))
        && pos(n(f, "spacing"))
        && pos(n(f, "boardT"))
        && pos(n(f, "holeEdge"))
        && pos(n(f, "thick"))
        && nn(n(f, "seam"))
        && n(f, "clearance").is_finite())
    {
        return pair("hardware.err.positive", None);
    }
    if !is_int_in(rows, 1.0, JOIN_MAX_ROWS) {
        return pair("hardware.err.join_rows", Some(json!({"max": JOIN_MAX_ROWS})));
    }
    if !(n(f, "clearance") > 0.0) {
        return pair("hardware.err.peg_fit", None);
    }
    let g = join_plate_geometry(f);
    if n(&g, "d") < PEG_MIN_D - 1e-9 {
        return pair("hardware.err.peg_thin", Some(json!({"d": r6(js::max(0.0, n(&g, "d"))), "min": PEG_MIN_D})));
    }
    if !(n(f, "thick") >= JOIN_MIN_WALL - 1e-9) {
        return pair("hardware.err.join_thin", Some(json!({"min": JOIN_MIN_WALL})));
    }
    if !(wall >= JOIN_MIN_WALL - 1e-9) {
        return pair("hardware.err.join_margin", Some(json!({"min": JOIN_MIN_WALL})));
    }
    if n(&g, "apart") <= n(&g, "d") + 1e-9 {
        return pair(
            "hardware.err.join_touch",
            Some(json!({"apart": r6(n(&g, "apart")), "d": r6(n(&g, "d")), "edge": r6((n(&g, "d") - n(f, "seam")) / 2.0)})),
        );
    }
    if rows > 1.0 && n(f, "spacing") <= n(&g, "d") + 1e-9 {
        return pair("hardware.err.peg_close", Some(json!({"min": r6(n(&g, "d"))})));
    }
    None
}

fn board_problem(f: &Value) -> Option<Value> {
    if !PEG_STYLES.contains(&s(f, "pegStyle")) || !matches!(f.get("lower"), Some(Value::Bool(_))) {
        return pair("hardware.err.kind", None);
    }
    if s(f, "pegStyle") == "slots" {
        return tongue_problem(f);
    }
    if s(f, "pegStyle") == "wire" {
        if !(pos(n(f, "wireD")) && pos(n(f, "spacing")) && pos(n(f, "width")) && n(f, "clearance").is_finite()) {
            return pair("hardware.err.positive", None);
        }
        if !nn(n(f, "clearance")) {
            return pair(
                "hardware.err.wire_narrow",
                Some(json!({"wire": r6(n(f, "wireD")), "slot": r6(n(f, "wireD") + n(f, "clearance"))})),
            );
        }
        if !(n(f, "wall") >= WIRE_MIN_WALL - 1e-9) {
            return pair("hardware.err.wire_wall", Some(json!({"min": WIRE_MIN_WALL})));
        }
        if jv::truthy(f.get("lower")) && n(f, "spacing") < 2.0 * n(f, "wireD") - 1e-9 {
            return pair("hardware.err.wire_close", Some(json!({"min": r6(2.0 * n(f, "wireD"))})));
        }
        return None;
    }
    if !(pos(n(f, "holeD")) && pos(n(f, "spacing")) && pos(n(f, "boardT")) && n(f, "clearance").is_finite() && pos(n(f, "tipH"))) {
        return pair("hardware.err.positive", None);
    }
    if !is_int_in(n(f, "columns"), 1.0, PEG_MAX_COLUMNS) {
        return pair("hardware.err.peg_columns", Some(json!({"max": PEG_MAX_COLUMNS})));
    }
    if !(n(f, "clearance") > 0.0) {
        return pair("hardware.err.peg_fit", None);
    }
    let g = peg_geometry(f);
    if n(&g, "d") < PEG_MIN_D - 1e-9 {
        return pair("hardware.err.peg_thin", Some(json!({"d": r6(js::max(0.0, n(&g, "d"))), "min": PEG_MIN_D})));
    }
    if n(f, "spacing") <= n(&g, "d") + 1e-9 {
        return pair("hardware.err.peg_close", Some(json!({"min": r6(n(&g, "d"))})));
    }
    if f.get("lock").is_some() && !matches!(f.get("lock"), Some(Value::Bool(_))) {
        return pair("hardware.err.kind", None);
    }
    if !places_of(f).places.contains('h') {
        return pair("hardware.err.peg_no_hook", None);
    }
    if jv::truthy(f.get("lock")) {
        if let Some(bad) = lock_problem(f) {
            return Some(bad);
        }
    } else if !(n(f, "tipH") <= n(&g, "maxTip") + 1e-9) {
        return pair(
            "hardware.err.peg_tip",
            Some(
                json!({"max": r6((n(&g, "maxTip") * 100.0).floor() / 100.0), "hole": r6(n(f, "holeD")), "board": r6(n(f, "boardT")), "d": r6(n(&g, "d"))}),
            ),
        );
    }
    let list = place_lists(f, n(f, "spacing")).0;
    hook_clash(&list, n(f, "spacing"), n(&g, "tip") + (n(&g, "d") / 2.0) * js::cos(n(&g, "turn")), n(&g, "d") / 2.0)
}

/// `wallmountProblem(f, pos, nn, SCREWS, holeOf)`: `[message key, values]` when the sizes cannot make the piece, else none. `with_hole_of` is whether
/// the caller passed `holeOf` (a `boardpanel` is only planned then, as the JS).
pub fn wallmount_problem(f: &Value, with_hole_of: bool) -> Option<Value> {
    let kind = s(f, "kind");
    if !wallmount_ops(f).contains(&s(f, "op")) {
        return pair(
            if kind == "boardjoiner" {
                "hardware.err.join_op"
            } else if kind == "boardpanel" {
                "hardware.err.board_op"
            } else {
                "hardware.err.mount_op"
            },
            None,
        );
    }
    match kind {
        "boardpanel" => {
            return if with_hole_of { crate::boardpanel::board_plan(f, crate::boardpanel::board_sides(64.0)).err() } else { None };
        }
        "boardpegs" => return board_problem(f),
        "slotback" => return conv(slotback::slotback_problem(f)),
        "wallpeg" => return conv(slotback::wallpeg_problem(f)),
        "slotpeg" => return conv(slotpeg::slot_peg_problem(f)),
        "boardjoiner" => return joiner_problem(f),
        _ => {}
    }
    let scr = jv::as_str(f.get("screw")).and_then(screw);
    if kind == "keyhole" {
        if scr.is_none() {
            return pair("hardware.err.kind", None);
        }
        if !(nn(n(f, "keyD")) && nn(n(f, "keyS")) && pos(n(f, "travel")) && pos(n(f, "lip")) && nn(n(f, "pocket")) && nn(n(f, "clearance")))
        {
            return pair("hardware.err.positive", None);
        }
        let g = slotback::keyhole_geometry(f);
        let sn = f.get("screw").cloned().unwrap_or(Value::Null);
        if g.entry < g.head - 1e-9 {
            return pair("hardware.err.key_entry", Some(json!({"min": r6(g.head), "screw": sn})));
        }
        if g.slot < g.d - 1e-9 {
            return pair("hardware.err.key_narrow", Some(json!({"min": r6(g.d), "screw": sn})));
        }
        if g.slot > g.head - 1.0 + 1e-9 {
            return pair("hardware.err.key_loose", Some(json!({"max": r6(g.head - 1.0), "screw": sn})));
        }
        let min = (g.entry + g.slot) / 2.0;
        if g.travel < min - 1e-9 {
            return pair("hardware.err.key_short", Some(json!({"min": r6(min)})));
        }
        return None;
    }
    if kind == "cleat" {
        if !CLEAT_SIDES.contains(&s(f, "side")) {
            return pair("hardware.err.kind", None);
        }
        if s(f, "side") == "both" && f.get("plane").is_some_and(|p| s(p, "kind") == "face") {
            return pair("hardware.err.cleat_both_face", None);
        }
        if !(pos(n(f, "length")) && pos(n(f, "height")) && pos(n(f, "thick"))) {
            return pair("hardware.err.positive", None);
        }
        let bevel = n(f, "bevel");
        if !(bevel.is_finite() && bevel >= BEVEL_MIN && bevel <= BEVEL_MAX) {
            return pair("hardware.err.cleat_bevel", Some(json!({"min": BEVEL_MIN, "max": BEVEL_MAX})));
        }
        let g = cleat_geometry(f);
        let wall = n(f, "wall");
        if n(&g, "back") < wall - 1e-9 {
            return pair("hardware.err.cleat_low", Some(json!({"min": r6(n(&g, "set") + wall)})));
        }
        if !is_int_in(n(f, "holes"), 0.0, 12.0) {
            return pair("hardware.err.positive", None);
        }
        if s(f, "side") != "part" && n(f, "holes") > 0.0 {
            if scr.is_none() {
                return pair("hardware.err.kind", None);
            }
            if n(&g, "depth") > n(f, "thick") - 0.4 + 1e-9 {
                return pair("hardware.err.csk_thin", Some(json!({"min": r6(n(&g, "depth") + 0.4)})));
            }
            if n(&g, "dk") + 2.0 * wall > n(&g, "back") + 1e-9 {
                return pair("hardware.err.cleat_holes_high", Some(json!({"min": r6(n(&g, "set") + n(&g, "dk") + 2.0 * wall)})));
            }
            if n(f, "holes") * (n(&g, "dk") + wall) > n(f, "length") + 1e-9 {
                return pair("hardware.err.csk_many", Some(json!({"max": (n(f, "length") / (n(&g, "dk") + wall)).floor()})));
            }
        }
        return None;
    }
    if kind == "adhesive" {
        return if pos(n(f, "length")) && pos(n(f, "width")) && pos(n(f, "depth")) { None } else { pair("hardware.err.positive", None) };
    }
    if !(pos(n(f, "tieW")) && pos(n(f, "tieT")) && nn(n(f, "clearance"))) {
        return pair("hardware.err.positive", None);
    }
    if kind == "zipslot" {
        if !ZIP_STYLES.contains(&s(f, "zipStyle")) {
            return pair("hardware.err.kind", None);
        }
        if s(f, "zipStyle") == "bridge" {
            return if pos(n(f, "length")) { None } else { pair("hardware.err.positive", None) };
        }
        if !pos(n(f, "spacing")) {
            return pair("hardware.err.positive", None);
        }
        let g = zip_geometry(f);
        if n(&g, "web") < n(f, "wall") - 1e-9 {
            return pair("hardware.err.zip_close", Some(json!({"min": r6(n(&g, "oh") + n(f, "wall"))})));
        }
        return None;
    }
    if pos(n(f, "length")) { None } else { pair("hardware.err.positive", None) }
}

fn keyhole_volume(g: &slotback::Keyhole) -> f64 {
    let (rr, h, l) = (g.entry / 2.0, g.slot / 2.0, g.travel);
    let overlap = h * js::sqrt((rr - h) * (rr + h)) + rr * rr * js::asin(h / rr);
    let face = std::f64::consts::PI * rr * rr + g.slot * l - overlap + std::f64::consts::PI * h * h / 2.0;
    face * g.lip + (std::f64::consts::PI * rr * rr + g.entry * l) * g.pocket
}

/// `wallmountVolume(f, SCREWS, thick = NaN)`: closed-form volume (mm³): what a cut removes from a flat part thick enough to take it, or what an
/// added piece is.
pub fn wallmount_volume(f: &Value, thick: f64) -> f64 {
    let pi = std::f64::consts::PI;
    match s(f, "kind") {
        "keyhole" => return keyhole_volume(&slotback::keyhole_geometry(f)),
        "adhesive" => return n(f, "length") * n(f, "width") * n(f, "depth"),
        "slotback" => {
            let g = slotback::slot_geometry(f);
            let k =
                slotback::keyhole_with(n(f, "neckD"), g.key.entry, g.key.slot, g.key.travel, g.key.lip, g.key.pocket, n(f, "clearance"));
            return g.at.len() as f64 * keyhole_volume(&k);
        }
        "wallpeg" => {
            let g = slotback::wall_peg_geometry(f);
            let (b, r, rr) = (n(f, "baseD") / 2.0, n(&g, "hole") / 2.0, n(&g, "sink") / 2.0);
            let cnt = jv::arr(g.get("at")).len() as f64;
            let base = if jv::is_true(f.get("strip")) {
                (pi * b * b + (cnt - 1.0) * n(f, "spacing") * n(f, "baseD")) * n(f, "baseT")
            } else {
                cnt * pi * b * b * n(f, "baseT")
            };
            let post = pi / 4.0 * (n(f, "neckD") * n(f, "neckD") * n(&g, "neckL") + n(f, "headD") * n(f, "headD") * n(&g, "headH"));
            let hole = pi * r * r * (n(&g, "height") - n(&g, "sinkDepth")) + pi * n(&g, "sinkDepth") / 3.0 * (r * r + r * rr + rr * rr);
            return base + cnt * (post - hole);
        }
        "boardjoiner" => {
            if s(f, "joinStyle") == "clip" {
                let g = join_clip_geometry(f);
                return n(&g, "length") * (n(&g, "outW") * n(&g, "outH") - n(&g, "inside") * n(&g, "reach"));
            }
            if s(f, "joinFor") == "slots" {
                let sg = join_slot_geometry(f);
                let (c, w, h) = (n(&sg, "lead"), n(&sg, "w"), n(&sg, "h"));
                let (w2, h2, a1) = (w - 2.0 * c, h - 2.0 * c, w * h);
                let cnt = jv::arr(sg.get("tongues")).len() as f64;
                return n(&sg, "width") * n(&sg, "height") * n(&sg, "thick")
                    + cnt * (a1 * (n(&sg, "tongueL") - c) + c * (a1 + w2 * h2) / 3.0 + c * (w * h2 + w2 * h) / 6.0);
            }
            let g = join_plate_geometry(f);
            return n(&g, "width") * n(&g, "height") * n(&g, "thick")
                + jv::arr(g.get("pegs")).len() as f64 * pi * n(&g, "d") * n(&g, "d") / 4.0 * n(&g, "pegL");
        }
        "boardpegs" => {
            if s(f, "pegStyle") == "wire" {
                let g = wire_geometry(f);
                let w = n(f, "width");
                let lower = if jv::truthy(f.get("lower")) { w * 2.0 * n(&g, "lip") * n(&g, "restH") } else { 0.0 };
                return w
                    * (n(&g, "depth") * (n(&g, "top") + n(&g, "lip"))
                        - n(&g, "slot") * n(&g, "lip")
                        - pi * n(&g, "slot") * n(&g, "slot") / 8.0)
                    + lower;
            }
            if s(f, "pegStyle") == "slots" {
                let h = tongue_geometry(f);
                return n(&h, "w")
                    * n(&h, "th")
                    * (jv::arr(h.get("hooks")).len() as f64 * (n(&h, "straight") + n(&h, "radius") * n(&h, "turn"))
                        + jv::arr(h.get("pegs")).len() as f64 * n(&h, "lowerL"));
            }
            let g = peg_geometry(f);
            let pegs = pi * n(&g, "d") * n(&g, "d") / 4.0
                * (jv::arr(g.get("hooks")).len() as f64 * (n(&g, "straight") + n(&g, "radius") * n(&g, "turn"))
                    + jv::arr(g.get("pegs")).len() as f64 * n(&g, "lowerL"));
            if !peg_locked(f) {
                return pegs;
            }
            let k = lock_geometry(f);
            return pegs + jv::arr(k.get("at")).len() as f64 * n(&k, "w") * (n(&k, "t") * n(&k, "length") + n(&k, "c") * n(&k, "c"));
        }
        "cleat" => {
            let g = cleat_geometry(f);
            let one = n(f, "length") * n(f, "thick") * (n(f, "height") - n(&g, "set") / 2.0);
            let (r, rr) = (n(&g, "hd") / 2.0, n(&g, "dk") / 2.0);
            let hole = pi * r * r * (n(f, "thick") - n(&g, "depth")) + pi * n(&g, "depth") / 3.0 * (r * r + r * rr + rr * rr);
            let holes = if s(f, "side") == "part" { 0.0 } else { n(f, "holes") * hole };
            return (if s(f, "side") == "both" { 2.0 } else { 1.0 }) * one - holes;
        }
        _ => {}
    }
    let g = zip_geometry(f);
    if s(f, "kind") == "zipanchor" {
        return n(f, "length") * (n(&g, "anchorW") * n(&g, "anchorH") - n(&g, "ow") * n(&g, "oh"));
    }
    if s(f, "zipStyle") == "bridge" {
        return n(f, "length") * (n(&g, "bridgeW") * n(&g, "bridgeH") - n(&g, "ow") * n(&g, "oh"));
    }
    2.0 * n(&g, "ow") * n(&g, "oh") * thick
}
