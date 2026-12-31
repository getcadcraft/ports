//! JS-oracle test for `cc_m3d::partlink` (partlink/index.js of the 0.17.0 tree, run under Node). Expected values are in
//! `data/partlink_oracle.json`, made with `node tests/oracle_js/o_partlink.mjs > tests/data/partlink_oracle.json`
//! (`MC_APP` names the app folder). Floats to 1e-9. Each case is `{ r }` or `{ err, vars }` as the script's `run` wrote it.

mod smlib_support;

use cc_m3d::partlink::*;
use serde_json::{Value, json};
use smlib_support::*;

const ORACLE: &str = include_str!("data/partlink_oracle.json");

fn nums(v: &Value) -> Vec<f64> {
    v.as_array().map(|a| a.iter().map(|x| x.as_f64().unwrap_or(f64::NAN)).collect()).unwrap_or_default()
}
fn mesh_of(v: &Value) -> Mesh {
    Mesh { positions: nums(&v["p"]), indices: nums(&v["i"]).iter().map(|x| *x as u32).collect() }
}
fn mj(m: &Mesh) -> Value {
    json!({ "p": m.positions, "i": m.indices })
}
fn m4(v: &Value) -> M4 {
    let n = nums(v);
    let mut o = [0.0; 16];
    for (d, s) in o.iter_mut().zip(&n) {
        *d = *s;
    }
    o
}
/// A result as the script's `run` writes it.
fn res<T>(r: Result<T, PartLinkError>, f: impl Fn(T) -> Value) -> Value {
    match r {
        Ok(v) => json!({ "r": f(v) }),
        Err(e) => json!({ "err": e.code, "vars": e.vars }),
    }
}
fn same(name: &str, exp: &Value, got: &Value) {
    assert_same(name, exp, got);
}
fn arr6(a: &[f64]) -> Value {
    json!(a)
}

#[test]
fn matrices() {
    let o = parse(ORACLE);
    let mx = &o["matrices"];
    let (place, scale) = (nums(&mx["place"]), nums(&mx["scale"]));
    let sc = m4(&mx["scale"]);
    let arr = |m: M4| json!(m);
    same("toLocal", &mx["toLocal"], &res(to_local_matrix(&place, None), arr));
    same("toLocalPre", &mx["toLocalPre"], &res(to_local_matrix(&place, Some(&sc)), arr));
    same("fromLocal", &mx["fromLocal"], &res(from_local_matrix(&place, None), arr));
    same("fromLocalPre", &mx["fromLocalPre"], &res(from_local_matrix(&place, Some(&sc)), arr));
    same("singular", &mx["singular"], &res(to_local_matrix(&[0.0; 16], None), arr));
    same("short", &mx["short"], &res(to_local_matrix(&[1.0, 2.0, 3.0], None), arr));
    let mut nan = place.clone();
    nan[15] = f64::NAN;
    same("nan", &mx["nan"], &res(to_local_matrix(&nan, None), arr));
    same("mmul", &mx["mmul"], &json!(mmul(&m4(&mx["place"]), &sc)));
    same("minv", &mx["minv"], &json!(minv(&sc)));
    assert!(minv(&[0.0; 16]).is_none());
    assert!(is_m(&place) && !is_m(&scale[..3]));
    let _ = scale;
}

#[test]
fn local_mesh_cases() {
    let o = parse(ORACLE);
    let lm = &o["localMesh"];
    let place_inv = to_local_matrix(&nums(&o["matrices"]["place"]), None).unwrap();
    let run = |tris: &[f64], m: Option<&M4>, tol: f64| res(local_mesh(tris, m, tol), |x| mj(&x));
    same("plain", &lm["plain"]["r"], &run(&nums(&lm["plain"]["tris"]), None, 0.001));
    same("mapped", &lm["mapped"]["r"], &run(&nums(&lm["mapped"]["tris"]), Some(&place_inv), 0.001));
    same("collapsed", &lm["collapsed"]["r"], &run(&nums(&lm["collapsed"]["tris"]), None, 0.001));
    same("tol", &lm["tol"]["r"], &run(&nums(&lm["tol"]["tris"]), None, 0.5));
    same("ragged", &lm["ragged"]["r"], &run(&[1.0, 2.0, 3.0, 4.0], None, 0.001));
    same("nan", &lm["nan"]["r"], &run(&[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, f64::NAN, 1.0, 0.0], None, 0.001));
    same("empty", &lm["empty"]["r"], &run(&[], None, 0.001));
}

fn stats_j(s: &MeshStats) -> Value {
    json!({ "triangles": s.triangles, "vertices": s.vertices, "box": s.box_, "volume": s.volume, "area": s.area, "closed": s.closed })
}

#[test]
fn mesh_stats_hash_compare() {
    let o = parse(ORACLE);
    let scale = m4(&o["matrices"]["scale"]);
    for (name, c) in o["meshes"].as_object().unwrap() {
        let m = mesh_of(&c["m"]);
        same(&format!("{name}.stats"), &c["stats"], &stats_j(&mesh_stats(&m)));
        assert_eq!(c["hash"].as_str().unwrap(), mesh_hash(&m, 0.01), "{name} hash");
        assert_eq!(c["hash1"].as_str().unwrap(), mesh_hash(&m, 1.0), "{name} hash q=1");
        same(&format!("{name}.mapped"), &c["mapped"], &mj(&map_mesh(&m, &scale)));
    }
    let get = |n: &str| mesh_of(&o["meshes"][n]["m"]);
    for (key, c) in o["compare"].as_object().unwrap() {
        let (a, b) = key.split_once('|').unwrap_or(("cube", "cubeMoved"));
        let tol = if key == "tolBig" { 0.1 } else { 0.01 };
        let r = compare_meshes(&get(a), &get(b), tol);
        let got = json!({
            "same": r.same, "triangles": { "before": r.triangles.0, "after": r.triangles.1 },
            "volume": { "before": r.volume_before, "after": r.volume_after, "change": r.volume_change, "pct": r.volume_pct },
            "size": { "before": r.size_before, "after": r.size_after },
            "box": { "before": arr6(&r.box_before), "after": arr6(&r.box_after), "moved": arr6(&r.moved) },
            "closed": { "before": r.closed.0, "after": r.closed.1 } });
        same(key, c, &got);
    }
}

#[test]
fn codec() {
    let o = parse(ORACLE);
    let tet = mesh_of(&o["meshes"]["tet"]["m"]);
    same("enc64", &o["codec"]["enc64"], &encode_mesh(&tet, false));
    same("enc32", &o["codec"]["enc32"], &encode_mesh(&mesh_of(&o["meshes"]["cubeBig"]["m"]), true));
    let frac = Mesh { positions: vec![0.1, 0.2, 0.3, 1.1, 2.2, 3.3, -0.7, 8.8, 9.9], indices: vec![0, 1, 2] };
    same("enc32frac", &o["codec"]["enc32frac"], &encode_mesh(&frac, true));
    for (name, c) in o["decode"].as_object().unwrap() {
        let m = if name == "nanFloat" {
            Some(&c["mm"])
        } else if c["m"].is_null() {
            None
        } else {
            Some(&c["m"])
        };
        let max = if name == "tooBig" { 2.0 } else { TRIANGLES };
        same(name, &c["r"], &res(decode_mesh(m, max), |x| mj(&x)));
    }
}

fn cinfo(r: Context) -> Value {
    json!({ "meshes": r.meshes.iter().map(|c| json!({ "id": c.id, "name": c.name, "cls": c.cls, "mesh": mj(&c.mesh) })).collect::<Vec<_>>(),
            "omitted": r.omitted, "outside": r.outside, "triangles": r.triangles })
}

#[test]
fn context() {
    let o = parse(ORACLE);
    let els: Vec<ContextElement> = o["context"]["elements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            let b = nums(&e["box"]);
            ContextElement {
                id: e["id"].as_str().unwrap().into(),
                name: e["name"].as_str().unwrap().into(),
                cls: e["cls"].as_str().unwrap().into(),
                box_: [b[0], b[1], b[2], b[3], b[4], b[5]],
                tris: if e["tris"].is_null() { None } else { Some(nums(&e["tris"])) },
                mesh: if e["mesh"].is_null() { None } else { Some(mesh_of(&e["mesh"])) },
            }
        })
        .collect();
    for (name, c) in o["context"]["cases"].as_object().unwrap() {
        let skip_id = c["o"]["skipId"].as_str().map(str::to_string);
        let skip = move |e: &ContextElement| skip_id.as_deref() == Some(e.id.as_str());
        let mut opts = ContextOpts::default();
        if let Some(x) = c["o"]["radius"].as_f64() {
            opts.radius = x;
        }
        if let Some(x) = c["o"]["budget"].as_f64() {
            opts.budget = x;
        }
        if let Some(x) = c["o"]["max"].as_u64() {
            opts.max = x as usize;
        }
        if !c["o"]["toLocal"].is_null() {
            opts.to_local = Some(m4(&c["o"]["toLocal"]));
        }
        if c["o"]["skipId"].is_string() {
            opts.skip = Some(&skip);
        }
        same(name, &c["r"], &res(context_meshes(&els, &[0.0, 0.0, 0.0, 1.0, 1.0, 1.0], &opts), cinfo));
    }
}

#[test]
fn prisms_and_solids() {
    let o = parse(ORACLE);
    let yup = |v: [f64; 3]| [v[0], v[2], -v[1]];
    for (name, c) in o["prism"].as_object().unwrap() {
        let p = clean_prism(&c["in"]);
        same(&format!("{name}.clean"), &c["clean"], &p.as_ref().map_or(Value::Null, Prism::to_json));
        let mapped = p.as_ref().and_then(|p| map_prism(p, &yup));
        same(&format!("{name}.mapped"), &c["mapped"], &mapped.as_ref().map_or(Value::Null, Prism::to_json));
    }
    for (name, c) in o["solid"].as_object().unwrap() {
        same(name, &c["clean"], &clean_solid(&c["in"]).as_ref().map_or(Value::Null, Solid::to_json));
    }
}

fn pkg_json(p: &Package) -> Value {
    json!({
        "link": p.link, "sentAt": p.sent_at, "rev": p.rev,
        "source": { "app": p.source.app, "file": p.source.file, "globalId": p.source.global_id, "ifcClass": p.source.ifc_class, "name": p.source.name,
                    "typeName": p.source.type_name, "storey": p.source.storey, "placement": p.source.placement, "unit": "mm" },
        "mesh": mj(&p.mesh), "hash": p.hash, "volume": p.volume, "closed": p.closed, "box": p.box_,
        "context": p.context.iter().map(|c| json!({ "id": c.id, "name": c.name, "cls": c.cls, "mesh": mj(&c.mesh) })).collect::<Vec<_>>(),
        "omitted": p.omitted, "prism": p.prism.as_ref().map_or(Value::Null, Prism::to_json) })
}
fn ref_json(r: &PartRef) -> Value {
    json!({ "link": r.link, "globalId": r.global_id, "name": r.name, "ifcClass": r.ifc_class, "file": r.file, "hash": r.hash, "rev": r.rev,
            "prism": r.prism.as_ref().map_or(Value::Null, Prism::to_json) })
}
fn from_json(f: &UpdateFrom) -> Value {
    json!({ "app": f.app, "part": f.part, "file": f.file })
}
fn upd_json(u: &Update) -> Value {
    json!({ "link": u.link, "rev": u.rev, "savedAt": u.saved_at, "baseHash": u.base_hash, "note": u.note, "from": from_json(&u.from),
            "mesh": mj(&u.mesh), "hash": u.hash, "volume": u.volume, "closed": u.closed, "box": u.box_,
            "solid": u.solid.as_ref().map_or(Value::Null, Solid::to_json) })
}

#[test]
fn packages() {
    let o = parse(ORACLE);
    let p = &o["package"];
    let mk = &p["make"];
    let ctx: Vec<ContextMesh> = mk["ctx"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| ContextMesh {
            id: c["id"].as_str().unwrap().into(),
            name: c["name"].as_str().unwrap().into(),
            cls: c["cls"].as_str().unwrap().into(),
            mesh: mesh_of(&c["mesh"]),
        })
        .collect();
    let cube = mesh_of(&o["meshes"]["cube"]["m"]);
    let empty = Mesh::default();
    let source = mk["source"].clone();
    let now = mk["now"].as_str().unwrap();
    let make = |link: &str, source: &Value, mesh: &Mesh, omitted: f64, prism: Option<&Value>, rev: f64| {
        res(make_package(&PackageArgs { link, source, mesh, context: &ctx, omitted, prism, rev, now }), |v| v)
    };
    let link = mk["link"].as_str().unwrap();
    same("make", &mk["r"], &make(link, &source, &cube, 3.0, None, 0.0));
    let prism = &p["makePrism"]["prism"];
    same("makePrism", &p["makePrism"]["r"], &make(link, &source, &cube, 3.0, Some(prism), 4.0));
    same("makeBadLink", &p["makeBadLink"]["r"], &make("short", &source, &cube, 3.0, None, 0.0));
    same("makeNoSource", &p["makeNoSource"]["r"], &make(link, &Value::Null, &cube, 3.0, None, 0.0));
    let mut s = source.clone();
    s["globalId"] = json!("");
    same("makeNoGlobal", &p["makeNoGlobal"]["r"], &make(link, &s, &cube, 3.0, None, 0.0));
    let mut s = source.clone();
    s["placement"] = json!([1]);
    same("makeBadPlace", &p["makeBadPlace"]["r"], &make(link, &s, &cube, 3.0, None, 0.0));
    same("makeEmpty", &p["makeEmpty"]["r"], &make(link, &source, &empty, 3.0, None, 0.0));
    same("makeNoApp", &p["makeNoApp"]["r"], &make(link, &p["makeNoApp"]["src"], &cube, 3.0, None, 0.0));
    same("makeOmitted", &p["makeOmitted"]["r"], &make(link, &source, &cube, -4.6, None, 0.0));
    for (name, c) in p.as_object().unwrap() {
        if name.starts_with("read") {
            same(name, &c["r"], &res(read_package(&c["raw"]), |x| pkg_json(&x)));
        }
    }
    let with = read_package(&p["readPrism"]["raw"]).unwrap();
    same("refFromPackage", &p["refFromPackage"], &res(Ok::<_, PartLinkError>(ref_from_package(&with)), |r| ref_json(&r)));
    let plain = read_package(&p["readOk"]["raw"]).unwrap();
    same("refFromPackagePlain", &p["refFromPackagePlain"], &res(Ok::<_, PartLinkError>(ref_from_package(&plain)), |r| ref_json(&r)));
}

#[test]
fn updates() {
    let o = parse(ORACLE);
    let u = &o["update"];
    let cube = mesh_of(&o["meshes"]["cube"]["m"]);
    let big = mesh_of(&u["make"]["mesh"]);
    let now = u["make"]["now"].as_str().unwrap();
    let link = "AbCdEfGh12-_";
    let from = json!({ "app": "", "part": "Bracket", "file": "b.part" });
    let base_hash = u["make"]["baseHash"].as_str().unwrap();
    let solid = u["make"]["solid"].clone();
    let note = "moved\u{7}";
    let mk = |rev: f64, mesh: &Mesh, solid: Option<&Value>| {
        make_update(&UpdateArgs { link, rev, mesh, from: &from, base_hash, note, solid, now })
    };
    same("make", &u["make"]["r"], &mk(2.0, &big, Some(&solid)).unwrap());
    let bare = json!({});
    let plain = |link: &str, rev: f64, mesh: &Mesh, solid: Option<&Value>| {
        make_update(&UpdateArgs { link, rev, mesh, from: &bare, base_hash: "", note: "", solid, now })
    };
    same("makeBadRev", &u["makeBadRev"], &res(plain(link, 0.0, &cube, None), |v| v));
    same("makeRevFrac", &u["makeRevFrac"], &res(plain(link, 1.5, &cube, None), |v| v));
    same("makeBadLink", &u["makeBadLink"], &res(plain("x", 1.0, &cube, None), |v| v));
    same("makeEmpty", &u["makeEmpty"], &res(plain(link, 1.0, &Mesh::default(), None), |v| v));
    let bad = json!({ "kind": "csg", "steps": [{ "op": "add" }] });
    let got = plain(link, 1.0, &cube, Some(&bad)).unwrap();
    assert!(got.get("solid").is_none());
    assert_eq!(u["makeBadSolid"].get("solid"), None);
    for (name, c) in u.as_object().unwrap() {
        if name.starts_with("read") {
            same(name, &c["r"], &res(read_update(&c["raw"]), |x| upd_json(&x)));
        }
    }
}

#[test]
fn refs_axes_ids() {
    let o = parse(ORACLE);
    for (name, c) in o["ref"].as_object().unwrap() {
        same(name, &c["r"], &read_ref(&c["raw"]).as_ref().map_or(Value::Null, ref_json));
    }
    let a = &o["axes"];
    same("z2y", &a["z2y"], &json!(z_up_to_y_up(&nums(&a["in"]))));
    same("y2z", &a["y2z"], &json!(y_up_to_z_up(&nums(&a["in"]))));
    for c in o["ids"]["cases"].as_array().unwrap() {
        assert_eq!(c[1].as_bool().unwrap(), is_link_id(c[0].as_str().unwrap()), "{}", c[0]);
    }
    for c in o["ids"]["bytes"].as_array().unwrap() {
        let b: Vec<u8> = nums(&c[0]).iter().map(|x| *x as u8).collect();
        assert_eq!(c[1].as_str().unwrap(), new_link_id(&b));
    }
}

#[test]
fn link_book() {
    let o = parse(ORACLE);
    let log = o["book"].as_array().unwrap();
    let mut book = LinkBook::default();
    let upd = |rev: f64, hash: &str, base: &str| Update {
        link: "link-aaaa1".into(),
        rev,
        saved_at: "s".into(),
        base_hash: base.into(),
        note: "n".into(),
        from: UpdateFrom { app: "PartCraft".into(), part: "p".into(), file: "f".into() },
        mesh: Mesh::default(),
        hash: hash.into(),
        volume: 5.0,
        closed: false,
        box_: vec![],
        solid: None,
    };
    let rj = |r: Option<LinkRec>| r.as_ref().map_or(Value::Null, LinkRec::to_json);
    let t = |n: u32| format!("2026-01-01T00:00:{n:02}Z");
    for (i, step) in log.iter().enumerate() {
        let name = step["name"].as_str().unwrap();
        let got: Value = match name {
            "sent1" => book
                .sent(&SentArgs {
                    link: "link-aaaa1",
                    global_id: "G1",
                    name: "Wall",
                    ifc_class: "IfcWall",
                    model: "M",
                    hash: "h1",
                    rev: 0.0,
                    now: &t(1),
                })
                .to_json(),
            "sent2" => book
                .sent(&SentArgs {
                    link: "link-bbbb2",
                    global_id: "G2",
                    name: "Door",
                    ifc_class: "IfcDoor",
                    model: "",
                    hash: "h2",
                    rev: 0.0,
                    now: &t(2),
                })
                .to_json(),
            "resendG1" => book
                .sent(&SentArgs {
                    link: "link-cccc3",
                    global_id: "G1",
                    name: "Wall\t2",
                    ifc_class: "IfcWall",
                    model: "",
                    hash: "h1b",
                    rev: 9.0,
                    now: &t(3),
                })
                .to_json(),
            "recvUnknown" => {
                let mut u = upd(1.0, "u1", "h1b");
                u.link = "nope-nope".into();
                rj(book.receive(&u, None, &t(0)))
            }
            "recv1" => rj(book.receive(&upd(1.0, "u1", "h1b"), Some("h1b"), &t(4))),
            "recvOlder" => rj(book.receive(&upd(1.0, "u1", "h1b"), None, &t(5))),
            "recv2stale" => rj(book.receive(&upd(2.0, "u2", "old"), Some("h1b"), &t(6))),
            "recv3nobase" => rj(book.receive(&upd(3.0, "u3", ""), Some("zzz"), &t(7))),
            "changed" => json!(book.changed().iter().map(|r| r.link.clone()).collect::<Vec<_>>()),
            "acceptWrong" => rj(book.accept("link-bbbb2", None, &t(0))),
            "accept" => rj(book.accept("link-aaaa1", Some(""), &t(8))),
            "acceptAgain" => rj(book.accept("link-aaaa1", None, &t(0))),
            "recvAfter" => rj(book.receive(&upd(4.0, "u4", "h1b"), None, &t(9))),
            "reject" => rj(book.reject("link-aaaa1", &t(10))),
            "rejectAgain" => rj(book.reject("link-aaaa1", &t(0))),
            "recv5" => rj(book.receive(&upd(5.0, "u5", "h1b"), None, &t(11))),
            "acceptHash" => rj(book.accept("link-aaaa1", Some("given"), &t(12))),
            "byElement" => json!(book.by_element("G1").iter().map(|r| r.link.clone()).collect::<Vec<_>>()),
            "pset" | "psetNew" => {
                let l = if name == "pset" { "link-aaaa1" } else { "link-bbbb2" };
                json!(pset_rows(book.get(l).unwrap()).into_iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>())
            }
            other => panic!("unknown step {other}"),
        };
        same(&format!("step {i} {name}"), &step["r"], &got);
        if !matches!(name, "changed" | "byElement" | "pset" | "psetNew") {
            same(&format!("step {i} {name} book"), &step["book"], &book.to_json());
        }
    }
}

#[test]
fn take_updates_over_memory_store() {
    let o = parse(ORACLE);
    let cube = mesh_of(&o["meshes"]["cube"]["m"]);
    let now = "2026-12-30T10:00:00.000Z";
    let mut bk = LinkBook::default();
    for (l, g, n, c, h, t) in [("link-aaaa1", "G1", "W", "IfcWall", "h1", 1), ("link-bbbb2", "G2", "D", "IfcDoor", "h2", 2)] {
        bk.sent(&SentArgs {
            link: l,
            global_id: g,
            name: n,
            ifc_class: c,
            model: "",
            hash: h,
            rev: 0.0,
            now: &format!("2026-01-01T00:00:{t:02}Z"),
        });
    }
    let bare = json!({});
    let mkup = |link: &str, base: &str| {
        make_update(&UpdateArgs { link, rev: 1.0, mesh: &cube, from: &bare, base_hash: base, note: "", solid: None, now }).unwrap()
    };
    let mut store = MemoryStore::default();
    store.put("update", "link-aaaa1", &mkup("link-aaaa1", "x"));
    store.put("update", "link-bbbb2", &json!({ "format": "junk" }));
    store.put("update", "link-zzzz9", &mkup("link-zzzz9", ""));
    let taken = take_updates(&mut store, &mut bk, &|r| Some(format!("cur-{}", r.link)), "@now");
    let t = &o["take"];
    let mask = |mut v: Value| {
        v["updatedAt"] = json!("@now");
        v
    };
    same("taken", &t["taken"], &Value::Array(taken.iter().map(|r| mask(r.to_json())).collect()));
    same("keysUpdate", &t["keysUpdate"], &json!(store.keys("update")));
    same("keysPending", &t["keysPending"], &json!(store.keys("pending")));
    same("book", &t["book"], &Value::Array(bk.list().iter().map(|r| mask(r.to_json())).collect()));
    same("pending", &t["updates"]["a"], &store.get("pending", "link-aaaa1").unwrap_or(Value::Null));
}
