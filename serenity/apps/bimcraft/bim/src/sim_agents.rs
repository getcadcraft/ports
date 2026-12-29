//! sim-agents.js (`problemsOut`): the Problems a people or acoustics run found, cut down to what the assistant program reads.
//! The tools themselves (`simTools`, `elecTools`) are host tool definitions and are not here.

use serde_json::{Value as J, json};

use crate::jsv::get;

/// Longest list of Problems a tool returns.
pub const LIMIT: usize = 100;

/// `problemsOut(list)`: the first 100 Problems as `{ code, severity, text, about (first 10 ids), req, found }`.
pub fn problems_out(list: &[J]) -> Vec<J> {
    list.iter()
        .take(LIMIT)
        .map(|p| {
            let about: Vec<J> = match get(p, "about") {
                Some(J::Array(a)) => a.iter().take(10).map(|a| get(a, "id").cloned().unwrap_or(J::Null)).collect(),
                _ => vec![],
            };
            json!({"code": get(p, "code"), "severity": get(p, "severity"), "text": get(p, "text"), "about": about, "req": get(p, "req"), "found": get(p, "found")})
        })
        .collect()
}
