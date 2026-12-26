//! fbx-parse.js (parseFbx) and fbx-write.js (writeFbx, decompose, compose) against the JavaScript's own results.
//!
//! The oracle: `tests/data/fbx_parse_write_oracle.json`, written by
//! `node gen-fbx.mjs > fbx_parse_write_oracle.json` (a script that imports `io/fbx-parse.js`, `io/fbx-write.js` and
//! `exr/zlib.js` from `modelcraft-0.16.0/app`). It holds: the bytes writeFbx wrote for ten scenes (a full one with
//! normals, two UV sets, colours, per-triangle materials, textures; mirrored and sheared nodes; a bad index; a very long
//! name; an empty scene) in both axis modes with the report; decompose / compose of seven matrices; and the parse of 400
//! binary and ASCII files: hand-built version 7000 to 20001 trees (narrow and wide headers, every property type, zlib
//! and stored arrays), arrays with wrong lengths, truncations and single-byte flips of two valid files, impossible
//! sizes, nesting 126 / 130 deep, ASCII files with comments, a byte order mark, over-long ids, `T F Y N`, hex and
//! unreadable numbers, and a dozen broken ones. Parses of long files are compared as a digest (node count, property
//! count, a sum of every number, a hash of every name and text); short ones as the whole tree.

use cc_io_m3d::fbx_parse::{Node, Prop, parse_fbx};
use cc_io_m3d::fbx_write::*;
use serde_json::{Value, json};

mod common;
use common::{arr64, same, unhex};

const ORACLE: &str = include_str!("data/fbx_parse_write_oracle.json");

fn oracle() -> Value {
    serde_json::from_str(ORACLE).expect("oracle")
}
fn f(v: &Value) -> f64 {
    match v {
        Value::String(s) if s == "NaN" => f64::NAN,
        _ => v.as_f64().unwrap_or(f64::NAN),
    }
}
fn fl(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(f).collect()).unwrap_or_default()
}
fn st(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

fn scene_of(j: &Value) -> WScene {
    let mut s = WScene { name: st(&j["name"]), up: st(&j["up"]), ..WScene::default() };
    if j["unit"].is_object() {
        s.unit = Some((st(&j["unit"]["name"]), f(&j["unit"]["cm"])));
    }
    for m in j["materials"].as_array().unwrap_or(&vec![]) {
        s.materials.push(WMaterial {
            id: st(&m["id"]),
            name: st(&m["name"]),
            color: m["color"].is_array().then(|| fl(&m["color"])),
            opacity: m["opacity"].is_number().then(|| f(&m["opacity"])),
            textures: m["textures"]
                .as_array()
                .unwrap_or(&vec![])
                .iter()
                .map(|t| WTexture { slot: st(&t["slot"]), image: st(&t["image"]), uv_set: t["uvSet"].as_str().map(str::to_string) })
                .collect(),
        });
    }
    for m in j["images"].as_array().unwrap_or(&vec![]) {
        s.images.push(WImage { id: st(&m["id"]), name: st(&m["name"]), bytes: unhex(m["bytes"]["bytes"].as_str().unwrap_or("")) });
    }
    for m in j["meshes"].as_array().unwrap_or(&vec![]) {
        let opt = |k: &str| m[k].is_array().then(|| fl(&m[k]));
        s.meshes.push(WMesh {
            id: st(&m["id"]),
            name: st(&m["name"]),
            positions: fl(&m["positions"]),
            indices: fl(&m["indices"]).iter().map(|x| *x as i32).collect(),
            normals: opt("normals"),
            uvs: opt("uvs"),
            uvs2: opt("uvs2"),
            colors: opt("colors"),
            tri_material: opt("triMaterial").map(|v| v.iter().map(|x| *x as i32).collect()),
        });
    }
    for n in j["nodes"].as_array().unwrap_or(&vec![]) {
        s.nodes.push(WNode {
            name: st(&n["name"]),
            parent: n["parent"].as_i64().unwrap_or(-1),
            matrix: n["matrix"].is_array().then(|| fl(&n["matrix"])),
            mesh: n["mesh"].as_str().map(str::to_string),
            materials: n["materials"].as_array().unwrap_or(&vec![]).iter().map(st).collect(),
        });
    }
    s
}

fn date() -> FbxDate {
    FbxDate::from_unix_ms(1_798_290_245_006)
}

fn written(o: &Value, scene: &str, out_up: &str) -> Result<(Vec<u8>, WReport), String> {
    let sc = scene_of(&o["sceneJson"][scene]);
    let opts =
        WOpts { out_up: out_up.into(), date: Some(date()), creator: Some(if scene == "longname" { "  ".into() } else { "tester".into() }) };
    write_fbx(&sc, &opts).map_err(|e| e.to_string())
}

fn report_json(r: &WReport) -> Value {
    json!({"meshes": r.meshes, "triangles": r.triangles, "vertices": r.vertices, "nodes": r.nodes, "materials": r.materials,
        "sheared": r.sheared, "baked": r.baked, "mirrored": r.mirrored, "units": r.units, "unitScaleFactor": r.unit_scale_factor,
        "up": r.up, "sourceUp": r.source_up, "version": r.version})
}

#[test]
fn date_from_ms() {
    let d = date();
    assert_eq!((d.year, d.month, d.day, d.hour, d.minute, d.second, d.ms), (2026, 12, 26, 13, 4, 5, 6));
    let e = FbxDate::from_unix_ms(0);
    assert_eq!((e.year, e.month, e.day), (1970, 1, 1));
    let l = FbxDate::from_unix_ms(951_782_400_000);
    assert_eq!((l.year, l.month, l.day), (2000, 2, 29));
}

#[test]
fn write_fbx_bytes() {
    let o = oracle();
    for w in o["writes"].as_array().expect("writes") {
        let (scene, out_up) = (w["scene"].as_str().expect("s"), w["outUp"].as_str().expect("u"));
        let name = format!("{scene}/{out_up}");
        let got = written(&o, scene, out_up);
        match (&w["res"]["ok"], &w["res"]["err"], got) {
            (ok, _, Ok((bytes, rep))) if ok.is_object() => {
                let want = unhex(ok["hex"].as_str().expect("hex"));
                assert_eq!(bytes.len(), want.len(), "{name}: length");
                if let Some(i) = bytes.iter().zip(&want).position(|(a, b)| a != b) {
                    panic!("{name}: first difference at byte {i}");
                }
                let mut want_rep = ok["report"].clone();
                if want_rep.get("textures").is_none() {
                    want_rep["textures"] = json!(0);
                }
                let mut got_rep = report_json(&rep);
                got_rep["textures"] = json!(rep.textures);
                if let Err(e) = same(&want_rep, &got_rep, &name) {
                    panic!("{e}");
                }
            }
            (_, err, Err(e)) if err.is_string() => assert_eq!(err.as_str().expect("e"), e, "{name}"),
            (a, b, c) => panic!("{name}: expected {a} / {b}, got {:?}", c.map(|x| x.1)),
        }
    }
}

#[test]
fn decompose_compose() {
    let o = oracle();
    for (i, c) in o["decomps"].as_array().expect("decomps").iter().enumerate() {
        let m = fl(&c["m"]);
        let mut a = [0.0; 16];
        a.copy_from_slice(&m);
        let d = decompose(&a);
        let got = json!({"t": d.t, "r": d.r, "s": d.s, "exact": d.exact});
        if let Err(e) = same(&c["d"], &got, &format!("decompose {i}")) {
            panic!("{e}");
        }
        if let Err(e) = same(&c["c"], &json!(compose(&d)), &format!("compose {i}")) {
            panic!("{e}");
        }
    }
}

fn sum_prop(p: &Prop) -> Value {
    match p {
        Prop::Num(v) => json!({"k": "n", "v": v}),
        Prop::Bool(b) => json!({"k": "b", "v": b}),
        Prop::Str(s) => json!({"k": "s", "v": s}),
        Prop::Raw(r) => json!({"k": "r", "hex": r.iter().map(|b| format!("{b:02x}")).collect::<String>()}),
        Prop::Arr(a) => {
            let mut v = arr64(a);
            v["k"] = json!("a");
            v
        }
    }
}
fn sum_node(n: &Node) -> Value {
    json!({"n": n.name, "p": n.props.iter().map(sum_prop).collect::<Vec<_>>(), "c": n.children.iter().map(sum_node).collect::<Vec<_>>()})
}

fn fnv_str(mut h: u32, s: &str) -> u32 {
    for b in s.bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(16_777_619);
    }
    h
}
fn digest(t: &cc_io_m3d::fbx_parse::Tree) -> Value {
    let (mut nodes, mut props, mut nums, mut h) = (0.0, 0.0, 0.0, 2_166_136_261u32);
    fn walk(n: &Node, nodes: &mut f64, props: &mut f64, nums: &mut f64, h: &mut u32) {
        *nodes += 1.0;
        *h = fnv_str(*h, &n.name);
        for p in &n.props {
            *props += 1.0;
            match p {
                Prop::Num(v) => *nums += v,
                Prop::Str(s) => *h = fnv_str(*h, s),
                Prop::Bool(b) => *nums += f64::from(u8::from(*b)),
                Prop::Raw(r) => *nums += r.iter().map(|x| f64::from(*x)).sum::<f64>(),
                Prop::Arr(a) => *nums += a.iter().sum::<f64>(),
            }
        }
        for c in &n.children {
            walk(c, nodes, props, nums, h);
        }
    }
    walk(&t.root, &mut nodes, &mut props, &mut nums, &mut h);
    json!({"binary": t.binary, "version": t.version, "nodes": nodes, "props": props, "nums": nums, "h": h})
}

#[test]
fn parse_fbx_cases() {
    let o = oracle();
    let mut ok = 0;
    let mut errs = 0;
    for c in o["parses"].as_array().expect("parses") {
        let name = c["name"].as_str().expect("name");
        let bytes: Vec<u8> = if let Some(h) = c["hex"].as_str() {
            unhex(h)
        } else {
            let src_name = c["recipe"]["src"].as_str().or(c["src"].as_str()).expect("src");
            let mut b = if let Some((scene, up)) = src_name.split_once('/') {
                written(&o, scene, up).expect("source").0
            } else {
                let h = o["parses"].as_array().expect("p").iter().find(|p| p["name"] == src_name).expect("src file");
                unhex(h["hex"].as_str().expect("hex"))
            };
            let r = &c["recipe"];
            if let Some(cut) = r["cut"].as_u64() {
                b.truncate(cut as usize);
            }
            if let Some(at) = r["flip"].as_u64() {
                b[at as usize] ^= r["xor"].as_u64().expect("xor") as u8;
            }
            b
        };
        let res = parse_fbx(&bytes);
        let full = c["hex"].is_string() && c["digest"].is_null();
        let got = match &res {
            Ok(t) => {
                ok += 1;
                json!({"ok": if full {
                    json!({"binary": t.binary, "version": t.version, "root": sum_node(&t.root)})
                } else { digest(t) }})
            }
            Err(e) => {
                errs += 1;
                json!({"err": e.message})
            }
        };
        if let Err(e) = same(&c["res"], &got, name) {
            panic!("{e}");
        }
    }
    assert!(ok > 80 && errs > 100, "{ok} ok, {errs} refused");
}
