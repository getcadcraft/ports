//! wall-host.js and wall-stack-model.js 0.17, the writers (draw/wall_host_ops.rs, draw/wall_stack_ops.rs): a wall hosted on another wall
//! (hostWallOn, setHostValues, setFree, carryHosts, followHosts, hostSnapshot / keepHosted / syncRepeats as `op` runs them) and stacked walls
//! (stackSnapshot / keepStacks, stackHost, stackMoveOpening, carryStacks, readNiches). Each scenario runs its steps as ONE change on a copy of a
//! base model and compares what every step returned or threw and every line that changed with the record the JavaScript (BimCraft 0.17.0)
//! made, with model-ops.js loaded so that its `op` runs only these two follow-ups. Expected values come from the JavaScript:
//!   node tests/wall_write_bases.mjs <scratch-dir> <bimcraft-0.17.0 release folder>   (the base models, tests/data/wall_write_bases_oracle.json)
//!   node tests/wall_host_ops_oracle.mjs tests/data <scratch-dir> <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::api::JsErr;
use cc_bim::draw::wall_host::{tie_from, write_tie};
use cc_bim::draw::wall_host_ops as host;
use cc_bim::draw::wall_model::{ModelWall, read_model_walls};
use cc_bim::draw::wall_openings::{self as wop, OpOut, OpenSpec, OpeningChange};
use cc_bim::draw::wall_ops::{Ctx, PlainHost, after_wall_move, op};
use cc_bim::draw::wall_shape_write::ShapeWriter;
use cc_bim::draw::wall_stack::{StackType, mark_stacks_in, write_stack_types};
use cc_bim::draw::wall_stack_ops as stack;
use cc_bim::draw::wall_write::{self as ww, Hooks, NewWall, UpdateOpts};
use cc_bim::draw::writer::W;
use common_e::{f, load, run_op};
use serde_json::{Value as J, json};

fn pin_wall(text: &str, id: f64) -> String {
    let add = format!(
        "#90000=IFCPROPERTYSINGLEVALUE('Pinned',$,IFCBOOLEAN(.T.),$);\n#90001=IFCPROPERTYSET('0Pin0000000000000001',$,'CadCraft_Pin',$,(#90000));\n#90002=IFCRELDEFINESBYPROPERTIES('0Pin0000000000000002',$,$,$,(#{id}),#90001);\nENDSEC;\nEND-ISO"
    );
    text.replacen("ENDSEC;\nEND-ISO", &add, 1)
}
fn num(v: &J) -> f64 {
    if v.is_null() { f64::NAN } else { f(v) }
}
fn opt(v: Option<&J>) -> Option<f64> {
    v.map(num)
}
fn v2(v: &J) -> Vec<f64> {
    v.as_array().unwrap().iter().map(num).collect()
}
fn wall_changes(c: &J) -> ww::WallChanges {
    let mut o = ww::WallChanges::default();
    o.a = c.get("a").map(v2);
    o.b = c.get("b").map(v2);
    o.type_key = c["typeKey"].as_str().map(str::to_string);
    o.ext_side = c["extSide"].as_str().map(str::to_string);
    o.justification = c["justification"].as_str().map(str::to_string);
    o.height = opt(c.get("height"));
    o.base_offset = opt(c.get("baseOffset"));
    o
}
fn spec_of(s: &J) -> OpenSpec {
    let mut o = OpenSpec::default();
    for (k, slot) in [("offset", &mut o.offset), ("width", &mut o.width), ("height", &mut o.height), ("sill", &mut o.sill)] {
        if let Some(v) = s.get(k) {
            *slot = num(v);
        }
    }
    if let Some(h) = s.get("head").filter(|h| !h.is_null()) {
        let mut r = cc_bim::draw::opening_heads::RawHead::new(h["kind"].as_str().unwrap_or(""));
        r.rise = h.get("rise").map_or(f64::NAN, num);
        r.radius = h.get("radius").map_or(f64::NAN, num);
        o.head = Some(r);
    }
    o
}
fn change_of(c: &J) -> OpeningChange {
    let mut o = OpeningChange::default();
    for (k, slot) in [("offset", &mut o.offset), ("width", &mut o.width), ("height", &mut o.height), ("sill", &mut o.sill)] {
        if let Some(v) = c.get(k) {
            *slot = Some(num(v));
        }
    }
    o
}
fn out_json(o: &OpOut) -> J {
    json!({"id": o.id, "ids": o.ids})
}
fn type_of(t: &J) -> StackType {
    StackType {
        id: t["id"].as_str().unwrap().to_string(),
        name: t["name"].as_str().unwrap().to_string(),
        align: t["align"].as_str().unwrap().to_string(),
        steps: t["steps"].as_array().unwrap().iter().map(|s| (s["typeKey"].as_str().unwrap().to_string(), s["height"].as_f64())).collect(),
    }
}
fn label(known: &[String]) -> impl FnMut(&str) -> String + use<'_> {
    let mut seen: Vec<String> = Vec::new();
    move |g: &str| {
        if g.is_empty() || known.iter().any(|k| k == g) {
            return g.to_string();
        }
        let k = seen.iter().position(|s| s == g).unwrap_or_else(|| {
            seen.push(g.to_string());
            seen.len() - 1
        });
        format!("?{k}")
    }
}
fn nj(v: Option<f64>) -> J {
    v.map_or(J::Null, |x| json!(x))
}

struct State {
    made: Vec<String>,
    opens: Vec<String>,
}

fn step(w: &mut W<'_>, s: &J, guids: &[String], levels: &[f64], st: &mut State) -> Result<J, JsErr> {
    let mut sw = ShapeWriter;
    let mut hostc = PlainHost;
    let mut ctx = Ctx { wall: Hooks { shape: Some(&mut sw), quantity: None }, host: &mut hostc, starter_lod: None };
    let ctx = &mut ctx;
    let g = |w: &mut W<'_>, st: &State, v: &J| -> Result<String, JsErr> {
        if let Some(p) = v.get("step") {
            let base = match p[0].as_u64() {
                Some(i) if i >= 100 => st.made.get(i as usize - 100).cloned().unwrap_or_default(),
                Some(i) => guids.get(i as usize).cloned().unwrap_or_default(),
                None => p[0].as_str().unwrap_or("").to_string(),
            };
            let k = p[1].as_f64().unwrap_or(0.0);
            let mut list: Vec<ModelWall> =
                read_model_walls(w, None)?.into_iter().filter(|y| y.stack_mark.as_ref().is_some_and(|m| m.id == base)).collect();
            list.sort_by(|a, b| {
                a.stack_mark.as_ref().map(|m| m.k).partial_cmp(&b.stack_mark.as_ref().map(|m| m.k)).unwrap_or(std::cmp::Ordering::Equal)
            });
            return Ok(list
                .iter()
                .find(|y| y.stack_mark.as_ref().is_some_and(|m| m.k == k))
                .map(|y| y.base.guid.clone())
                .unwrap_or_default());
        }
        Ok(match v.as_u64() {
            Some(i) if i >= 100 => st.made.get(i as usize - 100).cloned().unwrap_or_default(),
            Some(i) => guids.get(i as usize).cloned().unwrap_or_default(),
            None => v.as_str().unwrap_or("").to_string(),
        })
    };
    match s["fn"].as_str().unwrap_or("") {
        "addwall" => {
            let guid = format!("0HostOra{:014}", st.made.len() + 1);
            let sto = levels[s["storey"].as_u64().unwrap_or(0) as usize];
            let mut nw = NewWall::new(sto, [num(&s["a"][0]), num(&s["a"][1])], [num(&s["b"][0]), num(&s["b"][1])]);
            nw.type_key = s["type"].as_str().unwrap_or("ext-2x6").to_string();
            nw.guid = Some(guid.clone());
            if let Some(b) = s["more"]["bulge"].as_f64() {
                nw.bulge = b;
            }
            let (_, made) = ww::add_wall(w, &nw, None)?;
            st.made.push(guid);
            Ok(json!({"guid": made}))
        }
        "host" => {
            let (a, b) = (g(w, st, &s["wall"])?, g(w, st, &s["host"])?);
            Ok(out_json(&host::host_wall_on(w, ctx, &a, &b, s["face"].as_str().unwrap_or("left"))?))
        }
        "vals" => {
            let a = g(w, st, &s["wall"])?;
            let c = &s["ch"];
            let hv = host::HostValues {
                gap: opt(c.get("gap")),
                start: opt(c.get("start")),
                end: opt(c.get("end")),
                face: c["face"].as_str().map(str::to_string),
            };
            Ok(out_json(&host::set_host_values(w, ctx, &a, &hv)?))
        }
        "free" => {
            let mut list = Vec::new();
            for x in s["walls"].as_array().unwrap() {
                list.push(g(w, st, x)?);
            }
            let r = host::set_free(w, ctx, &list)?;
            Ok(json!({"id": r.id, "ids": r.ids}))
        }
        "upd" => {
            let guid = g(w, st, &s["wall"])?;
            let ch = wall_changes(&s["changes"]);
            let r = op(w, ctx, |w, ctx| {
                let before = read_model_walls(w, None)?;
                let ops0 = ctx.host.read_openings(w, &before)?;
                let r = ww::update_wall(w, &guid, &ch, &UpdateOpts::default(), None)?;
                after_wall_move(w, ctx, &before, &ops0, &r, false)?;
                Ok(r)
            })?;
            Ok(json!(r))
        }
        "del" => {
            let mut list = Vec::new();
            for x in s["walls"].as_array().unwrap() {
                list.push(g(w, st, x)?);
            }
            op(w, ctx, |w, _| ww::delete_walls(w, &list))?;
            Ok(J::Null)
        }
        "addOpen" => {
            let wall = g(w, st, &s["wall"])?;
            let r = wop::add_wall_opening(w, ctx, &wall, &spec_of(&s["spec"]))?;
            if let Some((guid, _)) = r.made.first() {
                st.opens.push(guid.clone());
            }
            Ok(out_json(&r))
        }
        "changeOpen" => {
            let o = st.opens.get(s["open"].as_u64().unwrap_or(0) as usize).cloned().unwrap_or_default();
            Ok(out_json(&wop::change_wall_opening(w, ctx, &o, &change_of(&s["ch"]))?))
        }
        "removeOpen" => {
            let o = st.opens.get(s["open"].as_u64().unwrap_or(0) as usize).cloned().unwrap_or_default();
            Ok(out_json(&wop::remove_wall_openings(w, ctx, &[o])?))
        }
        "followHosts" => Ok(json!({"wrote": host::follow_hosts(w)?})),
        "carry" => {
            let before = read_model_walls(w, None)?;
            let mut pairs = Vec::new();
            for p in s["pairs"].as_array().unwrap() {
                pairs.push((g(w, st, &p[0])?, g(w, st, &p[1])?));
            }
            host::carry_hosts(w, &before, &pairs)?;
            stack::carry_stacks(w, &before, &pairs)?;
            Ok(J::Null)
        }
        "tie" => {
            let (a, b) = (g(w, st, &s["wall"])?, g(w, st, &s["host"])?);
            let walls = read_model_walls(w, None)?;
            let x = walls.iter().find(|y| y.base.guid == a).ok_or_else(|| JsErr("TypeError: x".into()))?;
            let h = walls.iter().find(|y| y.base.guid == b).ok_or_else(|| JsErr("TypeError: h".into()))?;
            let tie = tie_from(h, x).ok_or_else(|| JsErr("TypeError: tie".into()))?;
            write_tie(w, x.base.id, &tie)?;
            Ok(J::Null)
        }
        "regen" => {
            let storey = levels[s["storey"].as_u64().unwrap_or(0) as usize];
            let force: Option<Vec<String>> = match s.get("force") {
                Some(a) => {
                    let mut l = Vec::new();
                    for x in a.as_array().unwrap() {
                        l.push(g(w, st, x)?);
                    }
                    Some(l)
                }
                None => None,
            };
            Ok(json!({"walls": ww::regen_walls(w, Some(storey), force.as_deref(), &mut ctx.wall)?}))
        }
        "types" => {
            let types: Vec<StackType> = s["types"].as_array().unwrap().iter().map(type_of).collect();
            write_stack_types(w, &types)?;
            Ok(J::Null)
        }
        "mark" => {
            let mut list = Vec::new();
            for x in s["walls"].as_array().unwrap() {
                list.push(g(w, st, x)?);
            }
            let ty = s["type"].as_str().unwrap_or("").to_string();
            op(w, ctx, |w, _| mark_stacks_in(w, &list, &ty))?;
            Ok(J::Null)
        }
        "stackHost" => {
            let c = &s["spec"];
            let wall = g(w, st, &c["wall"])?;
            let hs = stack::HostSpec {
                wall: wall.clone(),
                type_key: c["typeKey"].as_str().unwrap_or("").to_string(),
                sill: c.get("sill").map_or(f64::NAN, num),
                height: c.get("height").map_or(f64::NAN, num),
                width: c.get("width").map_or(f64::NAN, num),
                offset: c.get("offset").map_or(f64::NAN, num),
            };
            let r = stack::stack_host(w, &hs)?;
            let mut out = c.clone();
            out["wall"] = json!(wall);
            if r.wall != wall {
                out["wall"] = json!(r.wall);
                out["offset"] = json!(r.offset);
            }
            Ok(out)
        }
        "stackMove" => {
            let c = &s["ch"];
            let mv = stack::OpeningMove { offset: opt(c.get("offset")), ..Default::default() };
            let r = stack::stack_move_opening(w, s["guid"].as_str().unwrap_or(""), &mv)?;
            let mut out = c.clone();
            if let Some(wl) = r.wall {
                out["wall"] = json!(wl);
                out["offset"] = nj(r.offset);
            }
            Ok(out)
        }
        "niches" => {
            let walls = read_model_walls(w, None)?;
            Ok(J::Array(
                stack::read_niches(w, None, &walls)?
                    .iter()
                    .map(|n| json!({"id": n.id, "wall": n.wall, "offset": n.offset, "width": n.width, "height": n.height, "sill": n.sill, "depth": n.depth, "face": n.face, "foreign": n.foreign}))
                    .collect(),
            ))
        }
        "read" => {
            let walls = read_model_walls(w, None)?;
            let mut known: Vec<String> = guids.to_vec();
            known.extend(st.made.iter().cloned());
            let mut lab = label(&known);
            let view: Vec<J> = walls
                .iter()
                .map(|x| {
                    json!({"guid": lab(&x.base.guid), "a": x.base.a, "b": x.base.b, "bulge": if x.bulge.is_nan() { 0.0 } else { x.bulge }, "height": x.base.height,
                        "baseOffset": x.base.base_offset, "typeKey": x.base.type_key, "topLevel": x.base.top_level,
                        "hostTie": x.host_tie.as_ref().map(|t| json!({"host": lab(&t.host), "side": t.side, "gap": nj(t.gap), "start": nj(t.start), "end": nj(t.end), "dir": t.dir})),
                        "stack": x.stack_mark.as_ref().map(|m| json!({"id": lab(&m.id), "type": m.ty, "k": m.k, "n": m.n}))})
                })
                .collect();
            let opens: Vec<J> = wop::read_wall_openings(w, &walls)?
                .iter()
                .map(|o| json!({"wall": o.wall, "offset": o.s.offset, "width": o.s.width, "height": o.s.height, "sill": o.s.sill, "from": o.from.clone().unwrap_or_default()}))
                .collect();
            Ok(json!({"walls": view, "opens": opens}))
        }
        other => panic!("unknown step {other}"),
    }
}

fn run_file(file: &str) {
    let bases = load("wall_write_bases_oracle.json");
    let d = load(file);
    let mut n = 0;
    let mut skipped: Vec<String> = Vec::new();
    for sc in d["scenarios"].as_array().unwrap() {
        // a change that closes a room: the JavaScript writes the room (IfcSpace and its boundaries) in settle, and the 0.5-level slabs.rs storey
        // loops know neither arcs nor the 0.17 rules for rooms: these scenarios wait for the storey-loops / space port (listed by name below)
        let name = sc["name"].as_str().unwrap_or("?");
        // (stack-curved-move writes the room and deletes it again in the same change)
        if name.starts_with("stack-curved") || sc["op"]["changed"].as_object().is_some_and(|c| c.values().any(|l| l["c"] == "IfcSpace")) {
            skipped.push(sc["name"].as_str().unwrap_or("?").to_string());
            continue;
        }
        let base = sc["base"].as_str().unwrap();
        let info = &bases["info"][base];
        let mut text = info["text"].as_str().unwrap().to_string();
        if let Some(k) = sc["pinWall"].as_u64() {
            text = pin_wall(&text, f(&info["wallIds"][k as usize]));
        }
        let guids: Vec<String> = info["walls"].as_array().unwrap().iter().map(|g| g.as_str().unwrap().to_string()).collect();
        let levels: Vec<f64> = info["levels"].as_array().unwrap().iter().map(|l| f(&l["id"])).collect();
        let steps = sc["steps"].as_array().unwrap().clone();
        run_op(text, &sc["op"], move |w| {
            let mut st = State { made: Vec::new(), opens: Vec::new() };
            let results: Vec<J> = steps
                .iter()
                .map(|s| match step(w, s, &guids, &levels, &mut st) {
                    Ok(v) => json!({"ok": v}),
                    Err(e) => json!({"threw": e.0}),
                })
                .collect();
            Ok(json!({"results": results}))
        });
        n += 1;
    }
    eprintln!("{n} scenarios compared; waiting for the storey-loops port: {skipped:?}");
    assert!(n > 10, "{n} scenarios");
}

#[test]
fn walls_hosted_on_walls_agree_with_the_javascript() {
    run_file("wall_host_ops_oracle.json");
}
#[test]
fn stacked_walls_agree_with_the_javascript() {
    run_file("wall_stack_ops_oracle.json");
}
