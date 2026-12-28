//! sun-shadows-study.js (MW.320) — the arithmetic of a shadow study: day and year frames, the frame text a sheet view
//! keeps, frame names, GIF frame size and the contact-sheet grid. No DOM (the JavaScript 0.17.0 `app/sun-shadows-study.js`).

use crate::js::{self, num_str};

pub const MAX_FRAMES: usize = 96;
pub const GIF_DELAY_MS: u32 = 500;

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub date: String,
    pub minutes: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Box4 {
    pub x0: f64,
    pub y0: f64,
    pub x1: f64,
    pub y1: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct SunFrame {
    pub date: String,
    pub minutes: f64,
    pub b: Option<Box4>,
}

fn pad2(n: f64) -> String {
    let s = num_str(n);
    if s.chars().count() >= 2 { s } else { format!("0{s}") }
}
fn is_date(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 10 && b.iter().enumerate().all(|(i, c)| if i == 4 || i == 7 { *c == b'-' } else { c.is_ascii_digit() })
}

/// `gifSize(w, h, maxW = 900)` → (w, h).
pub fn gif_size(w: f64, h: f64, max_w: f64) -> (f64, f64) {
    if !(w >= 1.0 && h >= 1.0) {
        return (1.0, 1.0);
    }
    let k = js::min(1.0, max_w / w);
    (js::max(1.0, js::round(w * k)), js::max(1.0, js::round(h * k)))
}

/// `dayFrames(date, from, to, step)`.
pub fn day_frames(date: &str, from: f64, to: f64, step: f64) -> Vec<Frame> {
    let mut out = Vec::new();
    if !is_date(date) || ![from, to, step].iter().all(|x| x.is_finite()) || !(step >= 1.0) || to < from {
        return out;
    }
    let mut m = js::max(0.0, js::round(from));
    let st = js::round(step);
    while m <= js::min(1439.0, to) && out.len() <= MAX_FRAMES {
        out.push(Frame { date: date.to_string(), minutes: m });
        m += st;
    }
    out
}
/// `yearFrames(year, minutes)`: the 21st of each month at one time.
pub fn year_frames(year: &str, minutes: f64) -> Vec<Frame> {
    (0..12).map(|i| Frame { date: format!("{year}-{}-21", pad2(f64::from(i + 1))), minutes }).collect()
}

/// `sunFrame('YYYY-MM-DD|minutes[|x0|y0|x1|y1]')`.
pub fn sun_frame(text: &str) -> Option<SunFrame> {
    let p: Vec<&str> = text.split('|').collect();
    let first = p.first().copied().unwrap_or("");
    let second = p.get(1).copied();
    let minutes = js::str_num(second.unwrap_or(""));
    if !is_date(first)
        || second.is_none_or(str::is_empty)
        || !(minutes.is_finite() && minutes == minutes.trunc())
        || minutes < 0.0
        || minutes > 1439.0
    {
        return None;
    }
    let b: Vec<f64> = p.iter().skip(2).take(4).map(|x| js::str_num(x)).collect();
    let b = if p.len() >= 6 && b.len() == 4 && b.iter().all(|x| x.is_finite()) && b[2] > b[0] && b[3] > b[1] {
        Some(Box4 { x0: b[0], y0: b[1], x1: b[2], y1: b[3] })
    } else {
        None
    };
    Some(SunFrame { date: first.to_string(), minutes, b })
}
/// `sunFrameText(frame, box)`.
pub fn sun_frame_text(f: &Frame, b: Option<&Box4>) -> String {
    let mut s = format!("{}|{}", f.date, num_str(f.minutes));
    if let Some(b) = b {
        for v in [b.x0, b.y0, b.x1, b.y1] {
            s.push('|');
            s.push_str(&num_str(js::round(v)));
        }
    }
    s
}
/// `frameName(i, frame)` → 'shadow-01-2026-06-21-0800.png'.
pub fn frame_name(i: usize, f: &Frame) -> String {
    format!("shadow-{}-{}-{}{}.png", pad2((i + 1) as f64), f.date, pad2((f.minutes / 60.0).floor()), pad2(f.minutes % 60.0))
}
/// `sheetGrid(n, width, height)` → (cols, rows).
pub fn sheet_grid(n: usize, width: f64, height: f64) -> (usize, usize) {
    let (mut cols_b, mut rows_b, mut size_b) = (1usize, n, 0.0f64);
    for cols in 1..=n {
        let rows = n.div_ceil(cols);
        let size = js::min(width / cols as f64, height / rows as f64);
        if size > size_b {
            cols_b = cols;
            rows_b = rows;
            size_b = size;
        }
    }
    (cols_b, rows_b)
}
