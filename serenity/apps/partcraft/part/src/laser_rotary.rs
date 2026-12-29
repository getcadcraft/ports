//! laser/laser-rotary.js (0.17.0) — a rotary attachment on a laser (MW.103). The attachment is plugged in where one axis motor
//! was; the controller is told travel on that axis, the work turns. With the surface travel s along the turning direction, the
//! controller must be sent s × k, k = mmPerTurn / (π × d) ([`crate::laser::rotary_scale`]). A move with surface parts a (fixed
//! axis) and b (turning axis) at the typed speed F is written with b × k and the speed F × sqrt(a² + (b k)²) / sqrt(a² + b²),
//! so the speed on the surface stays F.

use crate::js;
use crate::laser::{rotary_circumference, rotary_scale};
use serde_json::Value;

/// A point of the surface.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}
/// What `rotaryMove` returns: what the file says, and the feed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Move {
    pub x: f64,
    pub y: f64,
    pub feed: f64,
}
fn rotary_of(machine: &Value) -> Option<&Value> {
    machine.get("rotary").filter(|r| crate::jv::truthy(Some(r)))
}
/// `rotaryMove(machine, from, to, feed)`: the turning-axis value is the surface value × k (positions, not only steps).
pub fn rotary_move(machine: &Value, from: Pt, to: Pt, feed: f64) -> Move {
    let k = rotary_scale(machine);
    let Some(r) = rotary_of(machine) else { return Move { x: to.x, y: to.y, feed } };
    if k == 1.0 {
        return Move { x: to.x, y: to.y, feed };
    }
    let turn_x = r.get("axis").and_then(Value::as_str) == Some("x");
    let (a, b) = if turn_x { (to.y - from.y, to.x - from.x) } else { (to.x - from.x, to.y - from.y) };
    let surf = js::hypot2(a, b);
    let f = if surf > 0.0 { feed * js::hypot2(a, b * k) / surf } else { feed };
    if turn_x { Move { x: to.x * k, y: to.y, feed: f } } else { Move { x: to.x, y: to.y * k, feed: f } }
}
/// What `rotaryStats` returns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RotaryStats {
    pub k: f64,
    pub circumference: f64,
    pub covered: f64,
    pub degrees: f64,
    pub wraps: bool,
}
/// `rotaryStats(machine, bounds)`; `bounds` = (x0, y0, x1, y1) or None.
pub fn rotary_stats(machine: &Value, bounds: Option<(f64, f64, f64, f64)>) -> RotaryStats {
    let k = rotary_scale(machine);
    let circ = rotary_circumference(machine);
    let (Some(r), Some(b)) = (rotary_of(machine), bounds) else {
        return RotaryStats { k, circumference: circ, covered: 0.0, degrees: 0.0, wraps: false };
    };
    let covered = if r.get("axis").and_then(Value::as_str) == Some("x") { b.2 - b.0 } else { b.3 - b.1 };
    RotaryStats {
        k,
        circumference: circ,
        covered,
        degrees: if circ > 0.0 { covered / circ * 360.0 } else { 0.0 },
        wraps: circ > 0.0 && covered > circ + 1e-9,
    }
}
/// `mmPerTurnFromTest(sent, degrees)`: sent × 360 / degrees (a test move sent, the angle it turned).
pub fn mm_per_turn_from_test(sent: f64, degrees: f64) -> f64 {
    if degrees > 0.0 { sent * 360.0 / degrees } else { 0.0 }
}
