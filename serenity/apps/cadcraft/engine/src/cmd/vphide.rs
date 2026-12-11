//! VPHIDE and VPSHOW (`vphide-cmd.js`, CadCraft 0.14.0, MW.306): hide picked objects in one sheet viewport, and show
//! them again. The engine is [`cc_cad::vphide`].
//!
//! ```text
//! VPHIDE (VPH)   from inside a viewport, or from the sheet (a selected viewport, the only one, or a click inside one:
//!                it is entered first, as MSPACE does): pick objects; they are hidden in that viewport only
//! VPSHOW (VPS)   inside a viewport: the hidden objects are the rubber band; pick one to bring it back, All for every
//!                one
//! ```
//!
//! The reference's window leaves the drawing on the model the moment a viewport is entered; this tree's windows do it
//! when the frame ends. So the command opens the model itself once the host has entered the viewport, and the
//! selection that follows is of model objects whichever host runs it.
//!
//! A key for an object that has none comes from [`Mint`]: the reference's ten random bytes are drawn here from the
//! time the host gives, the drawing's version and the viewport, so a session's journal replays to the same keys.
//!
//! Not here: the Properties row "Hidden objects" of a viewport (`installVpHide`).

use std::rc::Rc;

use cc_cad::entity::Entity;
use cc_cad::vphide::{hidden_count, hidden_ids, hide_objects, show_objects};
use cc_cad::{MODEL, SpaceId};
use serde_json::Value;

use crate::engine::{Ctx, Opts, R, Reply, doc_err};

/// A repeatable source of new keys (`newKey()`'s ten bytes): splitmix64 over a seed the session's values make.
struct Mint(u64);
impl Mint {
    fn new(c: &Ctx, vp: u64) -> Mint {
        let now = c.sh().host.borrow().now_ms().filter(|t| t.is_finite()).map_or(0, f64::to_bits);
        let version = c.doc().version;
        Mint(now ^ version.rotate_left(32) ^ vp.rotate_left(17))
    }
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn key(&mut self) -> String {
        let (a, b) = (self.next().to_le_bytes(), self.next().to_le_bytes());
        let mut bytes = [0u8; 10];
        for (o, v) in bytes.iter_mut().zip(a.iter().chain(b.iter())) {
            *o = *v;
        }
        cc_cad::filekeys::new_key(&bytes)
    }
}

fn is_on_viewport(e: &Entity) -> bool {
    e.typ() == "viewport" && e.extra.get("on") != Some(&Value::Bool(false))
}

/// `host.enteredViewportInfo()`: the viewport being worked in, as the drawing has it now (its sheet's space, its id);
/// None when either is gone.
fn entered(c: &Ctx) -> Option<(SpaceId, u64)> {
    let (space, id) = c.sh().host.borrow().viewport_entered()?;
    let d = c.doc();
    let on_sheet = d.layouts.iter().any(|l| l.space == space);
    (on_sheet && d.space_map(space).and_then(|m| m.get(&id)).is_some_and(|e| e.typ() == "viewport")).then_some((space, id))
}

/// `workViewport(c)`: the viewport to work in (entering one from the sheet when needed), or None after saying why.
async fn work_viewport(c: &Ctx) -> R<Option<(SpaceId, u64)>> {
    if let Some(ev) = entered(c) {
        return Ok(Some(ev));
    }
    if c.doc().layout().is_none() || !c.sh().host.borrow().has_viewports() {
        c.print(&c.t("vphide.sheet"));
        return Ok(None);
    }
    let (vps, sel): (Vec<u64>, Vec<u64>) = {
        let d = c.doc();
        (d.entities().filter(|e| is_on_viewport(e)).filter_map(|e| e.id).collect(), c.sh().host.borrow().selection())
    };
    if vps.is_empty() {
        c.print(&c.t("vphide.noviewport"));
        return Ok(None);
    }
    let mut vp = {
        let d = c.doc();
        sel.iter().copied().find(|id| d.get(*id).is_some_and(is_on_viewport)).or(if vps.len() == 1 { vps.first().copied() } else { None })
    };
    while vp.is_none() {
        let p = c.must_point(c.t("vphide.pick"), Opts::default()).await?;
        vp = {
            let d = c.doc();
            c.sh().host.borrow().viewport_at(&d, p).filter(|id| d.get(*id).is_some_and(is_on_viewport))
        };
        if vp.is_none() {
            c.print(&c.t("vphide.notinside"));
        }
    }
    let Some(id) = vp else { return Ok(None) };
    c.set_selection(&[]);
    let space = c.doc().space;
    c.sh().host.borrow_mut().enter_viewport(space, id);
    let ev = entered(c);
    if ev.is_some() {
        // the model, through the viewport (see the module's note)
        c.sh().doc.borrow_mut().set_space_id(MODEL);
    }
    Ok(ev)
}

/// The viewport as the drawing has it now.
fn viewport(c: &Ctx, space: SpaceId, vp: u64) -> Option<Entity> {
    c.doc().space_map(space).and_then(|m| m.get(&vp)).cloned()
}

pub async fn vphide(c: Ctx) -> R {
    let Some((space, vp)) = work_viewport(&c).await? else { return Ok(()) };
    let sel = c.select(Some(c.t("vphide.prompt")), false).await?;
    let ids: Vec<u64> = {
        let d = c.doc();
        sel.0.iter().copied().filter(|id| d.get(*id).is_some()).collect()
    };
    if ids.is_empty() {
        return Ok(());
    }
    let locked = {
        let d = c.doc();
        ids.iter().any(|id| !d.get(*id).is_some_and(|e| d.editable(e)))
    };
    if locked {
        c.print(&c.t("vphide.locked"));
        return Ok(());
    }
    let mut mint = Mint::new(&c, vp);
    let r = hide_objects(&mut c.sh().doc.borrow_mut(), space, vp, &ids, "VPHIDE", &mut || mint.key()).map_err(doc_err)?;
    c.flush_notes();
    c.set_selection(&[]); // what is hidden here cannot stay selected
    let said = match r {
        Some(r) if r.hidden > 0 => c.tv("vphide.done", &[("n", r.hidden.to_string()), ("total", r.total.to_string())]),
        _ => c.t("vphide.already"),
    };
    c.print(&said);
    Ok(())
}

/// VPSHOW's questions: a hidden object picked, All, or Enter → how many came back.
async fn show_some(c: &Ctx, space: SpaceId, vp: u64, shown: &mut usize) -> R {
    let show = |ids: Option<&[u64]>| -> R<usize> {
        let r = show_objects(&mut c.sh().doc.borrow_mut(), space, vp, ids, "VPSHOW").map_err(doc_err)?;
        c.flush_notes();
        Ok(r.map_or(0, |r| r.shown))
    };
    loop {
        let left = viewport(c, space, vp).map_or(0, |v| hidden_ids(&c.doc(), &v).len());
        if left == 0 {
            break;
        }
        // pale while you choose: the hidden objects are the rubber band
        c.preview(Some(Rc::new(move |sh, _| {
            let d = sh.doc.borrow();
            let Some(v) = d.space_map(space).and_then(|m| m.get(&vp)) else { return Vec::new() };
            let model = d.space_map(MODEL);
            hidden_ids(&d, v)
                .iter()
                .filter_map(|id| model.and_then(|m| m.get(id)))
                .map(|e| {
                    let mut g = e.clone();
                    g.extra.insert("ghost".into(), Value::Bool(true));
                    g
                })
                .collect()
        })));
        let options = vec![c.opt("A", &c.t("vpshow.opt.all"))];
        match c.point(c.t("vpshow.prompt"), Opts { none: true, options, ..Opts::default() }).await? {
            Reply::Null => break,
            Reply::Opt(k) if k == "A" => {
                *shown = shown.saturating_add(show(None)?);
                break;
            }
            Reply::Point(p, _) => {
                let id = c.sh().host.borrow().pick_hidden_at(&c.doc(), p);
                if let Some(id) = id {
                    *shown = shown.saturating_add(show(Some(&[id]))?);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

pub async fn vpshow(c: Ctx) -> R {
    let Some((space, vp)) = work_viewport(&c).await? else { return Ok(()) };
    let count = |c: &Ctx| viewport(c, space, vp).map_or(0, |v| hidden_count(&v));
    if count(&c) == 0 {
        c.print(&c.t("vpshow.none"));
        return Ok(());
    }
    let mut shown = 0usize;
    let r = show_some(&c, space, vp, &mut shown).await;
    c.preview(None);
    r?;
    if shown > 0 {
        c.print(&c.tv("vpshow.done", &[("n", shown.to_string()), ("total", count(&c).to_string())]));
    }
    Ok(())
}
