//! docx-place.js (0.17.0): the pure sizing helper. `placeDocx` itself is not here (see the ledger): it stands on the mtext editor,
//! the table engine and the picture store, which have no Rust port yet.

#![allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_possible_wrap)]

/// One point in millimetres (`PT_MM`).
pub const PT_MM: f64 = 25.4 / 72.0;

/// `Number.prototype.toPrecision(p)` followed by `+`: the value rounded to p significant digits, half up on the exact value.
pub fn to_precision_number(x: f64, p: usize) -> f64 {
    if !x.is_finite() || x == 0.0 || p == 0 {
        return x;
    }
    let s = format!("{:.60e}", x.abs());
    let Some((mant, exp)) = s.split_once('e') else { return x };
    let Ok(mut exp) = exp.parse::<i32>() else { return x };
    let mut digits: Vec<u8> = mant.bytes().filter(u8::is_ascii_digit).map(|b| b - b'0').collect();
    let up = digits.get(p).is_some_and(|d| *d >= 5);
    digits.truncate(p);
    if up {
        let mut i = digits.len();
        loop {
            if i == 0 {
                digits.insert(0, 1);
                digits.truncate(p);
                exp += 1;
                break;
            }
            i -= 1;
            match digits.get_mut(i) {
                Some(d) if *d == 9 => *d = 0,
                Some(d) => {
                    *d += 1;
                    break;
                }
                None => break,
            }
        }
    }
    let text: String = digits.iter().map(|d| char::from(b'0' + d)).collect();
    let (head, tail) = text.split_at(1.min(text.len()));
    let v: f64 = format!("{head}.{tail}0e{exp}").parse().unwrap_or(x.abs());
    if x < 0.0 { -v } else { v }
}

/// `defaultWidth(data, h)`: the default column width (drawing units) for a text height: the document's text width (`text_width_mm`)
/// in the same proportion as the body text (`body_pt`) is to `h`.
pub fn default_width(text_width_mm: f64, body_pt: f64, h: f64) -> f64 {
    to_precision_number(text_width_mm * (h / (body_pt * PT_MM)), 4)
}
