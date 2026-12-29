//! eg-agent.js (0.17.0): the 13 tool definitions against `egTools(app)` run under Node:
//!   node eg_oracle.mjs > tests/data/eg_agent_oracle.json   (a second run of the module: names, groups, titles, descriptions,
//!   property names and required lists; the definitions in src/eg_agent_tools.json come from `node eg_defs.mjs`.)

mod oracle_util;
use cc_civil::eg_agent::eg_tool_defs;
use oracle_util::assert_same;
use serde_json::{Value, json};

#[test]
fn definitions_match_the_module() {
    let o: Value = serde_json::from_str(include_str!("data/eg_agent_oracle.json")).expect("oracle");
    let defs = eg_tool_defs();
    assert_eq!(defs.len(), 13);
    let got: Vec<Value> = defs
        .iter()
        .map(|t| {
            let props: Vec<&String> = t["inputSchema"]["properties"].as_object().map(|m| m.keys().collect()).unwrap_or_default();
            let mut props: Vec<String> = props.into_iter().cloned().collect();
            props.sort();
            json!({ "name": t["name"], "group": t["group"], "title": t["title"], "hasRun": true, "untrusted": t["untrusted"] == json!(true), "rollbackPreview": t["rollbackPreview"] == json!(true),
                "descLen": t["description"].as_str().map_or(0, |d| d.encode_utf16().count()), "desc": t["description"], "props": props, "required": t["inputSchema"].get("required").cloned().unwrap_or(json!([])) })
        })
        .collect();
    let mut want = o["ft"].clone();
    for t in want.as_array_mut().into_iter().flatten() {
        let mut p: Vec<String> =
            t["props"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
        p.sort();
        t["props"] = json!(p);
    }
    assert_same(&want, &json!(got), "egTools definitions");
    assert_eq!(o["ft"], o["m"]);
}
