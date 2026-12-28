//! asm-connectors.js (0.17.0) — a part's connector as the end of a joint (0.14 MW.370). The connectors themselves are connectors.rs.
//!   End = { inst, con: 'c3', conName, plane: { kind: 'fixed', o, n } }
//! `con` is the connector's id in the part. The joint's frame is that connector's frame, read from the built part each time.

use crate::connectors::{self as c, CFrame};
use crate::i18n::{F, t};
use crate::js;
use crate::jv;
use crate::topo_refs as tr;
use crate::vec::{self as v, M4};
use serde_json::Value;

/// `connectorIn(part, id)`.
pub fn connector_in<'a>(part: Option<&'a Value>, id: Option<&Value>) -> Option<&'a Value> {
    jv::arr(part.and_then(|p| p.get("connectors")).filter(|x| jv::truthy(Some(x)))).iter().find(|x| jv::strict_eq(x.get("id"), id))
}

/// `liveConnector(c, build)`: the connector as it stands on this build: what it is on is read again (a configuration or a
/// parameter may have moved it).
pub fn live_connector(cn: &Value, build: Option<&Value>) -> Result<Value, String> {
    let (Some(rf), Some(b)) = (cn.get("ref").filter(|r| jv::truthy(Some(r))), build.filter(|b| jv::truthy(Some(b)))) else {
        return Ok(cn.clone());
    };
    let got = c::place_from_ref(&tr::tables(Some(b)), rf)?;
    let mut out = cn.clone();
    if let Some((place, _)) = got {
        jv::set(&mut out, "place", place);
    }
    Ok(out)
}

/// `connectorFrame(c, build)`: the connector's frame in part coordinates.
pub fn connector_frame(cn: &Value, build: Option<&Value>) -> Result<CFrame, String> {
    c::frame(&live_connector(cn, build)?)
}

/// `connectorMate(end, build, part)`: the mate frame of a connector end, or Err naming the connector.
pub fn connector_mate(end: &Value, build: Option<&Value>, part: &Value) -> Result<M4, String> {
    let Some(cn) = connector_in(Some(part), end.get("con")) else {
        let name = if jv::truthy(end.get("conName")) { js::string_of(end.get("conName")) } else { js::string_of(end.get("con")) };
        return Err(t("connectors.joint.gone", &[("connector", F::S(name)), ("part", F::S(js::string_of(part.get("name"))))]));
    };
    let f = connector_frame(cn, build)?;
    Ok(v::basis_matrix(f.x, f.y, f.z, f.o))
}

/// `connectorEnd(asm, instId, id, build)`: the joint end for connector `id` of instance `instId`, or None when the part has none of
/// that id.
pub fn connector_end(asm: &Value, inst_id: &str, id: &str, build: Option<&Value>) -> Result<Option<Value>, String> {
    let inst = jv::arr(asm.get("instances")).iter().find(|i| jv::is_str(i.get("id"), inst_id));
    let part = inst.and_then(|i| asm.get("parts").and_then(|p| p.get(js::str_of(i.get("part")))).and_then(|p| p.get("part")));
    let Some(cn) = connector_in(part, Some(&Value::String(id.into()))) else { return Ok(None) };
    let f = connector_frame(cn, build)?;
    let r = |a: [f64; 3]| jv::nums(&a.map(|x| js::fixed_num(x, 9)));
    let n12 = jv::nums(&f.z.map(|x| js::fixed_num(x, 12)));
    Ok(Some(jv::obj(vec![
        ("inst", inst_id.into()),
        ("con", cn.get("id").cloned().unwrap_or(Value::Null)),
        ("conName", cn.get("name").cloned().unwrap_or(Value::Null)),
        ("plane", jv::obj(vec![("kind", "fixed".into()), ("o", r(f.o)), ("n", n12)])),
    ])))
}

/// `suggestedKind(asm, ...ends)`: the joint kind the ends' connectors suggest (the first end's wins), or None.
pub fn suggested_kind(asm: &Value, ends: &[Value]) -> Option<String> {
    for e in ends {
        if !jv::truthy(e.get("con")) {
            continue;
        }
        let inst = jv::arr(asm.get("instances")).iter().find(|i| jv::strict_eq(i.get("id"), e.get("inst")));
        let part = inst.and_then(|i| asm.get("parts").and_then(|p| p.get(js::str_of(i.get("part")))).and_then(|p| p.get("part")));
        let cn = connector_in(part, e.get("con"));
        if let Some(k) = cn.and_then(|x| x.get("kind")).and_then(Value::as_str)
            && c::JOINT_KINDS.contains(&k)
        {
            return Some(k.to_string());
        }
    }
    None
}

/// `usesConnectorJoints(asm)`: does a joint of the assembly end on a connector? (Such a file needs a PartCraft that knows them.)
pub fn uses_connector_joints(asm: &Value) -> bool {
    jv::arr(asm.get("joints"))
        .iter()
        .any(|j| jv::truthy(j.get("a").and_then(|e| e.get("con"))) || jv::truthy(j.get("b").and_then(|e| e.get("con"))))
}

/// `matchConnector(oldPart, newPart, end)`: Replace part: the connector of the new part that takes an end's place: the one with the
/// same name (the same id first, when two share it), or None.
pub fn match_connector<'a>(old_part: &Value, new_part: &'a Value, end: &Value) -> Option<&'a Value> {
    let name: Value = match connector_in(Some(old_part), end.get("con")).and_then(|c| c.get("name")).filter(|n| !n.is_null()) {
        Some(n) => n.clone(),
        None => end.get("conName").cloned().unwrap_or(Value::Null),
    };
    let same: Vec<&Value> = jv::arr(new_part.get("connectors")).iter().filter(|c| jv::strict_eq(c.get("name"), Some(&name))).collect();
    if let Some(x) = same.iter().find(|c| jv::strict_eq(c.get("id"), end.get("con"))) {
        return Some(x);
    }
    if same.len() == 1 { same.first().copied() } else { None }
}
