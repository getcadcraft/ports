//! `htmlpage.js` (0.14.0, MW.49, HTMLOUT): a drawing as ONE web page that opens offline in any browser: the plotted
//! sheet as inline SVG with each layer in its own `<g data-layer>`, a style block, the data for measuring as a JSON
//! block, and the viewer script as text. Nothing is fetched.
//!
//! - [`snap_points`]: the points a measure can snap to, from a display list.
//! - [`drawing_scale`]: paper millimetres per drawing unit, for reading a distance in the drawing's units.
//! - [`to_html_page`]: the page.
//!
//! **Safety**, as in the reference: nothing from the drawing is ever joined into script or into an attribute here.
//! Layer names, text and the drawing name reach the page as escaped SVG text (the plot's SVG writer escapes them), or
//! inside the JSON block (every `<` written as `\u003c`, so `</script>` can never end it), and the viewer writes them
//! with `textContent`.
//!
//! **What this tree does not have.** The page stands on two things that are not here: plot.js's SVG writer (`toSvg`
//! with a group for every layer) and the viewer (`htmlpage-viewer.js`, a script). [`to_html_page`] therefore takes
//! both from its caller: the SVG text with what its writer counted, and the viewer's text. With those the page is the
//! reference's, byte for byte.

use std::collections::HashSet;

use cc_cad::{Doc, js};
use cc_cad_geom::geom::K;
use cc_cad_geom::jsmath::JsMath;
use cc_geom::P2;

use crate::plot::{DisplayList, Sheet, fmt_prec, n_of};

/// The most points a page carries for its measure to snap to.
pub const SNAP_CAP: usize = 200_000;

/// The first tag of the head.
pub const CSP: &str = "default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data:";

/// English words, for a caller that passes none (the window passes `plot.html.*` in the page's language).
pub const DEFAULT_LABELS: [(&str, &str); 16] = [
    ("fit", "Fit"),
    ("zoomIn", "Zoom in"),
    ("zoomOut", "Zoom out"),
    ("measure", "Measure"),
    ("layers", "Layers"),
    ("all", "All"),
    ("none", "None"),
    ("pickFirst", "Click the first point"),
    ("pickSecond", "Click the second point"),
    ("distance", "Distance {d} {u}   dx {dx}   dy {dy}"),
    ("units", "Units: {u}"),
    ("scale", "Scale {s}"),
    ("mixed", "Viewports differ in scale: distances use the first one"),
    ("pictures", "{n} picture(s) left out"),
    ("cap", "Measuring snaps to the first {n} points only"),
    ("made", "Made with CadCraft"),
];

const STYLE: &str = "html,body{margin:0;height:100%;font:14px system-ui,sans-serif;color:#222;background:#e8e8e8}
body{display:flex;flex-direction:column}
#cc-bar{display:flex;gap:6px;align-items:center;padding:6px 8px;background:#f6f6f6;border-bottom:1px solid #bbb;flex-wrap:wrap}
#cc-bar button,#cc-layers button{font:inherit;padding:4px 10px;border:1px solid #888;border-radius:4px;background:#fff;cursor:pointer}
#cc-bar button[aria-pressed=true]{background:#cde;border-color:#357}
#cc-read{margin-left:8px;min-height:1.2em}
#cc-main{flex:1;display:flex;min-height:0}
#cc-stage{flex:1;position:relative;overflow:hidden;touch-action:none;cursor:grab;min-width:0}
#cc-stage.measuring{cursor:crosshair}
#cc-svg{display:block;width:100%;height:100%;user-select:none}
#cc-svg path{vector-effect:non-scaling-stroke}
#cc-svg .ov{fill:none;stroke:#d00;stroke-width:1.5px;vector-effect:non-scaling-stroke}
#cc-svg .ov.snap{stroke:#090}
#cc-layers{width:220px;overflow:auto;padding:6px 8px;background:#f6f6f6;border-left:1px solid #bbb}
#cc-layers h2{font-size:14px;margin:0 0 6px}
#cc-layers ul{list-style:none;margin:6px 0 0;padding:0}
#cc-layers li{padding:2px 0;word-break:break-word}
#cc-foot{padding:4px 8px;background:#f6f6f6;border-top:1px solid #bbb;font-size:12px}
button:focus-visible,input:focus-visible{outline:2px solid #05c;outline-offset:1px}
@media(max-width:600px){#cc-layers{width:120px}}";

/// `Math.round(v * 1e6) / 1e6 || 0`: 6 decimals, never -0.
fn r6(v: f64) -> f64 {
    let r = js::round(v * 1e6) / 1e6;
    if r == 0.0 || r.is_nan() { 0.0 } else { r }
}

/// A point inside a viewport's outline (even-odd).
fn in_clip(clip: &[P2], x: f64, y: f64) -> bool {
    let mut inside = false;
    let Some(mut b) = clip.last() else { return false };
    for a in clip {
        if (a.y > y) != (b.y > y) && x < ((b.x - a.x) * (y - a.y)) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        b = a;
    }
    inside
}

/// `snapPoints`'s result.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snap {
    /// flat `[x, y, layer index, …]`, in the page's SVG units (mm, y down)
    pub pts: Vec<f64>,
    /// the layers' names, in the order first met
    pub layers: Vec<String>,
    /// more points than the cap: the rest were left out
    pub capped: bool,
    /// the points there are, kept or not
    pub total: usize,
}

/// `snapPoints(list, cap)`: the points a measure can snap to: line and arc ends, arc centres, the corners of filled
/// areas, points; each once for a layer, those a viewport's outline cuts off left out.
pub fn snap_points(list: &DisplayList, cap: usize) -> Snap {
    let mut out = Snap::default();
    let mut seen: HashSet<(u64, u64, usize)> = HashSet::new();
    for v in &list.views {
        let clip = v.clip.as_deref().filter(|c| c.len() >= 3);
        let lay = |out: &mut Snap, name: &str| -> usize {
            match out.layers.iter().position(|n| n == name) {
                Some(i) => i,
                None => {
                    out.layers.push(name.to_string());
                    out.layers.len().saturating_sub(1)
                }
            }
        };
        let mut add = |out: &mut Snap, x: f64, y: f64, layer: usize| {
            if !x.is_finite() || !y.is_finite() || clip.is_some_and(|c| !in_clip(c, x, y)) {
                return;
            }
            if !seen.insert((r6(x).to_bits(), r6(y).to_bits(), layer)) {
                return;
            }
            out.total = out.total.saturating_add(1);
            if out.pts.len() / 3 >= cap {
                out.capped = true;
                return;
            }
            out.pts.extend([r6(x), r6(list.h - y), crate::jsv::us2f(layer)]);
        };
        for f in &v.fills {
            let li = lay(&mut out, &f.layer);
            for l in &f.loops {
                for [x, y] in l.as_chunks::<2>().0 {
                    add(&mut out, *x, *y, li);
                }
            }
        }
        for s in &v.strokes {
            let li = lay(&mut out, &s.layer);
            for q in &s.prims {
                if q.k == K::L {
                    add(&mut out, q.x1, q.y1, li);
                    add(&mut out, q.x2, q.y2, li);
                } else {
                    add(&mut out, q.cx + q.r * q.a0.jcos(), q.cy + q.r * q.a0.jsin(), li);
                    add(&mut out, q.cx + q.r * q.a1.jcos(), q.cy + q.r * q.a1.jsin(), li);
                    add(&mut out, q.cx, q.cy, li);
                }
            }
        }
        for (_, x, y, layer) in &v.points {
            let li = lay(&mut out, layer);
            add(&mut out, *x, *y, li);
        }
    }
    out
}

/// `drawingScale`'s result.
#[derive(Clone, Debug, PartialEq)]
pub struct PageScale {
    pub mm_per_unit: f64,
    pub label: String,
    /// the sheet's viewports differ in scale: distances use the first one
    pub mixed: bool,
}

/// `drawingScale(doc, sheet)`: paper millimetres per drawing unit. A model plot: the plot's scale; a sheet: the first
/// viewport's (`mixed` when the viewports differ).
pub fn drawing_scale(doc: &Doc, sheet: Option<&Sheet>) -> PageScale {
    if let Some(s) = sheet.and_then(|s| s.scale.as_ref()).filter(|s| s.s > 0.0) {
        return PageScale { mm_per_unit: s.s, label: s.label.clone(), mixed: false };
    }
    let ss: Vec<f64> = sheet
        .map(|s| {
            s.views.iter().filter(|v| v.clip.is_some()).filter_map(|v| v.m).map(|m| js::hypot(m[0], m[1])).filter(|s| *s > 0.0).collect()
        })
        .unwrap_or_default();
    let Some(first) = ss.first().copied() else { return PageScale { mm_per_unit: 1.0, label: "1:1".into(), mixed: false } };
    let n = n_of(doc, "mm", first);
    let label = if n >= 1.0 { format!("1:{}", fmt_prec(n, 6)) } else { format!("{}:1", fmt_prec(1.0 / n, 6)) };
    PageScale { mm_per_unit: first, label, mixed: ss.iter().any(|s| (s - first).abs() > first * 1e-6) }
}

/// util.js `escXml`
fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// `JSON.stringify` of a text, then what keeps it inside a script element: every `<` as `\u003c`, the two line
/// separators JavaScript once took for line ends as `\u2028` / `\u2029`.
fn json_text(s: &str) -> String {
    let quoted = serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into());
    quoted.replace('<', "\\u003c").replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029")
}
/// `JSON.stringify` of a number (null for one that is none).
fn json_num(v: f64) -> String {
    if v.is_finite() { js::num_to_string(v) } else { "null".into() }
}
/// `+v.toFixed(4)`
fn fixed4(v: f64) -> f64 {
    js::str_to_number(&js::to_fixed(v, 4))
}

/// The plotted sheet as SVG, from plot.js's `toSvg(list, { pen, title, font, byLayer: true })`, which this tree does
/// not have: the text, and what the writer counted.
#[derive(Clone, Copy, Debug)]
pub struct PlotSvg<'a> {
    pub text: &'a str,
    /// pictures left out of the SVG (`report.pictures`)
    pub pictures: usize,
    /// text objects written (`report.texts`)
    pub texts: usize,
}

/// `toHtmlPage`'s options.
#[derive(Clone, Debug)]
pub struct PageOpts<'a> {
    /// the drawing's name (a path's last part is taken)
    pub name: &'a str,
    /// '2026-12-04'
    pub date: &'a str,
    /// the units in words: "Millimeters"
    pub units: &'a str,
    pub mm_per_unit: f64,
    /// the scale in words: "1:50"
    pub scale: &'a str,
    pub mixed: bool,
    pub lang: &'a str,
    /// the viewer's words, over [`DEFAULT_LABELS`]
    pub labels: &'a [(&'a str, &'a str)],
    pub cap: usize,
}
impl Default for PageOpts<'_> {
    fn default() -> Self {
        PageOpts {
            name: "Drawing1",
            date: "",
            units: "",
            mm_per_unit: 1.0,
            scale: "",
            mixed: false,
            lang: "en",
            labels: &[],
            cap: SNAP_CAP,
        }
    }
}

/// What the page holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageReport {
    pub layers: usize,
    pub snap_points: usize,
    pub capped: bool,
    pub pictures: usize,
    pub texts: usize,
}

/// `toHtmlPage`'s result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HtmlPage {
    pub text: String,
    pub report: PageReport,
}

/// `/^[a-z]{2,3}(-[A-Za-z0-9]{2,8})*$/`
fn safe_lang(lang: &str) -> &str {
    let mut parts = lang.split('-');
    let first = parts.next().unwrap_or("");
    let ok = (2..=3).contains(&first.len())
        && first.bytes().all(|c| c.is_ascii_lowercase())
        && parts.all(|p| (2..=8).contains(&p.len()) && p.bytes().all(|c| c.is_ascii_alphanumeric()));
    if ok { lang } else { "en" }
}

/// `toHtmlPage(list, opts)`: the page. `svg` is the sheet's SVG with its layers in groups, `viewer` the viewer
/// script's text (see the module's header: neither is made in this tree).
pub fn to_html_page(list: &DisplayList, svg: &PlotSvg<'_>, o: &PageOpts<'_>, viewer: &str) -> HtmlPage {
    let base = o.name.rsplit(['/', '\\']).next().unwrap_or("");
    let dn = if base.is_empty() { "Drawing1" } else { base };
    let sp = snap_points(list, o.cap);
    let (w, h) = (json_num(fixed4(list.w)), json_num(fixed4(list.h)));
    // the SVG for inline use: no XML prolog, no namespace URL (HTML knows it), sized by the page
    let mut body = svg.text;
    if body.starts_with("<?xml") {
        // .replace(/^<\?xml[^\n]*\n/, ''): the first line, when it ends
        if let Some(i) = body.find('\n') {
            body = body.get(i.saturating_add(1)..).unwrap_or("");
        }
    }
    let open =
        format!(r#"<svg id="cc-svg" viewBox="0 0 {w} {h}" preserveAspectRatio="xMidYMid meet" role="img" aria-label="{}">"#, xml(dn));
    let mut body = match body.strip_prefix("<svg ").and_then(|rest| rest.find('>').map(|i| rest.get(i.saturating_add(1)..).unwrap_or(""))) {
        Some(rest) => format!("{open}{rest}"),
        None => body.to_string(),
    };
    // names with geometry but no snap point still get a tick
    let mut layer_names = sp.layers.clone();
    const MARK: &str = "<g data-layer=\"";
    let mut at = 0usize;
    while let Some(i) = body.get(at..).and_then(|r| r.find(MARK)) {
        let start = at.saturating_add(i).saturating_add(MARK.len());
        let Some(len) = body.get(start..).and_then(|r| r.find('"')) else { break };
        let end = start.saturating_add(len);
        if !body.get(end..).is_some_and(|r| r.starts_with("\">")) {
            // not a group's tag: the next one may begin inside what was read
            at = start.saturating_sub(1);
            continue;
        }
        at = end;
        let n = body.get(start..end).unwrap_or("").replace("&quot;", "\"").replace("&gt;", ">").replace("&lt;", "<").replace("&amp;", "&");
        if !layer_names.contains(&n) {
            layer_names.push(n);
        }
    }
    // .replace(/<\/svg>\s*$/, '<g id="cc-over"></g>\n</svg>')
    let trimmed = js::trim_end(&body);
    if let Some(head) = trimmed.strip_suffix("</svg>") {
        body = format!("{head}<g id=\"cc-over\"></g>\n</svg>");
    }

    let mut labels: Vec<(&str, &str)> = DEFAULT_LABELS.to_vec();
    for (k, v) in o.labels {
        match labels.iter_mut().find(|(key, _)| key == k) {
            Some(slot) => slot.1 = v,
            None => labels.push((k, v)),
        }
    }
    let snap_n = sp.pts.len() / 3;
    let mut data = String::with_capacity(sp.pts.len().saturating_mul(8).saturating_add(2048));
    data.push_str(&format!(
        "{{\"v\":1,\"name\":{},\"date\":{},\"units\":{},\"scale\":{},\"mixed\":{},\"mmPerUnit\":{},\"sheet\":{{\"w\":{w},\"h\":{h}}},\"layers\":[{}],\"snap\":[",
        json_text(dn),
        json_text(o.date),
        json_text(o.units),
        json_text(o.scale),
        o.mixed,
        json_num(o.mm_per_unit),
        layer_names.iter().map(|n| json_text(n)).collect::<Vec<_>>().join(",")
    ));
    for (i, v) in sp.pts.iter().enumerate() {
        if i > 0 {
            data.push(',');
        }
        js::push_num(&mut data, *v);
    }
    data.push_str(&format!(
        "],\"snapN\":{snap_n},\"snapCap\":{},\"leftOut\":{{\"pictures\":{}}},\"labels\":{{{}}}}}",
        sp.capped,
        svg.pictures,
        labels.iter().map(|(k, v)| format!("{}:{}", json_text(k), json_text(v))).collect::<Vec<_>>().join(",")
    ));

    let text = format!(
        "<!DOCTYPE html>
<html lang=\"{lang}\">
<head>
<meta http-equiv=\"Content-Security-Policy\" content=\"{CSP}\">
<meta charset=\"utf-8\">
<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">
<title>{title}</title>
<style>{STYLE}</style>
</head>
<body>
<div id=\"cc-bar\" role=\"toolbar\"><span id=\"cc-read\" role=\"status\" aria-live=\"polite\"></span></div>
<div id=\"cc-main\">
<div id=\"cc-stage\">
{body}</div>
<aside id=\"cc-layers\"></aside>
</div>
<div id=\"cc-foot\"></div>
<script type=\"application/json\" id=\"cc-data\">{data}</script>
<script>{viewer}</script>
</body>
</html>
",
        lang = safe_lang(o.lang),
        title = xml(dn),
    );
    HtmlPage {
        text,
        report: PageReport { layers: layer_names.len(), snap_points: snap_n, capped: sp.capped, pictures: svg.pictures, texts: svg.texts },
    }
}
