//! hatch_tiles.rs and hatch.rs (hatch.js, landscape and paving patterns; CadCraft 0.17.0) against the JavaScript.
//! `tests/data/hatch_tiles_oracle.json` was made by `node hatch_tiles_oracle.mjs <0.17.0 app dir> > data/hatch_tiles_oracle.json`.

use cc_cad::Doc;
use cc_cad::entity::Entity;
use cc_cad_geom::hatch::{hatch_lines, pattern_names};
use cc_cad_geom::hatch_tiles::{PatFamily, Tile, pattern_tile, seeded_random, tile_lines};
use serde_json::{Value, json};

const ORACLE: &str = include_str!("data/hatch_tiles_oracle.json");

fn close(x: f64, y: f64, what: &str) {
    assert!((x - y).abs() <= 1e-9 * (1.0 + x.abs().max(y.abs())), "{what}: {x} vs {y}");
}
fn n(v: &Value) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn oracle() -> Value {
    serde_json::from_str(ORACLE).unwrap()
}

#[test]
fn names_in_the_javascript_order() {
    let o = oracle();
    let want: Vec<&str> = o["names"].as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect();
    assert_eq!(pattern_names(), want);
}

#[test]
fn seeded_random_matches() {
    for c in oracle()["rng"].as_array().unwrap() {
        let mut r = seeded_random(n(&c["seed"]));
        for (i, want) in c["v"].as_array().unwrap().iter().enumerate() {
            close(r.next_f64(), n(want), &format!("seed {} #{i}", c["seed"]));
        }
    }
}

fn pts(v: &Value) -> Vec<[f64; 2]> {
    v.as_array().unwrap().iter().map(|p| [n(&p[0]), n(&p[1])]).collect()
}

#[test]
fn tiles_and_their_lines_match() {
    let o = oracle();
    let tiles = o["tiles"].as_object().unwrap();
    assert_eq!(tiles.len(), 14);
    for (name, t) in tiles {
        let tile = pattern_tile(name).unwrap_or_else(|| panic!("{name}"));
        let want = Tile {
            u: [n(&t["U"][0]), n(&t["U"][1])],
            v: [n(&t["V"][0]), n(&t["V"][1])],
            scale: n(&t["scale"]),
            aspect: n(&t["aspect"]),
            polys: t["polys"].as_array().unwrap().iter().map(pts).collect(),
            strokes: t["strokes"].as_array().unwrap().iter().map(|s| [n(&s[0]), n(&s[1]), n(&s[2]), n(&s[3])]).collect(),
            tiling: t["tiling"].as_bool().unwrap(),
        };
        assert_eq!(tile.polys, want.polys, "{name} polys");
        assert_eq!(tile.strokes, want.strokes, "{name} strokes");
        assert_eq!((tile.u, tile.v, tile.tiling), (want.u, want.v, want.tiling), "{name}");
        close(tile.scale, want.scale, name);
        close(tile.aspect, want.aspect, name);
        let got: Vec<PatFamily> = tile_lines(&tile);
        let lines = t["lines"].as_array().unwrap();
        assert_eq!(got.len(), lines.len(), "{name} family count");
        for (i, (g, w)) in got.iter().zip(lines).enumerate() {
            let at = format!("{name}[{i}]");
            close(g.angle, n(&w["angle"]), &at);
            for (a, k) in [(g.x, "x"), (g.y, "y"), (g.dx, "dx"), (g.dy, "dy")] {
                close(a, n(&w[k]), &format!("{at}.{k}"));
            }
            let d = w["dashes"].as_array().unwrap();
            assert_eq!(g.dashes.len(), d.len(), "{at} dashes");
            for (a, b) in g.dashes.iter().zip(d) {
                close(*a, n(b), &at);
            }
        }
    }
}

#[test]
fn hatch_lines_match() {
    let doc = Doc::new();
    let sq = json!([0, 0, 100, 0, 100, 60, 0, 60, 0, 0]);
    for c in oracle()["hatch"].as_array().unwrap() {
        let name = c["n"].as_str().unwrap();
        let mut e = json!({"type": "hatch", "loops": [sq], "solid": false, "pattern": if c["o"] == "dense" { name.to_string() } else { name.to_lowercase() }});
        if let Some(o) = c["o"].as_object() {
            for (k, v) in o {
                e[k] = v.clone();
            }
        }
        if c["o"] == "dense" {
            e["loops"] = json!([[0, 0, 1e6, 0, 1e6, 1e6, 0, 1e6, 0, 0]]);
        }
        let ent = Entity::from_value(&e);
        let got = hatch_lines(&ent, &doc);
        let at = format!("{name} {}", c["o"]);
        if c["r"].is_null() {
            assert!(got.is_none(), "{at}");
            continue;
        }
        let got = got.unwrap_or_else(|| panic!("{at}: none"));
        let w = &c["r"];
        assert_eq!(got.len(), w["n"].as_u64().unwrap() as usize, "{at} count");
        let sum: f64 = got.iter().map(|p| p.x1 + p.y1 + p.x2 + p.y2).sum();
        close(sum, n(&w["sum"]), &format!("{at} sum"));
        for (g, wv) in got.iter().take(2).zip(w["first"].as_array().unwrap()) {
            for (a, k) in [(g.x1, "x1"), (g.y1, "y1"), (g.x2, "x2"), (g.y2, "y2")] {
                close(a, n(&wv[k]), &format!("{at} first {k}"));
            }
        }
        let tail: Vec<_> = got.iter().rev().take(2).rev().collect();
        for (g, wv) in tail.iter().zip(w["last"].as_array().unwrap()) {
            for (a, k) in [(g.x1, "x1"), (g.y1, "y1"), (g.x2, "x2"), (g.y2, "y2")] {
                close(a, n(&wv[k]), &format!("{at} last {k}"));
            }
        }
    }
}
