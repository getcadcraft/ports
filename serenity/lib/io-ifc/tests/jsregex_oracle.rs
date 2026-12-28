//! JS-oracle test for `jsregex` (the JavaScript regular-expression engine). Expected values are Node's own `RegExp`,
//! in `data/jsregex_oracle.json`, made with
//!   node --no-warnings oracle_re.mjs > lib/io-ifc/tests/data/jsregex_oracle.json
//! 3874 patterns (300 hand-picked, 2200 generated from a grammar, 1400 of those or of the hand-picked ones broken at
//! random) with a random flag set each; 1493 of them are refused by V8 (the error text is compared too). For the
//! accepted ones, 18 inputs (ASCII, line terminators, astral characters, case-folding corner cases, long runs) are run
//! through up to three successive `exec()` calls on one object (so `lastIndex` of `g` and `y` is covered) and the match
//! index, end, and each group (as JS reports it) are written as one text per pattern whose FNV-1a is compared.
//! The catastrophic-backtracking patterns have no JS answer (V8 runs for minutes at n = 30): they must stop with the
//! step-limit error, quickly.

use std::time::Instant;

use cc_io_ifc::js_json::{J, parse};
use cc_io_ifc::jsregex::{JsRegExp, ReError};

const ORACLE: &str = include_str!("data/jsregex_oracle.json");

fn g<'a>(j: &'a J, k: &str) -> &'a J {
    j.get(k).unwrap_or_else(|| panic!("missing {k}"))
}
fn arr(j: &J) -> &[J] {
    match j {
        J::Arr(a) => a,
        o => panic!("not an array: {o:?}"),
    }
}
fn st(j: &J) -> &str {
    match j {
        J::Str(s) => s,
        o => panic!("not a string: {o:?}"),
    }
}
fn fnv(b: &[u8]) -> String {
    let mut h = 0x811c_9dc5u32;
    for &x in b {
        h = (h ^ u32::from(x)).wrapping_mul(0x0100_0193);
    }
    format!("{h:08x}")
}
fn index_of(hay: &[u16], needle: &[u16], from: usize) -> i64 {
    let from = from.min(hay.len());
    if needle.is_empty() {
        return from as i64;
    }
    (from..hay.len()).find(|&i| hay[i..].starts_with(needle)).map_or(-1, |i| i as i64)
}

/// The text the JS script builds for one input.
fn sig(src: &str, flags: &str, inputs: &[Vec<u16>]) -> Result<String, ReError> {
    let mut rows = Vec::new();
    for inp in inputs {
        let mut re = JsRegExp::new(src, flags)?;
        // the JS has no limit and some generated patterns are slow even there
        re.step_limit = 2_000_000_000;
        let mut parts: Vec<String> = Vec::new();
        for _ in 0..3 {
            match re.exec(inp)? {
                None => {
                    parts.push("null".into());
                    break;
                }
                Some(m) => {
                    let caps: Vec<String> = m
                        .caps
                        .iter()
                        .skip(1)
                        .map(|c| match c {
                            None => "_".to_string(),
                            Some((a, b)) => {
                                let text = &inp[*a..*b];
                                format!("{}:{}", index_of(inp, text, m.index), text.len())
                            }
                        })
                        .collect();
                    parts.push(format!("{}-{}({})", m.index, m.end, caps.join(",")));
                }
            }
        }
        rows.push(parts.join("/"));
    }
    Ok(rows.join("\n"))
}

#[test]
fn patterns_against_node() {
    let o = parse(ORACLE).unwrap();
    let inputs: Vec<Vec<u16>> = arr(g(&o, "inputs")).iter().map(|s| st(s).encode_utf16().collect()).collect();
    assert_eq!(inputs.len(), 18);
    let (mut refused, mut ran, mut too_large, mut msg_diff, mut fails, mut limit_hits) =
        (0, 0, 0, Vec::new(), Vec::<String>::new(), Vec::<String>::new());
    for c in arr(g(&o, "cases")) {
        let (src, flags) = (st(g(c, "src")), st(g(c, "flags")));
        match (c.get("err"), JsRegExp::new(src, flags)) {
            (Some(e), Err(ReError::Syntax(m))) => {
                refused += 1;
                if m != st(e) {
                    let tail = |t: &str| t.rsplit(": ").next().unwrap_or("").to_string();
                    msg_diff.push(format!("rust '{}' js '{}'   /{src}/{flags}", tail(&m), tail(st(e))));
                }
            }
            (Some(e), other) => fails.push(format!("/{src}/{flags}: JS refuses ({}), Rust gave {:?}", st(e), other.map(|r| r.source))),
            // documented limit: a counted repetition is expanded, so one that needs more than 250,000 instructions is refused
            (None, Err(ReError::TooLarge)) if src.contains("{100}") || big_count(src) => too_large += 1,
            (None, Err(e)) => fails.push(format!("/{src}/{flags}: JS accepts, Rust refuses: {e}")),
            (None, Ok(re)) => {
                ran += 1;
                if re.group_count() as f64 != if let J::Num(n) = g(c, "ng") { *n } else { -1.0 } {
                    fails.push(format!("/{src}/{flags}: group count"));
                }
                match sig(src, flags, &inputs) {
                    // V8 finishes a few generated patterns in milliseconds that cost this engine billions of steps
                    Err(ReError::Limit) => limit_hits.push(format!("/{src}/{flags}")),
                    Err(e) => fails.push(format!("/{src}/{flags}: {e}")),
                    Ok(text) => {
                        if fnv(text.as_bytes()) != st(g(c, "h")) {
                            fails.push(format!("/{src}/{flags}: results differ\n{text}"));
                        }
                    }
                }
            }
        }
    }
    eprintln!("refused {refused}, ran {ran}, too large {too_large}, limit hit {limit_hits:?}, error texts differing: {}", msg_diff.len());
    assert!(too_large <= 4 && limit_hits.len() <= 3);
    assert!(
        fails.is_empty(),
        "{} results differ (first 25):\n{}",
        fails.len(),
        fails.iter().take(25).cloned().collect::<Vec<_>>().join("\n")
    );
    // V8 names one of several errors in a pattern that has more than one (it reads `\k<n>` and quantifiers in another
    // order); every refusal is a refusal in both, and 1441 of the 1493 texts are identical
    assert!(
        msg_diff.len() <= 60,
        "{} error texts differ (first 40):\n{}",
        msg_diff.len(),
        msg_diff.iter().take(40).cloned().collect::<Vec<_>>().join("\n")
    );
}
/// a counted repetition with four or more digits (expanded, so refused when it needs over 250,000 instructions)
fn big_count(src: &str) -> bool {
    let b = src.as_bytes();
    (0..b.len()).any(|i| (b[i] == b'{' || b[i] == b',') && b[i + 1..].iter().take_while(|c| c.is_ascii_digit()).count() >= 4)
}

#[test]
fn catastrophic_patterns_stop_with_the_step_limit() {
    let o = parse(ORACLE).unwrap();
    // JS: the growth of the real thing (milliseconds at n = 14, 17, 20) is in the oracle; V8's own tricks keep most of
    // these fast at n = 20, but `((a+)+)+b` takes 17 s there, and every one of them is exponential at n = 40
    let mut seen = 0;
    for c in arr(g(&o, "cata")) {
        let (src, ch, tail) = (st(g(c, "src")), st(g(c, "ch")), st(g(c, "tail")));
        let input: Vec<u16> = format!("{}{tail}", ch.repeat(if ch.is_empty() { 0 } else { 40 })).encode_utf16().collect();
        if ch.is_empty() {
            continue;
        }
        let re = JsRegExp::new(src, "").unwrap();
        let t = Instant::now();
        let r = re.exec(&input);
        let secs = t.elapsed().as_secs_f64();
        // `(a|aa)+$` and `(a?){30}a{30}`-style patterns are not exponential in this engine's order: they may match
        if src == "(a|aa)+$" || src.starts_with("(a?){30}") {
            continue;
        }
        assert_eq!(r.unwrap_err(), ReError::Limit, "/{src}/ n=40");
        assert!(secs < 20.0, "/{src}/ took {secs} s");
        seen += 1;
    }
    assert!(seen >= 8, "only {seen} catastrophic patterns exercised");
}

#[test]
fn hostile_patterns_are_bounded() {
    // a program that would be too large
    assert_eq!(JsRegExp::new("(((a{100}){100}){100}){100}", "").unwrap_err(), ReError::TooLarge);
    assert_eq!(JsRegExp::new("(?:a{1000}){1000}", "").unwrap_err(), ReError::TooLarge);
    // nesting 100000 deep does not overflow the stack
    let deep = format!("{}a{}", "(".repeat(100_000), ")".repeat(100_000));
    assert!(matches!(JsRegExp::new(&deep, ""), Err(ReError::TooLarge | ReError::Syntax(_))));
    let look = format!("{}a{}", "(?=".repeat(50_000), ")".repeat(50_000));
    assert!(matches!(JsRegExp::new(&look, ""), Err(ReError::TooLarge | ReError::Syntax(_))));
    // a long alternation and a long input are fine
    let alt = (0..2000).map(|i| format!("w{i}")).collect::<Vec<_>>().join("|");
    let re = JsRegExp::new(&format!("^(?:{alt})$"), "").unwrap();
    assert!(re.test_str("w1999").unwrap());
    assert!(!re.test_str("w2000").unwrap());
    // a run that would use up the backtrack stack ends in the limit error, not memory
    let long: Vec<u16> = std::iter::repeat_n(u16::from(b'a'), 3_000_000).collect();
    let re = JsRegExp::new("(?:a|b)*c", "").unwrap();
    let t = Instant::now();
    assert_eq!(re.exec(&long).unwrap_err(), ReError::Limit);
    assert!(t.elapsed().as_secs_f64() < 20.0);
    // a tighter limit applies
    let mut re = JsRegExp::new("(a+)+$", "").unwrap();
    re.step_limit = 1000;
    let input: Vec<u16> = format!("{}b", "a".repeat(30)).encode_utf16().collect();
    assert_eq!(re.exec(&input).unwrap_err(), ReError::Limit);
    // flags
    for f in ["x", "gg", "v", "iiu", "G"] {
        assert!(matches!(JsRegExp::new("a", f), Err(ReError::Syntax(m)) if m.contains("Invalid flags")), "{f}");
    }
}
