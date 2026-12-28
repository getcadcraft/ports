//! phase-scene.js (0.14 MW.548) — a plan scene shown through a phase view: `cleanPhaseView`, `phaseLook`, `phaseSceneOf`
//! (walls and symbols by phase, pale or out) and `phaseProjection` (a section or elevation's lines and cuts). No DOM
//! (the JavaScript 0.17.0 `app/phase-scene.js`).

use serde_json::{Map, Value as J};

use crate::jsv::{get, is_obj, jstr, truthy};

pub const PHASE_VIEWS: [&str; 4] = ["all", "result", "demo", "existing"];

/// `cleanPhaseView(m)`: anything but one of the four names is 'all'.
pub fn clean_phase_view(m: Option<&J>) -> &'static str {
    match m {
        Some(J::String(s)) => PHASE_VIEWS.iter().copied().find(|v| *v == s).unwrap_or("all"),
        _ => "all",
    }
}
/// 'solid' | 'pale' | 'hidden' for an element of phase `ph` in view `mode`.
pub fn phase_look(mode: Option<&J>, ph: Option<&str>, pale: bool) -> &'static str {
    let p = match ph {
        Some("existing") => "existing",
        Some("demolish") => "demolish",
        _ => "new",
    };
    let look = match clean_phase_view(mode) {
        "result" => {
            if p == "demolish" {
                "hidden"
            } else {
                "solid"
            }
        }
        "existing" => {
            if p == "new" {
                "pale"
            } else {
                "solid"
            }
        }
        "demo" => match p {
            "demolish" => "solid",
            "existing" => "pale",
            _ => "hidden",
        },
        _ => "solid",
    };
    if look == "hidden" && pale { "pale" } else { look }
}
fn phase_of(e: &J) -> Option<String> {
    match get(e, "phase") {
        Some(J::String(s)) => Some(s.clone()),
        _ => None,
    }
}
fn list<'a>(v: Option<&'a J>) -> &'a [J] {
    match v {
        Some(J::Array(a)) => a,
        _ => &[],
    }
}

/// `phaseSceneOf(scene, mode, { pale, edges })`: the scene to draw (a copy; the same value when nothing changes).
/// `edges` joins the solid walls' outlines again when walls were left out or drawn pale.
pub fn phase_scene_of(scene: &J, mode: Option<&J>, pale: bool, edges: Option<&dyn Fn(&[J]) -> J>) -> J {
    let m = clean_phase_view(mode);
    if !is_obj(Some(scene)) || (m == "all" && !pale) {
        return scene.clone();
    }
    let any = list(get(scene, "walls")).iter().any(|w| truthy(get(w, "phase")))
        || list(get(scene, "symbols")).iter().any(|s| truthy(get(s, "phase")));
    if !any {
        return scene.clone();
    }
    let mut cut = false;
    let mode_j = jstr(m);
    let mut pick = |items: &[J], walls: bool| -> Vec<J> {
        let mut out = Vec::new();
        for e in items {
            if !walls && !truthy(get(e, "guid")) {
                out.push(e.clone());
                continue;
            }
            let l = phase_look(Some(&mode_j), phase_of(e).as_deref(), pale);
            if l != "solid" && walls {
                cut = true;
            }
            if l == "hidden" {
                continue;
            }
            if l == "pale" {
                let mut o: Map<String, J> = e.as_object().cloned().unwrap_or_default();
                o.insert("pale".into(), J::Bool(true));
                for k in ["phase", "pen", "layers"] {
                    o.shift_remove(k);
                }
                out.push(J::Object(o));
            } else if !walls && m != "all" && phase_of(e).as_deref() == Some("demolish") {
                let mut o: Map<String, J> = e.as_object().cloned().unwrap_or_default();
                o.insert("demo".into(), J::Bool(true));
                out.push(J::Object(o));
            } else {
                out.push(e.clone());
            }
        }
        out
    };
    let walls = pick(list(get(scene, "walls")), true);
    let symbols = pick(list(get(scene, "symbols")), false);
    let mut out: Map<String, J> = scene.as_object().cloned().unwrap_or_default();
    out.insert("walls".into(), J::Array(walls.clone()));
    out.insert("symbols".into(), J::Array(symbols));
    out.insert("phaseApplied".into(), J::Bool(true));
    if cut && truthy(get(scene, "wallEdges")) {
        let solid: Vec<J> = walls.iter().filter(|w| !truthy(get(w, "pale"))).cloned().collect();
        let v = if solid.is_empty() {
            J::Array(vec![])
        } else if let Some(f) = edges {
            f(&solid)
        } else {
            let mut all = Vec::new();
            for w in &solid {
                match get(w, "pieces") {
                    Some(p) if truthy(Some(p)) => {
                        if let J::Array(a) = p {
                            all.extend(a.iter().cloned());
                        }
                    }
                    _ => all.push(get(w, "poly").cloned().unwrap_or(J::Null)),
                }
            }
            J::Array(all.into_iter().filter(|p| matches!(p, J::Array(a) if !a.is_empty())).collect())
        };
        out.insert("wallEdges".into(), v);
    }
    J::Object(out)
}

/// `phaseProjection(view, phaseOfKey, mode, { pale })` for a section or elevation. `phase_of_key(key)` → the element's phase.
pub fn phase_projection(view: &J, phase_of_key: &dyn Fn(&J) -> Option<String>, mode: Option<&J>, pale: bool) -> J {
    let m = clean_phase_view(mode);
    if !is_obj(Some(view)) || m == "all" || !(truthy(get(view, "lines")) || truthy(get(view, "cuts"))) {
        return view.clone();
    }
    let mode_j = jstr(m);
    let look_of = |key: Option<&J>| -> &'static str {
        match key {
            None | Some(J::Null) => "solid",
            Some(k) => phase_look(Some(&mode_j), phase_of_key(k).as_deref(), pale),
        }
    };
    let mut lines = Vec::new();
    let mut faded_lines: Vec<J> = list(get(view, "fadedLines")).to_vec();
    let mut demo_lines = Vec::new();
    let mut cuts = Vec::new();
    let mut faded_cuts: Vec<J> = list(get(view, "fadedCuts")).to_vec();
    let mut demo_cuts = Vec::new();
    for l in list(get(view, "lines")) {
        let key = match l {
            J::Array(a) => a.get(4),
            _ => None,
        };
        let k = look_of(key);
        if k == "hidden" {
            continue;
        }
        if k == "pale" {
            faded_lines.push(l.clone());
        } else if key.is_some_and(|x| !x.is_null()) && key.is_some_and(|x| phase_of_key(x).as_deref() == Some("demolish")) {
            demo_lines.push(l.clone());
        } else {
            lines.push(l.clone());
        }
    }
    for c in list(get(view, "cuts")) {
        let key = get(c, "key");
        let k = look_of(key);
        if k == "hidden" {
            continue;
        }
        let mk = |faded: bool| -> J {
            let mut o = Map::new();
            o.insert("key".into(), key.cloned().unwrap_or(J::Null));
            o.insert("loops".into(), get(c, "loops").cloned().unwrap_or(J::Null));
            if faded {
                o.insert("faded".into(), J::Bool(true));
            }
            J::Object(o)
        };
        if k == "pale" {
            faded_cuts.push(mk(true));
            continue;
        }
        cuts.push(c.clone());
        if key.is_some_and(|x| phase_of_key(x).as_deref() == Some("demolish")) {
            demo_cuts.push(mk(false));
        }
    }
    let mut out: Map<String, J> = view.as_object().cloned().unwrap_or_default();
    out.insert("lines".into(), J::Array(lines));
    out.insert("cuts".into(), J::Array(cuts));
    out.insert("fadedLines".into(), J::Array(faded_lines));
    out.insert("demoLines".into(), J::Array(demo_lines));
    out.insert("fadedCuts".into(), J::Array(faded_cuts));
    out.insert("demoCuts".into(), J::Array(demo_cuts));
    if let Some(J::Array(f)) = get(view, "faces") {
        out.insert("faces".into(), J::Array(f.iter().filter(|x| look_of(get(x, "key")) == "solid").cloned().collect()));
    }
    J::Object(out)
}
