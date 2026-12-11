//! The frames TCIRCLE draws (`tcircle-cmd.js`, CadCraft 0.14.0, MW.163): a circle, slot or rectangle round a text. The
//! reference keeps these functions beside its command; here they are the pure half, and TCIRCLE
//! (`cc-engine/src/cmd/tcircle.rs`) is thin over them.
//!
//! The box is the text's own measured box ([`crate::geom::text_layout`]: its real lines, not a paragraph's frame
//! width) in its turned frame, grown by factor × text height on every side. A circle is centered on it with its
//! diagonal as diameter. A rectangle is the grown box. A slot is the grown box with a half circle added outward on
//! each of its two short sides.
//!
//! The measure is this port's `text_layout`, which lays plain text out as the reference does (the tests compare the
//! boxes with the reference's for one line, several lines, a wrapped paragraph and every attachment). The reference's
//! later measures for inline format codes, right-to-left runs and 8-bit fonts are not in this port, so a text that
//! uses them is framed by its plain layout.

use cc_cad::entity::{Circle, Color, Entity, Geo, Poly, Vertex};
use cc_cad::js;

use crate::geom::text_layout;
use crate::jsmath::JsMath;

/// The offset factor TCIRCLE starts from (`TCIRCLE_OFFSET`).
pub const TCIRCLE_OFFSET: f64 = 0.35;

/// The frame's shape: `C`, `S` or `R`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Circle,
    Slot,
    Rect,
}

impl Shape {
    /// The shape an option key names.
    pub fn from_key(k: &str) -> Option<Shape> {
        match k {
            "C" => Some(Shape::Circle),
            "S" => Some(Shape::Slot),
            "R" => Some(Shape::Rect),
            _ => None,
        }
    }
}

/// What frames of one size keep constant: `W`, `H` or `B`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    Width,
    Height,
    Both,
}

impl Hold {
    /// What an option key names.
    pub fn from_key(k: &str) -> Option<Hold> {
        match k {
            "W" => Some(Hold::Width),
            "H" => Some(Hold::Height),
            "B" => Some(Hold::Both),
            _ => None,
        }
    }
}

/// A text TCIRCLE can frame: it has a height and some words (`framable`).
pub fn framable(e: &Entity) -> bool {
    match &e.geo {
        Geo::Text(t) => t.h > 0.0 && !js::trim(&t.s).is_empty(),
        _ => false,
    }
}

/// A text's grown box: its world center, its size and its turn; `d` is a circle's diameter when frames of one size
/// set it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameBox {
    pub cx: f64,
    pub cy: f64,
    pub w: f64,
    pub h: f64,
    pub rot: f64,
    pub d: Option<f64>,
}

/// The text's box grown by factor × height (`frameBox`); None for an object that is not a text.
pub fn frame_box(e: &Entity, factor: f64) -> Option<FrameBox> {
    let Geo::Text(t) = &e.geo else { return None };
    let [bx, by, bw, bh] = text_layout(t).bx;
    let m = factor * t.h;
    let rot = js::or(t.rot, 0.0);
    let (x, y) = (bx + bw / 2.0, by + bh / 2.0);
    let (c, s) = (rot.jcos(), rot.jsin());
    Some(FrameBox { cx: t.x + x * c - y * s, cy: t.y + x * s + y * c, w: bw + 2.0 * m, h: bh + 2.0 * m, rot, d: None })
}

/// Frames of one size (`constantBoxes`). `hold` is for slots and rectangles; circles take the largest diameter
/// whatever it says. Each frame keeps its own center and turn.
pub fn constant_boxes(boxes: &[FrameBox], shape: Shape, hold: Hold) -> Vec<FrameBox> {
    if boxes.is_empty() {
        return Vec::new();
    }
    let (mut w, mut h, mut d) = (0.0, 0.0, 0.0);
    for b in boxes {
        w = js::max(w, b.w);
        h = js::max(h, b.h);
        d = js::max(d, js::hypot(b.w, b.h));
    }
    if shape == Shape::Circle {
        return boxes.iter().map(|b| FrameBox { d: Some(d), ..*b }).collect();
    }
    boxes
        .iter()
        .map(|b| FrameBox { w: if hold == Hold::Height { b.w } else { w }, h: if hold == Hold::Width { b.h } else { h }, ..*b })
        .collect()
}

/// One box → the frame's geometry (`frameEntity`).
pub fn frame_geo(b: &FrameBox, shape: Shape) -> Geo {
    if shape == Shape::Circle {
        return Geo::Circle(Circle { cx: b.cx, cy: b.cy, r: b.d.unwrap_or_else(|| js::hypot(b.w, b.h)) / 2.0 });
    }
    let (c, s) = (b.rot.jcos(), b.rot.jsin());
    // corners counterclockwise from bottom left; a bulge of 1 on a side is a half circle outward from it
    let corners = [(-b.w / 2.0, -b.h / 2.0), (b.w / 2.0, -b.h / 2.0), (b.w / 2.0, b.h / 2.0), (-b.w / 2.0, b.h / 2.0)];
    // the short sides: left and right (sides 1 and 3) unless the box is taller than wide
    let first = if b.h <= b.w { 1 } else { 0 };
    let pts = corners
        .iter()
        .enumerate()
        .map(|(i, (x, y))| {
            let round = shape == Shape::Slot && (i == first || i == first + 2);
            Vertex::new(b.cx + x * c - y * s, b.cy + x * s + y * c, if round { 1.0 } else { 0.0 })
        })
        .collect();
    Geo::Poly(Poly { pts, closed: Some(true) })
}

/// How the frames are made (`framesFor`'s options).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameOpts {
    pub factor: f64,
    pub shape: Shape,
    pub constant: bool,
    pub hold: Hold,
}

impl Default for FrameOpts {
    fn default() -> Self {
        FrameOpts { factor: TCIRCLE_OFFSET, shape: Shape::Circle, constant: false, hold: Hold::Both }
    }
}

/// The frames for `texts`, each on its text's layer and at its elevation, color ByLayer (`framesFor`). An object that
/// is not a text gets no frame.
pub fn frames_for(texts: &[Entity], o: FrameOpts) -> Vec<Entity> {
    let framed: Vec<(&Entity, FrameBox)> = texts.iter().filter_map(|e| frame_box(e, o.factor).map(|b| (e, b))).collect();
    let mut boxes: Vec<FrameBox> = framed.iter().map(|(_, b)| *b).collect();
    if o.constant {
        boxes = constant_boxes(&boxes, o.shape, o.hold);
    }
    framed
        .iter()
        .zip(&boxes)
        .map(|((e, _), b)| {
            let mut f = Entity::with(frame_geo(b, o.shape), e.layer.clone(), Some(Color::Null));
            if let Some(z) = e.extra.get("z").and_then(serde_json::Value::as_f64)
                && z.is_finite()
                && z != 0.0
            {
                f.extra.insert("z".into(), cc_cad::num(z));
            }
            f
        })
        .collect()
}

#[cfg(test)]
mod tests {
    //! Expected values: the reference's `tcircle-cmd.js` (`framable`, `frameBox`, `constantBoxes`, `frameEntity`,
    //! `framesFor`) run under Node (CadCraft 0.14.0) on the same texts. They pin this port's `text_layout` to the
    //! reference's box for plain text as well.
    use super::*;
    use serde_json::json;
    use std::f64::consts::PI;

    fn texts() -> Vec<Entity> {
        [
            json!({ "type": "text", "layer": "A", "x": 0, "y": 0, "h": 2.5, "s": "ABC" }),
            json!({ "type": "text", "layer": "B", "x": 10, "y": 5, "h": 3, "s": "Hello world", "rot": PI / 6.0, "z": 4 }),
            json!({ "type": "text", "layer": "0", "x": 0, "y": 0, "h": 2.5, "s": "two\nlines" }),
            json!({ "type": "text", "layer": "0", "x": -5, "y": 7, "h": 2.5, "s": "Mid", "ha": "center", "va": "middle" }),
            json!({ "type": "text", "layer": "0", "x": 0, "y": 0, "h": 2.5, "s": "wrap this long text please", "ww": 20 }),
            json!({ "type": "text", "layer": "0", "x": 3, "y": 3, "h": 10, "s": "I", "rot": PI / 2.0, "wf": 0.8 }),
        ]
        .iter()
        .map(Entity::from_value)
        .collect()
    }
    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-9
    }
    fn pts(e: &Entity) -> Vec<(f64, f64, f64)> {
        match &e.geo {
            Geo::Poly(p) => {
                assert_eq!(p.closed, Some(true));
                p.pts.iter().map(|v| (v.x, v.y, v.bulge())).collect()
            }
            other => panic!("not a polyline: {other:?}"),
        }
    }
    fn same(got: &[(f64, f64, f64)], want: &[(f64, f64, f64)]) {
        assert_eq!(got.len(), want.len());
        for (g, w) in got.iter().zip(want) {
            assert!(close(g.0, w.0) && close(g.1, w.1) && g.2 == w.2, "{got:?} is not {want:?}");
        }
    }
    fn circle(e: &Entity) -> (f64, f64, f64) {
        match &e.geo {
            Geo::Circle(c) => (c.cx, c.cy, c.r),
            other => panic!("not a circle: {other:?}"),
        }
    }

    #[test]
    fn a_text_with_a_height_and_words_can_be_framed() {
        assert!(texts().iter().all(framable));
        for v in [
            json!({ "type": "text", "x": 0, "y": 0, "h": 0, "s": "x" }),
            json!({ "type": "text", "x": 0, "y": 0, "h": 2, "s": "   " }),
            json!({ "type": "line", "x1": 0, "y1": 0, "x2": 1, "y2": 1 }),
            json!({ "type": "text", "h": 2 }),
            json!(null),
        ] {
            assert!(!framable(&Entity::from_value(&v)), "{v}");
        }
    }

    #[test]
    fn the_box_is_the_texts_own_grown_by_the_factor() {
        // frameBox(e), frameBox(e, 0), frameBox(e, 1.5): cx, cy, then (w, h) of each, and the turn
        type Row = (f64, f64, [(f64, f64); 3], f64);
        let want: [Row; 6] = [
            (3.579387186629527, 1.25, [(8.908774373259053, 4.25), (7.158774373259054, 2.5), (14.658774373259053, 10.0)], 0.0),
            (
                18.196717872661665,
                11.464428077821506,
                [(22.76155988857939, 5.1), (20.66155988857939, 3.0), (29.66155988857939, 12.0)],
                0.5235987755982988,
            ),
            (
                3.579387186629527,
                -0.8333333333333335,
                [(8.908774373259053, 8.416666666666668), (7.158774373259054, 6.666666666666667), (14.658774373259053, 14.166666666666668)],
                0.0,
            ),
            (-5.0, 7.0, [(7.35933147632312, 4.25), (5.60933147632312, 2.5), (13.10933147632312, 10.0)], 0.0),
            (
                6.965529247910864,
                -2.916666666666667,
                [
                    (15.681058495821729, 12.583333333333334),
                    (13.931058495821729, 10.833333333333334),
                    (21.43105849582173, 18.333333333333336),
                ],
                0.0,
            ),
            (-2.0, 5.0, [(11.0, 17.0), (4.0, 10.0), (34.0, 40.0)], PI / 2.0),
        ];
        for (e, (cx, cy, sizes, rot)) in texts().iter().zip(want) {
            for (factor, (w, h)) in [TCIRCLE_OFFSET, 0.0, 1.5].into_iter().zip(sizes) {
                let b = frame_box(e, factor).expect("a text");
                assert!(close(b.cx, cx) && close(b.cy, cy) && close(b.w, w) && close(b.h, h) && close(b.rot, rot), "{b:?}");
                assert_eq!(b.d, None);
            }
        }
        assert_eq!(frame_box(&Entity::from_value(&json!({ "type": "line", "x1": 0, "y1": 0, "x2": 1, "y2": 1 })), 0.35), None);
    }

    #[test]
    fn the_box_follows_the_texts_attachment_and_line_spacing() {
        // frameBox of two lines at 0.3 rad with ls 1.2, at four attachments: cx, cy (w 9.296935933147633, h 7.4)
        let want = [
            ("right", "top", 1.114445095372468, -6.032861536854392),
            ("left", "bottom", 6.885554904627531, 2.0328615368543916),
            ("center", "baseline", 4.295520206661339, -2.9553364891256058),
            ("right", "middle", 0.22788447538844947, -3.1668520694775735),
        ];
        for (ha, va, cx, cy) in want {
            let e = Entity::from_value(
                &json!({ "type": "text", "layer": "0", "x": 4, "y": -2, "h": 2, "s": "Attach\nme", "ha": ha, "va": va, "rot": 0.3, "ls": 1.2 }),
            );
            let b = frame_box(&e, TCIRCLE_OFFSET).expect("a text");
            assert!(
                close(b.cx, cx) && close(b.cy, cy) && close(b.w, 9.296935933147633) && close(b.h, 7.4) && b.rot == 0.3,
                "{ha} {va}: {b:?}"
            );
        }
    }

    #[test]
    fn circles_slots_and_rectangles_each_their_own_size() {
        let t = texts();
        let circles = frames_for(&t, FrameOpts::default());
        let want = [
            (3.579387186629527, 1.25, 4.93530041724),
            (18.196717872661665, 11.464428077821506, 11.662960693595197),
            (3.579387186629527, -0.8333333333333335, 6.127938858446106),
            (-5.0, 7.0, 4.249184032799716),
            (6.965529247910864, -2.916666666666667, 10.052808977185936),
            (-2.0, 5.0, 10.124228365658293),
        ];
        assert_eq!(circles.len(), 6);
        for (e, w) in circles.iter().zip(want) {
            let c = circle(e);
            assert!(close(c.0, w.0) && close(c.1, w.1) && close(c.2, w.2), "{c:?}");
        }
        // each on its text's layer, color ByLayer, at its text's elevation
        let layers: Vec<Option<&str>> = circles.iter().map(|e| e.layer.as_deref()).collect();
        assert_eq!(layers, [Some("A"), Some("B"), Some("0"), Some("0"), Some("0"), Some("0")]);
        assert!(circles.iter().all(|e| e.color == Some(Color::Null) && e.id.is_none()));
        assert_eq!(circles[1].extra.get("z"), Some(&json!(4)));
        assert!(circles[0].extra.get("z").is_none());

        let slots = frames_for(&t, FrameOpts { shape: Shape::Slot, ..FrameOpts::default() });
        same(
            &pts(&slots[0]),
            &[
                (-0.8749999999999996, -0.875, 0.0),
                (8.033774373259053, -0.875, 1.0),
                (8.033774373259053, 3.375, 0.0),
                (-0.8749999999999996, 3.375, 1.0),
            ],
        );
        same(
            &pts(&slots[1]),
            &[
                (9.61567332602634, 3.56567332602634, 0.0),
                (29.327762419296988, 14.946453270316033, 1.0),
                (26.77776241929699, 19.36318282961667, 0.0),
                (7.06567332602634, 7.982402885326977, 1.0),
            ],
        );
        // a box taller than wide (a turned "I"): the half circles go on its bottom and top
        same(&pts(&slots[5]), &[(6.5, -0.5000000000000006, 1.0), (6.5, 10.5, 0.0), (-10.5, 10.5, 1.0), (-10.5, -0.4999999999999995, 0.0)]);
        let rects = frames_for(&t, FrameOpts { shape: Shape::Rect, ..FrameOpts::default() });
        same(
            &pts(&rects[2]),
            &[
                (-0.8749999999999996, -5.041666666666668, 0.0),
                (8.033774373259053, -5.041666666666668, 0.0),
                (8.033774373259053, 3.3750000000000004, 0.0),
                (-0.8749999999999996, 3.3750000000000004, 0.0),
            ],
        );
        same(
            &pts(&rects[3]),
            &[
                (-8.67966573816156, 4.875, 0.0),
                (-1.3203342618384402, 4.875, 0.0),
                (-1.3203342618384402, 9.125, 0.0),
                (-8.67966573816156, 9.125, 0.0),
            ],
        );
        same(
            &pts(&rects[4]),
            &[
                (-0.875, -9.208333333333334, 0.0),
                (14.806058495821729, -9.208333333333334, 0.0),
                (14.806058495821729, 3.375, 0.0),
                (-0.875, 3.375, 0.0),
            ],
        );
    }

    #[test]
    fn frames_of_one_size_keep_their_own_centers() {
        let t: Vec<Entity> = texts().into_iter().take(3).collect();
        let o = |shape, hold| FrameOpts { shape, constant: true, hold, ..FrameOpts::default() };
        // circles: the largest diameter, whatever is held
        for hold in [Hold::Both, Hold::Width] {
            let c = frames_for(&t, o(Shape::Circle, hold));
            let got: Vec<(f64, f64, f64)> = c.iter().map(circle).collect();
            for (g, w) in got.iter().zip([
                (3.579387186629527, 1.25),
                (18.196717872661665, 11.464428077821506),
                (3.579387186629527, -0.8333333333333335),
            ]) {
                assert!(close(g.0, w.0) && close(g.1, w.1) && close(g.2, 11.662960693595197), "{g:?}");
            }
        }
        // slots holding the width: one width, each its own height
        let sw = frames_for(&t, o(Shape::Slot, Hold::Width));
        same(
            &pts(&sw[0]),
            &[
                (-7.801392757660169, -0.875, 0.0),
                (14.960167130919222, -0.875, 1.0),
                (14.960167130919222, 3.375, 0.0),
                (-7.801392757660169, 3.375, 1.0),
            ],
        );
        same(
            &pts(&sw[2]),
            &[
                (-7.801392757660169, -5.041666666666668, 0.0),
                (14.960167130919222, -5.041666666666668, 1.0),
                (14.960167130919222, 3.3750000000000004, 0.0),
                (-7.801392757660169, 3.3750000000000004, 1.0),
            ],
        );
        // slots holding the height: one height, each its own width
        let sh = frames_for(&t, o(Shape::Slot, Hold::Height));
        same(
            &pts(&sh[0]),
            &[
                (-0.8749999999999996, -2.958333333333334, 0.0),
                (8.033774373259053, -2.958333333333334, 1.0),
                (8.033774373259053, 5.458333333333334, 0.0),
                (-0.8749999999999996, 5.458333333333334, 1.0),
            ],
        );
        same(
            &pts(&sh[1]),
            &[
                (10.444839992693005, 2.1295145314171453, 0.0),
                (30.156929085963657, 13.51029447570684, 1.0),
                (25.94859575263032, 20.799341624225864, 0.0),
                (6.236506659359673, 9.418561679936172, 1.0),
            ],
        );
        // rectangles holding both
        let rb = frames_for(&t, o(Shape::Rect, Hold::Both));
        same(
            &pts(&rb[0]),
            &[
                (-7.801392757660169, -2.958333333333334, 0.0),
                (14.960167130919222, -2.958333333333334, 0.0),
                (14.960167130919222, 5.458333333333334, 0.0),
                (-7.801392757660169, 5.458333333333334, 0.0),
            ],
        );
        same(
            &pts(&rb[1]),
            &[
                (10.444839992693005, 2.1295145314171453, 0.0),
                (30.156929085963657, 13.51029447570684, 0.0),
                (25.94859575263032, 20.799341624225864, 0.0),
                (6.236506659359673, 9.418561679936172, 0.0),
            ],
        );
        assert!(constant_boxes(&[], Shape::Circle, Hold::Both).is_empty());
    }

    #[test]
    fn a_slots_half_circles_go_on_its_short_sides() {
        // frameEntity({ cx: 0, cy: 0, w: 4, h: 10, rot: 0 }, 'S') and the square one
        let tall = FrameBox { cx: 0.0, cy: 0.0, w: 4.0, h: 10.0, rot: 0.0, d: None };
        let Geo::Poly(p) = frame_geo(&tall, Shape::Slot) else { panic!("not a polyline") };
        let got: Vec<(f64, f64, f64)> = p.pts.iter().map(|v| (v.x, v.y, v.bulge())).collect();
        assert_eq!(got, [(-2.0, -5.0, 1.0), (2.0, -5.0, 0.0), (2.0, 5.0, 1.0), (-2.0, 5.0, 0.0)]);
        let square = FrameBox { h: 4.0, ..tall };
        let Geo::Poly(p) = frame_geo(&square, Shape::Slot) else { panic!("not a polyline") };
        let got: Vec<(f64, f64, f64)> = p.pts.iter().map(|v| (v.x, v.y, v.bulge())).collect();
        assert_eq!(got, [(-2.0, -2.0, 0.0), (2.0, -2.0, 1.0), (2.0, 2.0, 0.0), (-2.0, 2.0, 1.0)]);
        assert_eq!(
            (Shape::from_key("S"), Shape::from_key("x"), Hold::from_key("W"), Hold::from_key("")),
            (Some(Shape::Slot), None, Some(Hold::Width), None)
        );
    }
}
