//! landscape/plant-labels.js (0.17.0): plant label styles and the label placer of the Landscape workspace. No DOM.
//!
//! A label sits at the plant's upper right; when that box would cross another label (or a fixed box) it moves out along the
//! eight directions in a set order, a step at a time, to the first free place, and is joined to its plant by a leader line.
//! Labels are placed from the top left down (y high to low, then x, then id) so the same plan always gives the same labels.

use crate::js::JsHypot;
use serde_json::Value;

use crate::js;

pub const LABEL_STYLES: [&str; 4] = ["text", "keycount", "botanical", "keyleader"];

/// `styleOf(item, ls)`: the style an object uses: its own, else the project's, else `text`.
pub fn style_of(item: Option<&Value>, ls: Option<&Value>) -> String {
    let pick = |v: Option<&Value>| {
        v.and_then(|o| o.get("labelStyle")).and_then(Value::as_str).filter(|s| LABEL_STYLES.contains(s)).map(str::to_string)
    };
    pick(item).or_else(|| pick(ls)).unwrap_or_else(|| "text".to_string())
}

/// The fields `styleLines` reads (`{ key, name, botanical, qty, text }`), as text.
#[derive(Clone, Debug, Default)]
pub struct LabelFields {
    pub key: String,
    pub name: String,
    pub botanical: String,
    pub qty: String,
    pub text: String,
}

/// `styleLines(style, v)`: the label's lines.
pub fn style_lines(style: &str, v: &LabelFields) -> Vec<String> {
    match style {
        "keycount" => vec![format!("{} x{}", v.key, v.qty)],
        "botanical" => [v.botanical.clone(), v.name.clone()].into_iter().filter(|s| !s.is_empty()).collect(),
        "keyleader" => vec![v.key.clone()],
        _ => vec![v.text.clone()],
    }
}

const WIDTH: f64 = 0.58;
const GAP: f64 = 0.25;

/// A box in project units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Box4 {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}

/// `labelBox(lines, h, x, y, align)`.
pub fn label_box(lines: &[String], h: f64, x: f64, y: f64, align: &str) -> Box4 {
    let longest = lines.iter().map(|s| js::len16(s) as f64).fold(1.0, f64::max);
    let w = longest * h * WIDTH;
    let tall = lines.len() as f64 * h * 1.25;
    let x0 = if align == "right" { x - w } else { x };
    Box4 { x0, y0: y - tall + h * 1.0, x1: x0 + w, y1: y + h * 1.0 }
}

fn hit(a: &Box4, b: &Box4, g: f64) -> bool {
    a.x0 < b.x1 + g && b.x0 < a.x1 + g && a.y0 < b.y1 + g && b.y0 < a.y1 + g
}

/// A label request: the plant's centre, its symbol's radius, the lines, and whether it is always on a leader.
#[derive(Clone, Debug)]
pub struct Request {
    pub id: usize,
    pub ax: f64,
    pub ay: f64,
    pub r: f64,
    pub lines: Vec<String>,
    pub leader: bool,
}

/// A placed label.
#[derive(Clone, Debug)]
pub struct Placed {
    pub id: usize,
    pub lines: Vec<String>,
    pub x: f64,
    pub y: f64,
    pub align: &'static str,
    /// `(from, to)` of the leader line, as `((x, y), (x, y))`.
    pub leader: Option<((f64, f64), (f64, f64))>,
    pub bx: Box4,
}

struct Pick {
    x: f64,
    y: f64,
    align: &'static str,
    bx: Box4,
}

fn dirs() -> [(f64, f64); 8] {
    let raw = [(1.0, 1.0), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0), (1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)];
    raw.map(|(x, y): (f64, f64)| {
        let n = x.hypot2(y);
        (x / n, y / n)
    })
}

/// `placeLabels(requests, { h, fixed, max })`: one placed label per request, in the request order.
pub fn place_labels(requests: &[Request], h: f64, fixed: &[Box4], max: usize) -> Vec<Placed> {
    let g = h * GAP;
    let mut order: Vec<&Request> = requests.iter().collect();
    order.sort_by(|a, b| js::ord(b.ay - a.ay).then_with(|| js::ord(a.ax - b.ax)).then_with(|| a.id.to_string().cmp(&b.id.to_string())));
    let mut taken: Vec<Box4> = fixed.to_vec();
    let mut out: Vec<(usize, Placed)> = Vec::new();
    let ds = dirs();
    for (n, q) in order.into_iter().enumerate() {
        let lines = &q.lines;
        let at = |dx: f64, dy: f64| -> Pick {
            let align = if dx < -0.3 { "right" } else { "left" };
            let px = q.ax
                + dx * (q.r + h * 0.4)
                + if dx < -0.3 {
                    -h * 0.3
                } else if dx > 0.3 {
                    h * 0.3
                } else {
                    0.0
                };
            let py = q.ay
                + dy * (q.r + h * 0.4)
                + if dy > 0.3 {
                    0.0
                } else if dy < -0.3 {
                    -h * 1.0
                } else {
                    0.0
                };
            Pick { x: px, y: py, align, bx: label_box(lines, h, px, py, align) }
        };
        let home_x = q.ax + q.r * 0.75;
        let home_y = q.ay + q.r * 0.75;
        let home = Pick { x: home_x, y: home_y, align: "left", bx: label_box(lines, h, home_x, home_y, "left") };
        let mut moved = false;
        let pick: Pick = if n >= max || (!q.leader && !taken.iter().any(|b| hit(&home.bx, b, g))) {
            home
        } else {
            moved = true;
            let mut found: Option<Pick> = None;
            let base = js::max(q.r + h * 0.4, 1e-9);
            'rings: for ring in 0..40 {
                for (dx, dy) in ds {
                    let step = ring as f64 * h * 1.5;
                    let c = at(dx * (1.0 + step / base), dy * (1.0 + step / base));
                    if !taken.iter().any(|b| hit(&c.bx, b, g)) {
                        found = Some(c);
                        break 'rings;
                    }
                }
            }
            found.unwrap_or_else(|| at(1.0, 1.0))
        };
        taken.push(pick.bx);
        let mut leader = None;
        if moved || q.leader {
            let b = pick.bx;
            let tx = js::min(js::max(q.ax, b.x0), b.x1);
            let ty = js::min(js::max(q.ay, b.y0), b.y1);
            let d = (tx - q.ax).hypot2(ty - q.ay);
            if d > q.r + 1e-9 {
                let k = q.r / d;
                leader = Some(((q.ax + (tx - q.ax) * k, q.ay + (ty - q.ay) * k), (tx, ty)));
            }
        }
        out.retain(|(i, _)| *i != q.id);
        out.push((q.id, Placed { id: q.id, lines: lines.clone(), x: pick.x, y: pick.y, align: pick.align, leader, bx: pick.bx }));
    }
    requests.iter().filter_map(|q| out.iter().find(|(i, _)| *i == q.id).map(|(_, p)| p.clone())).collect()
}
