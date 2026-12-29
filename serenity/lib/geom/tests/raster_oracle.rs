//! raster/trace.js, label and outlines against the 0.17.0 JS: `tests/data/raster_oracle.txt` was written by
//! `tests/data/raster_oracle.mjs` (node, the JS as released); each case holds the input bitmap and what the JS returned.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_geom::raster_trace::{TraceOpts, outlines, trace};
use cc_geom::raster_util::{Bitmap, label};

const DATA: &str = include_str!("data/raster_oracle.txt");

fn num(o: &str, key: &str) -> Option<f64> {
    let k = format!("\"{key}\":");
    let i = o.find(&k)? + k.len();
    let rest = &o[i..];
    let end = rest.find([',', '}']).unwrap();
    Some(rest[..end].parse().unwrap())
}
fn flag(o: &str, key: &str) -> Option<bool> {
    let k = format!("\"{key}\":");
    let i = o.find(&k)? + k.len();
    Some(o[i..].starts_with("true"))
}
fn win(o: &str) -> Option<[f64; 4]> {
    let i = o.find("\"win\":[")? + 7;
    let e = o[i..].find(']').unwrap();
    let v: Vec<f64> = o[i..i + e].split(',').map(|s| s.parse().unwrap()).collect();
    Some([v[0], v[1], v[2], v[3]])
}

fn close(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    match (a.parse::<f64>(), b.parse::<f64>()) {
        (Ok(x), Ok(y)) => (x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())),
        _ => false,
    }
}
fn same(name: &str, want: &str, got: &str) {
    let (w, g): (Vec<&str>, Vec<&str>) = (want.split_whitespace().collect(), got.split_whitespace().collect());
    assert!(w.len() == g.len() && w.iter().zip(&g).all(|(a, b)| close(a, b)), "{name}:\n want {want}\n got  {got}");
}
fn f(x: f64) -> String {
    format!("{x}")
}

#[test]
fn trace_label_outlines_match_js() {
    let mut lines = DATA.lines().peekable();
    let mut cases = 0;
    while let Some(l) = lines.next() {
        let name = l.strip_prefix("case ").unwrap().to_string();
        let dims: Vec<usize> = lines.next().unwrap().split(' ').skip(1).map(|s| s.parse().unwrap()).collect();
        let (w, h) = (dims[0], dims[1]);
        let mut data = Vec::new();
        for _ in 0..h {
            data.extend(lines.next().unwrap()[2..].bytes().map(|c| c - b'0'));
        }
        let bm = Bitmap { w, h, data };
        let o = lines.next().unwrap()[5..].to_string();
        let opts = TraceOpts {
            win: win(&o),
            tol: num(&o, "tol"),
            min_len: num(&o, "minLen"),
            square_deg: None,
            join_gap: num(&o, "joinGap"),
            arcs: flag(&o, "arcs"),
            text_max: num(&o, "textMax"),
            spur: num(&o, "spur"),
            hatch: flag(&o, "hatch"),
            hatch_len: None,
            hatch_gap: None,
        };
        let first = lines.next().unwrap();
        if let Some(e) = first.strip_prefix("err ") {
            let r = trace(&bm, &opts);
            assert_eq!(r.unwrap_err().message(), e, "{name}");
        } else {
            let r = trace(&bm, &opts).unwrap();
            let mut got: Vec<String> = Vec::new();
            for l in &r.lines {
                got.push(format!("L {} {} {} {}", f(l.x1), f(l.y1), f(l.x2), f(l.y2)));
            }
            for a in &r.arcs {
                got.push(format!("A {}", [a.cx, a.cy, a.r, a.a0, a.a1, a.sx, a.sy, a.ex, a.ey].map(f).join(" ")));
            }
            for t in &r.left.text {
                got.push(format!("T {}", [t.x0, t.y0, t.x1, t.y1, t.n].map(f).join(" ")));
            }
            for t in &r.left.hatch {
                got.push(format!("H {}", [t.x0, t.y0, t.x1, t.y1, t.n].map(f).join(" ")));
            }
            let p = &r.report;
            got.push(format!(
                "R {}",
                [
                    p.win[0],
                    p.win[1],
                    p.win[2],
                    p.win[3],
                    p.tol_px,
                    p.ink,
                    p.skeleton,
                    p.chains,
                    p.spurs,
                    p.lines,
                    p.arcs,
                    p.text_pieces,
                    p.text_pixels,
                    p.hatch_groups,
                    p.hatch_lines,
                    p.merged
                ]
                .map(f)
                .join(" ")
            ));
            // the line already read is the first expected one
            let mut want = vec![first.to_string()];
            while lines.peek().is_some_and(|l| !l.starts_with("B ")) {
                want.push(lines.next().unwrap().to_string());
            }
            assert_eq!(want.len(), got.len(), "{name}: {} lines expected, {} made", want.len(), got.len());
            for (a, b) in want.iter().zip(&got) {
                same(&name, a, b);
            }
        }
        // label and outlines
        let b = lines.next().unwrap();
        let lb = label(&bm);
        same(&name, b, &format!("B {}", lb.count));
        for (min_area, tol, max) in [(1.0, 0.0, 200usize), (5.0, 1.5, 3), (50.0, 0.0, 200)] {
            let head = lines.next().unwrap();
            let n: usize = head.rsplit(' ').next().unwrap().parse().unwrap();
            let os = outlines(&bm, min_area, tol, max);
            assert_eq!(os.len(), n, "{name} outlines {head}");
            for q in &os {
                let want = lines.next().unwrap();
                let mut got = format!(
                    "P {} {} {} {} {} {} {}",
                    f(q.area),
                    i32::from(q.edge),
                    f(q.bbox[0]),
                    f(q.bbox[1]),
                    f(q.bbox[2]),
                    f(q.bbox[3]),
                    q.points.len()
                );
                for p in &q.points {
                    got.push_str(&format!(" {} {}", f(p[0]), f(p[1])));
                }
                same(&format!("{name} outline"), want, &got);
            }
        }
        cases += 1;
    }
    assert!(cases >= 14);
}
