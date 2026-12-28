//! JS-oracle tests for `cc_m3d::acis_model` (acis/model.js at modelcraft-0.17.0, run under Node, on tokens.js). Expected
//! values are the Node output in `data/acis_model_oracle.json`, made with
//!   node oracle_model.mjs > apps/modelcraft/m3d/tests/data/acis_model_oracle.json
//! (the script runs `tokenize` and `decode` on the ACIS test solids of the 0.17.0 tree (`tests/tools/acis/fixtures.mjs`,
//! SAT text and SAB bytes, versions 400, 700 and 21500, with planes, cones, spheres, tori, B-spline surfaces and curves)
//! and on 252 damaged copies of nine of them). Every record's decoded object is written as one line of text (kind and
//! fields, numbers as JS prints them); the lines are hashed with FNV-1a over UTF-16 units and compared with the digest,
//! together with the record count, the number of records that decoded and the number of bodies.

use cc_m3d::acis_geom::{AcisCurve, AcisSurface, Bs3};
use cc_m3d::acis_model::{Cur, decode, read_bs, read_knots};
use cc_m3d::acis_tess::{Dec, Geo};
use cc_m3d::acis_tokens::{Field, Input, tokenize};
use cc_m3d::js;
use serde_json::Value;

const ORACLE: &str = include_str!("data/acis_model_oracle.json");

fn b64(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let (mut acc, mut n) = (0u32, 0);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        acc = (acc << 6) | u32::from(v);
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push(((acc >> n) & 0xFF) as u8);
        }
    }
    out
}
fn latin1_bytes(s: &str) -> Vec<u8> {
    s.chars().map(|c| c as u32 as u8).collect()
}
fn apply_ops(base: &[u8], ops: &Value) -> Vec<u8> {
    let mut b = base.to_vec();
    for o in ops.as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        if let Some(k) = o["cut"].as_u64() {
            b.truncate(k as usize);
        } else if let Some(a) = o["set"].as_array() {
            let pos = a[0].as_u64().unwrap_or(0) as usize;
            for (i, v) in a[1].as_array().map(|x| x.as_slice()).unwrap_or(&[]).iter().enumerate() {
                if let Some(slot) = b.get_mut(pos + i) {
                    *slot = v.as_u64().unwrap_or(0) as u8;
                }
            }
        } else if let Some(a) = o["del"].as_array() {
            let pos = (a[0].as_u64().unwrap_or(0) as usize).min(b.len());
            let n = (a[1].as_u64().unwrap_or(0) as usize).min(b.len() - pos);
            b.drain(pos..pos + n);
        } else if let Some(a) = o["ins"].as_array() {
            let pos = (a[0].as_u64().unwrap_or(0) as usize).min(b.len());
            let s = latin1_bytes(a[1].as_str().unwrap_or(""));
            b.splice(pos..pos, s);
        }
    }
    b
}
fn fnv(s: &str) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for u in s.encode_utf16() {
        h ^= u32::from(u);
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

fn s(x: f64) -> String {
    js::num_str(x)
}
fn so(x: Option<f64>) -> String {
    x.map_or("~".to_string(), s)
}
fn t(b: bool) -> String {
    (if b { "T" } else { "F" }).to_string()
}
fn v(x: [f64; 3]) -> String {
    format!("{} {} {}", s(x[0]), s(x[1]), s(x[2]))
}
fn vo(x: Option<[f64; 3]>) -> String {
    x.map_or("~".to_string(), v)
}
fn bsc(b: &Option<Bs3>) -> String {
    match b {
        None => "~".to_string(),
        Some(b) => {
            let join = |k: &[f64]| k.iter().map(|x| s(*x)).collect::<Vec<_>>().join(" ");
            let ctrl = b.ctrl.iter().map(|p| p.iter().map(|x| s(*x)).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join(";");
            let surf = b.deg_v.is_some();
            [
                "bs".to_string(),
                t(b.rational),
                b.deg_u.to_string(),
                b.deg_v.map_or("~".to_string(), |d| d.to_string()),
                join(&b.knots_u),
                if surf { join(&b.knots_v) } else { "~".to_string() },
                ctrl,
                b.nu.to_string(),
                if surf { b.nv.to_string() } else { "~".to_string() },
            ]
            .join("|")
        }
    }
}
fn canon_obj(o: Option<&Geo>) -> String {
    let Some(o) = o else { return "-".to_string() };
    match o {
        Geo::Body(b) => format!("body {} {} {} {}", b.i, b.lump, b.wire, b.transform),
        Geo::Lump(l) => format!("lump {} {}", l.next, l.shell),
        Geo::Shell(x) => format!("shell {} {} {} {}", x.next, x.subshell, x.face, x.wire),
        Geo::Subshell(x) => format!("subshell {} {} {} {}", x.parent, x.sibling, x.child, x.face),
        Geo::Face(f) => format!("face {} {} {} {} {} {} {}", f.next, f.loop_, f.shell, f.subshell, f.surface, t(f.reversed), t(f.double)),
        Geo::Loop(l) => format!("loop {} {} {}", l.next, l.coedge, l.face),
        Geo::Coedge(c) => format!("coedge {} {} {} {} {} {}", c.next, c.prev, c.partner, c.edge, t(c.reversed), c.owner),
        Geo::Edge(e) => format!("edge {} {} {} {} {} {} {}", e.v0, e.v1, so(e.t0), so(e.t1), e.coedge, e.curve, t(e.reversed)),
        Geo::Vertex(x) => format!("vertex {} {}", x.edge, x.point),
        Geo::Point(p) => format!("point {}", v(*p)),
        Geo::Transform(x) => format!("transform {};{};{} {} {}", v(x.rows[0]), v(x.rows[1]), v(x.rows[2]), v(x.t), s(x.s)),
        Geo::Surface(sf) => match sf {
            AcisSurface::Plane { root, normal, udir, reverse_v } => {
                format!("plane {} {} {} {}", v(*root), v(*normal), vo(*udir), t(*reverse_v))
            }
            AcisSurface::Cone { centre, normal, major, ratio, sin, cos, u_scale, reverse_u } => {
                format!(
                    "cone {} {} {} {} {} {} {} {}",
                    v(*centre),
                    v(*normal),
                    v(*major),
                    s(*ratio),
                    s(*sin),
                    s(*cos),
                    so(*u_scale),
                    t(*reverse_u)
                )
            }
            AcisSurface::Sphere { centre, radius, origin, pole, reverse_v } => {
                format!("sphere {} {} {} {} {}", v(*centre), s(*radius), vo(*origin), vo(*pole), t(*reverse_v))
            }
            AcisSurface::Torus { centre, normal, major, minor, origin, reverse_v } => {
                format!("torus {} {} {} {} {} {}", v(*centre), v(*normal), s(*major), s(*minor), vo(*origin), t(*reverse_v))
            }
            AcisSurface::Spline { reversed, bs, subtype } => format!("spline {} {} {}", t(*reversed), subtype, bsc(bs)),
            AcisSurface::Other { name } => format!("surface-other {name}"),
        },
        Geo::Curve(c) => match c {
            AcisCurve::Straight { root, dir } => format!("straight {} {}", v(*root), v(*dir)),
            AcisCurve::Ellipse { centre, normal, major, ratio } => {
                format!("ellipse {} {} {} {}", v(*centre), v(*normal), v(*major), s(*ratio))
            }
            AcisCurve::Intcurve { reversed, bs, subtype } => format!("intcurve {} {} {}", t(*reversed), subtype, bsc(bs)),
            AcisCurve::Other { name } => format!("curve-other {name}"),
        },
        Geo::Other { kind, name } => format!("other {kind} {name}"),
    }
}
fn summarise(d: &Dec) -> (usize, usize, usize, u32) {
    let lines: Vec<String> = (0..d.records.len()).map(|i| canon_obj(d.objs.get(i).and_then(|o| o.as_ref()))).collect();
    let canon = format!("{}\n#{}|{}", lines.join("\n"), d.bodies.iter().map(|b| b.i.to_string()).collect::<Vec<_>>().join(","), "VER");
    (lines.len(), lines.iter().filter(|l| *l != "-").count(), d.bodies.len(), fnv(&canon))
}

#[test]
fn decode_matches_the_js() {
    let doc: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let bases = &doc["baseList"];
    let cases = doc["cases"].as_array().map(|a| a.as_slice()).unwrap_or(&[]);
    assert!(cases.len() > 250);
    let mut with_spline = 0;
    for c in cases {
        let name = c["name"].as_str().unwrap_or("?");
        let (kind, data) = match c["base"].as_str() {
            Some(b) => (bases[b]["kind"].as_str().unwrap_or(""), bases[b]["data"].as_str().unwrap_or("")),
            None => (c["kind"].as_str().unwrap_or(""), c["data"].as_str().unwrap_or("")),
        };
        let mut bytes = if kind == "sab" { b64(data) } else { latin1_bytes(data) };
        if c["base"].is_string() {
            bytes = apply_ops(&bytes, &c["ops"]);
        }
        let tok = tokenize(Input::Bytes(&bytes));
        let d = decode(&tok);
        // the version is part of the hashed text in the JS (`dec.version`)
        let canon_with_ver = {
            let lines: Vec<String> = (0..d.records.len()).map(|i| canon_obj(d.objs.get(i).and_then(|o| o.as_ref()))).collect();
            format!("{}\n#{}|{}", lines.join("\n"), d.bodies.iter().map(|b| b.i.to_string()).collect::<Vec<_>>().join(","), tok.version)
        };
        let (n, nobj, nbody, _) = summarise(&d);
        let e = &c["expect"];
        assert_eq!(n as u64, e["n"].as_u64().unwrap_or(u64::MAX), "{name} n");
        assert_eq!(nobj as u64, e["nobj"].as_u64().unwrap_or(u64::MAX), "{name} nobj");
        assert_eq!(nbody as u64, e["nbody"].as_u64().unwrap_or(u64::MAX), "{name} nbody");
        assert_eq!(u64::from(fnv(&canon_with_ver)), e["digest"].as_u64().unwrap_or(u64::MAX), "{name} digest");
        if d.objs.iter().any(|o| matches!(o, Some(Geo::Surface(AcisSurface::Spline { bs: Some(_), .. })))) {
            with_spline += 1;
        }
    }
    assert!(with_spline > 10, "B-spline surfaces decoded in {with_spline} cases");
}

#[test]
fn cursor_reads_like_the_js() {
    let f = vec![
        Field::Ptr(4),
        Field::Num(2.0),
        Field::Str("reversed".into()),
        Field::Str("I".into()),
        Field::Bool(true),
        Field::Num(7.0),
        Field::Vec3([1.0, 2.0, 3.0]),
        Field::Num(1e13),
        Field::Str("nope".into()),
    ];
    let mut c = Cur::new(&f, 0);
    assert_eq!(c.ptr(), 4);
    assert_eq!(c.int(), 2.0);
    assert!(c.logical());
    assert_eq!(c.end(), None);
    assert_eq!(c.end(), Some(7.0));
    assert!(!c.bad);
    assert_eq!(c.vec(), [1.0, 2.0, 3.0]);
    assert!(!c.bad);
    // |x| >= 1e12 is refused, the cursor still moves
    assert_eq!(c.num(), 0.0);
    assert!(c.bad);
    c.bad = false;
    assert!(!c.logical());
    assert!(c.bad);
    assert!(c.done());
    assert_eq!(c.next(), None);
    // not a B-spline: nothing is read
    let g = vec![Field::Str("nullbs".into())];
    let mut c = Cur::new(&g, 0);
    assert!(read_bs(&mut c, true).is_none());
    assert_eq!(c.i, 0);
    // knots: (0, 3) (1, 3) of degree 3 → clamped to multiplicity 4
    let k = vec![Field::Num(0.0), Field::Num(3.0), Field::Num(1.0), Field::Num(3.0)];
    let mut c = Cur::new(&k, 0);
    assert_eq!(read_knots(&mut c, 2, 3), Some(vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0]));
    // decreasing knots are refused
    let k = vec![Field::Num(1.0), Field::Num(1.0), Field::Num(0.0), Field::Num(1.0)];
    let mut c = Cur::new(&k, 0);
    assert_eq!(read_knots(&mut c, 2, 3), None);
}
