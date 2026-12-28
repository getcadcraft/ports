//! JS-oracle tests for `cc_m3d::acis_read`, `acis_dxf` and `acis_messages` (acis/index.js, dxf.js and messages.js at
//! modelcraft-0.17.0, run under Node). Expected values are the Node output in `data/acis_read_oracle.json`, made with
//!   node oracle_read.mjs > apps/modelcraft/m3d/tests/data/acis_read_oracle.json
//! The script runs `readAcis` and `estimateAcis` on the ACIS test solids of the 0.17.0 tree (`tests/tools/acis/fixtures.mjs`:
//! box, cylinder, frustum, cone, sphere, hemisphere, torus, box with hole, spline patch, region, warped box; SAT text, SAB
//! bytes and base64, versions 400, 700 and 21500), under eight option sets (qualities, sag, longest edge, a low triangle
//! limit, a step), given as text, bytes and the entity forms lib/dwg uses, on odd inputs and on 120 damaged copies of six
//! of them; `addNotDrawn` / `notDrawnText` on five lists; `acisFromDxf`, `acisFromDxfDataStorage`, `b64ToBytes` and
//! `bytesToB64` on hand-made inputs; and `msg` on nine fills. Meshes are compared by counts, sums and an FNV-1a hash of the
//! index lists; floats to 1e-9 (relative, at least 1).

use cc_m3d::acis_dxf::*;
use cc_m3d::acis_messages::{MESSAGES, message, msg, msg_with};
use cc_m3d::acis_read::*;
use cc_m3d::acis_tess::{Opts, QualityIn, QualityInfo};
use cc_m3d::js;
use serde_json::Value;

const ORACLE: &str = include_str!("data/acis_read_oracle.json");
const TOL: f64 = 1e-9;

fn b64(s: &str) -> Vec<u8> {
    b64_to_bytes(s)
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
fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn close(a: f64, b: f64) -> bool {
    if a.is_nan() || b.is_nan() {
        return a.is_nan() && b.is_nan();
    }
    if a.is_infinite() || b.is_infinite() {
        return a == b;
    }
    (a - b).abs() <= TOL * b.abs().max(1.0)
}
/// a number the JS side wrote: null is undefined, "NaN" is NaN
fn jnum(v: &Value) -> Option<f64> {
    match v {
        Value::Null => None,
        Value::String(s) if s == "NaN" => Some(f64::NAN),
        _ => v.as_f64(),
    }
}
fn quality_in(v: &Value) -> QualityIn {
    match v {
        Value::Null => QualityIn::None,
        Value::String(s) => QualityIn::Name(s.clone()),
        q => QualityIn::Custom {
            angle: q["angle"].as_f64().unwrap_or(0.0),
            sag: q["sag"].as_f64().unwrap_or(0.0),
            sag_rel: q["sagRel"].as_f64().unwrap_or(0.0),
            max_edge: q["maxEdge"].as_f64().unwrap_or(0.0),
        },
    }
}
fn opts_of(o: &Value) -> Opts {
    Opts { max_triangles: o["maxTriangles"].as_f64(), step: o["step"].as_f64(), quality: quality_in(&o["quality"]) }
}
fn text_of(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| char::from(b)).collect()
}

fn check_info(label: &str, got: &Option<QualityInfo>, want: &Value) {
    match got {
        None => assert!(want.is_null(), "{label}: none vs {want}"),
        Some(g) => {
            assert_eq!(Some(g.name.as_str()), want["name"].as_str(), "{label} name");
            for (x, k) in [(g.angle, "angle"), (g.sag, "sag"), (g.sag_rel, "sagRel"), (g.max_edge, "maxEdge")] {
                assert!(close(x, want[k].as_f64().unwrap_or(f64::NAN)), "{label} {k}: {x} vs {}", want[k]);
            }
        }
    }
}

fn check_result(name: &str, r: &AcisResult, e: &Value) {
    assert_eq!(r.ok, e["ok"].as_bool().unwrap_or(false), "{name} ok");
    assert_eq!(r.why.as_deref(), e["why"].as_str(), "{name} why");
    assert_eq!(r.format.map(|f| f.name()), e["format"].as_str(), "{name} format");
    assert_eq!(r.version, e["version"].as_i64(), "{name} version");
    assert_eq!(r.product.as_deref(), e["product"].as_str(), "{name} product");
    assert_eq!(r.history, e["history"].as_bool().unwrap_or(false), "{name} history");
    assert_eq!(r.faces as u64, e["faces"].as_u64().unwrap_or(u64::MAX), "{name} faces");
    assert_eq!(r.drawn as u64, e["drawn"].as_u64().unwrap_or(u64::MAX), "{name} drawn");
    assert_eq!(r.triangles, e["triangles"].as_i64().unwrap_or(-1), "{name} triangles");
    assert_eq!(r.limited, e["limited"].as_bool(), "{name} limited");
    check_info(&format!("{name} used"), &r.used, &e["used"]);
    check_info(&format!("{name} asked"), &r.asked, &e["asked"]);
    let nd: Vec<(String, String, u64)> = e["notDrawn"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|x| (x[0].as_str().unwrap_or("").to_string(), x[1].as_str().unwrap_or("").to_string(), x[2].as_u64().unwrap_or(0)))
                .collect()
        })
        .unwrap_or_default();
    let got: Vec<(String, String, u64)> = r.not_drawn.iter().map(|x| (x.reason.clone(), x.what.clone(), x.n as u64)).collect();
    assert_eq!(got, nd, "{name} notDrawn");
    let bodies = e["bodies"].as_array().map(|a| a.as_slice()).unwrap_or(&[]);
    assert_eq!(r.bodies.len(), bodies.len(), "{name} bodies");
    for (i, (b, x)) in r.bodies.iter().zip(bodies).enumerate() {
        let l = format!("{name} body {i}");
        assert_eq!(b.positions.len() as u64, x["npos"].as_u64().unwrap_or(u64::MAX), "{l} npos");
        assert_eq!(b.triangles.len() as u64, x["ntri"].as_u64().unwrap_or(u64::MAX), "{l} ntri");
        assert_eq!(b.face_of.len() as u64, x["nface"].as_u64().unwrap_or(u64::MAX), "{l} nface");
        let sp: f64 = b.positions.iter().sum();
        assert!(close(sp, x["sumPos"].as_f64().unwrap_or(f64::NAN)), "{l} sumPos {sp} vs {}", x["sumPos"]);
        let st: f64 = b.triangles.iter().map(|&t| f64::from(t)).sum();
        assert_eq!(st, x["sumTri"].as_f64().unwrap_or(f64::NAN), "{l} sumTri");
        let sf: f64 = b.face_of.iter().map(|&t| f64::from(t)).sum();
        assert_eq!(sf, x["sumFace"].as_f64().unwrap_or(f64::NAN), "{l} sumFace");
        let ht = b.triangles.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(",");
        assert_eq!(u64::from(fnv(&ht)), x["hash"].as_u64().unwrap_or(u64::MAX), "{l} hash");
        let hf = b.face_of.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(",");
        assert_eq!(u64::from(fnv(&hf)), x["hashF"].as_u64().unwrap_or(u64::MAX), "{l} hashF");
        let faces = x["faces"].as_array().map(|a| a.as_slice()).unwrap_or(&[]);
        assert_eq!(b.faces.len(), faces.len(), "{l} faces");
        for (f, g) in b.faces.iter().zip(faces) {
            assert_eq!(Some(f.surface.as_str()), g[0].as_str(), "{l} surface");
            assert_eq!(Some(f.planar), g[1].as_bool(), "{l} planar");
            assert_eq!(f.loops.as_ref().map(|v| v.len() as u64), g[2].as_u64(), "{l} loops");
        }
        assert_eq!(b.closed, x["closed"].as_bool().unwrap_or(false), "{l} closed");
        assert_eq!(b.sheet, x["sheet"].as_bool().unwrap_or(false), "{l} sheet");
        match (b.volume, jnum(&x["volume"])) {
            (None, None) => {}
            (Some(g), Some(w)) => assert!(close(g, w), "{l} volume {g} vs {w}"),
            (g, w) => panic!("{l} volume {g:?} vs {w:?}"),
        }
        assert!(close(b.area, jnum(&x["area"]).unwrap_or(f64::NAN)), "{l} area {} vs {}", b.area, x["area"]);
        for k in 0..6 {
            assert!(close(b.box_[k], jnum(&x["box"][k]).unwrap_or(f64::NAN)), "{l} box {k}: {} vs {}", b.box_[k], x["box"][k]);
        }
    }
}

fn run_case(c: &Value, bases: &Value) -> (String, Vec<u8>, AcisResult, i64, Vec<i64>) {
    let name = c["name"].as_str().unwrap_or("?").to_string();
    let b = &bases[c["base"].as_str().unwrap_or("")];
    let data = b["data"].as_str().unwrap_or("");
    let mut bytes = if b["kind"].as_str() == Some("sab") { b64(data) } else { latin1_bytes(data) };
    bytes = apply_ops(&bytes, &c["ops"]);
    let text = text_of(&bytes);
    let b64text = bytes_to_b64(&bytes);
    let mode = c["mode"].as_str().unwrap_or("");
    let acis = |bytes: &[u8], text: &str, b64text: &str| -> AcisInOwned {
        match mode {
            "text" => AcisInOwned::Text(text.to_string()),
            "bytes" => AcisInOwned::Bytes(bytes.to_vec()),
            "ent-sat-text" => AcisInOwned::Entity("sat".into(), Some(text.to_string()), None),
            "ent-sat-bytes" => AcisInOwned::Entity("sat".into(), None, Some(bytes.to_vec())),
            "ent-sab-b64" => AcisInOwned::Entity("sab".into(), Some(b64text.to_string()), None),
            "ent-sab-bytes" => AcisInOwned::Entity("sab".into(), None, Some(bytes.to_vec())),
            "ent-none" => AcisInOwned::Entity("sat".into(), None, None),
            "ent-sab-none" => AcisInOwned::Entity("sab".into(), None, None),
            "ent-other-text" => AcisInOwned::Entity("xyz".into(), Some(text.to_string()), None),
            _ => AcisInOwned::Text(String::new()),
        }
    };
    let input = acis(&bytes, &text, &b64text);
    let r = read_acis(&input.as_in(), &if c["opts"].is_null() { Opts::default() } else { opts_of(&c["opts"]) });
    let mut est_total = 0;
    let mut ests = Vec::new();
    if let Some(qs) = c["estq"].as_array() {
        for q in qs {
            let n = estimate_acis(&input.as_in(), &quality_in(q));
            ests.push(n);
            est_total += n;
        }
    }
    (name, bytes, r, est_total, ests)
}

enum AcisInOwned {
    Text(String),
    Bytes(Vec<u8>),
    Entity(String, Option<String>, Option<Vec<u8>>),
}
impl AcisInOwned {
    fn as_in(&self) -> AcisIn<'_> {
        match self {
            AcisInOwned::Text(s) => AcisIn::Text(s),
            AcisInOwned::Bytes(b) => AcisIn::Bytes(b),
            AcisInOwned::Entity(f, t, b) => AcisIn::Entity { format: f, text: t.as_deref(), bytes: b.as_deref() },
        }
    }
}

#[test]
fn read_acis_matches_the_js() {
    let doc: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let bases = &doc["baseList"];
    let cases = doc["cases"].as_array().map(|a| a.as_slice()).unwrap_or(&[]);
    assert!(cases.len() > 250);
    let (mut drawn_cases, mut estimated) = (0, 0);
    for c in cases {
        let (name, _bytes, r, _t, ests) = run_case(c, bases);
        check_result(&name, &r, &c["expect"]);
        if r.ok {
            drawn_cases += 1;
        }
        if let Some(want) = c["est"].as_array() {
            let want: Vec<i64> = want.iter().map(|x| x.as_i64().unwrap_or(-1)).collect();
            assert_eq!(ests, want, "{name} estimates");
            estimated += 1;
        }
    }
    assert!(drawn_cases > 150, "{drawn_cases} cases drew something");
    assert!(estimated > 10);
}

#[test]
fn not_drawn_reports_match_the_js() {
    let doc: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let nds = doc["nd"].as_array().map(|a| a.as_slice()).unwrap_or(&[]);
    let mut acc: Vec<(String, usize)> = Vec::new();
    let to_list = |v: &Value| -> Vec<NotDrawn> {
        v.as_array()
            .map(|a| {
                a.iter()
                    .map(|x| NotDrawn {
                        reason: x["reason"].as_str().unwrap_or("").to_string(),
                        what: x["what"].as_str().unwrap_or("").to_string(),
                        n: x["n"].as_u64().unwrap_or(0) as usize,
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let to_map = |v: &Value| -> Vec<(String, usize)> {
        v.as_array()
            .map(|a| a.iter().map(|x| (x[0].as_str().unwrap_or("").to_string(), x[1].as_u64().unwrap_or(0) as usize)).collect())
            .unwrap_or_default()
    };
    for (i, e) in nds.iter().enumerate() {
        if e["list"].is_array() {
            let list = to_list(&e["list"]);
            assert_eq!(not_drawn_text(&list), e["text"].as_str().unwrap_or("?"), "text {i}");
            let mut m = Vec::new();
            add_not_drawn(&mut m, &list);
            assert_eq!(m, to_map(&e["map"]), "map {i}");
            assert_eq!(not_drawn_text_map(&m), e["mapText"].as_str().unwrap_or("?"), "map text {i}");
            add_not_drawn(&mut acc, &list);
        } else {
            assert_eq!(acc, to_map(&e["acc"]), "accumulated");
            assert_eq!(not_drawn_text_map(&acc), e["accText"].as_str().unwrap_or("?"), "accumulated text");
        }
    }
}

fn pairs(v: &Value) -> Vec<(i64, String)> {
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|p| {
                    let t = match &p[1] {
                        Value::String(s) => s.clone(),
                        Value::Number(n) => js::num_str(n.as_f64().unwrap_or(f64::NAN)),
                        _ => String::new(),
                    };
                    (p[0].as_i64().unwrap_or(-1), t)
                })
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn dxf_and_base64_match_the_js() {
    let doc: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let d = &doc["dxf"];
    let mut found = 0;
    for (i, g) in d["groups"].as_array().map(|a| a.as_slice()).unwrap_or(&[]).iter().enumerate() {
        if g["notarray"].as_bool() == Some(true) {
            continue;
        }
        let got = acis_from_dxf(&pairs(&g["g"]));
        match (&got, &g["out"]) {
            (None, Value::Null) => {}
            (Some(s), o) => {
                assert_eq!(Some(s.format), o["format"].as_str(), "groups {i} format");
                assert_eq!(Some(s.data.as_str()), o["data"].as_str(), "groups {i} data");
                found += 1;
            }
            (g, o) => panic!("groups {i}: {g:?} vs {o}"),
        }
    }
    assert!(found >= 6, "{found}");
    for (i, s) in d["storage"].as_array().map(|a| a.as_slice()).unwrap_or(&[]).iter().enumerate() {
        let got: Vec<(String, String)> = acis_from_dxf_data_storage(&pairs(&s["p"])).into_iter().map(|(k, v)| (k, hex(&v))).collect();
        let want: Vec<(String, String)> = s["out"]
            .as_array()
            .map(|a| a.iter().map(|x| (x[0].as_str().unwrap_or("").to_string(), x[1].as_str().unwrap_or("").to_string())).collect())
            .unwrap_or_default();
        assert_eq!(got, want, "storage {i}");
    }
    for s in d["b64"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let t = s["s"].as_str().unwrap_or("");
        assert_eq!(hex(&b64_to_bytes(t)), s["out"].as_str().unwrap_or("?"), "b64 {t:?}");
    }
    for s in d["b64rt"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let h = s["b"].as_str().unwrap_or("");
        let bytes: Vec<u8> = (0..h.len() / 2).map(|i| u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap_or(0)).collect();
        assert_eq!(bytes_to_b64(&bytes), s["out"].as_str().unwrap_or("?"));
    }
    // (decrypt is covered by the groups above: every 3DSOLID line there went through it)
    assert_eq!(decrypt("^ "), "A");
}

#[test]
fn messages_match_the_js() {
    let doc: Value = serde_json::from_str(ORACLE).unwrap_or(Value::Null);
    let d = &doc["dxf"];
    assert_eq!(MESSAGES.len() as u64, d["nmsg"].as_u64().unwrap_or(0));
    let table = MESSAGES.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("\n");
    assert_eq!(u64::from(fnv(&table)), d["msgHash"].as_u64().unwrap_or(u64::MAX));
    for m in d["msgs"].as_array().map(|a| a.as_slice()).unwrap_or(&[]) {
        let k = m["k"].as_str().unwrap_or("");
        let fill: Vec<(&str, String)> = m["f"]
            .as_object()
            .map(|o| {
                o.iter()
                    .map(|(n, v)| {
                        (
                            n.as_str(),
                            match v {
                                Value::String(s) => s.clone(),
                                _ => js::num_str(v.as_f64().unwrap_or(f64::NAN)),
                            },
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(msg(k, &fill), m["out"].as_str().unwrap_or("?"), "{k}");
    }
    // a page catalog is asked first
    let cat = |k: &str, _f: &[(&str, String)]| if k == "ccacis.q.fine" { Some("Fino".to_string()) } else { None };
    assert_eq!(msg_with("ccacis.q.fine", &[], Some(&cat)), "Fino");
    assert_eq!(msg_with("ccacis.q.coarse", &[], Some(&cat)), "Coarse");
    assert!(message("ccacis.q.fine").is_some() && message("nope").is_none());
}
