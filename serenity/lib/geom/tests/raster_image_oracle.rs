//! raster/image.js against the 0.17.0 JS: `tests/data/image_oracle.txt` was written by `tests/data/image_oracle.mjs` (node, the JS as
//! released); each case holds the parameters, the input picture and what the JS returned.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]

use cc_geom::raster_image::*;
use cc_geom::raster_util::Bitmap;

const DATA: &str = include_str!("data/image_oracle.txt");

fn nums(s: &str) -> Vec<f64> {
    s.split_whitespace().map(|t| if t == "NaN" { f64::NAN } else { t.parse().unwrap() }).collect()
}
fn pts(p: &[f64]) -> Vec<(f64, f64)> {
    p.chunks(2).map(|c| (c[0], c[1])).collect()
}
fn bytes(v: &[f64]) -> Vec<u8> {
    v.iter().map(|x| *x as u8).collect()
}
fn flat(v: &[u8]) -> Vec<f64> {
    v.iter().map(|x| f64::from(*x)).collect()
}

fn run(name: &str, f: &str, p: &[f64], pw: &str, img: &mut Image) -> Result<Vec<f64>, String> {
    let g = || Bitmap { w: img.w, h: img.h, data: img.data.clone() };
    let e = |r: cc_geom::raster_util::RasterError| r.key;
    Ok(match f {
        "toGrey" => {
            let r = to_grey(img);
            if name == "rgba" {
                let mut v = vec![r.w as f64, r.h as f64];
                v.extend(flat(&r.data));
                v
            } else {
                flat(&r.data)
            }
        }
        "otsu" => vec![f64::from(otsu(&g()))],
        "flatten" => flat(&flatten(&g(), p[0]).map_err(e)?.data),
        "threshold" => {
            let mode = match pw {
                "auto" => ThresholdMode::Auto,
                "otsu" => ThresholdMode::Otsu,
                "level" => ThresholdMode::Level,
                _ => ThresholdMode::Adaptive,
            };
            flat(&threshold(&g(), &ThresholdOpts { mode, level: p[1], window: p[2], k: p[3] }).map_err(e)?.data)
        }
        "bitmapToGrey" => flat(&bitmap_to_grey(&g()).data),
        "greyToBitmap" => flat(&grey_to_bitmap(&g(), p[0]).data),
        "despeckle" => {
            let mut b = g();
            let (r, k) = despeckle(&mut b, p[0]);
            let mut v = vec![r as f64, k as f64];
            v.extend(flat(&b.data));
            v
        }
        "findSkew" => {
            let s = find_skew(&g(), p[0]);
            vec![s.deg, s.confidence, s.points as f64]
        }
        "rotateGrey" => flat(&rotate_grey(&g(), p[0], p[1] as u8).map_err(e)?.data),
        "rotateBitmap" => flat(&rotate_bitmap(&g(), p[0]).map_err(e)?.data),
        "crop" => {
            let r = crop(img, p[0], p[1], p[2], p[3]).map_err(e)?;
            let mut v = vec![r.w as f64, r.h as f64, r.x0 as f64, r.y0 as f64];
            v.extend(flat(&r.data));
            v
        }
        "paintPolygon" => {
            let n = paint_polygon(img, &pts(&p[1..]), p[0]);
            let mut v = vec![n as f64];
            v.extend(flat(&img.data));
            v
        }
        "paintRect" => {
            let n = paint_rect(img, p[0], p[1], p[2], p[3], p[4]);
            let mut v = vec![n as f64];
            v.extend(flat(&img.data));
            v
        }
        "rotateImage" => flat(&rotate_image(img, p[0], p[1] as u8).map_err(e)?.data),
        "eraseRect" => {
            let mut b = g();
            let n = erase_rect(&mut b, p[0], p[1], p[2], p[3], p[4] as u8);
            let mut v = vec![n as f64];
            v.extend(flat(&b.data));
            v
        }
        "erasePolygon" => {
            let mut b = g();
            let n = erase_polygon(&mut b, &pts(&p[1..]), p[0] as u8);
            let mut v = vec![n as f64];
            v.extend(flat(&b.data));
            v
        }
        _ => panic!("unknown fn {f}"),
    })
}

#[test]
fn image_functions_match_js() {
    let mut lines = DATA.lines();
    let mut cases = 0;
    while let Some(l) = lines.next() {
        let mut it = l.strip_prefix("case ").unwrap().split(' ');
        let (name, f) = (it.next().unwrap().to_string(), it.next().unwrap().to_string());
        let pl = lines.next().unwrap().strip_prefix("p ").unwrap_or("");
        let pword = pl.split(' ').next().unwrap_or("");
        let p: Vec<f64> = pl.split_whitespace().map(|t| t.parse().unwrap_or(f64::NAN)).collect();
        let il = nums(lines.next().unwrap().strip_prefix("i ").unwrap());
        let mut img = Image { w: il[0] as usize, h: il[1] as usize, channels: il[2] as usize, data: bytes(&il[3..]), x0: 0, y0: 0 };
        let ol = lines.next().unwrap().strip_prefix("o ").unwrap();
        let got = run(&name, &f, &p, pword, &mut img);
        if let Some(key) = ol.strip_prefix("err ") {
            assert_eq!(got.unwrap_err(), key, "{f} {name}");
        } else {
            let want = nums(ol);
            let got = got.unwrap_or_else(|e| panic!("{f} {name}: error {e}"));
            assert_eq!(want.len(), got.len(), "{f} {name}: length");
            for (i, (a, b)) in want.iter().zip(&got).enumerate() {
                assert!((a - b).abs() <= 1e-9 * (1.0 + a.abs().max(b.abs())), "{f} {name}: cell {i}: want {a} got {b}");
            }
        }
        cases += 1;
    }
    assert!(cases >= 90, "{cases} cases");
}
