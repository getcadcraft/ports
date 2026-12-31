//! `noteIdentity` of pdf-read.js (0.17.0): what a note's private JSON still says when the markup restore turns the rest down (another program moved the note):
//! its id and the BCF topic it was imported as. Untrusted: the caller checks the topic (`cleanBcfGuid`).

use serde_json::Value;

/// `{ id, bcfGuid }`, each perhaps absent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NoteIdentity {
    pub id: Option<String>,
    pub bcf_guid: Option<Value>,
}

/// `noteIdentity(json)`: the id (letters, digits, dot, underscore, hyphen; 1 to 80) and `bcfGuid` of a version 1 record, else nothing.
pub fn note_identity(json: &str) -> NoteIdentity {
    let Ok(d) = serde_json::from_str::<Value>(json) else { return NoteIdentity::default() };
    if d.get("v").and_then(Value::as_f64) != Some(1.0) {
        return NoteIdentity::default();
    }
    let id = d
        .get("id")
        .and_then(Value::as_str)
        .filter(|s| (1..=80).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')))
        .map(str::to_string);
    NoteIdentity { id, bcf_guid: d.get("bcfGuid").cloned() }
}
