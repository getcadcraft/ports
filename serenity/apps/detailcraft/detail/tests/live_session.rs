//! live-session.js `leaveSession` of 0.17.0 against the JS under node, with clients that log what is called on them. Oracle: `DC_APP=<0.17.0 app folder> node
//! --import ./reg.mjs o_live_session.mjs ../data/live_session_oracle.json` in tests/oracle_js.

use cc_detail::live_session::{LiveClient, leave_session};
use serde_json::Value;

struct Client {
    over: bool,
    host: bool,
    throws: bool,
    log: Vec<&'static str>,
}
impl LiveClient for Client {
    fn is_final(&self) -> bool {
        self.over
    }
    fn is_host(&self) -> bool {
        self.host
    }
    fn end(&mut self) -> Result<(), String> {
        self.log.push("end");
        if self.throws { Err("not connected".to_string()) } else { Ok(()) }
    }
    fn leave(&mut self) {
        self.log.push("leave");
    }
}

#[test]
fn leaving_a_live_session() {
    let o: Vec<Value> = serde_json::from_str(include_str!("data/live_session_oracle.json")).unwrap_or_default();
    assert_eq!(o.len(), 7);
    for c in &o {
        let r = if c["o"].is_null() {
            leave_session(None)
        } else {
            let mut cl = Client {
                over: c["o"]["final"] == Value::Bool(true),
                host: c["o"]["role"] == "host",
                throws: c["o"]["throws"] == Value::Bool(true),
                log: Vec::new(),
            };
            let r = leave_session(Some(&mut cl));
            let want: Vec<&str> = c["log"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            assert_eq!(cl.log, want, "{}", c["name"]);
            r
        };
        assert_eq!(r, c["r"] == Value::Bool(true), "{}", c["name"]);
    }
}
