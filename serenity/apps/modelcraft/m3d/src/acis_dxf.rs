//! acis/dxf.js — where a DXF keeps a solid's ACIS data (cc-acis, docs/ACIS-READER.md § 1; spec gap: found in the ODA File
//! Converter's DXF of the corpus files), and base64 for SAB bytes. Ported from `modelcraft-0.17.0/app/acis/dxf.js`
//! (shipped unchanged by CadCraft, ModelCraft and PartCraft).
//!
//! A DXF's `[code, value]` pairs are `(i64, String)` here (the JS passes numbers and strings; a number is its text).
//! `b64_to_bytes` reads base64 as Node's `Buffer.from(s, 'base64')` does (what the JS uses where `Buffer` exists):
//! characters outside the alphabet are skipped, both the `+/` and the `-_` alphabets are read, and a `=` ends the data.

use crate::js;

/// tokens.js `LIMITS.bytes`
const MAX_BYTES: usize = 64 * 1024 * 1024;

/// A solid's ACIS data as a DXF gives it: SAT text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SatText {
    /// always `sat`
    pub format: &'static str,
    pub data: String,
}

/// `parseInt(s, 10)`: the leading integer of `s`, None for NaN.
fn parse_int(s: &str) -> Option<f64> {
    let t = js::trim(s);
    let (neg, rest) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    let v = js::str_num(&digits);
    Some(if neg { -v } else { v })
}

/// DXF R2000–R2010: the entity's group 1 lines (each a new line of SAT text, group 3 continuing the line before) under the
/// 0x9F − c substitution (space and tab stay). Version (group 70) 1 or 2 only. → SAT text or None.
pub fn acis_from_dxf(groups: &[(i64, String)]) -> Option<SatText> {
    let mut ver = Some(1.0);
    for (c, v) in groups {
        if *c == 70 {
            ver = parse_int(v);
            break;
        }
    }
    let mut lines: Vec<String> = Vec::new();
    let mut total = 0usize;
    for (c, v) in groups {
        if *c != 1 && *c != 3 {
            continue;
        }
        total += v.encode_utf16().count();
        if total > MAX_BYTES {
            return None;
        }
        match lines.last_mut() {
            Some(last) if *c != 1 => last.push_str(v),
            _ => lines.push(v.clone()),
        }
    }
    if lines.is_empty() {
        return None;
    }
    if ver != Some(1.0) && ver != Some(2.0) {
        return None;
    }
    let text = lines.iter().map(|l| decrypt(l)).collect::<Vec<_>>().join("\n");
    if js::trim(&text).is_empty() { None } else { Some(SatText { format: "sat", data: text }) }
}

/// One DXF string's text → SAT text: the DXF caret escapes first (`^ ` is a caret, `^@` … `^_` the control characters
/// 0–31; the substitution turns 'A' into '^', so every A of the text comes as `^ `), then 0x9F − c for 0x21..0x7E and a
/// tab as a space.
pub fn decrypt(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut unescaped: Vec<char> = Vec::with_capacity(chars.len());
    if s.contains('^') {
        let mut i = 0;
        while let Some(&c) = chars.get(i) {
            if c == '^' {
                if let Some(&n) = chars.get(i + 1) {
                    if n == ' ' || ('@'..='_').contains(&n) {
                        unescaped.push(if n == ' ' { '^' } else { char::from_u32(n as u32 - 64).unwrap_or('\0') });
                        i += 2;
                        continue;
                    }
                }
            }
            unescaped.push(c);
            i += 1;
        }
    } else {
        unescaped = chars;
    }
    let mut o = String::with_capacity(unescaped.len());
    for c in unescaped {
        let k = c as u32;
        if (0x21..=0x7E).contains(&k) {
            o.push(char::from_u32(0x9F - k).unwrap_or('\0'));
        } else if k == 9 {
            o.push(' ');
        } else {
            o.push(c);
        }
    }
    o
}

/// DXF 2013+: the ACDSDATA section's `[code, value]` pairs → handle (upper case) → bytes, in the order the handles are first
/// stored. A record whose group 2 names `ASM_Data` holds group 94 (the byte count) and group 310 lines of hex; its entity's
/// handle is the group 320 before.
pub fn acis_from_dxf_data_storage(pairs: &[(i64, String)]) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = Vec::new();
    let mut handle: Option<String> = None;
    let mut field = String::new();
    let mut want: f64 = 0.0;
    let mut parts: Option<Vec<Vec<u8>>> = None;
    let mut got: usize = 0;
    let flush =
        |handle: &Option<String>, parts: &mut Option<Vec<Vec<u8>>>, got: &mut usize, want: &mut f64, out: &mut Vec<(String, Vec<u8>)>| {
            if let (Some(h), Some(p)) = (handle, parts.as_ref()) {
                if !h.is_empty() && *got > 0 {
                    let mut b: Vec<u8> = Vec::with_capacity(*got);
                    for x in p {
                        b.extend_from_slice(x);
                    }
                    if *want != 0.0 && *want <= *got as f64 {
                        // subarray(0, want): a negative end counts from the end
                        let end = if *want < 0.0 { (*got as f64 + *want).max(0.0) } else { *want };
                        b.truncate(end as usize);
                    }
                    match out.iter_mut().find(|(k, _)| k == h) {
                        Some(e) => e.1 = b,
                        None => out.push((h.clone(), b)),
                    }
                }
            }
            *parts = None;
            *got = 0;
            *want = 0.0;
        };
    for (c, v) in pairs {
        match *c {
            0 => {
                flush(&handle, &mut parts, &mut got, &mut want, &mut out);
                handle = None;
                field.clear();
                continue;
            }
            320 => {
                flush(&handle, &mut parts, &mut got, &mut want, &mut out);
                let up = js::trim(v).to_uppercase();
                // .replace(/^0+(?=.)/, ''): leading zeros, one character stays
                let keep = up.chars().count().saturating_sub(1);
                let zeros = up.chars().take_while(|&ch| ch == '0').count().min(keep);
                handle = Some(up.chars().skip(zeros).collect());
                continue;
            }
            2 => {
                flush(&handle, &mut parts, &mut got, &mut want, &mut out);
                field = js::trim(v).to_string();
                continue;
            }
            _ => {}
        }
        if field != "ASM_Data" {
            continue;
        }
        if *c == 94 {
            let w = parse_int(v).unwrap_or(0.0);
            want = if w.is_nan() { 0.0 } else { w };
            if want > MAX_BYTES as f64 {
                want = 0.0;
                field.clear();
                continue;
            }
            parts = Some(Vec::new());
            continue;
        }
        if *c == 310 {
            if let Some(p) = parts.as_mut() {
                let h = js::trim(v);
                if !h.bytes().all(|x| x.is_ascii_hexdigit()) || h.len() % 2 != 0 {
                    parts = None;
                    field.clear();
                    continue;
                }
                if got + h.len() / 2 > MAX_BYTES {
                    parts = None;
                    field.clear();
                    continue;
                }
                let hb = h.as_bytes();
                let mut b = Vec::with_capacity(hb.len() / 2);
                for pair in hb.chunks(2) {
                    let digit = |k: usize| pair.get(k).and_then(|c| (*c as char).to_digit(16)).unwrap_or(0);
                    b.push((digit(0) * 16 + digit(1)) as u8);
                }
                got += b.len();
                p.push(b);
            }
        }
    }
    flush(&handle, &mut parts, &mut got, &mut want, &mut out);
    out
}

/// `b64ToBytes(s)`: Node's `Buffer.from(s, 'base64')`.
pub fn b64_to_bytes(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut acc, mut n) = (0u32, 0u32);
    for c in s.chars() {
        let v: u32 = match c {
            'A'..='Z' => c as u32 - 'A' as u32,
            'a'..='z' => c as u32 - 'a' as u32 + 26,
            '0'..='9' => c as u32 - '0' as u32 + 52,
            '+' | '-' => 62,
            '/' | '_' => 63,
            '=' => break,
            _ => continue,
        };
        acc = (acc << 6) | v;
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push(((acc >> n) & 0xFF) as u8);
        }
    }
    out
}

/// `bytesToB64(bytes)`: standard base64 with padding.
pub fn bytes_to_b64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(b.len().div_ceil(3) * 4);
    for ch in b.chunks(3) {
        let at = |k: usize| u32::from(ch.get(k).copied().unwrap_or(0));
        let x = (at(0) << 16) | (at(1) << 8) | at(2);
        let sym = |sh: u32| T.get((x >> sh) as usize & 63).map_or('=', |c| *c as char);
        out.push(sym(18));
        out.push(sym(12));
        out.push(if ch.len() > 1 { sym(6) } else { '=' });
        out.push(if ch.len() > 2 { sym(0) } else { '=' });
    }
    out
}
