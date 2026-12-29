//! ifc-civil-networks.js (0.17.0): the network half of the whole-project IFC export, moved out of `writeCivilIfc()` unchanged as one
//! per-feature writer — the pipe network (`IfcPipeSegment`, `IfcDistributionChamberElement`, one system with its rules), the water
//! mains (pipes, then hydrants, valves and fittings, one distribution system) and the utility networks (pipes and cables, chambers,
//! hydrants and valves, one system per service).
//!
//! Like [`crate::ifc_civil_site`] it takes the closures of `writeCivilIfc` as a trait ([`NetworksIfcCtx`]: `w.ent` / `w.pt` / `w.dir` /
//! `w.has`, `root`, `pset`, `qto`, `element`, `shape`, the file-origin shifts, `unit`, the token `R`, `words`) and makes exactly the calls
//! the JavaScript makes, in the same order (an entity is written before the check that skips it, as in the JavaScript).
//!
//! Deviations, only on input the model gatherer never produces: JS throws on a network, water or utility record without its lists; here
//! a missing list reads as empty. A missing name is the empty text.

use serde_json::Value;

use crate::ifc_civil_corridors::{Attr, ElementSpec, Id, Prop, PropVal, Qty, ShapeRep, step_list, step_string};
use crate::js::{arr, hypot, max, numf, string_of, string_or_empty, truthy};

/// The counters this writer increments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetCount {
    Pipes,
    Structures,
}

/// The `writeCivilIfc` closures as the networks writer uses them.
pub trait NetworksIfcCtx {
    fn lx(&self, x: f64) -> f64;
    fn ly(&self, y: f64) -> f64;
    fn lz(&self, z: f64) -> f64;
    /// `unit`: `'m'` or `'ft'`.
    fn unit(&self) -> String;
    /// `ctx.R(x)`: a real token.
    fn r(&self, x: f64) -> String;
    /// `ctx.words(text)`.
    fn words(&self, text: &str) -> String;
    fn w_has(&mut self, cls: &str) -> bool;
    /// `O2`: the origin point of the 2D plane.
    fn o2(&mut self) -> Id;
    fn ax2d0(&mut self) -> Id;
    fn c_body(&mut self) -> Id;
    fn site(&mut self) -> Id;
    fn put(&mut self, container: Id, el: Id);
    fn root(&mut self, cls: &str, tag: &str, attrs: &[(&str, Attr)]) -> Id;
    fn w_ent(&mut self, cls: &str, attrs: &[(&str, Attr)]) -> Id;
    fn w_pt(&mut self, p: &[f64]) -> Id;
    fn w_dir(&mut self, d: &[f64]) -> Id;
    fn pset(&mut self, objs: &[Id], name: &str, props: &[Prop], tag: &str);
    fn qto(&mut self, objs: &[Id], name: &str, qs: &[Qty], tag: &str);
    fn element(&mut self, spec: ElementSpec) -> Id;
    fn shape(&mut self, reps: &[ShapeRep]) -> Id;
    fn count(&mut self, what: NetCount);
}

fn s(x: &str) -> Attr {
    Attr::Raw(step_string(x))
}
fn l(ids: &[Id]) -> Attr {
    Attr::Raw(step_list(ids))
}
fn raw(x: &str) -> Attr {
    Attr::Raw(x.to_string())
}
fn pv(v: Option<&Value>) -> PropVal {
    match v {
        None | Some(Value::Null) => PropVal::Null,
        Some(Value::Number(_)) => PropVal::Num(numf(v)),
        Some(Value::Bool(b)) => PropVal::Bool(*b),
        Some(Value::String(t)) => PropVal::Str(t.clone()),
        Some(x) => PropVal::Str(crate::js::to_js_string(x)),
    }
}
fn prop(name: &str, v: PropVal, kind: &'static str) -> Prop {
    Prop { name: name.to_string(), value: v, kind }
}
fn plabel(name: &str, v: String) -> Prop {
    prop(name, PropVal::Str(v), "label")
}
fn pnum(name: &str, v: f64, kind: &'static str) -> Prop {
    prop(name, PropVal::Num(v), kind)
}
/// `a || b` for a text.
fn or_text(v: Option<&Value>, other: &str) -> String {
    if truthy(v) { string_of(v) } else { other.to_string() }
}
fn xyz(p: Option<&Value>) -> (f64, f64, f64) {
    (numf(p.and_then(|q| q.get("x"))), numf(p.and_then(|q| q.get("y"))), numf(p.and_then(|q| q.get("z"))))
}

/// `extrude(profile, at, depth)`.
fn extrude(ctx: &mut dyn NetworksIfcCtx, profile: &Id, at: &Id, depth: f64) -> Id {
    let dir = ctx.w_dir(&[0.0, 0.0, 1.0]);
    let d = Attr::Raw(ctx.r(max(depth, 1e-6)));
    ctx.w_ent(
        "IfcExtrudedAreaSolid",
        &[("SweptArea", Attr::Id(profile.clone())), ("Position", Attr::Id(at.clone())), ("ExtrudedDirection", Attr::Id(dir)), ("Depth", d)],
    )
}
/// The body of one `IfcCircleProfileDef` solid: `extrude(circle, placement, depth)` as `shape([[cBody, 'Body', 'SweptSolid', [solid]]])`.
fn body_shape(ctx: &mut dyn NetworksIfcCtx, solid: Id) -> Id {
    let cb = ctx.c_body();
    ctx.shape(&[ShapeRep { context: cb, ident: "Body".into(), ty: "SweptSolid".into(), items: vec![solid] }])
}
fn element(ctx: &mut dyn NetworksIfcCtx, cls: &str, pre: &str, name: String, label: String, tag: &str, rep: Id) -> Id {
    ctx.element(ElementSpec { cls: cls.into(), pre: pre.into(), name, label, tag: tag.into(), rep: Some(rep), at: None, extra: Vec::new() })
}
fn circle(ctx: &mut dyn NetworksIfcCtx, radius: f64) -> Id {
    let ax = ctx.ax2d0();
    let r = ctx.r(radius);
    ctx.w_ent("IfcCircleProfileDef", &[("ProfileType", raw(".AREA.")), ("Position", Attr::Id(ax)), ("Radius", Attr::Raw(r))])
}
/// The cylinder of one run between its ends `a` and `b` (`p.a`, `p.b`): the profile, the placement along the run and the extrusion.
/// `lift` is added to the start's z (a pipe of the storm network is laid at its invert plus the radius).
fn run_solid(ctx: &mut dyn NetworksIfcCtx, p: &Value, lift: f64) -> Option<Id> {
    let r = numf(p.get("dia")) / 2.0;
    let (ax, ay, az) = xyz(p.get("a"));
    let (bx, by, bz) = xyz(p.get("b"));
    let (dx, dy, dz) = (bx - ax, by - ay, bz - az);
    let l3 = crate::js::hypot3(dx, dy, dz);
    if !(l3 > 1e-9) {
        return None;
    }
    let u = [dx / l3, dy / l3, dz / l3];
    let h = hypot(u[0], u[1]);
    let hl = if truthy_num(h) { h } else { 1.0 };
    let rf = [-u[1] / hl, u[0] / hl, 0.0];
    let prof = circle(ctx, r);
    let loc = ctx.w_pt(&[ctx.lx(ax), ctx.ly(ay), ctx.lz(az + lift * r)]);
    let axis = ctx.w_dir(&u);
    let refd = ctx.w_dir(&rf);
    let at = ctx.w_ent("IfcAxis2Placement3D", &[("Location", Attr::Id(loc)), ("Axis", Attr::Id(axis)), ("RefDirection", Attr::Id(refd))]);
    Some(extrude(ctx, &prof, &at, l3))
}
/// JS truthiness of a number (`0` and `NaN` are false).
fn truthy_num(x: f64) -> bool {
    x != 0.0 && !x.is_nan()
}
fn system_class(ctx: &mut dyn NetworksIfcCtx) -> &'static str {
    if ctx.w_has("IfcDistributionSystem") { "IfcDistributionSystem" } else { "IfcSystem" }
}

/// `writeIfcNetworks(ctx)`.
pub fn write_ifc_networks(ctx: &mut dyn NetworksIfcCtx, model: &Value) {
    let unit = ctx.unit();
    let metric = unit == "m";
    let site = ctx.site();

    // ---- the pipe network
    if let Some(net) = model.get("network").filter(|n| truthy(Some(n))) {
        let mut members: Vec<Id> = Vec::new();
        for p in arr(net.get("pipes")) {
            let Some(solid) = run_solid(ctx, p, 1.0) else { continue };
            let ptag = format!("pipe|{}", string_of(p.get("id")));
            let rep = body_shape(ctx, solid);
            let el = element(ctx, "IfcPipeSegment", "RIGIDSEGMENT", string_or_empty(p.get("name")), "Pipe".into(), &ptag, rep);
            ctx.put(site.clone(), el.clone());
            members.push(el.clone());
            ctx.count(NetCount::Pipes);
            ctx.qto(
                &[el.clone()],
                "Qto_PipeSegmentBaseQuantities",
                &[Qty { key: "Length", kind: "len", value: numf(p.get("len")) }],
                &ptag,
            );
            let (a, b) = (p.get("a"), p.get("b"));
            ctx.pset(
                &[el],
                "CadCraft_Pipe",
                &[
                    pnum("InvertUpstream", numf(a.and_then(|q| q.get("z"))), "len"),
                    pnum("InvertDownstream", numf(b.and_then(|q| q.get("z"))), "len"),
                    pnum("InsideDiameter", numf(p.get("dia")), "pos"),
                    prop("Diameter", pv(p.get("diaText")), "label"),
                    prop("Slope", pv(p.get("slope")), "ratio"),
                    prop("MinimumCover", pv(p.get("cover")), "len"),
                    prop("From", pv(p.get("from")), "label"),
                    prop("To", pv(p.get("to")), "label"),
                    plabel("Note", "Body = the inside diameter (wall thickness is not modeled)".into()).with_kind("text"),
                ],
                &ptag,
            );
        }
        for st in arr(net.get("structures")) {
            let stag = format!("struct|{}", string_of(st.get("id")));
            let (sx, sy) = (numf(st.get("x")), numf(st.get("y")));
            let (bottom, rim, w_, len) = (numf(st.get("bottom")), numf(st.get("rim")), numf(st.get("w")), numf(st.get("l")));
            let loc = ctx.w_pt(&[ctx.lx(sx), ctx.ly(sy), ctx.lz(bottom)]);
            let at = ctx.w_ent("IfcAxis2Placement3D", &[("Location", Attr::Id(loc))]);
            let prof = if st.get("shape").and_then(Value::as_str) == Some("rect") {
                let ang = numf(st.get("ang"));
                let dir = ctx.w_dir(&[ang.cos(), ang.sin()]);
                let o2 = ctx.o2();
                let pos = ctx.w_ent("IfcAxis2Placement2D", &[("Location", Attr::Id(o2)), ("RefDirection", Attr::Id(dir))]);
                let (xd, yd) = (ctx.r(len), ctx.r(w_));
                ctx.w_ent(
                    "IfcRectangleProfileDef",
                    &[("ProfileType", raw(".AREA.")), ("Position", Attr::Id(pos)), ("XDim", Attr::Raw(xd)), ("YDim", Attr::Raw(yd))],
                )
            } else {
                circle(ctx, w_ / 2.0)
            };
            if !(w_ > 0.0) {
                continue;
            }
            let solid = extrude(ctx, &prof, &at, rim - bottom);
            let rep = body_shape(ctx, solid);
            let label = ctx.words(&string_of(st.get("kind")));
            let el = element(
                ctx,
                "IfcDistributionChamberElement",
                &string_of(st.get("predefined")),
                string_or_empty(st.get("name")),
                label,
                &stag,
                rep,
            );
            ctx.put(site.clone(), el.clone());
            members.push(el.clone());
            ctx.count(NetCount::Structures);
            ctx.qto(
                &[el.clone()],
                "Qto_DistributionChamberElementBaseQuantities",
                &[Qty { key: "Depth", kind: "len", value: rim - bottom }],
                &stag,
            );
            ctx.pset(
                &[el],
                "CadCraft_Structure",
                &[
                    prop("Kind", pv(st.get("kind")), "label"),
                    prop("Type", pv(st.get("typeName")), "label"),
                    pnum("Rim", rim, "len"),
                    pnum("Floor", bottom, "len"),
                    prop("SumpDepth", pv(st.get("sumpDepth")), "len"),
                    prop("RimFrom", pv(st.get("rimFrom")), "label"),
                ],
                &stag,
            );
        }
        if !members.is_empty() {
            let sanitary = net.get("type").and_then(Value::as_str) == Some("sanitary");
            let cls = system_class(ctx);
            let sys = ctx.root(
                cls,
                "system",
                &[
                    ("Name", s(&string_of(net.get("name")))),
                    ("ObjectType", s(if sanitary { "Sanitary sewer" } else { "Storm drainage" })),
                    ("PredefinedType", raw(if sanitary { ".SEWAGE." } else { ".STORMWATER." })),
                ],
            );
            ctx.root(
                "IfcRelAssignsToGroup",
                "system|members",
                &[("RelatedObjects", l(&members)), ("RelatingGroup", Attr::Id(sys.clone()))],
            );
            let rules = net.get("rules");
            ctx.pset(
                &[sys],
                "CadCraft_PipeRules",
                &[
                    prop("MinimumSlope", pv(rules.and_then(|r| r.get("minSlope"))), "ratio"),
                    prop("MinimumCover", pv(rules.and_then(|r| r.get("minCover"))), "len"),
                    prop("MinimumDrop", pv(rules.and_then(|r| r.get("minDrop"))), "len"),
                ],
                "system",
            );
        }
    }

    // ---- the water mains
    if let Some(wat) = model.get("water").filter(|n| truthy(Some(n))) {
        let mut members: Vec<Id> = Vec::new();
        for p in arr(wat.get("pipes")) {
            let Some(solid) = run_solid(ctx, p, 0.0) else { continue };
            let ptag = format!("wmain|{}", string_of(p.get("id")));
            let rep = body_shape(ctx, solid);
            let el = element(ctx, "IfcPipeSegment", "RIGIDSEGMENT", string_or_empty(p.get("name")), "Water main".into(), &ptag, rep);
            ctx.put(site.clone(), el.clone());
            members.push(el.clone());
            ctx.count(NetCount::Pipes);
            ctx.qto(
                &[el.clone()],
                "Qto_PipeSegmentBaseQuantities",
                &[Qty { key: "Length", kind: "len", value: numf(p.get("len")) }],
                &ptag,
            );
            ctx.pset(
                &[el],
                "CadCraft_WaterMain",
                &[
                    prop("Diameter", pv(p.get("diaText")), "label"),
                    pnum("InsideDiameter", numf(p.get("dia")), "pos"),
                    prop("Cover", pv(p.get("cover")), "len"),
                    plabel("Note", "Laid at the ground less the cover (a design aid: the invert is not surveyed).".into()),
                ],
                &ptag,
            );
        }
        let kind_of = |k: &str| -> Option<(&'static str, &'static str, &'static str)> {
            Some(match k {
                "hydrant" => ("IfcFireSuppressionTerminal", "FIREHYDRANT", "Hydrant"),
                "valve" => ("IfcValve", "ISOLATING", "Gate valve"),
                "airvalve" => ("IfcValve", "AIRRELEASE", "Air valve"),
                "blowoff" => ("IfcValve", "FLUSHING", "Blow-off"),
                "meter" => ("IfcFlowMeter", "WATERMETER", "Water meter"),
                "tee" => ("IfcPipeFitting", "JUNCTION", "Tee"),
                "cross" => ("IfcPipeFitting", "JUNCTION", "Cross"),
                "bend" => ("IfcPipeFitting", "BEND", "Bend"),
                "reducer" => ("IfcPipeFitting", "TRANSITION", "Reducer"),
                "cap" => ("IfcPipeFitting", "OBSTRUCTION", "Cap"),
                _ => return None,
            })
        };
        for f in arr(wat.get("fixtures")) {
            let kind = string_of(f.get("kind"));
            let Some(k) = kind_of(&kind) else { continue };
            let fd = numf(f.get("dia"));
            let rr = max(if fd > 0.0 { fd / 2.0 } else { 0.0 }, if metric { 0.1 } else { 0.35 });
            let hydrant = kind == "hydrant";
            let h = if hydrant { (if metric { 1.0 } else { 3.3 }) + numf(wat.get("cover")) } else { 2.0 * rr };
            let fz = numf(f.get("z"));
            let base = if hydrant { fz } else { fz - rr };
            let ftag = format!("wfit|{}", string_of(f.get("id")));
            let prof = circle(ctx, rr);
            let loc = ctx.w_pt(&[ctx.lx(numf(f.get("x"))), ctx.ly(numf(f.get("y"))), ctx.lz(base)]);
            let at = ctx.w_ent("IfcAxis2Placement3D", &[("Location", Attr::Id(loc))]);
            let solid = extrude(ctx, &prof, &at, h);
            let rep = body_shape(ctx, solid);
            let el = element(ctx, k.0, k.1, string_or_empty(f.get("name")), k.2.into(), &ftag, rep);
            ctx.put(site.clone(), el.clone());
            members.push(el.clone());
            ctx.count(NetCount::Pipes);
            let mut props = vec![
                plabel("Kind", k.2.into()),
                plabel(
                    "Source",
                    if f.get("source").and_then(Value::as_str) == Some("placed") {
                        "Placed by the person"
                    } else {
                        "Implied by the layout"
                    }
                    .into(),
                ),
            ];
            if f.get("angle").is_some_and(|a| !a.is_null()) {
                props.push(pnum("Angle", numf(f.get("angle")), "real"));
            }
            ctx.pset(&[el], "CadCraft_WaterFitting", &props, &ftag);
        }
        if !members.is_empty() {
            let cls = system_class(ctx);
            let sys = ctx.root(
                cls,
                "system|water",
                &[
                    ("Name", s(&string_of(wat.get("name")))),
                    ("ObjectType", s("Water main")),
                    ("PredefinedType", raw(".DOMESTICCOLDWATER.")),
                ],
            );
            ctx.root("IfcRelAssignsToGroup", "system|water|members", &[("RelatedObjects", l(&members)), ("RelatingGroup", Attr::Id(sys))]);
        }
    }

    // ---- utility networks
    if let Some(utl) = model.get("utilities").filter(|n| truthy(Some(n))) {
        let mut by_svc: Vec<(String, Vec<Id>)> = Vec::new();
        let mut add = |svc: &str, el: &Id| {
            if let Some(e) = by_svc.iter_mut().find(|e| e.0 == svc) {
                e.1.push(el.clone());
            } else {
                by_svc.push((svc.to_string(), vec![el.clone()]));
            }
        };
        let attribution = truthy(utl.get("attribution"));
        let source_text = |v: &Value| -> String {
            if v.get("source").and_then(Value::as_str) == Some("osm") {
                format!("OpenStreetMap {}", string_of(v.get("osm")))
            } else {
                "Drawn".into()
            }
        };
        for p in arr(utl.get("runs")) {
            let Some(solid) = run_solid(ctx, p, 0.0) else { continue };
            let ptag = format!("util|{}", string_of(p.get("id")));
            let cable = truthy(p.get("cable"));
            let rep = body_shape(ctx, solid);
            let el = element(
                ctx,
                if cable { "IfcCableSegment" } else { "IfcPipeSegment" },
                if cable { "CABLESEGMENT" } else { "RIGIDSEGMENT" },
                string_or_empty(p.get("name")),
                string_of(p.get("service")),
                &ptag,
                rep,
            );
            ctx.put(site.clone(), el.clone());
            add(&string_of(p.get("service")), &el);
            ctx.count(NetCount::Pipes);
            let mut props = vec![
                plabel("Service", string_of(p.get("service"))),
                plabel("Material", or_text(p.get("material"), "")),
                plabel("Owner", or_text(p.get("owner"), "")),
                prop("Cover", pv(p.get("depth")), "len"),
                plabel("Source", source_text(p)),
            ];
            if attribution {
                props.push(plabel("Attribution", string_of(utl.get("attribution"))));
            }
            ctx.pset(&[el], "CadCraft_Utility", &props, &ptag);
        }
        let nk = |k: &str| -> Option<(&'static str, &'static str)> {
            Some(match k {
                "hydrant" => ("IfcFireSuppressionTerminal", "FIREHYDRANT"),
                "manhole" => ("IfcDistributionChamberElement", "MANHOLE"),
                "chamber" => ("IfcDistributionChamberElement", "INSPECTIONCHAMBER"),
                "valve" => ("IfcValve", "ISOLATING"),
                "cabinet" => ("IfcDistributionChamberElement", "FORMEDDUCT"),
                _ => return None,
            })
        };
        for n in arr(utl.get("nodes")) {
            let kind = string_of(n.get("kind"));
            let Some(k) = nk(&kind) else { continue };
            let rr = if metric { 0.4 } else { 1.3 };
            let ntag = format!("util|{}", string_of(n.get("id")));
            let prof = circle(ctx, rr);
            let loc = ctx.w_pt(&[ctx.lx(numf(n.get("x"))), ctx.ly(numf(n.get("y"))), ctx.lz(numf(n.get("z")))]);
            let axis = ctx.w_dir(&[0.0, 0.0, 1.0]);
            let refd = ctx.w_dir(&[1.0, 0.0, 0.0]);
            let at = ctx
                .w_ent("IfcAxis2Placement3D", &[("Location", Attr::Id(loc)), ("Axis", Attr::Id(axis)), ("RefDirection", Attr::Id(refd))]);
            let solid = extrude(ctx, &prof, &at, 2.0 * rr);
            let rep = body_shape(ctx, solid);
            let el = element(ctx, k.0, k.1, string_or_empty(n.get("name")), kind.clone(), &ntag, rep);
            ctx.put(site.clone(), el.clone());
            add(&string_of(n.get("service")), &el);
            ctx.count(NetCount::Pipes);
            let mut props = vec![
                plabel("Service", string_of(n.get("service"))),
                plabel("Owner", or_text(n.get("owner"), "")),
                plabel("Source", source_text(n)),
            ];
            if attribution {
                props.push(plabel("Attribution", string_of(utl.get("attribution"))));
            }
            ctx.pset(&[el], "CadCraft_Utility", &props, &ntag);
        }
        for (svc, members) in by_svc {
            let pt = match svc.as_str() {
                "water" => ".DOMESTICCOLDWATER.",
                "sewer" => ".SEWAGE.",
                "storm" => ".STORMWATER.",
                "gas" => ".GAS.",
                "power" => ".ELECTRICAL.",
                "telecom" => ".COMMUNICATION.",
                _ => ".NOTDEFINED.",
            };
            let cls = system_class(ctx);
            let sys = ctx.root(
                cls,
                &format!("system|util|{svc}"),
                &[("Name", s(&svc)), ("ObjectType", s("Utility network")), ("PredefinedType", raw(pt))],
            );
            ctx.root(
                "IfcRelAssignsToGroup",
                &format!("system|util|{svc}|members"),
                &[("RelatedObjects", l(&members)), ("RelatingGroup", Attr::Id(sys))],
            );
        }
    }
}

impl Prop {
    /// The row with another property type key.
    fn with_kind(mut self, kind: &'static str) -> Prop {
        self.kind = kind;
        self
    }
}
