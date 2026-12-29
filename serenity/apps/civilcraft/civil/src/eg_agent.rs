//! eg-agent.js (0.17.0): the round-2 CivilCraft tools for AI assistants and scripts: what each tool is called, what it takes and
//! what it says it returns. This file holds the 13 definitions exactly as `egTools(app)` makes them (generated from the JavaScript
//! by `eg_defs.mjs`, text unchanged; the definitions do not depend on the project's units).
//!
//! The runs of the tools are not here: `rain_run`, `route_find`, `route_alignment_add`, `pond_*`, `pad_create`, `corridor_create`,
//! `alignment_radius_set`, `pad_level_set`, `earthwork_run` need the project's graded surface and corridor builders wired to the
//! controller; `site_find` and `progress_check` stand on `site-sources.js` and `progress.js`, which are not in the crate.
//! [`crate::earthwork`] holds the balancer `earthwork_run` calls.

use serde_json::Value;

/// `egTools(app)` without the runs: the tool definitions in the order the JS gives them.
pub fn eg_tool_defs() -> Vec<Value> {
    serde_json::from_str::<Value>(include_str!("eg_agent_tools.json")).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default()
}
