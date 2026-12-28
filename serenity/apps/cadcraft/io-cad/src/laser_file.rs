//! laser-file.js (CadCraft 0.17.0): the Laser job (`doc.meta.laser`) a drawing keeps, in an unused block CADCRAFT_LASER whose POINTs
//! carry one JSON record as CADCRAFT xdata ("CCLASER:<n>:<piece>"). The job's own cleaning (`cleanJob`, laser/laser-model.js) lives in
//! the Laser program's model; it is handed in as `clean_job` so this crate need not depend on that program.
#![allow(clippy::arithmetic_side_effects)]

use cc_cad::doc::Doc;
use cc_cad::entity::Obj;
use cc_cad::js;
use serde_json::Value;

use crate::cc_chunks;

pub const LASER_BLOCK: &str = "CADCRAFT_LASER";
const PAYLOAD: &str = "cadcraft-laser";
const MAX_TEXT: usize = 2_000_000;

/// `isLaserBlock(name)`
pub fn is_laser_block(name: &str) -> bool {
    name.to_uppercase() == LASER_BLOCK
}

/// `keptJob(obj)`: the cleaned job, or None when it has no layers (or `obj` is no object).
pub fn kept_job(obj: &Value, clean_job: &dyn Fn(&Value) -> Value) -> Option<Value> {
    if !(obj.is_object() || obj.is_array()) {
        return None;
    }
    let job = clean_job(obj);
    if job.get("layers").and_then(Value::as_array).is_some_and(|l| !l.is_empty()) { Some(job) } else { None }
}

/// `laserPayload(doc)`: the POINT texts (one string each) that carry the job, or None. ASCII only: every other character is a JSON
/// `\uXXXX` escape, so each string is the same bytes in an R12 DXF's code page, a DXF 2000 and a DWG.
pub fn laser_payload(doc: &Doc, clean_job: &dyn Fn(&Value) -> Value) -> Option<Vec<Vec<String>>> {
    let job = kept_job(doc.meta.get("laser")?, clean_job)?;
    let mut top = Obj::new();
    top.insert("format".into(), PAYLOAD.into());
    top.insert("version".into(), 1.into());
    top.insert("job".into(), job);
    let text = cc_chunks::ascii_escape(&js::json_stringify(&Value::Object(top)));
    Some(cc_chunks::pieces("CCLASER:", &text).into_iter().map(|p| vec![p]).collect())
}

/// `laserFromPayload(ents)`: the job an entity list carries, or None.
pub fn laser_from_payload(ents: &[Value], clean_job: &dyn Fn(&Value) -> Value) -> Option<Value> {
    let parts = cc_chunks::parts(ents, "CCLASER:");
    if parts.is_empty() {
        return None;
    }
    let text: String = parts.concat();
    if text.encode_utf16().count() > MAX_TEXT {
        return None;
    }
    let o = cc_chunks::record(&text, PAYLOAD)?;
    kept_job(o.get("job")?, clean_job)
}
