//! ifc-civil-site.js (0.17.0): the site half of the whole-project IFC export, moved out of `writeCivilIfc()` unchanged as one
//! per-feature writer — fences (posts, panels, rails, pickets and gates as elements with `CadCraft_Fence`, one system per fence),
//! parcels (footprints), the Landscape workspace's elements (bodies as cylinders / prisms / meshes, property sets, materials and layer
//! sets, element types shared by key) and building masses (a building, its storeys, the mass as a proxy).
//!
//! Like [`crate::ifc_civil_corridors`] it takes the closures of `writeCivilIfc` as a trait ([`SiteIfcCtx`]: `w.ent` / `w.pt` /
//! `w.dir` / `w.has`, `root`, `pset`, `element`, `shape`, `place`, `tess`, the unit / origin shifts and the tokens `R`, `E`, `T`,
//! `words`) and makes exactly the calls the JavaScript makes, in the same order.
//!
//! Deviations, only on input the model gatherer never produces: JS throws on a fence without `posts` / `panels` / `rails` / `gates`,
//! on `model.parcels`, `model.landscape` or `model.masses` missing, and on a landscape element without `cls`; here a missing list
//! reads as empty and a missing `cls` as the empty text. Object keys are visited in the JSON's own order (JS puts integer-like keys
//! first). A mass without points writes no closing point.

use serde_json::Value;

use crate::ifc_civil_corridors::{Attr, ElementSpec, Id, Prop, PropVal, ShapeRep, step_list, step_string};
use crate::js::{arr, fin, num_to_string, numf, slice16_range, string_of, string_or_empty, to_js_string, truthy};

/// The counters this writer touches (`counts.fences`, `.parcels`, `.landscape`, `.psets`, `.masses`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SiteCount {
    Fences,
    Parcels,
    Landscape,
    Psets,
    Masses,
}

/// The `writeCivilIfc` closure as the site writer uses it.
pub trait SiteIfcCtx {
    fn lx(&self, x: f64) -> f64;
    fn ly(&self, y: f64) -> f64;
    fn lz(&self, z: f64) -> f64;
    /// `o`: the file origin `(x, y, z)`.
    fn origin(&self) -> (f64, f64, f64);
    fn m2(&self, a: f64) -> f64;
    /// `ctx.R(x)`: a real token.
    fn r(&self, x: f64) -> String;
    /// `ctx.E(text)`: an enumeration token.
    fn e(&self, text: &str) -> String;
    /// `ctx.words(text)`.
    fn words(&self, text: &str) -> String;
    /// `T[kind](value)`: a typed property value token (`bool`, `int`, `real`, `text`, `label`).
    fn t_tok(&self, kind: &str, v: &PropVal) -> String;
    fn w_has(&mut self, cls: &str) -> bool;
    fn o3(&mut self) -> Id;
    fn ax2d0(&mut self) -> Id;
    fn c_body(&mut self) -> Id;
    fn c_foot(&mut self) -> Id;
    fn site(&mut self) -> Id;
    fn site_lp(&mut self) -> Id;
    fn site_kids_push(&mut self, el: Id);
    fn put(&mut self, container: Id, el: Id);
    fn root(&mut self, cls: &str, tag: &str, attrs: &[(&str, Attr)]) -> Id;
    fn w_ent(&mut self, cls: &str, attrs: &[(&str, Attr)]) -> Id;
    fn w_pt(&mut self, p: &[f64]) -> Id;
    fn w_dir(&mut self, d: &[f64]) -> Id;
    fn pset(&mut self, objs: &[Id], name: &str, props: &[Prop], tag: &str);
    /// `place(rel, at)`.
    fn place(&mut self, rel: Option<Id>, at: Option<Id>) -> Id;
    fn element(&mut self, spec: ElementSpec) -> Id;
    fn shape(&mut self, reps: &[ShapeRep]) -> Id;
    /// `tess({ pos, idx, closed })` → `[representation type, item]`.
    fn tess(&mut self, pos: &[f64], idx: &[f64], closed: bool) -> (String, Id);
    fn count(&mut self, what: SiteCount);
    fn count_get(&self, what: SiteCount) -> f64;
}

fn raw(s: String) -> Attr {
    Attr::Raw(s)
}
fn s(x: &str) -> Attr {
    Attr::Raw(step_string(x))
}
fn l(ids: &[Id]) -> Attr {
    Attr::Raw(step_list(ids))
}
fn id(i: &Id) -> Attr {
    Attr::Id(i.clone())
}

/// A property value as the JavaScript row carries it.
fn pv(v: Option<&Value>) -> PropVal {
    match v {
        None | Some(Value::Null) => PropVal::Null,
        Some(Value::Number(_)) => PropVal::Num(numf(v)),
        Some(Value::Bool(b)) => PropVal::Bool(*b),
        Some(Value::String(t)) => PropVal::Str(t.clone()),
        Some(x) => PropVal::Str(to_js_string(x)),
    }
}
fn prop(name: &str, v: PropVal, kind: &'static str) -> Prop {
    Prop { name: name.to_string(), value: v, kind }
}
fn pnum(name: &str, v: f64, kind: &'static str) -> Prop {
    prop(name, PropVal::Num(v), kind)
}
fn plabel(name: &str, v: String) -> Prop {
    prop(name, PropVal::Str(v), "label")
}
/// `a || b` for a text.
fn or_text(v: Option<&Value>, other: &str) -> String {
    if truthy(v) { string_of(v) } else { other.to_string() }
}
/// `a || b` for a number.
fn or_num(v: Option<&Value>, other: f64) -> f64 {
    if truthy(v) { numf(v) } else { other }
}
fn xyz(p: Option<&Value>) -> (f64, f64, f64) {
    (numf(p.and_then(|q| q.get("x"))), numf(p.and_then(|q| q.get("y"))), numf(p.and_then(|q| q.get("z"))))
}

/// The `value(v, key)` of the landscape property sets: `[kind, value]`.
fn value(v: &Value, key: &str) -> (&'static str, PropVal) {
    match v {
        Value::Bool(b) => ("bool", PropVal::Bool(*b)),
        Value::Number(_) if fin(Some(v)).is_some() => {
            let x = numf(Some(v));
            if key.ends_with("Count") && x.fract() == 0.0 { ("int", PropVal::Num(x)) } else { ("real", PropVal::Num(x)) }
        }
        _ => {
            let t = string_or_empty(Some(v));
            if crate::js::len16(&t) > 255 {
                ("text", PropVal::Str(slice16_range(&to_js_string(v), 0, Some(2000))))
            } else {
                ("label", PropVal::Str(t))
            }
        }
    }
}
/// `Object.entries(pr).filter(([, v]) => v !== '' && v != null)`.
fn entries(pr: Option<&Value>) -> Vec<(&String, &Value)> {
    match pr.and_then(Value::as_object) {
        Some(m) => m.iter().filter(|(_, v)| !v.is_null() && v.as_str() != Some("")).collect(),
        None => Vec::new(),
    }
}

fn rect(ctx: &mut dyn SiteIfcCtx, ax2d0: &Id, xd: f64, yd: f64) -> Id {
    let (x, y) = (ctx.r(xd), ctx.r(yd));
    ctx.w_ent(
        "IfcRectangleProfileDef",
        &[("ProfileType", raw(".AREA.".into())), ("Position", id(ax2d0)), ("XDim", raw(x)), ("YDim", raw(y))],
    )
}

/// `solidAlong(a, b, xd, yd, midUp)`: a rectangle `xd` by `yd` swept from `a` to `b`.
fn solid_along(ctx: &mut dyn SiteIfcCtx, ax2d0: &Id, a: (f64, f64, f64), b: (f64, f64, f64), xd: f64, yd: f64, mid_up: f64) -> Option<Id> {
    let (dx, dy, dz) = (b.0 - a.0, b.1 - a.1, b.2 - a.2);
    let l3 = crate::js::hypot3(dx, dy, dz);
    if !(l3 > 1e-9) {
        return None;
    }
    let u = [dx / l3, dy / l3, dz / l3];
    let hl = {
        let h = crate::js::hypot3(u[0], u[1], 0.0);
        if h == 0.0 || h.is_nan() { 1.0 } else { h }
    };
    let rf = [-u[1] / hl, u[0] / hl, 0.0];
    let area = rect(ctx, ax2d0, xd, yd);
    let loc = ctx.w_pt(&[ctx.lx(a.0), ctx.ly(a.1), ctx.lz(a.2 + mid_up)]);
    let axis = ctx.w_dir(&u);
    let refd = ctx.w_dir(&rf);
    let pos = ctx.w_ent("IfcAxis2Placement3D", &[("Location", id(&loc)), ("Axis", id(&axis)), ("RefDirection", id(&refd))]);
    let ext = ctx.w_dir(&[0.0, 0.0, 1.0]);
    let depth = ctx.r(l3);
    Some(ctx.w_ent(
        "IfcExtrudedAreaSolid",
        &[("SweptArea", id(&area)), ("Position", id(&pos)), ("ExtrudedDirection", id(&ext)), ("Depth", raw(depth))],
    ))
}

struct Ls<'a> {
    z: &'a Id,
    ax2d0: &'a Id,
    o: (f64, f64, f64),
}

fn ext(ctx: &mut dyn SiteIfcCtx, k: &Ls, prof: &Id, z0: f64, z1: f64) -> Id {
    let pt = ctx.w_pt(&[0.0, 0.0, z0]);
    let pos = ctx.w_ent("IfcAxis2Placement3D", &[("Location", id(&pt))]);
    let depth = ctx.r(crate::js::max(1e-4, z1 - z0));
    ctx.w_ent(
        "IfcExtrudedAreaSolid",
        &[("SweptArea", id(prof)), ("Position", id(&pos)), ("ExtrudedDirection", id(k.z)), ("Depth", raw(depth))],
    )
}

fn poly_prof(ctx: &mut dyn SiteIfcCtx, pts: &[Value]) -> Id {
    let mut ring: Vec<Id> = pts.iter().map(|p| ctx.w_pt(&[numf(p.get("x")), numf(p.get("y"))])).collect();
    if let Some(f) = ring.first().cloned() {
        ring.push(f);
    }
    let curve = ctx.w_ent("IfcPolyline", &[("Points", l(&ring))]);
    ctx.w_ent("IfcArbitraryClosedProfileDef", &[("ProfileType", raw(".AREA.".into())), ("OuterCurve", id(&curve))])
}

/// `lsSolids(b)`: `[representation type, item]` for a landscape element's body.
fn ls_solids(ctx: &mut dyn SiteIfcCtx, k: &Ls, b: Option<&Value>) -> Vec<(String, Id)> {
    let Some(b) = b.filter(|v| truthy(Some(*v))) else { return Vec::new() };
    let kind = b.get("kind").and_then(Value::as_str).unwrap_or("");
    let mut out = Vec::new();
    match kind {
        "cylinders" => {
            for p in arr(b.get("parts")).iter().filter(|p| numf(p.get("r")) > 0.0 && numf(p.get("z1")) > numf(p.get("z0"))) {
                let radius = ctx.r(numf(p.get("r")));
                let prof = ctx.w_ent(
                    "IfcCircleProfileDef",
                    &[("ProfileType", raw(".AREA.".into())), ("Position", id(k.ax2d0)), ("Radius", raw(radius))],
                );
                out.push(("SweptSolid".to_string(), ext(ctx, k, &prof, numf(p.get("z0")), numf(p.get("z1")))));
            }
        }
        "prism" => {
            let pts = arr(b.get("pts"));
            if pts.len() >= 3 && numf(b.get("z1")) > numf(b.get("z0")) {
                let prof = poly_prof(ctx, pts);
                out.push(("SweptSolid".to_string(), ext(ctx, k, &prof, numf(b.get("z0")), numf(b.get("z1")))));
            }
        }
        "prisms" => {
            for q in arr(b.get("list")) {
                let mut m = serde_json::Map::new();
                m.insert("kind".into(), Value::String("prism".into()));
                if let Some(o) = q.as_object() {
                    for (key, v) in o {
                        m.insert(key.clone(), v.clone());
                    }
                }
                out.extend(ls_solids(ctx, k, Some(&Value::Object(m))));
            }
        }
        "mesh" => {
            let idx = arr(b.get("indices"));
            if idx.len() >= 3 {
                let mut pos: Vec<f64> = arr(b.get("positions")).iter().map(|v| numf(Some(v))).collect();
                let mut i = 0;
                while i < pos.len() {
                    pos[i] += k.o.0;
                    if i + 1 < pos.len() {
                        pos[i + 1] += k.o.1;
                    }
                    if i + 2 < pos.len() {
                        pos[i + 2] += k.o.2;
                    }
                    i += 3;
                }
                let idx: Vec<f64> = idx.iter().map(|v| numf(Some(v))).collect();
                out.push(ctx.tess(&pos, &idx, false));
            }
        }
        _ => {}
    }
    out
}

/// `writeIfcSite(ctx)`: fences, parcels, landscape elements and building masses.
pub fn write_ifc_site(ctx: &mut dyn SiteIfcCtx, model: &Value) {
    let o = ctx.origin();
    let ax2d0 = ctx.ax2d0();
    let c_body = ctx.c_body();
    let site = ctx.site();

    // ---- fences
    for fm in arr(model.get("fences")) {
        let mut members: Vec<Id> = Vec::new();
        let ptag = format!("fence|{}", string_of(fm.get("id")));
        let fname = string_of(fm.get("name"));
        let fence_name = or_text(fm.get("name"), &string_of(fm.get("id")));
        let ftype = string_or_empty(fm.get("type"));
        let panel_thk = fm.get("panelThk");
        // add(spec, solid, kind, props)
        let add = |ctx: &mut dyn SiteIfcCtx, members: &mut Vec<Id>, spec: ElementSpec, solid: Option<Id>, kind: &str, props: Vec<Prop>| {
            let Some(solid) = solid else { return };
            let rep = ctx.shape(&[ShapeRep { context: c_body.clone(), ident: "Body".into(), ty: "SweptSolid".into(), items: vec![solid] }]);
            let tag = spec.tag.clone();
            let el = ctx.element(ElementSpec { rep: Some(rep), ..spec });
            ctx.put(site.clone(), el.clone());
            members.push(el.clone());
            ctx.count(SiteCount::Fences);
            let mut rows = vec![plabel("Fence", fence_name.clone()), plabel("Part", kind.to_string()), plabel("Type", ftype.clone())];
            rows.extend(props);
            ctx.pset(&[el], "CadCraft_Fence", &rows, &tag);
        };
        let spec = |cls: &str, pre: &str, name: String, label: &str, tag: String, extra: Vec<(String, Attr)>| ElementSpec {
            cls: cls.into(),
            pre: pre.into(),
            name,
            label: label.into(),
            tag,
            rep: None,
            at: None,
            extra,
        };
        for p in arr(fm.get("posts")) {
            let sp =
                spec("IfcMember", "POST", format!("{fname} post"), "Fence post", format!("{ptag}|{}", string_of(p.get("id"))), Vec::new());
            let size = numf(p.get("size"));
            let area = rect(ctx, &ax2d0, size, size);
            let pt = ctx.w_pt(&[ctx.lx(numf(p.get("x"))), ctx.ly(numf(p.get("y"))), ctx.lz(numf(p.get("base")))]);
            let pos = ctx.w_ent("IfcAxis2Placement3D", &[("Location", id(&pt))]);
            let dir = ctx.w_dir(&[0.0, 0.0, 1.0]);
            let len = numf(p.get("top")) - numf(p.get("base"));
            let depth = ctx.r(len);
            let solid = ctx.w_ent(
                "IfcExtrudedAreaSolid",
                &[("SweptArea", id(&area)), ("Position", id(&pos)), ("ExtrudedDirection", id(&dir)), ("Depth", raw(depth))],
            );
            add(ctx, &mut members, sp, Some(solid), "post", vec![prop("PostKind", pv(p.get("kind")), "label"), pnum("Length", len, "len")]);
        }
        for n in arr(fm.get("panels")) {
            let sp = spec(
                "IfcRailing",
                "USERDEFINED",
                format!("{fname} panel"),
                "Fence panel",
                format!("{ptag}|{}", string_of(n.get("id"))),
                Vec::new(),
            );
            let h = numf(n.get("height"));
            let solid = solid_along(ctx, &ax2d0, xyz(n.get("a")), xyz(n.get("b")), or_num(panel_thk, h * 0.02), h, h / 2.0);
            add(
                ctx,
                &mut members,
                sp,
                solid,
                "panel",
                vec![prop("Height", pv(n.get("height")), "len"), prop("Length", pv(n.get("len")), "len")],
            );
        }
        for r in arr(fm.get("rails")) {
            let sp = spec(
                "IfcMember",
                "USERDEFINED",
                format!("{fname} rail"),
                "Fence rail",
                format!("{ptag}|{}", string_of(r.get("id"))),
                Vec::new(),
            );
            let size = numf(r.get("size"));
            let solid = solid_along(ctx, &ax2d0, xyz(r.get("a")), xyz(r.get("b")), size, size, 0.0);
            add(ctx, &mut members, sp, solid, "rail", Vec::new());
        }
        for k in arr(fm.get("pickets")) {
            let hl = crate::js::hypot3(numf(k.get("dx")), numf(k.get("dy")), 0.0);
            let hl = if hl == 0.0 || hl.is_nan() { 1.0 } else { hl };
            let kw = numf(k.get("w"));
            let thk = or_num(panel_thk, kw * 0.5);
            let sp = spec(
                "IfcMember",
                "USERDEFINED",
                format!("{fname} picket"),
                "Fence picket",
                format!("{ptag}|{}", string_of(k.get("id"))),
                Vec::new(),
            );
            let area = rect(ctx, &ax2d0, kw, thk);
            let pt = ctx.w_pt(&[ctx.lx(numf(k.get("x"))), ctx.ly(numf(k.get("y"))), ctx.lz(numf(k.get("z")))]);
            let axis = ctx.w_dir(&[0.0, 0.0, 1.0]);
            let rd = ctx.w_dir(&[numf(k.get("dx")) / hl, numf(k.get("dy")) / hl, 0.0]);
            let pos = ctx.w_ent("IfcAxis2Placement3D", &[("Location", id(&pt)), ("Axis", id(&axis)), ("RefDirection", id(&rd))]);
            let dir = ctx.w_dir(&[0.0, 0.0, 1.0]);
            let depth = ctx.r(numf(k.get("height")));
            let solid = ctx.w_ent(
                "IfcExtrudedAreaSolid",
                &[("SweptArea", id(&area)), ("Position", id(&pos)), ("ExtrudedDirection", id(&dir)), ("Depth", raw(depth))],
            );
            add(ctx, &mut members, sp, Some(solid), "picket", vec![prop("Height", pv(k.get("height")), "len")]);
        }
        for g in arr(fm.get("gates")) {
            let h = numf(g.get("height"));
            let name = if truthy(g.get("name")) { string_of(g.get("name")) } else { format!("{fname} gate") };
            let extra = vec![("OverallHeight".to_string(), raw(ctx.r(h))), ("OverallWidth".to_string(), raw(ctx.r(numf(g.get("width")))))];
            let sp = spec("IfcDoor", "GATE", name, "Fence gate", format!("{ptag}|{}", string_of(g.get("id"))), extra);
            let solid = solid_along(ctx, &ax2d0, xyz(g.get("a")), xyz(g.get("b")), or_num(panel_thk, h * 0.02), h, h / 2.0);
            add(
                ctx,
                &mut members,
                sp,
                solid,
                "gate",
                vec![prop("Width", pv(g.get("width")), "len"), prop("Leaves", pv(g.get("leaves")), "int")],
            );
        }
        if !members.is_empty() {
            let cls = if ctx.w_has("IfcDistributionSystem") { "IfcDistributionSystem" } else { "IfcSystem" };
            let sys = ctx.root(
                cls,
                &format!("system|{ptag}"),
                &[("Name", s(&fence_name)), ("ObjectType", s("Fence")), ("PredefinedType", raw(".NOTDEFINED.".into()))],
            );
            ctx.root(
                "IfcRelAssignsToGroup",
                &format!("system|{ptag}|members"),
                &[("RelatedObjects", l(&members)), ("RelatingGroup", id(&sys))],
            );
        }
    }

    // ---- parcels (footprints)
    let c_foot = ctx.c_foot();
    for r in arr(model.get("parcels")) {
        let mut ring: Vec<Id> = arr(r.get("pts")).iter().map(|q| ctx.w_pt(&[ctx.lx(numf(q.get("x"))), ctx.ly(numf(q.get("y")))])).collect();
        if let Some(f) = ring.first().cloned() {
            ring.push(f);
        }
        let curve = ctx.w_ent("IfcPolyline", &[("Points", l(&ring))]);
        let rep = ctx.shape(&[ShapeRep { context: c_foot.clone(), ident: "FootPrint".into(), ty: "Curve2D".into(), items: vec![curve] }]);
        let tag = format!("parcel|{}", string_of(r.get("id")));
        let el = ctx.element(ElementSpec {
            cls: "IfcGeographicElement".into(),
            pre: "USERDEFINED".into(),
            name: string_of(r.get("name")),
            label: "Parcel".into(),
            tag: tag.clone(),
            rep: Some(rep),
            at: None,
            extra: vec![("ObjectType".into(), s("Parcel"))],
        });
        ctx.put(site.clone(), el.clone());
        ctx.count(SiteCount::Parcels);
        let area = ctx.m2(numf(r.get("area")));
        ctx.pset(&[el], "CadCraft_Parcel", &[pnum("Area", area, "area")], &tag);
    }

    // ---- the Landscape workspace
    let mut types: Vec<(String, (Id, Vec<Id>))> = Vec::new();
    let mut materials: Vec<(String, Id)> = Vec::new();
    let z = ctx.w_dir(&[0.0, 0.0, 1.0]);
    let xd = ctx.w_dir(&[1.0, 0.0, 0.0]);
    let k = Ls { z: &z, ax2d0: &ax2d0, o };
    for (i, e) in arr(model.get("landscape")).iter().enumerate() {
        let tag = format!("ls|{}", if truthy(e.get("tag")) { string_of(e.get("tag")) } else { num_to_string(i as f64) });
        let at = e.get("at").filter(|v| truthy(Some(*v)));
        let (ax, ay, az, rot) = match at {
            Some(a) => (numf(a.get("x")), numf(a.get("y")), or_num(a.get("z"), 0.0), or_num(a.get("rot"), 0.0)),
            None => (o.0, o.1, 0.0, 0.0),
        };
        let pt = ctx.w_pt(&[ctx.lx(ax), ctx.ly(ay), ctx.lz(az)]);
        let rd = if rot != 0.0 && !rot.is_nan() { ctx.w_dir(&[rot.cos(), rot.sin(), 0.0]) } else { xd.clone() };
        let plc = ctx.w_ent("IfcAxis2Placement3D", &[("Location", id(&pt)), ("Axis", id(&z)), ("RefDirection", id(&rd))]);
        let items = ls_solids(ctx, &k, e.get("body"));
        let mut kinds: Vec<&String> = Vec::new();
        for it in &items {
            if !kinds.contains(&&it.0) {
                kinds.push(&it.0);
            }
        }
        let rep = if items.is_empty() {
            None
        } else {
            let ty = if kinds.len() == 1 { kinds[0].clone() } else { "SolidModel".to_string() };
            Some(ctx.shape(&[ShapeRep {
                context: c_body.clone(),
                ident: "Body".into(),
                ty,
                items: items.iter().map(|x| x.1.clone()).collect(),
            }]))
        };
        let predefined = e.get("predefined");
        let label = if truthy(e.get("objectType")) {
            string_of(e.get("objectType"))
        } else {
            let pre = string_or_empty(predefined);
            let text = if truthy(predefined) && pre != "NOTDEFINED" && pre != "USERDEFINED" {
                pre
            } else {
                string_or_empty(e.get("cls")).strip_prefix("Ifc").map(str::to_string).unwrap_or_else(|| string_or_empty(e.get("cls")))
            };
            ctx.words(&text)
        };
        let extra =
            if truthy(e.get("objectType")) { vec![("ObjectType".to_string(), s(&string_of(e.get("objectType"))))] } else { Vec::new() };
        let el = ctx.element(ElementSpec {
            cls: string_or_empty(e.get("cls")),
            pre: or_text(predefined, "NOTDEFINED"),
            name: string_of(e.get("name")),
            label: label.clone(),
            tag: tag.clone(),
            rep,
            at: Some(plc),
            extra,
        });
        ctx.put(site.clone(), el.clone());
        ctx.count(SiteCount::Landscape);
        if let Some(ps) = e.get("psets").and_then(Value::as_object) {
            for (pn, pr) in ps {
                let rows: Vec<Prop> = entries(Some(pr))
                    .into_iter()
                    .map(|(key, v)| {
                        let (f, x) = value(v, key);
                        Prop { name: key.clone(), value: x, kind: f }
                    })
                    .collect();
                ctx.pset(&[el.clone()], pn, &rows, &tag);
            }
        }
        if truthy(e.get("material")) {
            let mat_v = e.get("material");
            let mut mat = |ctx: &mut dyn SiteIfcCtx, n: &str| -> Id {
                if let Some((_, m)) = materials.iter().find(|(k2, _)| k2 == n) {
                    return m.clone();
                }
                let m = ctx.w_ent("IfcMaterial", &[("Name", s(n))]);
                materials.push((n.to_string(), m.clone()));
                m
            };
            let reference =
                match mat_v {
                    Some(Value::String(t)) => mat(ctx, t),
                    _ => {
                        let mut layers: Vec<Id> = Vec::new();
                        for m in arr(mat_v) {
                            let name = string_of(m.get("name"));
                            let material = mat(ctx, &name);
                            let thick = ctx.r(crate::js::max(numf(m.get("thickness")), 1e-6));
                            layers.push(ctx.w_ent(
                                "IfcMaterialLayer",
                                &[("Material", id(&material)), ("LayerThickness", raw(thick)), ("Name", s(&name))],
                            ));
                        }
                        ctx.w_ent("IfcMaterialLayerSet", &[("MaterialLayers", l(&layers)), ("LayerSetName", s(&tag))])
                    }
                };
            ctx.root(
                "IfcRelAssociatesMaterial",
                &format!("mat|{tag}"),
                &[("RelatedObjects", l(std::slice::from_ref(&el))), ("RelatingMaterial", id(&reference))],
            );
        }
        if let Some(ty_v) = e.get("type").filter(|v| truthy(Some(*v))) {
            let key = string_of(ty_v.get("key"));
            let pos = match types.iter().position(|(k2, _)| *k2 == key) {
                Some(p) => p,
                None => {
                    let want =
                        if truthy(ty_v.get("cls")) { string_of(ty_v.get("cls")) } else { format!("{}Type", string_of(e.get("cls"))) };
                    let tcls = if ctx.w_has(&want) {
                        want.clone()
                    } else if ctx.w_has("IfcCivilElementType") {
                        "IfcCivilElementType".to_string()
                    } else {
                        "IfcBuildingElementProxyType".to_string()
                    };
                    let mut sets: Vec<Id> = Vec::new();
                    if let Some(ps) = ty_v.get("psets").filter(|v| truthy(Some(*v))).and_then(Value::as_object) {
                        for (pn, pr) in ps {
                            let mut single: Vec<Id> = Vec::new();
                            for (kk, v) in entries(Some(pr)) {
                                let (f, x) = value(v, kk);
                                let tok = ctx.t_tok(f, &x);
                                single.push(ctx.w_ent("IfcPropertySingleValue", &[("Name", s(kk)), ("NominalValue", raw(tok))]));
                            }
                            if single.is_empty() {
                                continue;
                            }
                            ctx.count(SiteCount::Psets);
                            sets.push(ctx.root(
                                "IfcPropertySet",
                                &format!("tpset|{key}|{pn}"),
                                &[("Name", s(pn)), ("HasProperties", l(&single))],
                            ));
                        }
                    }
                    let pre =
                        if truthy(ty_v.get("predefined")) { string_of(ty_v.get("predefined")) } else { or_text(predefined, "NOTDEFINED") };
                    let attrs = [
                        ("Name", s(&string_of(ty_v.get("name")))),
                        ("HasPropertySets", if sets.is_empty() { Attr::Null } else { l(&sets) }),
                        ("Tag", s(&key)),
                        ("ElementType", if tcls != want { s(&label) } else { Attr::Null }),
                        ("PredefinedType", raw(ctx.e(&pre))),
                        ("_ot", raw(label.clone())),
                    ];
                    let t = ctx.root(&tcls, &format!("type|{key}"), &attrs);
                    types.push((key.clone(), (t, Vec::new())));
                    types.len() - 1
                }
            };
            types[pos].1.1.push(el.clone());
        }
    }
    for (key, (reference, members)) in &types {
        ctx.root("IfcRelDefinesByType", &format!("rdt|{key}"), &[("RelatedObjects", l(members)), ("RelatingType", id(reference))]);
    }

    // ---- building masses
    let site_lp = ctx.site_lp();
    for m in arr(model.get("masses")) {
        let tag = if truthy(m.get("id")) { string_of(m.get("id")) } else { num_to_string(ctx.count_get(SiteCount::Masses)) };
        let mut pts: Vec<(f64, f64)> = arr(m.get("pts")).iter().map(|p| (numf(p.get("x")), numf(p.get("y")))).collect();
        let mut a = 0.0;
        for i in 0..pts.len() {
            let (p, q) = (pts[i], pts[(i + 1) % pts.len()]);
            a += p.0 * q.1 - q.0 * p.1;
        }
        if a < 0.0 {
            pts.reverse();
        }
        let floors = numf(m.get("floors"));
        let fh = numf(m.get("floorHeight"));
        let z0 = numf(m.get("z0"));
        let hm = floors * fh;
        let fp = (a / 2.0).abs();
        let bpt = ctx.w_pt(&[0.0, 0.0, ctx.lz(z0)]);
        let bpl = ctx.w_ent("IfcAxis2Placement3D", &[("Location", id(&bpt))]);
        let b_lp = ctx.place(Some(site_lp.clone()), Some(bpl));
        let building = ctx.root(
            "IfcBuilding",
            &format!("building|{tag}"),
            &[("Name", s(&string_of(m.get("name")))), ("ObjectPlacement", id(&b_lp)), ("CompositionType", raw(".ELEMENT.".into()))],
        );
        ctx.site_kids_push(building.clone());
        let mut storeys: Vec<Id> = Vec::new();
        let mut kk = 0.0;
        while kk < floors {
            let spt = ctx.w_pt(&[0.0, 0.0, kk * fh]);
            let spl = ctx.w_ent("IfcAxis2Placement3D", &[("Location", id(&spt))]);
            let placed = ctx.place(Some(b_lp.clone()), Some(spl));
            let elev = ctx.r(z0 + kk * fh);
            storeys.push(ctx.root(
                "IfcBuildingStorey",
                &format!("storey|{tag}|{}", num_to_string(kk)),
                &[
                    ("Name", s(&format!("Level {}", num_to_string(kk + 1.0)))),
                    ("ObjectPlacement", id(&placed)),
                    ("CompositionType", raw(".ELEMENT.".into())),
                    ("Elevation", raw(elev)),
                ],
            ));
            kk += 1.0;
        }
        let mut ring: Vec<Id> = pts.iter().map(|p| ctx.w_pt(&[ctx.lx(p.0), ctx.ly(p.1)])).collect();
        if let Some(f) = ring.first().cloned() {
            ring.push(f);
        }
        let curve = ctx.w_ent("IfcPolyline", &[("Points", l(&ring))]);
        let prof = ctx.w_ent("IfcArbitraryClosedProfileDef", &[("ProfileType", raw(".AREA.".into())), ("OuterCurve", id(&curve))]);
        let o3 = ctx.o3();
        let pos = ctx.w_ent("IfcAxis2Placement3D", &[("Location", id(&o3))]);
        let depth = ctx.r(hm);
        let solid = ctx.w_ent(
            "IfcExtrudedAreaSolid",
            &[("SweptArea", id(&prof)), ("Position", id(&pos)), ("ExtrudedDirection", id(&z)), ("Depth", raw(depth))],
        );
        let placed = ctx.place(Some(b_lp.clone()), None);
        let rep = ctx.shape(&[ShapeRep { context: c_body.clone(), ident: "Body".into(), ty: "SweptSolid".into(), items: vec![solid] }]);
        let proxy = ctx.root(
            "IfcBuildingElementProxy",
            &format!("mass|{tag}"),
            &[
                ("Name", s(&string_of(m.get("name")))),
                ("Description", s("Building mass")),
                ("ObjectPlacement", id(&placed)),
                ("Representation", id(&rep)),
                ("PredefinedType", raw(".NOTDEFINED.".into())),
            ],
        );
        let rows = vec![
            plabel("MassId", tag.clone()),
            plabel("Use", or_text(m.get("use"), "")),
            prop("Floors", pv(m.get("floors")), "int"),
            prop("FloorHeight", pv(m.get("floorHeight")), "len"),
            pnum("Height", hm, "len"),
            prop("GroundFloorLevel", pv(m.get("z0")), "len"),
            pnum("FootprintArea", ctx.m2(fp), "area"),
            pnum("GrossFloorArea", ctx.m2(fp * floors), "area"),
            plabel("BaseOnSlope", or_text(m.get("base"), "")),
            plabel("Ground", or_text(m.get("ground"), "")),
            plabel("Parcel", or_text(m.get("parcel"), "")),
        ];
        ctx.pset(std::slice::from_ref(&proxy), "CadCraft_SiteMass", &rows, &format!("mass|{tag}"));
        ctx.put(building.clone(), proxy);
        ctx.root("IfcRelAggregates", &format!("rel-storeys|{tag}"), &[("RelatingObject", id(&building)), ("RelatedObjects", l(&storeys))]);
        ctx.count(SiteCount::Masses);
    }
}
