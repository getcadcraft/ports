//! fence-bim.js, the unit conversions that stand on numbers alone: the fence library's layout (metres) in plan millimetres (`layoutMm`)
//! and the ground-height lookup in metres (`zAtOf`). The fence generator itself (lib/fence/index.js), the railing items, the terrain
//! lookup and the writers stand on modules this crate does not hold (see the ledger).

use serde_json::{Map, Value as J};

use crate::jsv::{get, jnum, num};

/// `{ ...q, key: q.key * k }` for each key of `keys`
fn scaled(q: &J, keys: &[&str], k: f64) -> J {
    let mut o: Map<String, J> = q.as_object().cloned().unwrap_or_default();
    for key in keys {
        o.insert((*key).to_string(), jnum(num(get(q, key)) * k));
    }
    J::Object(o)
}
fn point(q: Option<&J>, k: f64) -> J {
    match q {
        Some(q) => scaled(q, &["x", "y", "z"], k),
        None => J::Object(Map::new()),
    }
}
fn each(list: Option<&J>, f: &dyn Fn(&J) -> J) -> J {
    J::Array(list.and_then(J::as_array).map(|a| a.iter().map(f).collect()).unwrap_or_default())
}
/// `layoutMm(L)`: the lib's layout (metres) in plan millimetres, the writer's unit
pub fn layout_mm(l: &J) -> J {
    let k = 1000.0;
    let with_ab = |q: &J, keys: &[&str]| {
        let mut o = scaled(q, keys, k);
        if let Some(m) = o.as_object_mut() {
            m.insert("a".into(), point(get(q, "a"), k));
            m.insert("b".into(), point(get(q, "b"), k));
        }
        o
    };
    let stats = get(l, "stats").cloned().unwrap_or(J::Null);
    let mut st: Map<String, J> = stats.as_object().cloned().unwrap_or_default();
    st.insert("length".into(), jnum(num(get(&stats, "length")) * k));
    st.insert("panelArea".into(), jnum(num(get(&stats, "panelArea")) * k * k));
    st.insert("railLength".into(), jnum(num(get(&stats, "railLength")) * k));
    let mut out = Map::new();
    out.insert("posts".into(), each(get(l, "posts"), &|q| scaled(q, &["x", "y", "ground", "base", "top", "size"], k)));
    out.insert("panels".into(), each(get(l, "panels"), &|q| with_ab(q, &["height", "len"])));
    out.insert("rails".into(), each(get(l, "rails"), &|q| with_ab(q, &["size"])));
    out.insert("gates".into(), each(get(l, "gates"), &|q| with_ab(q, &["width", "height"])));
    out.insert("stats".into(), J::Object(st));
    out.insert("problems".into(), get(l, "problems").cloned().unwrap_or(J::Null));
    J::Object(out)
}
/// `zAtOf(ground)`: ground height in metres at (x, y) metres from a lookup in millimetres; None = the level (0)
pub fn z_at_of(ground: Option<&dyn Fn(f64, f64) -> Option<f64>>, x: f64, y: f64) -> Option<f64> {
    match ground {
        None => Some(0.0),
        Some(g) => g(x * 1000.0, y * 1000.0).map(|v| v / 1000.0),
    }
}
