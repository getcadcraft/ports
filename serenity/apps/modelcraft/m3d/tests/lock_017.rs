//! `lockOf`, `lockState`, `lockBroken` and the refusal in `change` of model.js (0.17.0) against the JS run under Node on a real `Model`: folders A (locked) > B and C,
//! four placements of the root (in B, in A, in C, in none), what is locked, what a moved, removed, refiled or re-defined placement breaks, and `change` undoing an edit that
//! breaks a lock. Oracle: `MC_APP=<ModelCraft 0.17.0 app folder> node tests/oracle_js/o_lock.mjs tests/data/lock_017_oracle.json`. The refusal's words are the catalog's
//! (the JS file ran without its catalog and says the key).

mod m4common;
use cc_m3d::Model;
use cc_m3d::model::place;
use m4common::same;
use serde_json::{Value, json};

fn oracle() -> Value {
    serde_json::from_str(include_str!("data/lock_017_oracle.json")).expect("oracle")
}
fn at(x: f64) -> [f64; 16] {
    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x, 0.0, 0.0, 1.0]
}
fn setup() -> (Model, String, Vec<f64>, [String; 3]) {
    let mut m = Model::new();
    let (mut ids, mut fo) = (Vec::new(), [String::new(), String::new(), String::new()]);
    let mut g = String::new();
    m.change("setup", |m| {
        let a = m.add_folder("A", None)?;
        let b = m.add_folder("B", Some(&a))?;
        let c = m.add_folder("C", None)?;
        g = m.new_def("group", Some("G"));
        let root = m.root().map(|r| r.id.clone()).unwrap_or_default();
        for k in 0..4 {
            let r = m.root_mut().expect("root");
            ids.push(place(r, &g, &at(f64::from(k))));
        }
        m.set_folder(&root, &[ids[0]], Some(&b))?;
        m.set_folder(&root, &[ids[1]], Some(&a))?;
        m.set_folder(&root, &[ids[2]], Some(&c))?;
        fo = [a, b, c];
        Ok(())
    })
    .expect("setup");
    (m, g, ids, fo)
}
fn lock(m: &mut Model, id: &str, on: bool) {
    if let Some(f) = m.folders.iter_mut().find(|f| f.id == id) {
        f.locked = on;
    }
    m.bump_version(); // a direct edit: nothing kept from before it is right
}
fn set_m(m: &mut Model, iid: f64, x: f64) {
    if let Some(i) = m.root_mut().and_then(|r| r.insts.get_mut(iid)) {
        i.m = at(x);
    }
}
fn finals(m: &Model) -> Value {
    // by id: the probes above took a placement out and put it back at the end of the list, which the JS reads back in id order
    let mut all: Vec<(f64, Value)> =
        m.root().map(|r| r.insts.iter().map(|(id, i)| (id, json!([id, i.def, i.m.to_vec(), i.folder]))).collect()).unwrap_or_default();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    Value::Array(all.into_iter().map(|(_, v)| v).collect())
}

#[test]
fn locks_as_the_js_has_them() {
    let o = oracle();
    let (mut m, g, ids, [a, b, c]) = setup();
    same(&json!(ids), &o["ids"]["p"], "placement ids");
    assert_eq!(json!([a, b, c, g, "root"]), json!([o["ids"]["a"], o["ids"]["b"], o["ids"]["c"], o["ids"]["g"], o["ids"]["root"]]));
    assert!(m.lock_state().is_none() && o["stateFree"].is_null());
    lock(&mut m, &a, true);
    // lockOf: the folder's name, or none
    let mut got: Vec<Value> = ids.iter().chain([&999.0]).map(|i| json!(m.lock_of("root", *i).map(|f| f.name.clone()))).collect();
    got.push(json!(m.lock_of("nope", ids[0]).map(|f| f.name.clone())));
    same(&json!(got), &o["lockOf"], "lockOf");
    // lockState
    let st = m.lock_state().expect("a locked folder");
    let want = o["state"].as_array().cloned().unwrap_or_default();
    assert_eq!(st.len(), want.len());
    for (h, w) in st.iter().zip(&want) {
        assert_eq!(format!("{}:{}", h.def_id, h.iid), w[0].as_str().unwrap_or(""));
        let joined = h.m.iter().map(|x| format!("{x}")).collect::<Vec<_>>().join(",");
        assert_eq!(
            (h.def.as_str(), joined.as_str(), h.fid.as_str(), h.folder.as_str()),
            (
                w[1]["def"].as_str().unwrap_or(""),
                w[1]["m"].as_str().unwrap_or(""),
                w[1]["fid"].as_str().unwrap_or(""),
                w[1]["folder"].as_str().unwrap_or("")
            )
        );
    }
    assert_eq!(m.lock_broken(&st), None);
    assert!(o["broken0"].is_null());
    // lockBroken after a placement moved, was removed, was refiled or re-defined (and back)
    set_m(&mut m, ids[0], 9.0);
    assert_eq!(m.lock_broken(&st).as_deref(), o["movedP1"].as_str());
    set_m(&mut m, ids[0], 0.0);
    set_m(&mut m, ids[2], 9.0);
    assert_eq!(m.lock_broken(&st).as_deref(), o["movedP3"].as_str());
    set_m(&mut m, ids[2], 2.0);
    let saved = m.root().and_then(|r| r.insts.get(ids[1]).cloned()).expect("p2");
    if let Some(r) = m.root_mut() {
        r.insts.delete(ids[1]);
    }
    assert_eq!(m.lock_broken(&st).as_deref(), o["removedP2"].as_str());
    if let Some(r) = m.root_mut() {
        r.insts.set(ids[1], saved);
    }
    if let Some(i) = m.root_mut().and_then(|r| r.insts.get_mut(ids[0])) {
        i.folder = None;
    }
    assert_eq!(m.lock_broken(&st).as_deref(), o["outOfFolderP1"].as_str());
    if let Some(i) = m.root_mut().and_then(|r| r.insts.get_mut(ids[0])) {
        i.folder = Some(b.clone());
    }
    if let Some(i) = m.root_mut().and_then(|r| r.insts.get_mut(ids[1])) {
        i.folder = Some(c.clone());
    }
    assert_eq!(m.lock_broken(&st).as_deref(), o["otherFolderP2"].as_str());
    if let Some(i) = m.root_mut().and_then(|r| r.insts.get_mut(ids[1])) {
        i.folder = Some(a.clone());
        i.def = "zz".into();
    }
    assert_eq!(m.lock_broken(&st).as_deref(), o["redefP2"].as_str());
    if let Some(i) = m.root_mut().and_then(|r| r.insts.get_mut(ids[1])) {
        i.def = g.clone();
    }
    assert!(m.lock_broken(&st).is_none() && o["broken1"].is_null());
    // change(): refused (and undone) or let through
    let refusal = cc_m3d::i18n::t("m3d.folder.locked", &[("folder", "A")]);
    let ch = o["changes"].as_array().cloned().unwrap_or_default();
    let r0 = m.change("move locked", |m| {
        set_m(m, ids[0], 7.0);
        Ok(())
    });
    let results = [
        r0,
        m.change("remove locked", |m| {
            if let Some(r) = m.root_mut() {
                r.insts.delete(ids[1]);
            }
            Ok(())
        }),
        m.change("free ones", |m| {
            set_m(m, ids[2], 7.0);
            set_m(m, ids[3], 8.0);
            Ok(())
        }),
        m.change("unlock and move", |m| {
            lock(m, &a, false);
            set_m(m, ids[0], 6.0);
            Ok(())
        }),
        m.change("lock then move", |m| {
            lock(m, &a, true);
            Ok(())
        }),
        m.change("move after lock", |m| {
            set_m(m, ids[0], 5.0);
            Ok(())
        }),
    ];
    assert_eq!(results.len(), ch.len());
    for (r, c) in results.iter().zip(&ch) {
        let label = c["label"].as_str().unwrap_or("");
        match r {
            Ok(()) => assert!(c.get("err").is_none(), "{label}: JS refused"),
            Err(e) => {
                assert_eq!(c["err"], json!("m3d.folder.locked"), "{label}: Rust refused, JS did not");
                assert_eq!(e.to_string(), refusal, "{label}");
            }
        }
    }
    same(&finals(&m), &o["final"], "placements after");
}
