//! print3d.js `limitColors` against the JavaScript's own results.
//!
//! The oracle: `tests/data/limit_colors_oracle.json`, written by `node gen-lim.mjs`: imports `print3d.js` from
//! `modelcraft-0.16.0/app` and runs it on short lists (bad colours, null, upper case, empty) and five random lists of 300
//! colours from 40 with limits 16, 4, 8, 2 and 1.
use cc_io_m3d::limit_colors::limit_colors;
use serde_json::Value;

#[test]
fn limit_colors_oracle() {
    let o: Value = serde_json::from_str(include_str!("data/limit_colors_oracle.json")).expect("oracle");
    for c in o.as_array().expect("cases") {
        let cols: Vec<Option<&str>> = c["colors"].as_array().expect("c").iter().map(Value::as_str).collect();
        let got = limit_colors(&cols, c["max"].as_u64().expect("m") as usize);
        let want: Vec<(String, String)> =
            c["res"].as_array().expect("r").iter().map(|p| (p[0].as_str().expect("a").into(), p[1].as_str().expect("b").into())).collect();
        assert_eq!(got, want, "{c}");
    }
}
