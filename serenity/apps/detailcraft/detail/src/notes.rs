//! A catalog key with its fills, before the text is made: modules written after DetailCraft 0.17.0 hand these out so
//! that a caller (and the parity tests) can see which key a warning uses; `text()` is the JS's `t(key, fills)`.

use crate::i18n::{F, t};
use crate::js::num_to_string;

#[derive(Clone, Debug)]
pub struct Note {
    pub key: String,
    pub fills: Vec<(String, F)>,
}
impl Note {
    pub fn new(key: &str, fills: Vec<(&str, F)>) -> Note {
        Note { key: key.to_string(), fills: fills.into_iter().map(|(k, v)| (k.to_string(), v)).collect() }
    }
    /// `t(key, fills)`.
    pub fn text(&self) -> String {
        let v: Vec<(&str, F)> = self.fills.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        t(&self.key, &v)
    }
    /// The form `key#[["name","value"],…]` (every fill as `String(value)`), the same as the JS parity harness writes when its `t` is
    /// replaced by a stub; the tests compare this.
    pub fn stub(&self) -> String {
        if self.fills.is_empty() {
            return self.key.clone();
        }
        let parts: Vec<String> = self
            .fills
            .iter()
            .map(|(k, v)| {
                let s = match v {
                    F::N(x) => num_to_string(*x),
                    F::S(s) => s.clone(),
                };
                format!("[{},{}]", serde_json::Value::String(k.clone()), serde_json::Value::String(s))
            })
            .collect();
        format!("{}#[{}]", self.key, parts.join(","))
    }
}
