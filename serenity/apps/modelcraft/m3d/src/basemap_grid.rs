//! basemap.js — the small pure part that "Map under the model" stands on: web Mercator (`lonLatToMerc`,
//! `mercToLonLat`), the XYZ tile grid, `tileAt`, `pickMatrix`, `gridTiles`, `clean`, `checkImageData`, `xyzUrl`, and
//! `planSquare` / `cornerLonLats` of map-under.js that use them. The URL checks (`checkUrl`, `checkTemplate`) need the
//! WHATWG URL parser, which this crate does not have, so `cleanRecord` and `readRecords` are not here.

use crate::js::{hypot2, round, trim};
use crate::jsmath::JsMath;
use crate::map_under::{MAX_PX, MAX_ZOOM, ground_per_mercator};

pub const R_MERC: f64 = 6378137.0;
pub const HALF_MERC: f64 = core::f64::consts::PI * R_MERC;
pub const MAX_IMAGE_BYTES: f64 = 25.0 * 1024.0 * 1024.0;

/// `lonLatToMerc(lon, lat)`.
pub fn lon_lat_to_merc(lon: f64, lat: f64) -> [f64; 2] {
    let l = crate::js::max(-85.0511287798066, crate::js::min(85.0511287798066, lat));
    let pi = core::f64::consts::PI;
    [R_MERC * lon * pi / 180.0, R_MERC * libm::log((pi / 4.0 + l * pi / 360.0).jtan())]
}
/// `mercToLonLat(x, y)`.
pub fn merc_to_lon_lat(x: f64, y: f64) -> [f64; 2] {
    let pi = core::f64::consts::PI;
    [x / R_MERC * 180.0 / pi, (2.0 * libm::exp(y / R_MERC).jatan() - pi / 2.0) * 180.0 / pi]
}

/// A tile matrix of a grid.
#[derive(Clone, Debug, PartialEq)]
pub struct Matrix {
    pub id: String,
    pub res: f64,
    pub tw: f64,
    pub th: f64,
    pub mw: f64,
    pub mh: f64,
}
/// A tile grid: its origin (top left) and matrices.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub code: f64,
    pub origin: [f64; 2],
    pub matrices: Vec<Matrix>,
}
/// `XYZ_GRID`: the standard "Google" grid, 256 px tiles, zoom 0 one tile for the world (23 levels).
pub fn xyz_grid() -> Grid {
    Grid {
        code: 3857.0,
        origin: [-HALF_MERC, HALF_MERC],
        matrices: (0..23)
            .map(|z| {
                let n = 2f64.powi(z);
                Matrix { id: z.to_string(), res: (2.0 * HALF_MERC) / 256.0 / n, tw: 256.0, th: 256.0, mw: n, mh: n }
            })
            .collect(),
    }
}

/// `tileAt(lon, lat, z)`: tile column and row of a lon/lat at zoom `z` (None past the grid, where the JS would throw).
pub fn tile_at(lon: f64, lat: f64, z: usize) -> Option<[f64; 2]> {
    let [x, y] = lon_lat_to_merc(lon, lat);
    let g = xyz_grid();
    let m = g.matrices.get(z)?;
    Some([((x + HALF_MERC) / (m.res * 256.0)).floor(), ((HALF_MERC - y) / (m.res * 256.0)).floor()])
}

fn by_res_desc(g: &Grid) -> Vec<Matrix> {
    let mut ms = g.matrices.clone();
    ms.sort_by(|a, b| b.res.partial_cmp(&a.res).unwrap_or(core::cmp::Ordering::Equal));
    ms
}
/// `pickMatrix(grid, res)`: the coarsest matrix whose pixels are no larger than 1.5 screen pixels (None for no matrices).
pub fn pick_matrix(g: &Grid, res: f64) -> Option<Matrix> {
    let ms = by_res_desc(g);
    let mut pick = ms.first()?.clone();
    for m in &ms {
        pick = m.clone();
        if m.res <= res * 1.5 {
            break;
        }
    }
    Some(pick)
}

/// A tile of `gridTiles`: column, row and its bounds in grid units.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    pub col: f64,
    pub row: f64,
    pub bounds: [f64; 4],
}
/// `gridTiles(grid, bbox, res, { cap })` → (matrix, tiles); a coarser matrix when more than `cap` tiles would be needed.
pub fn grid_tiles(g: &Grid, bbox: [f64; 4], res: f64, cap: usize) -> Option<(Matrix, Vec<Tile>)> {
    let ms = by_res_desc(g);
    let pick = pick_matrix(g, res)?;
    let mut i = ms.iter().position(|m| *m == pick).map_or(-1, |p| p as i64);
    while i >= 0 {
        let m = &ms[i as usize];
        let (tw, th) = (m.res * m.tw, m.res * m.th);
        let mut c0 = ((bbox[0] - g.origin[0]) / tw).floor();
        let mut c1 = ((bbox[2] - g.origin[0]) / tw).floor();
        let mut r0 = ((g.origin[1] - bbox[3]) / th).floor();
        let mut r1 = ((g.origin[1] - bbox[1]) / th).floor();
        c0 = crate::js::max(0.0, c0);
        r0 = crate::js::max(0.0, r0);
        if m.mw.is_finite() {
            c1 = crate::js::min(m.mw - 1.0, c1);
        }
        if m.mh.is_finite() {
            r1 = crate::js::min(m.mh - 1.0, r1);
        }
        if !(c1 >= c0 && r1 >= r0) {
            return Some((m.clone(), vec![]));
        }
        if (c1 - c0 + 1.0) * (r1 - r0 + 1.0) > cap as f64 && i > 0 {
            i -= 1;
            continue;
        }
        let mut tiles = Vec::new();
        let mut r = r0;
        while r <= r1 {
            let mut c = c0;
            while c <= c1 {
                if tiles.len() >= cap {
                    break;
                }
                tiles.push(Tile {
                    col: c,
                    row: r,
                    bounds: [g.origin[0] + c * tw, g.origin[1] - (r + 1.0) * th, g.origin[0] + (c + 1.0) * tw, g.origin[1] - r * th],
                });
                c += 1.0;
            }
            r += 1.0;
        }
        let (cx, cy) = ((bbox[0] + bbox[2]) / 2.0, (bbox[1] + bbox[3]) / 2.0);
        let d = |t: &Tile| hypot2((t.bounds[0] + t.bounds[2]) / 2.0 - cx, (t.bounds[1] + t.bounds[3]) / 2.0 - cy);
        tiles.sort_by(|a, b| (d(a) - d(b)).partial_cmp(&0.0).unwrap_or(core::cmp::Ordering::Equal));
        return Some((m.clone(), tiles));
    }
    Some((ms.first()?.clone(), vec![]))
}

/// `clean(v, max)`: control characters to spaces, white space collapsed, trimmed, cut to `max` UTF-16 units.
pub fn clean(v: &str, max: usize) -> String {
    let mut s = String::new();
    for c in v.chars() {
        let u = c as u32;
        s.push(if u <= 8 || u == 0x0b || u == 0x0c || (0x0e..=0x1f).contains(&u) || u == 0x7f { ' ' } else { c });
    }
    let mut out = String::new();
    let mut ws = false;
    for c in s.chars() {
        if crate::js::is_ws(c) {
            ws = true;
        } else {
            if ws && !out.is_empty() {
                out.push(' ');
            }
            ws = false;
            out.push(c);
        }
    }
    let t = trim(&out).to_string();
    crate::js::slice16(&t, max)
}

/// `checkImageData(v)`: a PNG or JPEG data URL of at most 25 MB.
pub fn check_image_data(v: &str) -> bool {
    if v.encode_utf16().count() as f64 > (MAX_IMAGE_BYTES * 4.0 / 3.0).ceil() + 40.0 {
        return false;
    }
    let Some(rest) = v.strip_prefix("data:image/png;base64,").or_else(|| v.strip_prefix("data:image/jpeg;base64,")) else { return false };
    let body = rest.trim_end_matches('=');
    !body.is_empty() && body.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
}

/// `xyzUrl(template, z, x, y, subdomains)`: the first of each placeholder replaced, as the JS `replace` with a string.
pub fn xyz_url(template: &str, z: f64, x: f64, y: f64, subdomains: &str) -> String {
    let mut subs: String = subdomains.chars().filter(char::is_ascii_alphanumeric).collect();
    if subs.is_empty() {
        subs = "abc".into();
    }
    let sb: Vec<char> = subs.chars().collect();
    let n = |v: f64| crate::js::num_str(v);
    let at = (x + y) % sb.len() as f64;
    let pick = if at >= 0.0 && at.fract() == 0.0 { sb[at as usize].to_string() } else { "undefined".to_string() };
    let once = |s: String, from: &str, to: &str| s.replacen(from, to, 1);
    let mut s = once(template.to_string(), "{z}", &n(z));
    s = once(s, "{x}", &n(x));
    s = once(s, "{-y}", &n(2f64.powf(z) - 1.0 - y));
    s = once(s, "{y}", &n(y));
    once(s, "{s}", &pick)
}

/// A tile of a `planSquare`: its address and where it lands in the picture (pixels, y down).
#[derive(Clone, Debug, PartialEq)]
pub struct PlanTile {
    pub x: f64,
    pub y: f64,
    pub u: f64,
    pub v: f64,
    pub w: f64,
    pub h: f64,
}
/// `planSquare(...)`: the tile level, the picture's size, the square in Mercator metres and every tile.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub z: usize,
    pub px: f64,
    pub bbox: [f64; 4],
    pub metres_per_pixel: f64,
    pub tiles: Vec<PlanTile>,
}
/// `planSquare({ lat, lon, side }, { maxPx, maxZoom })`.
pub fn plan_square(lat: f64, lon: f64, side: f64, max_px: Option<f64>, max_zoom: Option<f64>) -> Option<Plan> {
    let (max_px, max_zoom) = (max_px.unwrap_or(MAX_PX), max_zoom.unwrap_or(MAX_ZOOM));
    let k = ground_per_mercator(lat);
    let [mx, my] = lon_lat_to_merc(lon, lat);
    let (hx, hy) = (side / 2.0 / k.0, side / 2.0 / k.1);
    let bbox = [mx - hx, my - hy, mx + hx, my + hy];
    let span = 2.0 * crate::js::max(hx, hy);
    let grid = xyz_grid();
    let mut z = crate::js::max(0.0, crate::js::min(max_zoom, grid.matrices.len() as f64 - 1.0));
    if z.is_nan() {
        return None;
    }
    while z > 0.0 && span / grid.matrices.get(z as usize)?.res > max_px {
        z -= 1.0;
    }
    let m = grid.matrices.get(z as usize)?.clone();
    let px = crate::js::max(1.0, crate::js::min(max_px, round(span / m.res)));
    let one = Grid { matrices: vec![m.clone()], ..grid };
    let (_, tiles) = grid_tiles(&one, bbox, m.res, 1024)?;
    let (sx, sy) = (px / (bbox[2] - bbox[0]), px / (bbox[3] - bbox[1]));
    Some(Plan {
        z: z as usize,
        px,
        bbox,
        metres_per_pixel: side / px,
        tiles: tiles
            .iter()
            .map(|t| PlanTile {
                x: t.col,
                y: t.row,
                u: (t.bounds[0] - bbox[0]) * sx,
                v: (bbox[3] - t.bounds[3]) * sy,
                w: (t.bounds[2] - t.bounds[0]) * sx,
                h: (t.bounds[3] - t.bounds[1]) * sy,
            })
            .collect(),
    })
}

/// `cornerLonLats(plan)`: the picture's corners as [lon, lat]: north-west, north-east, south-east, south-west.
pub fn corner_lon_lats(plan: &Plan) -> [[f64; 2]; 4] {
    let [x0, y0, x1, y1] = plan.bbox;
    [[x0, y1], [x1, y1], [x1, y0], [x0, y0]].map(|[x, y]| merc_to_lon_lat(x, y))
}
