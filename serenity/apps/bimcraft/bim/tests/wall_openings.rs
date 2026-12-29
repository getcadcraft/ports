//! wall-shape.js 0.17 beyond the body writer (draw/wall_openings.rs): wall openings with heads, reveals and lintels (put / add / change / remove,
//! opening <-> door or window), the Shape op, the base on the ground, copyShape and the Shape hook afterMove. Each scenario runs its steps as ONE
//! change on a copy of a base model and compares what every step returned or threw and every line that changed with the record the JavaScript
//! (BimCraft 0.17.0) made. Expected values come from the JavaScript (the steps are the ops' bodies without op()'s follow-ups):
//!   node tests/wall_write_bases.mjs <scratch-dir> <bimcraft-0.17.0 release folder>   (the base models, tests/data/wall_write_bases_oracle.json)
//!   node tests/wall_openings_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::api::JsErr;
use cc_bim::draw::opening_heads::RawHead;
use cc_bim::draw::wall_geom::Profile;
use cc_bim::draw::wall_model::read_model_walls;
use cc_bim::draw::wall_openings::{self as wop, Lintel, OpOut, OpenSpec, OpeningChange, Reveal, ShapeChange};
use cc_bim::draw::wall_ops::{Ctx, PlainHost};
use cc_bim::draw::wall_shape_write::ShapeWriter;
use cc_bim::draw::wall_taper::RawNum;
use cc_bim::draw::wall_write::{self as ww, Hooks, UpdateOpts};
use cc_bim::draw::writer::W;
use common_e::{f, load, run_op};
use serde_json::{Value as J, json};

const MISSING: [(&str, &str); 1] = [("hostwall.err.derived", "hostwall.err.derived")];
fn pin_wall(text: &str, id: f64) -> String {
    let add = format!(
        "#90000=IFCPROPERTYSINGLEVALUE('Pinned',$,IFCBOOLEAN(.T.),$);\n#90001=IFCPROPERTYSET('0Pin0000000000000001',$,'CadCraft_Pin',$,(#90000));\n#90002=IFCRELDEFINESBYPROPERTIES('0Pin0000000000000002',$,$,$,(#{id}),#90001);\nENDSEC;\nEND-ISO"
    );
    text.replacen("ENDSEC;\nEND-ISO", &add, 1)
}
fn text_of(e: &JsErr) -> String {
    MISSING.iter().find(|(k, _)| *k == e.0).map_or_else(|| e.0.clone(), |(_, t)| (*t).to_string())
}
fn num(v: &J) -> f64 {
    if v.is_null() { f64::NAN } else { f(v) }
}
fn opt_num(v: &J) -> Option<f64> {
    if v.is_null() { None } else { v.as_f64() }
}
fn head_of(v: &J) -> Option<RawHead> {
    if v.is_null() {
        return None;
    }
    let mut h = RawHead::new(v["kind"].as_str().unwrap_or(""));
    h.rise = v.get("rise").map_or(f64::NAN, num);
    h.radius = v.get("radius").map_or(f64::NAN, num);
    h.pts = v["pts"].as_array().map(|a| a.iter().map(|p| [num(&p[0]), num(&p[1]), p.get(2).map_or(0.0, num)]).collect());
    Some(h)
}
fn reveal_of(v: &J) -> Option<Reveal> {
    if v.is_null() { None } else { Some(Reveal { finish: v["finish"].as_str().unwrap_or("").to_string(), depth: opt_num(&v["depth"]) }) }
}
fn lintel_of(v: &J) -> Option<Lintel> {
    if v.is_null() {
        return None;
    }
    Some(Lintel {
        height: v.get("height").map_or(f64::NAN, num),
        bearing: v.get("bearing").map_or(f64::NAN, num),
        material: v["material"].as_str().unwrap_or("").to_string(),
        guid: String::new(),
    })
}
fn spec_of(s: &J) -> OpenSpec {
    let mut o = OpenSpec::default();
    for (k, slot) in [("offset", &mut o.offset), ("width", &mut o.width), ("height", &mut o.height), ("sill", &mut o.sill)] {
        if let Some(v) = s.get(k) {
            *slot = num(v);
        }
    }
    o.head = head_of(&s["head"]);
    o.reveal = reveal_of(&s["reveal"]);
    o.lintel = lintel_of(&s["lintel"]);
    o
}
fn change_of(c: &J) -> OpeningChange {
    let mut o = OpeningChange::default();
    for (k, slot) in [("offset", &mut o.offset), ("width", &mut o.width), ("height", &mut o.height), ("sill", &mut o.sill)] {
        if let Some(v) = c.get(k) {
            *slot = Some(num(v));
        }
    }
    if let Some(h) = c.get("head") {
        o.head = Some(head_of(h));
        o.head_dia = h.get("dia").and_then(J::as_f64);
    }
    if let Some(r) = c.get("reveal") {
        o.reveal = Some(reveal_of(r));
    }
    if let Some(l) = c.get("lintel") {
        o.lintel = Some(lintel_of(l));
    }
    o
}
fn profile_of(v: &J) -> Option<Profile> {
    if v.is_null() {
        return None;
    }
    let line = |x: &J| -> Option<Vec<[f64; 2]>> { x.as_array().map(|a| a.iter().map(|p| [num(&p[0]), num(&p[1])]).collect()) };
    Some(Profile { top: line(&v["top"]), bottom: line(&v["bottom"]) })
}
fn shape_change_of(c: &J) -> ShapeChange {
    let mut o = ShapeChange::default();
    if let Some(p) = c.get("profile") {
        o.profile = Some(profile_of(p));
    }
    if let Some(a) = c.get("attachTop") {
        o.attach_top = Some(a.as_str().unwrap_or("").to_string());
    }
    if let Some(a) = c.get("attachBase") {
        o.attach_base = Some(a.as_str().unwrap_or("").to_string());
    }
    if let Some(s) = c.get("slant") {
        // `Array.isArray(ch.slant) && ch.slant.some(|v| |v| > 1e-9) ? ch.slant.map(Number) : null` (a string entry is NaN)
        o.slant = Some(s.as_array().map(|a| a.iter().map(|v| if v.is_string() { f64::NAN } else { num(v) }).collect()));
    }
    o
}
fn raw(o: &J, k: &str) -> RawNum {
    match o.get(k) {
        None | Some(J::Null) => RawNum { nullish: true, n: f64::NAN },
        Some(J::String(s)) => RawNum { nullish: false, n: cc_bim::js::str_num(s) },
        Some(v) => RawNum { nullish: false, n: f(v) },
    }
}
fn wall_changes(c: &J) -> ww::WallChanges {
    let mut o = ww::WallChanges::default();
    if c.get("a").is_some() {
        o.a = Some(c["a"].as_array().unwrap().iter().map(num).collect());
    }
    if c.get("b").is_some() {
        o.b = Some(c["b"].as_array().unwrap().iter().map(num).collect());
    }
    o.type_key = c["typeKey"].as_str().map(str::to_string);
    o.taper = match c.get("taper") {
        None => ww::TaperChange::Unset,
        Some(J::Null) => ww::TaperChange::Clear,
        Some(t) => ww::TaperChange::Set { ts: raw(t, "ts"), te: raw(t, "te"), fix: t["fix"].as_str().map(str::to_string) },
    };
    o
}

fn out_json(o: &OpOut, with_made: bool) -> J {
    let mut m = json!({"id": o.id, "ids": o.ids});
    if with_made {
        m["made"] = json!(o.made.iter().map(|x| x.1).collect::<Vec<_>>());
    }
    m
}
fn head_json(h: &Option<RawHead>) -> J {
    let Some(h) = h else { return J::Null };
    match h.kind.as_str() {
        "arch" => json!({"kind": h.kind, "rise": h.rise}),
        "rounded" => json!({"kind": h.kind, "radius": h.radius}),
        "outline" => {
            json!({"kind": h.kind, "pts": h.pts.as_ref().map(|p| p.iter().map(|q| if q[2] != 0.0 { json!([q[0], q[1], q[2]]) } else { json!([q[0], q[1]]) }).collect::<Vec<_>>())})
        }
        _ => json!({"kind": h.kind}),
    }
}

struct State {
    made: Vec<String>,
    elem: Vec<String>,
    seq: u64,
}

fn step(w: &mut W<'_>, s: &J, guids: &[String], levels: &[(f64, Option<String>)], st: &mut State) -> Result<J, JsErr> {
    let g = |v: &J| -> String {
        v.as_u64().map_or_else(|| v.as_str().unwrap_or("").to_string(), |i| guids.get(i as usize).cloned().unwrap_or_default())
    };
    let open = |v: &J, st: &State| -> String {
        match v.get("open").and_then(J::as_u64) {
            Some(i) => st.made.get(i as usize).cloned().unwrap_or_default(),
            None => v.as_str().unwrap_or("").to_string(),
        }
    };
    let mut sw = ShapeWriter;
    let mut host = PlainHost;
    let mut ctx = Ctx { wall: Hooks { shape: Some(&mut sw), quantity: None }, host: &mut host, starter_lod: None };
    let ctx = &mut ctx;
    match s["fn"].as_str().unwrap_or("") {
        "add" => {
            let r = wop::add_wall_opening_inner(w, ctx, &g(&s["wall"]), &spec_of(&s["spec"]))?;
            if let Some((guid, _)) = r.made.first() {
                st.made.push(guid.clone());
            }
            Ok(out_json(&r, true))
        }
        "change" => Ok(out_json(&wop::change_wall_opening_inner(w, ctx, &open(&s["open"], st), &change_of(&s["ch"]))?, false)),
        "remove" => {
            let list: Vec<String> = s["opens"].as_array().unwrap().iter().map(|o| open(o, st)).collect();
            Ok(out_json(&wop::remove_wall_openings_inner(w, ctx, &list)?, false))
        }
        "read" => {
            let walls = read_model_walls(w, None)?;
            let list = wop::read_wall_openings(w, &walls)?;
            Ok(J::Array(
                list.iter()
                    .map(|o| {
                        json!({"id": o.id, "wall": o.wall, "offset": o.s.offset, "width": o.s.width, "height": o.s.height, "sill": o.s.sill,
                            "head": head_json(&o.s.head),
                            "reveal": o.s.reveal.as_ref().map(|r| json!({"finish": r.finish, "depth": r.depth})),
                            "lintel": o.s.lintel.as_ref().map(|l| json!({"height": l.height, "bearing": l.bearing, "material": l.material, "guid": if l.guid.is_empty() { "" } else { "<g>" }})),
                            "through": o.through})
                    })
                    .collect(),
            ))
        }
        "elems" => {
            let walls = read_model_walls(w, None)?;
            let plain: Vec<_> = walls.iter().map(|x| x.base.clone()).collect();
            let l = cc_bim::draw::openings::read_openings(w, None, &plain)?;
            st.elem = l.iter().map(|o| o.guid.clone()).collect();
            Ok(json!(l.iter().map(|o| o.id).collect::<Vec<_>>()))
        }
        "shape" => Ok(out_json(&wop::set_wall_shape_inner(w, ctx, &g(&s["wall"]), &shape_change_of(&s["ch"]))?, false)),
        "shapes" => {
            let list: Vec<String> = s["walls"].as_array().unwrap().iter().map(&g).collect();
            Ok(out_json(&wop::set_walls_shape_inner(w, ctx, &list, &shape_change_of(&s["ch"]))?, false))
        }
        "shapeIn" => {
            let walls = read_model_walls(w, None)?;
            let guid = g(&s["wall"]);
            let wall = walls.iter().find(|x| x.base.guid == guid).cloned().ok_or_else(|| JsErr("TypeError: wall".into()))?;
            wop::set_wall_shape_in(w, &wall, &shape_change_of(&s["ch"]))?;
            ww::regen_walls(w, wall.base.storey, Some(std::slice::from_ref(&wall.base.guid)), &mut ctx.wall)?;
            Ok(J::Null)
        }
        "regen" => {
            let storey = levels.get(s["storey"].as_u64().unwrap_or(0) as usize).map(|l| l.0);
            let force: Option<Vec<String>> = s.get("force").map(|a| a.as_array().unwrap().iter().map(&g).collect());
            Ok(json!({"walls": ww::regen_walls(w, storey, force.as_deref(), &mut ctx.wall)?}))
        }
        "update" => {
            let r = ww::update_wall(w, &g(&s["wall"]), &wall_changes(&s["changes"]), &UpdateOpts::default(), None)?;
            Ok(json!({"guids": r}))
        }
        "readGround" => {
            let walls = read_model_walls(w, None)?;
            let guid = g(&s["wall"]);
            let wall = walls.iter().find(|x| x.base.guid == guid).ok_or_else(|| JsErr("TypeError: wall".into()))?;
            let (on, step) = wop::read_base_on_ground(w, wall)?;
            Ok(json!({"onGround": on, "step": step}))
        }
        "ground" => {
            let args = &s["args"];
            let on = args.get("onGround").and_then(J::as_bool).unwrap_or(true);
            let step = args.get("step").and_then(J::as_f64).unwrap_or(wop::GROUND_STEP);
            Ok(out_json(&wop::set_wall_base_on_ground_inner(w, ctx, &g(&s["wall"]), on, step)?, false))
        }
        "groundBottom" => {
            let walls = read_model_walls(w, None)?;
            let guid = g(&s["wall"]);
            let wall = walls.iter().find(|x| x.base.guid == guid).ok_or_else(|| JsErr("TypeError: wall".into()))?;
            let fj = s["f"].clone();
            let k = |n: &str| fj[n].as_f64().unwrap_or(0.0);
            let kind = fj["kind"].as_str().unwrap_or("").to_string();
            let func = move |x: f64, y: f64| -> Option<f64> {
                match kind.as_str() {
                    "slope" => Some(k("z0") + k("kx") * x + k("ky") * y),
                    "steps" => Some(k("z0") + (x / k("step")).floor() * k("rise")),
                    "hole" => {
                        if x > k("from") && x < k("to") {
                            None
                        } else {
                            Some(k("z0") + k("kx") * x)
                        }
                    }
                    _ => None,
                }
            };
            Ok(match wop::ground_bottom(wall, &func, s["step"].as_f64().unwrap_or(f64::NAN)) {
                Some(l) => json!(l),
                None => J::Null,
            })
        }
        "copy" => {
            let before = read_model_walls(w, None)?;
            let sg = g(&s["src"]);
            let Some(src) = before.iter().find(|x| x.base.guid == sg) else { return Err(JsErr("TypeError: src".into())) };
            let ops = wop::read_wall_openings(w, &before)?;
            let seq = &mut st.seq;
            let mut fresh = |_: &mut W<'_>, key: &str| -> String {
                let n = 10_000_000_000u64 + key.len() as u64 * 7 + *seq;
                *seq += 1;
                format!("0CopyShape{}", &n.to_string()[1..])
            };
            let drop = s["attach"].as_bool().unwrap_or(false);
            let attach = move |x: &str| if drop { String::new() } else { x.to_string() };
            let cs = wop::CopySource { wall: src, openings: &ops };
            let wrote = wop::copy_shape(w, &cs, &g(&s["dst"]), &mut fresh, &attach)?;
            Ok(json!({"wrote": wrote}))
        }
        "move" => {
            let before = read_model_walls(w, None)?;
            let guid = g(&s["wall"]);
            let ops0 = ctx.host.read_openings(w, &before)?;
            let r = ww::update_wall(w, &guid, &wall_changes(&s["changes"]), &UpdateOpts::default(), None)?;
            cc_bim::draw::wall_ops::after_wall_move(w, ctx, &before, &ops0, &r, false)?;
            Ok(json!({"guids": r}))
        }
        other => panic!("unknown step {other}"),
    }
}

fn run_file(file: &str) {
    let bases = load("wall_write_bases_oracle.json");
    let d = load(file);
    let mut n = 0;
    for sc in d["scenarios"].as_array().unwrap() {
        // openingToElement / elementsToOpenings make and read doors and windows with the 0.17 model-openings.js, which is not ported (the 0.5
        // openings.rs makes other lines): their scenarios stay in the oracle file for that port
        if sc["name"].as_str().is_some_and(|x| x.starts_with("to-")) {
            continue;
        }
        let base = sc["base"].as_str().unwrap();
        let info = &bases["info"][base];
        let mut text = info["text"].as_str().unwrap().to_string();
        if let Some(k) = sc["pinWall"].as_u64() {
            text = pin_wall(&text, f(&info["wallIds"][k as usize]));
        }
        let guids: Vec<String> = info["walls"].as_array().unwrap().iter().map(|g| g.as_str().unwrap().to_string()).collect();
        let levels: Vec<(f64, Option<String>)> =
            info["levels"].as_array().unwrap().iter().map(|l| (f(&l["id"]), l["guid"].as_str().map(str::to_string))).collect();
        let steps = sc["steps"].as_array().unwrap().clone();
        run_op(text, &sc["op"], move |w| {
            let mut st = State { made: Vec::new(), elem: Vec::new(), seq: 0 };
            let results: Vec<J> = steps
                .iter()
                .map(|s| match step(w, s, &guids, &levels, &mut st) {
                    Ok(v) => json!({"ok": v}),
                    Err(e) => json!({"threw": text_of(&e)}),
                })
                .collect();
            Ok(json!({"results": results}))
        });
        n += 1;
    }
    assert!(n > 10, "{n} scenarios");
}

#[test]
fn wall_openings_agree_with_the_javascript() {
    run_file("wall_openings_oracle.json");
}
#[test]
fn wall_shape_ops_agree_with_the_javascript() {
    run_file("wall_shape_ops_oracle.json");
}
#[test]
fn wall_ground_copy_move_agree_with_the_javascript() {
    run_file("wall_ground_copy_oracle.json");
}
