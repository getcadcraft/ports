//! narration.js (narration.rs) against the JavaScript's own run (BimCraft 0.17.0), recorded in data/narration_oracle.json by:
//!   node tests/oracle_js/narration.mjs tests/data <bimcraft-0.17.0 release folder>
mod common_e;
use cc_bim::narration::*;
use common_e::{close, load};
use serde_json::{Value as J, json};

fn f(v: &J) -> f64 {
    v.as_f64().unwrap_or(f64::NAN)
}
fn cues_of(v: &J) -> Vec<Cue> {
    v.as_array().unwrap().iter().map(|c| Cue { t: f(&c["t"]), text: c["text"].as_str().unwrap().to_string() }).collect()
}
fn cues_json(c: &[Cue]) -> J {
    J::Array(c.iter().map(|x| json!({"t": x.t, "text": x.text})).collect())
}
fn nar_json(n: &Option<Narration>) -> J {
    n.as_ref().map_or(J::Null, |n| json!({"lang": n.lang, "cues": cues_json(&n.cues)}))
}

#[test]
fn constants_read_clean_encode_decode() {
    let d = load("narration_oracle.json");
    assert_eq!((MAX_CUES, MAX_TEXT), (f(&d["consts"]["MAX_CUES"]) as usize, f(&d["consts"]["MAX_TEXT"]) as usize));
    for c in d["read"].as_array().unwrap() {
        close(&json!(read_seconds(c["t"].as_str().unwrap())), &c["out"], "readSeconds");
    }
    for c in d["clean"].as_array().unwrap() {
        close(&nar_json(&clean_narration(&c["in"])), &c["out"], &format!("clean {}", c["in"]));
    }
    for c in d["enc"].as_array().unwrap() {
        if let Some(s) = c.get("dec") {
            close(&nar_json(&decode(s.as_str().unwrap())), &c["out"], "decode");
        } else if let Some(s) = c.get("dec2") {
            // the JavaScript's `String(s ?? '')` of undefined, null and 5
            let text = match s {
                J::String(t) if t == "$undef" => "",
                J::String(t) => t.as_str(),
                J::Null => "",
                _ => "5",
            };
            close(&nar_json(&decode(text)), &c["out"], "decode2");
        } else {
            assert_eq!(json!(encode(&c["in"])), c["out"], "encode {}", c["in"]);
        }
    }
}

#[test]
fn parse_script_and_script_of() {
    let d = load("narration_oracle.json");
    for c in d["parse"].as_array().unwrap() {
        let text = match &c["in"] {
            J::Null => "".to_string(),
            J::String(s) => s.clone(),
            other => other.to_string(),
        };
        let (cues, problems) = parse_script(&text, f(&c["duration"]));
        let pj: Vec<J> = problems.iter().map(|p| json!({"code": p.code, "severity": p.severity, "text": p.text})).collect();
        close(&json!({"cues": cues_json(&cues), "problems": pj}), &c["out"], &format!("parse {:?}", c["in"]));
    }
    for c in d["script"].as_array().unwrap() {
        assert_eq!(json!(script_of(&cues_of(&c["cues"]))), c["out"], "scriptOf");
    }
}

#[test]
fn cues_subtitles_and_voices() {
    let d = load("narration_oracle.json");
    for c in d["srt"].as_array().unwrap() {
        let (cues, dur) = (cues_of(&c["cues"]), f(&c["d"]));
        let dur = if dur.is_nan() { 0.0 } else { dur };
        assert_eq!(json!(to_srt(&cues, dur)), c["srt"], "srt {}", c["cues"]);
        assert_eq!(json!(to_vtt(&cues, dur)), c["vtt"], "vtt {}", c["cues"]);
        let (fc, late) = fit(&cues, dur);
        close(&json!({"cues": cues_json(&fc), "late": late}), &c["fit"], "fit");
        let ends: Vec<f64> = (0..cues.len()).map(|i| end_of(&cues, i, dur)).collect();
        close(&json!(ends), &c["ends"], "endOf");
    }
    for c in d["cue"].as_array().unwrap() {
        let cues = cues_of(&c["cues"]);
        let got = cue_at(&cues, f(&c["t"]), f(&c["d"])).map(|i| json!({"t": cues[i].t, "text": cues[i].text}));
        close(&got.unwrap_or(J::Null), &c["out"], &format!("cueAt {} {}", c["cues"], c["t"]));
    }
    let mut errs = 0;
    for c in d["voice"].as_array().unwrap() {
        let lang = match &c["lang"] {
            J::String(s) if s == "$undef" => J::Null,
            other => other.clone(),
        };
        match voice_for(&c["voices"], &lang) {
            Ok(Some(i)) => assert_eq!(json!({"ok": {"idx": i}}), c["out"], "voice {c}"),
            Ok(None) => assert_eq!(json!({"ok": null}), c["out"], "voice {c}"),
            Err(_) => {
                errs += 1;
                assert!(c["out"].get("err").is_some(), "voice {c}");
            }
        }
    }
    assert!(errs > 0);
}
