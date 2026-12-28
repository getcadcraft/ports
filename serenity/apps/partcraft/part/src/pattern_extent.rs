//! pattern-extent.js (0.15 / 0.17.0): how far a linear pattern's copies run. Here: the kinds of extent and the tests of which
//! linear pattern needs them (`usesExtent`, `usesPatternExtent`), which a file's version asks.

use crate::jv;
use serde_json::Value;

/// `EXTENTS`.
pub const EXTENTS: [&str; 4] = ["spacing", "length", "face", "point"];

/// `isSecond(f)`: a second direction with more than one copy.
fn is_second(f: &Value) -> bool {
    jv::int(f.get("count2")).is_some_and(|c| c > 1.0)
}
/// `live(f, s)`: is the direction `s` ('' or '2') in use?
fn live(f: &Value, second: bool) -> bool {
    jv::is_str(f.get("type"), "lpattern") && (!second || is_second(f))
}
/// `extentOf(f, s)`: the extent of direction `s` ('spacing' unless a known one is set on a live direction).
pub fn extent_of(f: &Value, second: bool) -> &'static str {
    let key = if second { "extent2" } else { "extent" };
    let ext = f.get(key).and_then(Value::as_str);
    match ext {
        Some(e) if live(f, second) => EXTENTS.iter().find(|x| **x == e).copied().unwrap_or("spacing"),
        _ => "spacing",
    }
}
/// `usesExtent(f)`: does a linear pattern run both ways or to an extent other than the spacing?
pub fn uses_extent(f: &Value) -> bool {
    jv::is_str(f.get("type"), "lpattern")
        && [false, true]
            .iter()
            .any(|&s| (live(f, s) && jv::is_true(f.get(if s { "both2" } else { "both" }))) || extent_of(f, s) != "spacing")
}
/// `usesPatternExtent(part)`.
pub fn uses_pattern_extent(part: &Value) -> bool {
    jv::arr(part.get("features")).iter().any(uses_extent)
}
