//! The 0.14.0 forward-port, slice T6 (files): the SVG reader and the objects made from it, against the reference.
//!
//! `data/fp14_t6_svg.json` is what 0.14.0's `svgread.js` (`readSvg`) and `svgin.js` (`sizeOf`, `buildObjects`) answer
//! under node for 144 SVG texts: shapes, paths, transforms, sizes and units, colors, groups, `<use>`, the XML reader's
//! corners, and the errors. The reference has no test of its own for these modules. Every number is compared exactly:
//! the port computes with the same functions (`cc_cad_geom::jsmath`).
//!
//! Where the port departs from the reference on purpose, the file says so in the case: a drawing whose coordinates are
//! not finite numbers is refused (`"error": "read"`, with a `note`), where the reference places the objects.

use cc_cad::Doc;
use cc_cad::entity::Geo;
use cc_geom::P2;
use cc_io_cad::svgin::{BuildOpts, PlaceOpts, build_objects, clean_block_name, place_svg, scale_for, size_of, svg_text_of};
use cc_io_cad::svgread::{
    Curve, MAX_BYTES, MAX_CURVES, MAX_DEPTH, Paint, SvgData, SvgError, clean_layer_name, length_mm, paint_of, parse_transform, path_curves,
    read_svg, xml_tree,
};
use serde_json::{Value, json};

fn cases() -> Vec<Value> {
    let text = include_str!("data/fp14_t6_svg.json");
    serde_json::from_str::<Value>(text).expect("the expected values").as_array().expect("a list").clone()
}

fn wrap(body: &str) -> String {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="50mm" viewBox="0 0 200 100">{body}</svg>"#)
}

/// The texts too long to keep in the file, made as the generator made them.
fn generated(name: &str) -> String {
    match name {
        "err-too-many" => wrap(&format!(r#"<path d="M0 0{}" stroke="red" fill="none"/>"#, " l1 0 0 1".repeat(25001))),
        "ok-max-curves" => wrap(&format!(r#"<path d="M0 0{}" stroke="red" fill="none"/>"#, " l1 0 0 1".repeat(25000))),
        "err-too-many-then-bad" => {
            wrap(&format!(r#"<path d="M0 0{} L" stroke="red" fill="none"/><line x2="1" stroke="red"/>"#, " l1 0 0 1".repeat(25001)))
        }
        "err-too-many-polyline" => {
            let pts: Vec<String> = (0..50002).map(|i| format!("{i},{}", i % 2)).collect();
            wrap(&format!(r#"<polyline points="{}" stroke="red" fill="none"/>"#, pts.join(" ")))
        }
        other => panic!("no generator for {other}"),
    }
}

fn text_of(c: &Value) -> String {
    match c["svg"].as_str() {
        Some(s) => s.to_string(),
        None => generated(c["gen"].as_str().expect("svg or gen")),
    }
}

fn pt(v: &Value) -> [f64; 2] {
    [v[0].as_f64().expect("x"), v[1].as_f64().expect("y")]
}

fn curve_of(v: &Value) -> Curve {
    match v["k"].as_str() {
        Some("line") => Curve::Line { a: pt(&v["a"]), b: pt(&v["b"]) },
        Some("bez") => Curve::Bez(v["P"].as_array().expect("P").iter().map(pt).collect()),
        Some("ell") => Curve::Ell {
            c: pt(&v["c"]),
            u: pt(&v["u"]),
            v: pt(&v["v"]),
            t0: v["t0"].as_f64().expect("t0"),
            t1: v["t1"].as_f64().expect("t1"),
        },
        k => panic!("curve kind {k:?}"),
    }
}

/// Two JSON values with numbers compared as numbers (5 and 5.0 are one number).
fn same(a: &Value, b: &Value, path: &str) -> Result<(), String> {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            if x.as_f64() == y.as_f64() {
                Ok(())
            } else {
                Err(format!("{path}: {x} != {y}"))
            }
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                return Err(format!("{path}: {} items != {}", x.len(), y.len()));
            }
            x.iter().zip(y).enumerate().try_for_each(|(i, (p, q))| same(p, q, &format!("{path}[{i}]")))
        }
        (Value::Object(x), Value::Object(y)) => {
            if x.len() != y.len() {
                return Err(format!("{path}: keys {:?} != {:?}", x.keys().collect::<Vec<_>>(), y.keys().collect::<Vec<_>>()));
            }
            x.iter().try_for_each(|(k, p)| match y.get(k) {
                Some(q) => same(p, q, &format!("{path}.{k}")),
                None => Err(format!("{path}: no key {k}")),
            })
        }
        _ => {
            if a == b {
                Ok(())
            } else {
                Err(format!("{path}: {a} != {b}"))
            }
        }
    }
}

/// `readSvg` on every text: the same curves, colors, layers, size, unit, counts and left-out kinds; the same error.
#[test]
fn the_reader_answers_as_the_reference_does() {
    let all = cases();
    assert_eq!(all.len(), 144);
    let mut read = 0usize;
    for c in &all {
        let name = c["name"].as_str().expect("name");
        let got = read_svg(&text_of(c));
        if let Some(err) = c["error"].as_str() {
            assert_eq!(
                got.as_ref().err(),
                Some(&SvgError(match err {
                    "not_svg" => "not_svg",
                    "empty" => "empty",
                    "too_many" => "too_many",
                    "read" => "read",
                    other => panic!("{name}: error {other}"),
                })),
                "{name}"
            );
            continue;
        }
        let data = got.unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let want = &c["read"];
        assert_eq!(data.w, want["size"]["w"].as_f64().expect("w"), "{name}: width");
        assert_eq!(data.h, want["size"]["h"].as_f64().expect("h"), "{name}: height");
        assert_eq!(data.unit.as_str(), want["unit"].as_str().expect("unit"), "{name}: unit");
        assert_eq!(data.count, want["count"].as_u64().expect("count") as usize, "{name}: count");
        let skipped: Vec<Value> = data.skipped.iter().map(|(k, n)| json!([k, n])).collect();
        assert_eq!(Value::Array(skipped), want["skipped"], "{name}: left out");
        let Some(items) = want["items"].as_array() else {
            // the one at the limit: counted, not kept in the file
            assert_eq!(data.items.len(), c["itemCount"].as_u64().expect("itemCount") as usize, "{name}");
            assert_eq!(data.items.iter().map(|i| i.curves.len()).sum::<usize>(), c["curveCount"].as_u64().expect("curveCount") as usize);
            continue;
        };
        assert_eq!(data.items.len(), items.len(), "{name}: items");
        for (i, (it, w)) in data.items.iter().zip(items).enumerate() {
            assert_eq!(it.stroke.as_deref(), w["stroke"].as_str(), "{name}: item {i} stroke");
            assert_eq!(it.fill.as_deref(), w["fill"].as_str(), "{name}: item {i} fill");
            assert_eq!(it.layer.as_deref(), w["layer"].as_str(), "{name}: item {i} layer");
            let curves: Vec<Curve> = w["curves"].as_array().expect("curves").iter().map(curve_of).collect();
            assert_eq!(it.curves, curves, "{name}: item {i} curves");
        }
        read += 1;
    }
    assert_eq!(read, 132, "texts read and compared curve for curve");
}

/// `sizeOf` and `buildObjects` on every text that reads, at the file's own size and scaled, moved and with layers.
#[test]
fn the_objects_are_the_reference_s() {
    let mut built = 0usize;
    let mut objects = 0usize;
    for c in &cases() {
        let name = c["name"].as_str().expect("name");
        let Some(variants) = c["build"].as_array() else { continue };
        let data = read_svg(&text_of(c)).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        for (mm, want) in [1.0, 25.4].iter().zip(c["sizeOf"].as_array().expect("sizeOf")) {
            let (w, h) = size_of(&data, *mm);
            assert_eq!((w, h), (want["w"].as_f64().expect("w"), want["h"].as_f64().expect("h")), "{name}: size at {mm}");
        }
        for v in variants {
            assert_eq!(v["finite"], json!(true), "{name}");
            let o = &v["opts"];
            let opts = BuildOpts {
                k: o["k"].as_f64().expect("k"),
                at: P2::new(o["at"]["x"].as_f64().expect("x"), o["at"]["y"].as_f64().expect("y")),
                layers: o["layers"].as_bool().expect("layers"),
                default_layer: o["defaultLayer"].as_str().expect("defaultLayer"),
            };
            let got = build_objects(&data, &opts);
            if let Err(e) = same(&Value::Array(got.objects.clone()), &v["objects"], "objects") {
                panic!("{name} {o}: {e}");
            }
            assert_eq!(json!(got.layer_names), v["layerNames"], "{name}: layers");
            let counts: serde_json::Map<String, Value> = got.counts.list().iter().map(|(k, n)| ((*k).to_string(), json!(n))).collect();
            assert_eq!(Value::Object(counts), v["counts"], "{name}: counts");
            assert_eq!(got.kinds.len(), got.objects.len());
            built += 1;
            objects += got.objects.len();
        }
    }
    assert_eq!(built, 262, "131 texts, two ways each");
    assert!(objects > 600, "{objects}");
}

// ---------------------------------------------------------------------------------------------- the reader's parts

/// 0.14.0 `xmlTree` under node: names lose their prefix and capitals, a tag with an attribute that has no quotes is not
/// a tag, `xlink:` is dropped from an attribute's name, entities are replaced once.
#[test]
fn the_xml_reader_takes_what_the_reference_s_patterns_take() {
    let t = xml_tree(r##"<svg:SVG a=1><G ID='x' xlink:href="#a&amp;&#65;&#x42;&amp;lt;"><line x2=5/><path d="M0 0"/></G></svg:SVG>"##)
        .expect("tree");
    // <svg:SVG a=1> is not a tag (the value has no quotes), so G is the first element
    assert_eq!(t.len(), 3);
    assert_eq!(t.name(1), "g");
    assert_eq!(t.attr(1, "id"), Some("x"));
    assert_eq!(t.attr(1, "href"), Some("#a&AB&lt;"));
    assert_eq!(t.children(1), vec![2]);
    assert_eq!(t.name(2), "path");
    assert_eq!(t.attr(2, "d"), Some("M0 0"));
    assert!(t.children(0) == vec![1] && !t.is_empty());
}

/// Expected values: `lengthMm`, `parseTransform`, `paintOf`, `pathCurves` of 0.14.0 run under node with these inputs.
#[test]
fn lengths_transforms_paints_and_paths() {
    let l = |s: &str| length_mm(s).map(|l| (l.mm, l.unit));
    assert_eq!(l("25.4mm"), Some((25.4, "mm")));
    assert_eq!(l(" 2 IN "), Some((50.8, "in")));
    assert_eq!(l("96"), Some((25.4, "px")));
    assert_eq!(l("72pt"), Some((25.4, "pt")));
    assert_eq!(l("6pc"), Some((25.4, "pc")));
    assert_eq!(l("4q"), Some((1.0, "q")));
    assert_eq!(l("1e1cm"), Some((100.0, "cm")));
    assert_eq!(l("50%"), None);
    assert_eq!(l("5em"), None);
    assert_eq!(l("abc"), None);
    assert_eq!(l("5 5"), None);
    assert_eq!(l(""), None);

    assert_eq!(parse_transform("translate(3 4) scale(2)"), [2.0, 0.0, 0.0, 2.0, 3.0, 4.0]);
    assert_eq!(parse_transform("matrix(1,2,3,4,5,6)"), [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    assert_eq!(parse_transform("rotate(90)"), [6.123233995736766e-17, 1.0, -1.0, 6.123233995736766e-17, 0.0, 0.0]);
    assert_eq!(parse_transform("rotate(90 10 0)"), [6.123233995736766e-17, 1.0, -1.0, 6.123233995736766e-17, 10.0, -10.0]);
    assert_eq!(parse_transform("skewX(45)"), [1.0, 0.0, 0.9999999999999999, 1.0, 0.0, 0.0]);
    assert_eq!(parse_transform("nothing here"), [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    let col = |s: &str| Paint::Color(Some(s.to_string()));
    assert_eq!(paint_of(Some("#Abc")), col("#aabbcc"));
    assert_eq!(paint_of(Some("#11223344")), col("#112233"));
    assert_eq!(paint_of(Some("rgb(255, 128, 0)")), col("#ff8000"));
    assert_eq!(paint_of(Some("rgb(100%,50%,0%)")), col("#ff8000"));
    assert_eq!(paint_of(Some("Orange")), col("#ffa500"));
    assert_eq!(paint_of(Some("none")), Paint::Color(None));
    assert_eq!(paint_of(Some("no-such-color")), Paint::Color(None));
    assert_eq!(paint_of(Some("url(#g)")), Paint::Gradient);
    assert_eq!(paint_of(Some("currentColor")), Paint::Current);
    assert_eq!(paint_of(Some("inherit")), Paint::Inherit);
    assert_eq!(paint_of(None), Paint::Inherit);
    // the reference finds Object.prototype's members in its table of names; here they are no colors
    assert_eq!(paint_of(Some("constructor")), Paint::Color(None));

    assert_eq!(
        path_curves("M0 0 L 10 0 q 5 5 10 0 z"),
        Ok(vec![
            Curve::Line { a: [0.0, 0.0], b: [10.0, 0.0] },
            Curve::Bez(vec![[10.0, 0.0], [15.0, 5.0], [20.0, 0.0]]),
            Curve::Line { a: [20.0, 0.0], b: [0.0, 0.0] },
        ])
    );
    assert_eq!(path_curves("L 5 5 x"), Ok(vec![Curve::Line { a: [0.0, 0.0], b: [5.0, 5.0] }]));
    assert_eq!(path_curves("5 5"), Err(SvgError("bad_path")));
    assert_eq!(path_curves("M 0 0 L 5"), Err(SvgError("bad_path")));
    assert_eq!(path_curves(""), Ok(vec![]));

    assert_eq!(clean_layer_name("  a<b>  c\t\td:e  "), "ab cde");
    assert_eq!(clean_layer_name(&"é".repeat(70)).chars().count(), 64);
    assert_eq!(clean_block_name("plan.v2.svg"), "plan.v2");
    assert_eq!(clean_block_name(".svg"), "SVG");
    assert_eq!(clean_block_name("a/b:c*.svgz"), "abc");
    assert_eq!(clean_block_name("name."), "name.");
}

// ---------------------------------------------------------------------------------------------- hostile files

fn line_svg(body: &str) -> String {
    format!("<svg>{body}<line x2=\"1\" stroke=\"red\"/></svg>")
}

/// The bounds this port adds (the reference recurses, and its patterns and its `<use>` have no limit): each ends the
/// read with an error; none panics, hangs or fills the memory.
#[test]
fn hostile_files_end_in_an_error() {
    // nesting: 1,024 levels are read, one more is refused (the reference dies of a full stack at a few thousand)
    let deep = |n: usize| format!("<svg>{}<line x2=\"1\" stroke=\"red\"/>{}</svg>", "<g>".repeat(n), "</g>".repeat(n));
    assert_eq!(read_svg(&deep(MAX_DEPTH - 2)).map(|d| d.count), Ok(1));
    assert_eq!(read_svg(&deep(MAX_DEPTH + 1)).err(), Some(SvgError("read")));
    assert_eq!(read_svg(&deep(200_000)).err(), Some(SvgError("read")));
    // the same nesting never closed, and with unknown elements
    assert_eq!(read_svg(&format!("<svg>{}", "<x>".repeat(300_000))).err(), Some(SvgError("read")));

    // <use> of <use>: eight levels of twelve links each over a leaf that draws nothing is 4.3e8 visits (the reference
    // counts curves only, so it walks them all); the walk's budget ends it
    let mut bomb = String::from("<svg><defs><g id=\"u0\"><rect width=\"0\" height=\"1\"/></g>");
    for i in 1..=8 {
        bomb.push_str(&format!("<g id=\"u{i}\">{}</g>", format!("<use href=\"#u{}\"/>", i - 1).repeat(12)));
    }
    bomb.push_str("</defs><use href=\"#u8\"/><line x2=\"1\"/></svg>");
    assert_eq!(read_svg(&bomb).err(), Some(SvgError("too_many")));
    // the same with a leaf that draws: the reference's own limit of curves ends it first
    assert_eq!(read_svg(&bomb.replace("width=\"0\"", "width=\"1\"")).err(), Some(SvgError("too_many")));

    // tags that never close: "<a <a <a …" costs the reference's pattern the square of the length
    let open = format!("<svg>{}", "<a ".repeat(400_000));
    assert_eq!(read_svg(&open).err(), Some(SvgError("read")));
    // the same with white space that every attempt reads and gives back: after an attribute's name, and after its "="
    // where no quote follows (found by review; each attempt is charged for all it looked at)
    for tail in [format!("x{}", " ".repeat(2_000_000)), format!("x={}", " ".repeat(2_000_000))] {
        let text = format!("<svg>{}{tail}", "<a ".repeat(5_000));
        assert_eq!(read_svg(&text).err(), Some(SvgError("read")), "{}", tail.get(..2).unwrap_or(""));
    }
    // closing tags of elements that are not open, under deep nesting
    let stray = format!("<svg>{}{}", "<g>".repeat(1000), "</x>".repeat(400_000));
    assert_eq!(read_svg(&stray).err(), Some(SvgError("read")));
    // unterminated comments, CDATA, instructions, doctypes and quotes: read once each, the drawing still comes in
    for junk in ["<!--", "<![CDATA[", "<?", "<!DOCTYPE [", "<!DOCTYPE "] {
        let text = format!("<svg><line x2=\"1\" stroke=\"red\"/></svg>{}", junk.repeat(100_000));
        assert_eq!(read_svg(&text).map(|d| d.count), Ok(1), "{junk}");
    }
    let quotes = format!("<svg><line x2=\"1\" stroke=\"red\"/></svg>{}", "<a b='".repeat(100_000));
    assert_eq!(read_svg(&quotes).map(|d| d.count), Ok(1));

    // more elements than a file may have
    let many = format!("<svg>{}</svg>", "<g/>".repeat(1_000_001));
    assert_eq!(read_svg(&many).err(), Some(SvgError("read")));

    // one shape of more curves than a file may bring in is counted, not kept
    let long = format!("<svg><path d=\"M0 0{}\"/></svg>", " l1 0".repeat(MAX_CURVES + 1));
    assert_eq!(read_svg(&long).err(), Some(SvgError("too_many")));
    assert_eq!(path_curves(&format!("M0 0{}", " l1 0".repeat(MAX_CURVES + 1))), Err(SvgError("too_many")));
    assert_eq!(path_curves(&format!("M0 0{}", " l1 0".repeat(MAX_CURVES))).map(|c| c.len()), Ok(MAX_CURVES));

    // numbers that are none: no object with a coordinate that is not a number reaches a drawing
    for body in [
        "<line x2=\"1e999\" stroke=\"red\"/>",
        "<circle r=\"1e200\" transform=\"scale(1e200)\"/>",
        "<path d=\"M0 0 L 1e308 0\" transform=\"matrix(1e308 0 0 1e308 1e308 0)\"/>",
    ] {
        assert_eq!(read_svg(&line_svg(body)).err(), Some(SvgError("read")), "{body}");
    }
    // text that is not XML at all, and bytes that are not text
    assert_eq!(read_svg(&"<".repeat(100_000)).err(), Some(SvgError("not_svg")));
    assert_eq!(read_svg("\0\0\0").err(), Some(SvgError("not_svg")));
    let noise: Vec<u8> = (0..60_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
    let text = svg_text_of(&noise).expect("any bytes are text");
    assert!(read_svg(&text).is_err());
}

/// Every prefix of a file that reads is a file too: none may panic (cut tags, cut quotes, cut entities, cut numbers).
#[test]
fn every_cut_of_a_file_is_read_or_refused() {
    let text = "<?xml version=\"1.0\"?><!DOCTYPE svg [<!ENTITY x \"y\">]><svg width=\"10mm\" viewBox=\"0 0 5 5\"><!-- c --><g id=\"A&amp;B\" \
                style=\"stroke:#f00;fill:none\" transform=\"rotate(30 1 1) scale(2)\"><path d=\"M0 0 a5 5 0 0110 0 C1 2 3 4 5 6 Q7 8 9 0z\"/>\
                <rect width=\"3\" height=\"2\" rx=\"1\"/><use xlink:href=\"#A&#38;B\" x=\"1e1\"/><polygon points=\"0,0 1,0 1,1\" fill=\"rgb(1 2 3)\"/>\
                </g><text>é</text></svg>";
    let mut ok = 0usize;
    for (i, _) in text.char_indices() {
        if read_svg(&text[..i]).is_ok() {
            ok += 1;
        }
    }
    assert!(read_svg(text).is_ok());
    assert!(ok > 0 && ok < text.len());
}

// ---------------------------------------------------------------------------------------------- the file's bytes

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255];
    out.extend(cc_io_cad::plot::deflate_raw(data));
    out.extend(cc_io_cad::zip::crc32(data).to_le_bytes());
    out.extend((data.len() as u32).to_le_bytes());
    out
}

/// `svgTextOf` (svgin-cmd.js): the size cap before and after unzipping, a zipped file, a byte order mark, bytes that
/// are not UTF-8. The reference unzips with the browser's `DecompressionStream('gzip')`; the same rules here.
#[test]
fn the_bytes_of_a_file_become_its_text() {
    let svg = "<svg><line x2=\"1\" stroke=\"red\"/></svg>";
    assert_eq!(svg_text_of(svg.as_bytes()).as_deref(), Ok(svg));
    assert_eq!(svg_text_of(&[&[0xef, 0xbb, 0xbf][..], svg.as_bytes()].concat()).as_deref(), Ok(svg));
    assert_eq!(svg_text_of(&[0x3c, 0xff, 0x3e]).as_deref(), Ok("<\u{fffd}>"));
    assert_eq!(svg_text_of(&vec![b' '; MAX_BYTES]).map(|t| t.len()), Ok(MAX_BYTES));
    assert_eq!(svg_text_of(&vec![b' '; MAX_BYTES + 1]), Err(SvgError("big")));

    let z = gzip(svg.as_bytes());
    assert_eq!(svg_text_of(&z).as_deref(), Ok(svg));
    // with a file name, a comment, an extra field and a header check in the header
    let mut named = vec![0x1f, 0x8b, 8, 0x1e, 0, 0, 0, 0, 0, 3, 2, 0, 9, 9];
    named.extend(b"a.svg\0note\0\x12\x34");
    named.extend(&z[10..]);
    assert_eq!(svg_text_of(&named).as_deref(), Ok(svg));
    // damaged: a wrong check sum, a wrong length, a cut stream, bytes after the end, another method
    let n = z.len();
    let mut bad = z.clone();
    bad[n - 8] ^= 1;
    assert_eq!(svg_text_of(&bad), Err(SvgError("read")));
    let mut bad = z.clone();
    bad[n - 1] ^= 1;
    assert_eq!(svg_text_of(&bad), Err(SvgError("read")));
    for cut in [3, 10, 12, n - 9, n - 1] {
        assert_eq!(svg_text_of(&z[..cut]), Err(SvgError("read")), "cut at {cut}");
    }
    assert_eq!(svg_text_of(&[&z[..], &[0][..]].concat()), Err(SvgError("read")));
    let mut bad = z.clone();
    bad[2] = 7;
    assert_eq!(svg_text_of(&bad), Err(SvgError("read")));
    // a zip that unpacks past the cap: 21 MB of spaces in 20 kB
    let bomb = gzip(&vec![b' '; MAX_BYTES + 1024 * 1024]);
    assert!(bomb.len() < 64 * 1024);
    assert_eq!(svg_text_of(&bomb), Err(SvgError("big")));
    let full = gzip(&vec![b' '; MAX_BYTES]);
    assert_eq!(svg_text_of(&full).map(|t| t.len()), Ok(MAX_BYTES));
}

// ---------------------------------------------------------------------------------------------- placing

fn read(text: &str) -> SvgData {
    read_svg(text).expect("the text reads")
}

/// `scaleFor` of 0.14.0 under node: `{}` → 1 / mmPerUnit; a width → width / the file's width; a scale → scale /
/// mmPerUnit; a width or a scale that is 0, negative, NaN or infinite → null.
#[test]
fn the_scale_from_a_width_or_a_factor() {
    let d = read(&wrap(r#"<rect width="200" height="100" fill="none" stroke="red"/>"#));
    assert_eq!((d.w, d.h), (100.0, 50.0));
    assert_eq!(scale_for(None, None, &d, 1.0), Some(1.0));
    assert_eq!(scale_for(None, None, &d, 25.4), Some(1.0 / 25.4));
    assert_eq!(scale_for(Some(250.0), None, &d, 25.4), Some(2.5));
    assert_eq!(scale_for(Some(250.0), Some(9.0), &d, 25.4), Some(2.5));
    assert_eq!(scale_for(None, Some(2.0), &d, 25.4), Some(2.0 / 25.4));
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(scale_for(Some(bad), None, &d, 1.0), None);
        assert_eq!(scale_for(None, Some(bad), &d, 1.0), None);
    }
}

const PLAN: &str = r##"<svg width="100mm" height="50mm" viewBox="0 0 200 100">
  <g id="Walls"><path d="M0 0 H200 V100 H0 Z" fill="none" stroke="#000"/><line x1="0" y1="50" x2="200" y2="50" stroke="#f00"/></g>
  <g id="doors"><circle cx="50" cy="50" r="10" fill="#00f"/><path d="M100 50 A 20 20 0 0 1 120 70" fill="none" stroke="green"/></g>
  <ellipse cx="150" cy="25" rx="20" ry="10" fill="none" stroke="#123456"/>
  <path d="M10 90 C 20 80 30 80 40 90" fill="none" stroke="#f00"/>
</svg>"##;

/// `placeSvg`, loose objects: one undo step, the objects on the current layer in the file's colors. Expected objects:
/// 0.14.0 `placeSvg` under node on a new drawing with the current layer "A" (ids 1 to 6 and one spline); here the
/// spline is left out and said, since this tree has no spline object.
#[test]
fn loose_objects_in_one_undo_step() {
    let data = read(PLAN);
    let mut doc = Doc::new();
    doc.add_layer(&json!({ "name": "A" }));
    doc.current.layer = "A".into();
    let before = doc.undo_stack.len();
    let r = place_svg(&mut doc, &data, &PlaceOpts { k: 2.0, at: P2::new(1000.0, 500.0), layers: false, block: None }).expect("placed");
    assert_eq!(doc.undo_stack.len(), before + 1);
    assert_eq!(doc.undo_stack.last().map(|s| s.label.as_str()), Some("SVGIN"));
    assert_eq!(r.block_name, None);
    assert_eq!(r.left_out, 1, "the Bezier curve");
    assert_eq!(r.ids.len(), 6);
    assert_eq!(r.counts.list(), [("poly", 1), ("line", 1), ("circle", 1), ("arc", 1), ("ellipse", 1), ("spline", 0), ("hatch", 1)]);
    let all: Vec<Value> = doc.all().iter().map(cc_cad::Entity::to_value).collect();
    let want = json!([
        { "id": 1, "type": "poly", "layer": "A", "color": 7, "closed": true,
          "pts": [{ "x": 1000, "y": 600, "b": 0 }, { "x": 1200, "y": 600, "b": 0 }, { "x": 1200, "y": 500, "b": 0 }, { "x": 1000, "y": 500, "b": 0 }] },
        { "id": 2, "type": "line", "layer": "A", "color": "#ff0000", "x1": 1000, "y1": 550, "x2": 1200, "y2": 550 },
        { "id": 3, "type": "circle", "layer": "A", "color": "#0000ff", "cx": 1050, "cy": 550, "r": 10 },
        { "id": 4, "type": "hatch", "layer": "A", "color": "#0000ff", "solid": true },
        { "id": 5, "type": "arc", "layer": "A", "color": "#008000", "cx": 1100, "cy": 530, "r": 20 },
        { "id": 6, "type": "ellipse", "layer": "A", "color": "#123456", "cx": 1150, "cy": 575, "mx": 20, "my": 0, "ratio": 0.5, "t0": 0, "t1": std::f64::consts::TAU },
    ]);
    assert_eq!(all.len(), 6);
    for (got, want) in all.iter().zip(want.as_array().expect("list")) {
        for (k, v) in want.as_object().expect("object") {
            if let Err(e) = same(&got[k], v, k) {
                panic!("object {}: {e}", want["id"]);
            }
        }
    }
    // the arc of the file runs from (100, 50) to (120, 70); seen with y up it is the quarter from 0 to 90 degrees
    let Geo::Arc(a) = &doc.all()[4].geo else { panic!("an arc") };
    assert_eq!((a.a0, a.a1), (0.0, std::f64::consts::FRAC_PI_2));
    // the fill of the circle: one loop of 48 steps, closed on its first point
    let Geo::Hatch(h) = &doc.all()[3].geo else { panic!("a hatch") };
    assert_eq!((h.loops.len(), h.loops[0].len(), h.solid), (1, 98, Some(true)));
    assert_eq!(doc.layers.keys().cloned().collect::<Vec<_>>(), ["0", "A"]);

    assert_eq!(doc.undo().as_deref(), Some("SVGIN"));
    assert_eq!(doc.count(), 0);
}

/// `placeSvg` with the groups as layers: a layer is made for a group's name unless one of that name is there, whatever
/// its capitals; the layers come and go with the one undo step. Expected: 0.14.0 `placeSvg` under node, the drawing
/// having a layer "WALLS": layers ["0", "WALLS", "doors"], the two wall objects on "WALLS".
#[test]
fn the_groups_of_the_file_as_layers() {
    let data = read(PLAN);
    let mut doc = Doc::new();
    doc.add_layer(&json!({ "name": "WALLS", "color": 3 }));
    let r = place_svg(&mut doc, &data, &PlaceOpts { k: 1.0, at: P2::new(0.0, 0.0), layers: true, block: None }).expect("placed");
    assert_eq!(r.ids.len(), 6);
    assert_eq!(doc.layers.keys().cloned().collect::<Vec<_>>(), ["0", "WALLS", "doors"]);
    let made = doc.layers.get("doors").expect("the layer").to_value();
    assert_eq!(made["color"], json!(7));
    assert_eq!((made["linetype"].as_str(), made["lineweight"].as_f64()), (Some("Continuous"), Some(-3.0)));
    assert_eq!((&made["on"], &made["frozen"], &made["locked"], &made["plot"]), (&json!(true), &json!(false), &json!(false), &json!(true)));
    let layers: Vec<String> = doc.all().iter().map(|e| e.layer.clone().unwrap_or_default()).collect();
    assert_eq!(layers, ["WALLS", "WALLS", "doors", "doors", "doors", "0"]);
    assert_eq!(doc.undo_stack.len(), 1);
    doc.undo();
    assert_eq!(doc.layers.keys().cloned().collect::<Vec<_>>(), ["0", "WALLS"]);
    assert_eq!(doc.count(), 0);
}

/// `placeSvg` as one block: the objects in the block about its own origin on layer 0 (or their group's layer), one
/// reference at the point on the current layer, a taken name made free with a number. Expected: 0.14.0 `placeSvg`
/// under node with `block: 'plan.svg'` twice → "plan" and "plan-2", `ids` one reference each.
#[test]
fn one_block_and_its_reference() {
    let data = read(PLAN);
    let mut doc = Doc::new();
    doc.add_layer(&json!({ "name": "A" }));
    doc.current.layer = "A".into();
    let o = PlaceOpts { k: 2.0, at: P2::new(1000.0, 500.0), layers: false, block: Some("plan.svg") };
    let r = place_svg(&mut doc, &data, &o).expect("placed");
    assert_eq!(r.block_name.as_deref(), Some("plan"));
    assert_eq!((r.ids.len(), r.counts.total(), r.left_out), (1, 6, 1));
    let b = doc.blocks.get("plan").expect("the block");
    assert_eq!(b.entities.len(), 6);
    assert!(b.entities.iter().all(|e| e.layer.as_deref() == Some("0") && e.id.is_none()));
    let Geo::Circle(c) = &b.entities[2].geo else { panic!("a circle") };
    assert_eq!((c.cx, c.cy, c.r), (50.0, 50.0, 10.0));
    let ins = doc.get(r.ids[0]).expect("the reference").to_value();
    assert_eq!(
        (ins["type"].as_str(), ins["block"].as_str(), ins["layer"].as_str(), ins["x"].as_f64(), ins["y"].as_f64()),
        (Some("insert"), Some("plan"), Some("A"), Some(1000.0), Some(500.0))
    );
    assert_eq!(
        (ins["sx"].as_f64(), ins["sy"].as_f64(), ins["rot"].as_f64(), &ins["color"]),
        (Some(1.0), Some(1.0), Some(0.0), &Value::Null)
    );
    assert_eq!(doc.undo_stack.len(), 1);

    let again = place_svg(&mut doc, &data, &PlaceOpts { layers: true, ..o }).expect("placed");
    assert_eq!(again.block_name.as_deref(), Some("plan-2"));
    let b2 = doc.blocks.get("plan-2").expect("the second block");
    let layers: Vec<&str> = b2.entities.iter().map(|e| e.layer.as_deref().unwrap_or("")).collect();
    assert_eq!(layers, ["Walls", "Walls", "doors", "doors", "doors", "0"]);
    doc.undo();
    assert!(doc.blocks.get("plan-2").is_none() && doc.blocks.get("plan").is_some() && doc.layers.get("Walls").is_none());
    doc.undo();
    assert!(doc.blocks.get("plan").is_none() && doc.count() == 0);
}

/// A file of 20,000 groups, each with a name of its own and one line: 20,000 layers and objects in one undo step, in
/// time that grows with their number, not its square.
#[test]
fn many_groups_become_many_layers() {
    let mut text = String::from("<svg>");
    for i in 0..20_000 {
        text.push_str(&format!("<g id=\"L{i}\"><line x1=\"{i}\" x2=\"{i}\" y2=\"5\" stroke=\"red\"/></g>"));
    }
    text.push_str("</svg>");
    let data = read(&text);
    assert_eq!((data.count, data.items.len()), (20_000, 20_000));
    let mut doc = Doc::new();
    let r = place_svg(&mut doc, &data, &PlaceOpts { k: 1.0, at: P2::new(0.0, 0.0), layers: true, block: None }).expect("placed");
    assert_eq!((r.ids.len(), r.counts.line, doc.layers.len()), (20_000, 20_000, 20_001));
    assert_eq!(doc.undo_stack.len(), 1);
    doc.undo();
    assert_eq!((doc.count(), doc.layers.len()), (0, 1));
}

/// A file of nothing the drawing can hold changes nothing: no undo step, no empty block.
#[test]
fn nothing_to_place_changes_nothing() {
    let data = read(r#"<svg><path d="M0 0 C 1 2 3 4 5 0" fill="none" stroke="red"/></svg>"#);
    for block in [None, Some("curve.svg")] {
        let mut doc = Doc::new();
        let r = place_svg(&mut doc, &data, &PlaceOpts { k: 1.0, at: P2::new(0.0, 0.0), layers: true, block }).expect("nothing");
        assert_eq!((r.ids.len(), r.counts.total(), r.left_out, r.block_name), (0, 0, 1, None));
        assert!(doc.undo_stack.is_empty() && doc.blocks.is_empty() && doc.count() == 0);
    }
}

// ---------------------------------------------------------------------------------------------- the web page

/// `data/fp14_t6_htmlpage.json`: 0.14.0's `htmlpage.js` under node on one small drawing plotted two ways (fitted, and
/// at 1:5): `snapPoints` (all, and capped at 5), `drawingScale`, and `toHtmlPage`, with the SVG that plot.js's `toSvg`
/// made for it and the viewer's text replaced by a mark. The display list is this tree's own, from the same drawing.
#[test]
fn the_web_page_of_a_plot_is_the_reference_s() {
    use cc_io_cad::htmlpage::{CSP, DEFAULT_LABELS, PageOpts, PlotSvg, SNAP_CAP, drawing_scale, snap_points, to_html_page};
    use cc_io_cad::plot::{display_list, model_sheet};
    let want: Value = serde_json::from_str(include_str!("data/fp14_t6_htmlpage.json")).expect("the expected values");
    assert_eq!(json!(SNAP_CAP), want["consts"]["SNAP_CAP"]);
    assert_eq!(json!(CSP), want["consts"]["CSP"]);
    assert_eq!(json!(DEFAULT_LABELS.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>()), want["consts"]["DEFAULT_LABELS"]);
    let mut doc = Doc::new();
    doc.load(&want["drawing"]);
    let a = &want["area"];
    let f = |k: &str| a[k].as_f64().expect("area");
    let area = cc_cad_geom::geom::Bounds { min_x: f("minX"), min_y: f("minY"), max_x: f("maxX"), max_y: f("maxY") };
    for c in want["cases"].as_array().expect("cases") {
        let label = c["label"].as_str().expect("label");
        let sheet = model_sheet(&doc, &area, "iso-a3", false, c["n"].as_f64());
        let list = display_list(&doc, &sheet, false);
        assert_eq!((list.w, list.h), (c["list"]["w"].as_f64().expect("w"), c["list"]["h"].as_f64().expect("h")), "{label}");
        for (cap, key) in [(SNAP_CAP, "snap"), (5, "snap5")] {
            let sp = snap_points(&list, cap);
            let w = &c[key];
            let pts: Vec<f64> = w["pts"].as_array().expect("pts").iter().map(|v| v.as_f64().expect("number")).collect();
            assert_eq!(sp.pts, pts, "{label} {key}");
            assert_eq!(json!(sp.layers), w["layers"], "{label} {key}");
            assert_eq!((json!(sp.capped), json!(sp.total)), (w["capped"].clone(), w["total"].clone()), "{label} {key}");
        }
        let sc = drawing_scale(&doc, Some(&sheet));
        assert_eq!(
            (json!(sc.mm_per_unit), json!(sc.label), json!(sc.mixed)),
            (c["scale"]["mmPerUnit"].clone(), c["scale"]["label"].clone(), c["scale"]["mixed"].clone())
        );

        let o = &c["opts"];
        let labels: Vec<(&str, &str)> =
            o["labels"].as_object().expect("labels").iter().map(|(k, v)| (k.as_str(), v.as_str().expect("text"))).collect();
        let svg = PlotSvg {
            text: c["svg"]["text"].as_str().expect("svg"),
            pictures: c["svg"]["report"]["pictures"].as_u64().expect("pictures") as usize,
            texts: c["svg"]["report"]["texts"].as_u64().expect("texts") as usize,
        };
        let opts = PageOpts {
            name: o["name"].as_str().expect("name"),
            date: o["date"].as_str().expect("date"),
            units: o["units"].as_str().expect("units"),
            mm_per_unit: o["mmPerUnit"].as_f64().expect("mmPerUnit"),
            scale: o["scale"].as_str().expect("scale"),
            mixed: o["mixed"].as_bool().expect("mixed"),
            lang: o["lang"].as_str().expect("lang"),
            labels: &labels,
            cap: SNAP_CAP,
        };
        let page = to_html_page(&list, &svg, &opts, "/*viewer*/");
        assert_eq!(page.text, c["page"]["text"].as_str().expect("page"), "{label}");
        let r = &c["page"]["report"];
        assert_eq!(
            json!([page.report.layers, page.report.snap_points, page.report.capped, page.report.pictures, page.report.texts]),
            json!([r["layers"], r["snapPoints"], r["capped"], r["pictures"], r["texts"]])
        );
        // what keeps the drawing's words out of the page's script: no "<" inside the data block, the name escaped
        let data = page.text.split("id=\"cc-data\">").nth(1).and_then(|t| t.split("</script>").next()).expect("the data block");
        assert!(!data.contains('<') && !data.contains('\u{2028}') && data.contains("Fit \\u003c/script>\\u003cb>"));
        assert!(
            page.text.contains("<title>Plan &lt;A&amp;B&gt;.dwg</title>")
                && page.text.starts_with("<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta http-equiv=\"Content-Security-Policy\"")
        );
    }
    // a sheet's scale is its first viewport's; `mixed` when the viewports differ (expected: `drawingScale` under node)
    let got: Vec<Value> = {
        use cc_io_cad::plot::{Sheet, SheetView};
        let view = |clip: bool, m: [f64; 6]| SheetView {
            clip: clip.then(|| vec![P2::new(0.0, 0.0)]),
            m: Some(m),
            entities: Vec::new(),
            frozen: None,
        };
        let sheet = |views: Vec<SheetView>| Sheet { w: 1.0, h: 1.0, views, name: String::new(), scale: None };
        let sheets = [
            None,
            Some(sheet(vec![view(true, [0.02, 0.0, 0.0, 0.02, 0.0, 0.0]), view(true, [0.0, 0.02, -0.02, 0.0, 5.0, 5.0])])),
            Some(sheet(vec![
                view(true, [0.02, 0.0, 0.0, 0.02, 0.0, 0.0]),
                view(true, [0.1, 0.0, 0.0, 0.1, 5.0, 5.0]),
                view(false, [9.0, 0.0, 0.0, 9.0, 0.0, 0.0]),
            ])),
            Some(sheet(vec![view(true, [3.0, 4.0, -4.0, 3.0, 0.0, 0.0])])),
        ];
        sheets
            .iter()
            .map(|s| {
                let sc = drawing_scale(&doc, s.as_ref());
                json!({ "mmPerUnit": sc.mm_per_unit, "label": sc.label, "mixed": sc.mixed })
            })
            .collect()
    };
    for (g, w) in got.iter().zip(want["scales"].as_array().expect("scales")) {
        same(g, w, "scale").unwrap_or_else(|e| panic!("{e}"));
    }
    // the page's language is a plain tag or English
    let list = display_list(&doc, &model_sheet(&doc, &area, "iso-a3", false, None), false);
    let svg = PlotSvg { text: "<svg x>\n</svg>\n", pictures: 2, texts: 1 };
    for (lang, tag) in
        [("es-MX", "es-MX"), ("zh-Hant-TW", "zh-Hant-TW"), ("\"><script>", "en"), ("EN", "en"), ("e", "en"), ("en-", "en"), ("", "en")]
    {
        let page = to_html_page(&list, &svg, &PageOpts { lang, ..PageOpts::default() }, "");
        assert!(page.text.contains(&format!("<html lang=\"{tag}\">")), "{lang}");
        assert_eq!((page.report.pictures, page.report.texts), (2, 1));
        assert!(page.text.contains("\"leftOut\":{\"pictures\":2}") && page.text.contains("<g id=\"cc-over\"></g>\n</svg></div>"));
    }
}
