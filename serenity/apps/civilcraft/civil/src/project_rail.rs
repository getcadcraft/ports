//! project.js (0.17.0), the railway part: an alignment's rail settings as the corridor takes them (`railAsm`), its cant plan (`railPlan`),
//! the turnouts and crossovers placed on it (`railTurnouts`) and every placed turnout of the project (`allTurnouts`), with each
//! turnout's diverging rails at the main track's top of rail for the 3D view (site3d.js `turnouts`).

use std::sync::Arc;

use serde_json::{Value, json};

use crate::alignment::Alignment;
use crate::js::{arr, truthy};
use crate::project::Project;
use crate::rail::{cant_plan, kmh};
use crate::rail_clearance::RailAlign;
use crate::rail_turnouts::{place_all, turnout_lines_3d};

/// `new RailAlign` over a built alignment: the stations, `pointAt`, `stationOffset` and the key stations as the turnout placement reads them.
pub fn with_rail_align<R>(al: &Alignment, f: impl FnOnce(&RailAlign) -> R) -> R {
    let point_at = |sta: f64| al.point_at(sta).map_or((f64::NAN, f64::NAN, f64::NAN), |p| (p.x, p.y, p.dir));
    let station_offset = |x: f64, y: f64| al.station_offset(x, y).map(|s| (s.sta, s.off, s.outside));
    let keys: Vec<f64> = al.key_stations().into_iter().map(|(s, _)| s).collect();
    let ra = RailAlign {
        ok: al.ok(),
        start: al.start,
        end: al.end,
        length: al.length,
        point_at: &point_at,
        key_stations: &keys,
        station_offset: &station_offset,
    };
    f(&ra)
}

impl Project {
    /// `railAsm(a)`: `{ rail: { ...a.rail, speed, minSpeed, id, name } }` for a track (the speeds in km/h from its design speed and the
    /// slowest trains' speed), else `{}`.
    pub fn rail_asm(&self, a: &Value) -> Value {
        let rail = a.get("rail").filter(|r| r.get("on").is_some_and(|o| truthy(Some(o))));
        let Some(rail) = rail else { return json!({}) };
        let units_m = self.state.get("units").and_then(Value::as_str) == Some("m");
        let unit = a
            .get("design")
            .and_then(|d| d.get("unit"))
            .filter(|u| truthy(Some(u)))
            .and_then(Value::as_str)
            .unwrap_or(if units_m { "km/h" } else { "mph" })
            .to_string();
        let mut r = rail.clone();
        r["speed"] = kmh(a.get("design").and_then(|d| d.get("speed")), &unit);
        r["minSpeed"] = kmh(rail.get("minSpeed"), &unit);
        r["id"] = a.get("id").cloned().unwrap_or(Value::Null);
        r["name"] = a.get("name").cloned().unwrap_or(Value::Null);
        json!({ "rail": r })
    }

    /// `railPlan(a)`: the alignment's cant plan and its warnings (rail.js `cantPlan`), with or without a corridor; `None` when not a track.
    pub fn rail_plan(&mut self, a: &Value) -> Option<Value> {
        a.get("rail").and_then(|r| r.get("on")).filter(|o| truthy(Some(o)))?;
        let al = self.alignment(a);
        if !al.ok() {
            return None;
        }
        let asm = self.rail_asm(a);
        let r = asm.get("rail")?;
        let units = crate::js::to_js_string(self.state.get("units").unwrap_or(&Value::Null));
        let speed = r.get("speed").and_then(Value::as_f64);
        let min_speed = r.get("minSpeed").and_then(Value::as_f64);
        Some(cant_plan(&al, r, speed, min_speed, &units, &crate::js::string_of(a.get("id")), &crate::js::string_of(a.get("name"))))
    }

    /// `railTurnouts(a)`: the turnouts and crossovers placed on this alignment (`geo.turnouts` with `alignment` = its id), in project
    /// coordinates; `[]` when none. Any alignment may carry them; the checks run for railways.
    pub fn rail_turnouts(&mut self, a: &Value) -> Value {
        let id = a.get("id");
        let list: Vec<Value> = arr(self.state.get("geo").and_then(|g| g.get("turnouts")))
            .iter()
            .filter(|x| x.get("alignment") == id && id.is_some())
            .cloned()
            .collect();
        if list.is_empty() {
            return json!([]);
        }
        let al: Arc<Alignment> = self.alignment(a);
        if !al.ok() {
            return json!([]);
        }
        let units = crate::js::to_js_string(self.state.get("units").unwrap_or(&Value::Null));
        let rail = a.get("rail").filter(|r| r.get("on").is_some_and(|o| truthy(Some(o)))).cloned();
        let idt = crate::js::string_of(id);
        with_rail_align(&al, |ra| place_all(ra, Some(&Value::Array(list)), &idt, &units, rail.as_ref(), None))
    }

    /// `allTurnouts()`: every placed turnout of the project: `[{ alignment: a, placed }]`.
    pub fn all_turnouts(&mut self) -> Vec<(Value, Value)> {
        let als = arr(self.state.get("alignments")).to_vec();
        als.into_iter()
            .filter_map(|a| {
                let placed = self.rail_turnouts(&a);
                placed.as_array().is_some_and(|p| !p.is_empty()).then_some((a, placed))
            })
            .collect()
    }

    /// site3d.js `siteInput` `turnouts`: each turnout's diverging rails at the main track's top of rail (its design profile; none = not
    /// drawn in 3D): `[{ id, pts, owner: { kind: 'alignment', id, name } }]`.
    pub fn turnouts_3d(&mut self) -> Vec<Value> {
        let mut out = Vec::new();
        for (a, placed) in self.all_turnouts() {
            if arr(a.get("pvis")).len() < 2 {
                continue;
            }
            let pr = self.design_profile(&a);
            if !pr.ok() {
                continue;
            }
            let lines = turnout_lines_3d(Some(&placed), &|sta| pr.elevation_at(sta));
            for mut l in arr(Some(&lines)).iter().cloned() {
                l["owner"] = json!({ "kind": "alignment", "id": a.get("id"), "name": a.get("name") });
                out.push(l);
            }
        }
        out
    }
}
