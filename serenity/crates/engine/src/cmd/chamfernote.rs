//! CHAMFERNOTE (`chamfernote-cmd.js`, CadCraft 0.14.0, MW.336): a chamfer note placed with one pick. The measuring and
//! the text are [`cc_cad_geom::chamfernote`].
//!
//! ```text
//! CHAMFERNOTE (CHN)   pick the chamfer line: the note reads its distances and angle from the two lines it joins and is
//!                     written as 2 x 45°, 2 x 2, C2 or length / angle (the drawing's note settings; option Settings),
//!                     on a leader or along the chamfer.
//! ```
//!
//! One undo step. The note keeps which chamfer it belongs to (extended data `CADCRAFT_CHAMFERNOTE`, naming the chamfer
//! and its two sides by their object keys): when the corner changes, its text changes in the same step
//! ([`cc_cad_geom::chamfernote::follow`], installed by the engine). The drawing's note settings are `doc.meta.mech`;
//! changing them is not an undo step, as in the reference.
//!
//! This port has no keys on every object (see the model's note): the chamfer and its sides get one here when they
//! have none, which is the reference's own path for a drawing whose objects carry no keys.

use cc_cad::entity::{Entity, Geo, Mleader, Text};
use cc_cad::{Obj, js};
use cc_cad_geom::chamfernote::{
    Chamfer, FORMATS, MECH_KEY, Mech, chamfer_at, chamfer_text, clean_mech, count_prefix, key_of, length_writer, new_key, note_xd,
    settings_of,
};
use cc_cad_geom::jsmath::JsMath;
use cc_geom::P2;
use serde_json::Value;

use crate::engine::{Ctx, Opts, R, Reply};
use crate::input::{Def, Opt};

const PI: f64 = core::f64::consts::PI;

/// Our own option words, shown as written (`O(key, label)`).
fn own(key: &str, label: String) -> Opt {
    Opt { key: key.into(), label: label.clone(), en: Some(label), hidden: false }
}

/// A typed answer as upper-case text (`kw`).
fn kw(r: &Reply) -> String {
    match r {
        Reply::Opt(k) | Reply::Str(k) => k.to_uppercase(),
        _ => String::new(),
    }
}

/// `doc.current.dim[k] || d`
fn dim_or(c: &Ctx, k: &str, d: f64) -> f64 {
    js::or(c.doc().current.dim.get(k).and_then(Value::as_f64), d)
}

/// Place a note for the chamfer `m`; one undo step → the new note's id (`placeNote`).
pub fn place_note(c: &Ctx, m: &Chamfer, st: &Mech, count: u32) -> R<u64> {
    let text = {
        let d = c.doc();
        format!("{}{}", count_prefix(count, st.mult), chamfer_text(m, st, &length_writer(&d, Some(st))).0)
    };
    let mid = P2::new((m.a.x + m.b.x) / 2.0, (m.a.y + m.b.y) / 2.0);
    let scale = dim_or(c, "scale", 1.0);
    let h = dim_or(c, "txt", 2.5) * scale;
    // from the chamfer outward, toward the cut-off corner
    let out = P2::new(m.v.x - mid.x, m.v.y - mid.y);
    let len = js::or(Some(js::hypot(out.x, out.y)), 1.0);
    let u = P2::new(out.x / len, out.y / len);
    let geo = if st.place == "along" {
        let mut rot = (m.b.y - m.a.y).jatan2(m.b.x - m.a.x);
        if rot.jcos() < -1e-9 || (rot.jcos().abs() <= 1e-9 && rot.jsin() < 0.0) {
            rot += PI;
        }
        let (nx, ny) = (-rot.jsin(), rot.jcos());
        let sgn = if nx * u.x + ny * u.y >= 0.0 { 1.0 } else { -1.0 };
        let off = h * 0.6;
        Geo::Text(Text {
            x: mid.x + sgn * nx * off,
            y: mid.y + sgn * ny * off,
            h,
            s: text,
            rot: Some(rot),
            ha: Some("center".into()),
            va: Some("baseline".into()),
            wf: Some(1.0),
            ww: None,
            ls: None,
        })
    } else {
        let reach = h * 5.0;
        let to = P2::new(mid.x + u.x * reach, mid.y + u.y * reach);
        let asz = dim_or(c, "asz", 2.5) * scale;
        let gap = c.doc().current.dim.get("gap").and_then(Value::as_f64).unwrap_or(0.625) * scale;
        let mut look = Obj::new();
        look.insert("asz".into(), cc_cad::num(asz));
        look.insert("dogleg".into(), cc_cad::num(asz));
        look.insert("gap".into(), cc_cad::num(gap));
        Geo::Mleader(Mleader {
            pts: vec![mid, to],
            dir: Some(if to.x >= mid.x { 1.0 } else { -1.0 }),
            s: Some(text),
            h: Some(h),
            ww: None,
            ls: None,
            st: Some(look),
        })
    };
    let mut note: Entity = crate::cmd::draw::ent(c, geo);
    let ids = [Some(m.id), m.sides[0], m.sides[1]];
    c.change("CHAMFERNOTE", |d| {
        // the chamfer and its sides need keys, so the note can find them again
        let mut keys: Vec<String> = Vec::with_capacity(3);
        for id in ids {
            let Some((id, o)) = id.and_then(|id| d.get(id).cloned().map(|o| (id, o))) else {
                keys.push(String::new());
                continue;
            };
            if let Some(k) = key_of(&o) {
                keys.push(k.to_string());
                continue;
            }
            let k = new_key(d);
            let mut keyed = o;
            keyed.extra.insert("key".into(), Value::String(k.clone()));
            d.update(id, keyed)?;
            keys.push(k);
        }
        let [k0, k1, k2] = [0, 1, 2].map(|i| keys.get(i).map_or("", String::as_str));
        note.extra.insert("xd".into(), note_xd(k0, m.piece, st, k1, k2, count));
        d.add_id(note)
    })
}

/// The letters of the four formats, in the order of [`FORMATS`].
const FORMAT_KEYS: [&str; 4] = ["D", "T", "C", "L"];

/// Option Settings: the format, the multiplier sign and the place of new notes (`askSettings`).
async fn ask_settings(c: &Ctx) -> R {
    let cur = settings_of(&c.doc());
    let ask = |prompt: &str, options: Vec<Opt>, default: &str| {
        c.keyword(c.t(prompt), Opts { options, default: Some(Def::Str(default.into())), ..Opts::default() })
    };
    let formats: Vec<Opt> = FORMATS.iter().zip(FORMAT_KEYS).map(|(k, key)| own(key, c.t(&format!("chamfer.fmt.{k}")))).collect();
    let at = FORMATS.iter().position(|k| *k == cur.fmt).unwrap_or(0);
    let f = kw(&ask("chamfer.set.fmt", formats, FORMAT_KEYS.get(at).copied().unwrap_or("D")).await?);
    let first = |s: &str| s.chars().next().map(String::from).unwrap_or_default();
    let fmt = FORMAT_KEYS.iter().position(|k| *k == first(&f)).and_then(|i| FORMATS.get(i).copied()).unwrap_or(cur.fmt);
    let signs = vec![own("X", c.t("chamfer.mult.x")), own("M", c.t("chamfer.mult.times"))];
    let m = kw(&ask("chamfer.set.mult", signs, if cur.mult == "x" { "X" } else { "M" }).await?);
    let mult = if first(&m) == "M" { "×" } else { "x" };
    let places = vec![own("L", c.t("chamfer.place.leader")), own("A", c.t("chamfer.place.along"))];
    let p = kw(&ask("chamfer.set.place", places, if cur.place == "along" { "A" } else { "L" }).await?);
    let place = if first(&p) == "A" { "along" } else { "leader" };
    let next = Mech { fmt, mult, place, ..cur };
    c.sh.doc.borrow_mut().meta.insert(MECH_KEY.into(), next.to_value());
    let vars = [
        ("fmt", c.t(&format!("chamfer.fmt.{fmt}"))),
        ("mult", c.t(if mult == "x" { "chamfer.mult.x" } else { "chamfer.mult.times" })),
        ("place", c.t(&format!("chamfer.place.{place}")).to_lowercase()),
    ];
    c.print(&c.tv("chamfer.set.done", &vars));
    Ok(())
}

/// `CHAMFERNOTE` (`CHN`).
pub async fn chamfernote(c: Ctx) -> R {
    loop {
        let options = vec![own("S", c.t("chamfer.opt.settings"))];
        let (id, at) = match c.entity(c.t("chamfer.prompt"), Opts { none: true, options, ..Opts::default() }).await? {
            Reply::Pick { id, at, .. } => (id, at),
            Reply::Opt(k) => {
                if k.to_uppercase() == "S" {
                    ask_settings(&c).await?;
                }
                continue;
            }
            _ => return Ok(()),
        };
        let measured = chamfer_at(&c.doc(), id, Some(at), None);
        let m = match measured {
            Ok(m) => m,
            Err(e) => {
                c.print(&c.t(&format!("chamfer.err.{}", e.code())));
                continue;
            }
        };
        let st = clean_mech(Some(&settings_of(&c.doc()).to_value()));
        let mut n = 1u32;
        if st.count {
            let q = c.number(c.t("chamfer.count"), Opts { default: Some(Def::Num(1.0)), ..Opts::default() }).await?;
            if let Reply::Num(q) = q
                && q.fract() == 0.0
                && let Some(k) = (1u32..=999).find(|k| f64::from(*k) == q)
            {
                n = k;
            }
        }
        let (text, fell) = {
            let d = c.doc();
            let (text, fell) = chamfer_text(&m, &st, &length_writer(&d, Some(&st)));
            (format!("{}{text}", count_prefix(n, st.mult)), fell)
        };
        place_note(&c, &m, &st, n)?;
        c.print(&c.tv("chamfer.done", &[("text", text.clone())]));
        if fell {
            c.print(&c.tv("chamfer.fell", &[("text", text)]));
        }
        c.set_selection(&[]);
        return Ok(());
    }
}
