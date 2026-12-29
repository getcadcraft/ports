//! beam-blockouts.js of BimCraft 0.17.0 against the release's own answers (tests/data/fp21b3_blockouts_oracle.json, made by
//! tests/fp21b3_blockouts_oracle.mjs).
mod common_e;
use cc_bim::beam_blockouts as bo;
use common_e::{close, f, load};
use serde_json::{Value as J, json};

fn pt(v: &J) -> [f64; 2] {
    [f(&v[0]), f(&v[1])]
}
fn beam(v: &J) -> bo::BeamFrame {
    bo::BeamFrame { len: f(&v["len"]), bulge: f(&v["bulge"]), end_rise: f(&v["endRise"]) }
}
fn sec(v: &J) -> bo::Sec {
    bo::Sec {
        width: f(&v["width"]),
        depth: f(&v["depth"]),
        loops: v["loops"].as_array().unwrap().iter().map(|l| l.as_array().unwrap().iter().map(pt).collect()).collect(),
    }
}
fn bj(b: &bo::Blockout) -> J {
    json!({"along": b.along, "length": b.length, "width": b.width, "depth": b.depth, "across": b.across, "down": b.down})
}
fn list(v: &J) -> Vec<bo::Blockout> {
    v.as_array().unwrap().iter().map(bo::tidy_json).collect()
}
fn res<T>(r: Result<T, cc_bim::api::JsErr>, ok: impl Fn(T) -> J) -> J {
    match r {
        Ok(x) => ok(x),
        Err(e) => json!({"threw": e.0}),
    }
}

#[test]
fn blockouts() {
    let o = load("fp21b3_blockouts_oracle.json");
    for c in o["clean"].as_array().unwrap() {
        let name = format!("clean {} {} {}", c["bn"], c["sn"], c["ln"]);
        let (b, s) = (beam(&c["beam"]), sec(&c["sec"]));
        let got = res(bo::clean_blockouts(Some(&c["list"]), &b, &s, None), |l| json!(l.iter().map(bj).collect::<Vec<_>>()));
        close(&got, &c["r"], &name);
        let got = res(bo::clean_blockouts(Some(&c["list"]), &b, &s, Some(&[0])), |l| json!(l.iter().map(bj).collect::<Vec<_>>()));
        close(&got, &c["r2"], &format!("{name} (first only)"));
    }
    for c in o["boxes"].as_array().unwrap() {
        let l = list(&c["list"]);
        let got: Vec<J> = bo::blockout_boxes(&beam(&c["beam"]), &l, &sec(&c["sec"]))
            .iter()
            .map(|b| b.as_ref().map_or(J::Null, |b| json!({"x": b.x, "y": b.y, "z": b.z})))
            .collect();
        close(&json!(got), &c["r"], "boxes");
    }
    for c in o["removed"].as_array().unwrap() {
        let (b, s, l) = (beam(&c["beam"]), sec(&c["sec"]), list(&c["list"]));
        close(&json!(bo::removed_volume(&b, &l, &s, None)), &c["r"], "removed");
        close(&json!(bo::removed_volume(&b, &l, &s, Some(&[[0.0, 2000.0], [2500.0, 1500.0]]))), &c["r2"], "removed pieces");
    }
    for c in o["mirror"].as_array().unwrap() {
        // the JavaScript spreads the record it is given: a key the record lacks stays absent
        let got: Vec<J> = bo::mirror_blockouts(&list(&c["list"])).iter().map(bj).collect();
        for (g, w) in got.iter().zip(c["r"].as_array().unwrap()) {
            let g: serde_json::Map<String, J> =
                g.as_object().unwrap().iter().filter(|(k, _)| w.get(k.as_str()).is_some()).map(|(k, v)| (k.clone(), v.clone())).collect();
            close(&J::Object(g), w, "mirror");
        }
    }
    for c in o["text"].as_array().unwrap() {
        let got = bo::blockouts_text(&list(&c["list"]), &|v| cc_bim::draw::writer::round6(v / 25.4));
        assert_eq!(&got, c["r"].as_str().unwrap(), "text {}", c["list"]);
    }
    for c in o["from"].as_array().unwrap() {
        let got: Vec<J> = bo::blockouts_from_text(c["tx"].as_str().unwrap(), f(&c["k"])).iter().map(bj).collect();
        close(&json!(got), &c["r"], &format!("from {}", c["tx"]));
    }
    for c in o["clear"].as_array().unwrap() {
        let col = &c["c"];
        let cb = bo::ColumnBox {
            round: col["shape"] == "round",
            at: pt(&col["at"]),
            width: f(&col["width"]),
            depth: col.get("depth").map_or(0.0, f),
            angle: col.get("angle").map_or(0.0, f),
        };
        let l = list(&c["list"]);
        assert_eq!(json!(bo::column_clear([0.0, 0.0], [6000.0, 0.0], &cb, &l, 500.0)), c["r"], "clear {col} {}", c["ln"]);
        assert_eq!(json!(bo::column_clear([0.0, 0.0], [0.0, 0.0], &cb, &l, 500.0)), c["r0"], "clear zero {col}");
    }
}
