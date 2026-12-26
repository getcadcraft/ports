//! io/mesh-writers.js (0.16): the model as VRML (.wrl), AMF (.amf) or an OpenSCAD script (.scad), with the three writers it
//! uses from io/meshfmt (write-vrml.js, write-amf.js, write-scad.js: their number format, names and checks).
//! One object per top-level group or component (the faces loose in the model make one more), each in its main paint colour:
//! the colour that covers most of its surface. 64-bit. Errors are the JavaScript's own worded errors.

use crate::meshup::{to_y, zy};
use cc_m3d::Model;
use cc_m3d::js;
use cc_m3d::vec::{M4, det3, invert};
use std::collections::{HashMap, HashSet};

/// One object: its place in the model (`key`: the top-level placement id, empty = loose), name, main colour `#rrggbb`,
/// points (metres, Z up unless turned) and triangle corner indices.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshObject {
    pub key: String,
    pub name: String,
    pub color: Option<String>,
    pub positions: Vec<f64>,
    pub indices: Vec<u32>,
}

/// A colour as the writers take it: `#rrggbb` text or r, g, b in 0 to 1.
#[derive(Clone, Debug, PartialEq)]
pub enum ColorIn {
    Hex(String),
    Rgb([f64; 3]),
}

/// An object as the writers take it (`{ name, color, positions, indices }`).
#[derive(Clone, Debug, PartialEq)]
pub struct WObject {
    pub name: String,
    pub color: Option<ColorIn>,
    pub positions: Vec<f64>,
    pub indices: Vec<u32>,
}
impl From<&MeshObject> for WObject {
    fn from(o: &MeshObject) -> Self {
        WObject {
            name: o.name.clone(),
            color: o.color.clone().map(ColorIn::Hex),
            positions: o.positions.clone(),
            indices: o.indices.clone(),
        }
    }
}

type Res<T> = Result<T, String>;

/// `WRITE_LIMITS`.
pub const WRITE_LIMITS: (f64, f64) = (20_000_000.0, 20_000_000.0);

fn hex(c: [f64; 3]) -> String {
    let mut s = String::from("#");
    for v in c {
        s.push_str(&format!("{:02x}", js::round(v) as i64));
    }
    s
}

/// `meshObjects(model, { yUp })`.
pub fn mesh_objects(model: &Model, y_up: bool) -> Vec<MeshObject> {
    struct G {
        verts: HashMap<[u64; 3], u32>,
        pos: Vec<f64>,
        idx: Vec<u32>,
        area: Vec<(String, f64)>,
    }
    let mut order: Vec<String> = Vec::new();
    let mut groups: HashMap<String, G> = HashMap::new();
    let norm_bits = |v: f64| if v.is_nan() { f64::NAN.to_bits() } else { (v + 0.0).to_bits() };
    crate::meshimp::world_faces(model, true, &mut |c0, path| {
        let c: Vec<_> = c0
            .into_iter()
            .map(|mut q| {
                if y_up {
                    q.pos = zy(q.pos);
                }
                q
            })
            .collect();
        let key = path.first().map_or(String::new(), |k| js::num_str(*k));
        if !groups.contains_key(&key) {
            order.push(key.clone());
            groups.insert(key.clone(), G { verts: HashMap::new(), pos: Vec::new(), idx: Vec::new(), area: Vec::new() });
        }
        let Some(g) = groups.get_mut(&key) else { return };
        let at: Vec<u32> = c
            .iter()
            .map(|q| {
                let k = [norm_bits(q.pos[0]), norm_bits(q.pos[1]), norm_bits(q.pos[2])];
                let next = (g.pos.len() / 3) as u32;
                *g.verts.entry(k).or_insert_with(|| {
                    g.pos.extend_from_slice(&q.pos);
                    next
                })
            })
            .collect();
        if c.len() < 3 || at.len() < 3 {
            return;
        }
        let (a, b, d) = (c[0].pos, c[1].pos, c[2].pos);
        let (ux, uy, uz, vx, vy, vz) = (b[0] - a[0], b[1] - a[1], b[2] - a[2], d[0] - a[0], d[1] - a[1], d[2] - a[2]);
        let area = js::hypot3(uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx);
        let col = c[0].col.map_or(String::new(), hex);
        match g.area.iter_mut().find(|(k, _)| *k == col) {
            Some(e) => e.1 += area,
            None => g.area.push((col, area)),
        }
        g.idx.extend_from_slice(&at[..3]);
    });
    let mut out = Vec::new();
    for key in order {
        let Some(mut g) = groups.remove(&key) else { continue };
        if g.idx.is_empty() {
            continue;
        }
        let root = model.def("root");
        let inst = if key.is_empty() { None } else { key.parse::<f64>().ok().and_then(|k| root.and_then(|d| d.insts.get(k))) };
        let def = inst.and_then(|i| model.def(&i.def));
        let name = if key.is_empty() {
            "Model".to_string()
        } else {
            inst.and_then(|i| i.name.clone())
                .filter(|s| !s.is_empty())
                .or_else(|| def.map(|d| d.name.clone()).filter(|s| !s.is_empty()))
                .unwrap_or_else(|| "Object".into())
        };
        js::sort_by(&mut g.area, |x, y| y.1 - x.1);
        let color = g.area.iter().find(|(c, _)| !c.is_empty()).map(|(c, _)| c.clone());
        out.push(MeshObject { key, name, color, positions: g.pos, indices: g.idx });
    }
    out
}

/// `fmt(v)` of write-vrml.js: at most 9 significant digits and never an exponent.
pub fn fmt(v: f64) -> String {
    if !v.is_finite() || v.abs() < 1e-15 {
        return "0".into();
    }
    let s = js::num_str(js::to_precision(v, 9).parse::<f64>().unwrap_or(f64::NAN));
    if !s.contains(['e', 'E']) {
        return s;
    }
    let x: f64 = s.parse().unwrap_or(f64::NAN);
    if x.abs() >= 1.0 {
        return format!("{:.0}", js::round(x));
    }
    let digits = js::min(30.0, js::max(0.0, -x.abs().log10().floor() + 8.0)) as usize;
    let f = js::to_fixed(x, digits);
    if f.contains('.') { f.trim_end_matches('0').trim_end_matches('.').to_string() } else { f }
}

/// `safeName(s, fallback)`: letters, digits and underscore; a leading digit gets an underscore; never empty.
pub fn safe_name(s: &str, fallback: &str) -> String {
    let mut t = String::new();
    let mut run = false;
    for c in s.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            t.push(c);
            run = false;
        } else if !run {
            t.push('_');
            run = true;
        }
    }
    let mut t = t.trim_matches('_').to_string();
    if t.is_empty() {
        t = fallback.to_string();
    }
    if t.starts_with(|c: char| c.is_ascii_digit()) { format!("_{t}") } else { t }
}

/// `rgbOf(c)`: red, green, blue in 0 to 1, or none.
pub fn rgb_of(c: Option<&ColorIn>) -> Option<[f64; 3]> {
    match c? {
        ColorIn::Rgb(v) => Some(v.map(|x| js::min(1.0, js::max(0.0, js::or(x, 0.0))))),
        ColorIn::Hex(s) => {
            let h = s.strip_prefix('#').unwrap_or(s);
            if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
                return None;
            }
            let p = |k: usize| f64::from(u8::from_str_radix(h.get(k * 2..k * 2 + 2).unwrap_or("0"), 16).unwrap_or(0)) / 255.0;
            Some([p(0), p(1), p(2)])
        }
    }
}

/// `checkObjects(objects)` → (triangles, vertices).
pub fn check_objects(objects: &[WObject]) -> Res<(f64, f64)> {
    if objects.is_empty() {
        return Err("There is nothing to write: no shape has a triangle.".into());
    }
    let (mut tris, mut verts) = (0.0, 0.0);
    for o in objects {
        let n = (o.indices.len() / 3) as f64;
        if n == 0.0 || o.positions.len() < 9 {
            let nm = if o.name.is_empty() { "unnamed" } else { &o.name };
            return Err(format!("The shape \"{nm}\" has no triangles, so no file was written."));
        }
        tris += n;
        verts += o.positions.len() as f64 / 3.0;
    }
    if tris > WRITE_LIMITS.1 || verts > WRITE_LIMITS.0 {
        return Err(
            "This model has more triangles than the file readers accept, so no file was written. Use a coarser chord tolerance.".into()
        );
    }
    Ok((tris, verts))
}

fn unit_m(u: &str) -> Option<f64> {
    match u {
        "m" => Some(1.0),
        "mm" => Some(0.001),
        "in" => Some(0.0254),
        _ => None,
    }
}

/// Options of the writers: `from` and `unit` as the format names them, `up`, `name`.
#[derive(Clone, Debug, Default)]
pub struct WriteOpts<'a> {
    pub from: &'a str,
    pub unit: &'a str,
    pub up: &'a str,
    pub name: &'a str,
}

/// `vrmlText(objects, { from, unit, up, name })`.
pub fn vrml_text(objects: &[WObject], o: &WriteOpts) -> Res<String> {
    check_objects(objects)?;
    let from = unit_m(o.from).unwrap_or(0.001);
    let unit_key = if unit_m(o.unit).is_some() { o.unit } else { "mm" };
    let k = from / unit_m(unit_key).unwrap_or(0.001);
    let y_up = o.up == "y";
    let mut names: HashMap<String, usize> = HashMap::new();
    let unit_name = match unit_key {
        "m" => "meter",
        "mm" => "millimeter",
        _ => "inch",
    };
    let mut out: Vec<String> = vec![
        "#VRML V2.0 utf8".into(),
        format!("# unit of the numbers: {unit_name}{}", if unit_key == "m" { " (the VRML unit)" } else { "" }),
        format!("# up axis of the model: {}", if y_up { "Y" } else { "Z (turned to Y up by the first Transform)" }),
    ];
    if !o.name.is_empty() {
        out.push(format!("# {}", nl_to_space(o.name)));
    }
    out.push(format!("Transform {{{}", if y_up { "" } else { " rotation 1 0 0 -1.5707963267948966" }));
    out.push("  children [".into());
    for ob in objects {
        let base = safe_name(&ob.name, "Object");
        let n = *names.get(&base).unwrap_or(&0);
        names.insert(base.clone(), n + 1);
        let def = if n > 0 { format!("{base}_{}", n + 1) } else { base };
        let rgb = rgb_of(ob.color.as_ref());
        let g = |i: usize| ob.positions.get(i).copied().unwrap_or(f64::NAN);
        let pts: Vec<String> =
            (0..ob.positions.len()).step_by(3).map(|i| format!("{} {} {}", fmt(g(i) * k), fmt(g(i + 1) * k), fmt(g(i + 2) * k))).collect();
        let faces: Vec<String> = ob.indices.as_chunks::<3>().0.iter().map(|t| format!("{},{},{},-1", t[0], t[1], t[2])).collect();
        out.push(format!("    DEF {def} Shape {{"));
        if let Some(c) = rgb {
            let cl: Vec<String> = c.iter().map(|v| fmt(js::round(v * 1e6) / 1e6)).collect();
            out.push(format!("      appearance Appearance {{ material Material {{ diffuseColor {} }} }}", cl.join(" ")));
        }
        out.extend([
            "      geometry IndexedFaceSet {".to_string(),
            "        coord Coordinate { point [".into(),
            format!("          {}", pts.join(",\n          ")),
            "        ] }".into(),
            "        coordIndex [".into(),
            format!("          {}", faces.join(",\n          ")),
            "        ]".into(),
            "        solid TRUE".into(),
            "        ccw TRUE".into(),
            "        creaseAngle 0.5".into(),
            "      }".into(),
            "    }".into(),
        ]);
    }
    out.push("  ]".into());
    out.push("}".into());
    Ok(out.join("\n") + "\n")
}

fn nl_to_space(s: &str) -> String {
    let mut out = String::new();
    let mut run = false;
    for c in s.chars() {
        if c == '\r' || c == '\n' {
            if !run {
                out.push(' ');
            }
            run = true;
        } else {
            out.push(c);
            run = false;
        }
    }
    out
}

fn amf_esc(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() {
        match c {
            '\u{0}'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' => {}
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            _ => o.push(c),
        }
    }
    o
}

/// `amfText(objects, { from, unit, name })`: `unit` is `millimeter`, `inch` or `meter`.
pub fn amf_text(objects: &[WObject], o: &WriteOpts) -> Res<String> {
    check_objects(objects)?;
    let mm = |u: &str| match u {
        "millimeter" => Some(1.0),
        "inch" => Some(25.4),
        "meter" => Some(1000.0),
        _ => None,
    };
    let unit = if mm(o.unit).is_some() { o.unit } else { "millimeter" };
    let from = match o.from {
        "mm" => 1.0,
        "in" => 25.4,
        "m" => 1000.0,
        _ => 1.0,
    };
    let k = from / mm(unit).unwrap_or(1.0);
    let mut out: Vec<String> = vec!["<?xml version=\"1.0\" encoding=\"UTF-8\"?>".into(), format!("<amf unit=\"{unit}\" version=\"1.1\">")];
    if !o.name.is_empty() {
        out.push(format!("  <metadata type=\"name\">{}</metadata>", amf_esc(o.name)));
    }
    for (n, ob) in objects.iter().enumerate() {
        out.push(format!("  <object id=\"{n}\">"));
        let nm = if ob.name.is_empty() { format!("Object {n}") } else { ob.name.clone() };
        out.push(format!("    <metadata type=\"name\">{}</metadata>", amf_esc(&nm)));
        if let Some(c) = rgb_of(ob.color.as_ref()) {
            out.push(format!("    <color><r>{}</r><g>{}</g><b>{}</b></color>", fmt(c[0]), fmt(c[1]), fmt(c[2])));
        }
        out.push("    <mesh>".into());
        out.push("      <vertices>".into());
        let g = |i: usize| ob.positions.get(i).copied().unwrap_or(f64::NAN);
        for i in (0..ob.positions.len()).step_by(3) {
            out.push(format!(
                "        <vertex><coordinates><x>{}</x><y>{}</y><z>{}</z></coordinates></vertex>",
                fmt(g(i) * k),
                fmt(g(i + 1) * k),
                fmt(g(i + 2) * k)
            ));
        }
        out.push("      </vertices>".into());
        out.push("      <volume>".into());
        for t in ob.indices.as_chunks::<3>().0 {
            out.push(format!("        <triangle><v1>{}</v1><v2>{}</v2><v3>{}</v3></triangle>", t[0], t[1], t[2]));
        }
        out.push("      </volume>".into());
        out.push("    </mesh>".into());
        out.push("  </object>".into());
    }
    out.push("</amf>".into());
    Ok(out.join("\n") + "\n")
}

const RESERVED: &[&str] = &[
    "cube",
    "sphere",
    "cylinder",
    "polyhedron",
    "union",
    "difference",
    "intersection",
    "hull",
    "minkowski",
    "translate",
    "rotate",
    "scale",
    "mirror",
    "multmatrix",
    "color",
    "group",
    "render",
    "circle",
    "square",
    "polygon",
    "text",
    "surface",
    "import",
    "projection",
    "offset",
    "resize",
    "children",
    "linear_extrude",
    "rotate_extrude",
    "for",
    "if",
    "else",
    "let",
    "each",
    "module",
    "function",
    "include",
    "use",
    "true",
    "false",
    "undef",
];

/// `num(v)` of write-scad.js: at most 6 decimals and never an exponent.
pub fn scad_num(v: f64) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let s = js::to_fixed(v, 6);
    let t = if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    if t == "-0" { "0".into() } else { t }
}

fn rgb_text(rgb: &[f64; 3]) -> String {
    format!("[{}]", rgb.iter().map(|v| scad_num(js::round(v * 10000.0) / 10000.0)).collect::<Vec<_>>().join(", "))
}

/// `openEdges(positions, indices, k)`: edges that one face alone owns, after points at one place are joined.
pub fn open_edges(positions: &[f64], indices: &[u32], k: f64) -> f64 {
    let mut key: HashMap<String, usize> = HashMap::new();
    let n = positions.len() / 3;
    let g = |i: usize| positions.get(i).copied().unwrap_or(f64::NAN);
    let mut id = Vec::with_capacity(n);
    for i in 0..n {
        let s = format!("{},{},{}", scad_num(g(i * 3) * k), scad_num(g(i * 3 + 1) * k), scad_num(g(i * 3 + 2) * k));
        let next = key.len();
        id.push(*key.entry(s).or_insert(next));
    }
    let mut dir: HashMap<(usize, usize), f64> = HashMap::new();
    let at = |i: u32| id.get(i as usize).copied().unwrap_or(usize::MAX);
    for t in indices.as_chunks::<3>().0 {
        for e in 0..3 {
            let (a, b) = (at(t[e]), at(t[(e + 1) % 3]));
            if a == b {
                continue;
            }
            *dir.entry((a, b)).or_insert(0.0) += 1.0;
        }
    }
    let mut open = 0.0;
    for ((a, b), n) in &dir {
        let back = dir.get(&(*b, *a)).copied().unwrap_or(0.0);
        if back != *n {
            open += (n - back).abs();
        }
    }
    open
}

/// One placement of an object (`instances`): the object's index, the matrix (column-major, translation in `from` units)
/// and an own colour.
#[derive(Clone, Debug)]
pub struct ScadInst {
    pub object: usize,
    pub matrix: Option<M4>,
    pub color: Option<ColorIn>,
}

/// The report of a written model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Report {
    pub objects: usize,
    pub triangles: f64,
    pub open: usize,
    pub calls: usize,
}

/// `scadText(objects, { name, from, unit, instances })`.
pub fn scad_text(objects: &[WObject], o: &WriteOpts, instances: &[ScadInst]) -> Res<(String, Report)> {
    let (tris, _) = check_objects(objects)?;
    let from = unit_m(o.from).unwrap_or(0.001);
    let unit_key = if unit_m(o.unit).is_some() { o.unit } else { "mm" };
    let k = from / unit_m(unit_key).unwrap_or(0.001);
    let unit_name = match unit_key {
        "m" => "meters",
        "mm" => "millimeters",
        _ => "inches",
    };
    let insts: Vec<&ScadInst> = instances.iter().filter(|q| q.object < objects.len()).collect();
    let mut names: HashMap<String, usize> = HashMap::new();
    let mut module: Vec<String> = Vec::new();
    for ob in objects {
        let mut base = safe_name(&ob.name, "Object");
        if RESERVED.contains(&base.as_str()) {
            base.push('_');
        }
        let lk = base.to_lowercase();
        let n = *names.get(&lk).unwrap_or(&0);
        names.insert(lk, n + 1);
        module.push(if n > 0 { format!("{base}_{}", n + 1) } else { base });
    }
    let mut seen: HashSet<String> = HashSet::new();
    for i in 0..module.len() {
        let mut m = module[i].clone();
        let mut c = 2;
        while seen.contains(&m.to_lowercase()) {
            m = format!("{}_{c}", strip_num_suffix(&module[i]));
            c += 1;
        }
        module[i] = m.clone();
        seen.insert(m.to_lowercase());
    }
    let mut body: Vec<String> = Vec::new();
    let mut open: Vec<(usize, f64)> = Vec::new();
    for (i, ob) in objects.iter().enumerate() {
        let np = ob.positions.len() / 3;
        let nt = ob.indices.len() / 3;
        let oe = open_edges(&ob.positions, &ob.indices, k);
        if oe != 0.0 {
            open.push((i, oe));
        }
        let cs: Vec<&&ScadInst> = insts.iter().filter(|q| q.object == i).collect();
        let rgbs: Vec<Option<[f64; 3]>> = cs.iter().map(|q| rgb_of(q.color.as_ref()).or_else(|| rgb_of(ob.color.as_ref()))).collect();
        let txt = |r: &Option<[f64; 3]>| r.as_ref().map_or(String::new(), rgb_text);
        let own = rgb_of(ob.color.as_ref());
        let same = cs.is_empty() || rgbs.iter().all(|r| txt(r) == txt(&rgbs[0]));
        let mod_rgb = if cs.is_empty() {
            own
        } else if same {
            rgbs[0]
        } else {
            None
        };
        if oe != 0.0 {
            let nm: String = {
                let mut s = String::new();
                let mut run = false;
                for c in ob.name.chars() {
                    if matches!(c, '\r' | '\n' | '"') {
                        if !run {
                            s.push(' ');
                        }
                        run = true;
                    } else {
                        s.push(c);
                        run = false;
                    }
                }
                s
            };
            body.push(format!(
                "// OPEN: \"{nm}\" is not a closed solid ({} edge{} with no partner face); written as it is",
                js::num_str(oe),
                if oe == 1.0 { "" } else { "s" }
            ));
        }
        body.push(format!("module {}() {{", module[i]));
        if let Some(c) = mod_rgb {
            body.push(format!("  color({})", rgb_text(&c)));
        }
        let g = |q: usize| ob.positions.get(q).copied().unwrap_or(f64::NAN);
        let pts: Vec<String> = (0..np)
            .map(|p| format!("[{}, {}, {}]", scad_num(g(p * 3) * k), scad_num(g(p * 3 + 1) * k), scad_num(g(p * 3 + 2) * k)))
            .collect();
        let fc: Vec<String> =
            (0..nt).map(|t| format!("[{}, {}, {}]", ob.indices[t * 3], ob.indices[t * 3 + 2], ob.indices[t * 3 + 1])).collect();
        body.push("  polyhedron(".into());
        if np > 200 || nt > 200 {
            body.push("    points = [".into());
            body.push(format!("      {}", pts.join(",\n      ")));
            body.push("    ],".into());
            body.push("    faces = [".into());
            body.push(format!("      {}", fc.join(",\n      ")));
            body.push("    ],".into());
        } else {
            body.push(format!("    points = [{}],", pts.join(", ")));
            body.push(format!("    faces = [{}],", fc.join(", ")));
        }
        body.push("    convexity = 10".into());
        body.push("  );".into());
        body.push("}".into());
        body.push(String::new());
    }
    let mut call_lines: Vec<String> = Vec::new();
    let mut ncalls = 0usize;
    for (i, ob) in objects.iter().enumerate() {
        let cs: Vec<&&ScadInst> = insts.iter().filter(|q| q.object == i).collect();
        if cs.is_empty() {
            call_lines.push(format!("{}();", module[i]));
            ncalls += 1;
            continue;
        }
        let rg: Vec<Option<[f64; 3]>> = cs.iter().map(|q| rgb_of(q.color.as_ref()).or_else(|| rgb_of(ob.color.as_ref()))).collect();
        let txt = |r: &Option<[f64; 3]>| r.as_ref().map_or(String::new(), rgb_text);
        let mod_has_color = rg.iter().all(|x| txt(x) == txt(&rg[0]));
        for q in cs {
            let m = q.matrix.unwrap_or([1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
            let rows: Vec<String> = (0..3)
                .map(|r| {
                    format!("[{}]", (0..4).map(|c| scad_num(m[c * 4 + r] * if c == 3 { k } else { 1.0 })).collect::<Vec<_>>().join(", "))
                })
                .collect();
            let rgb = rgb_of(q.color.as_ref()).or_else(|| rgb_of(ob.color.as_ref()));
            let pre = match (mod_has_color, rgb) {
                (false, Some(c)) => format!("color({}) ", rgb_text(&c)),
                _ => String::new(),
            };
            call_lines.push(format!("{pre}multmatrix([{}, [0, 0, 0, 1]]) {}();", rows.join(", "), module[i]));
            ncalls += 1;
        }
    }
    let nm = nl_to_space(if o.name.is_empty() { "Model" } else { o.name });
    let pl = |n: usize| if n == 1 { "" } else { "s" };
    let mut out: Vec<String> = vec![
        format!("// {nm}"),
        format!("// {unit_name}, Z up"),
        format!(
            "// {} object{}, {} triangles, {ncalls} call{}{}",
            objects.len(),
            pl(objects.len()),
            js::num_str(tris),
            pl(ncalls),
            if open.is_empty() { String::new() } else { format!(", {} open (not closed solids)", open.len()) }
        ),
        "// the shape of each object, not the steps that made it".into(),
        String::new(),
    ];
    out.extend(body);
    out.extend(call_lines);
    Ok((out.join("\n") + "\n", Report { objects: objects.len(), triangles: tris, open: open.len(), calls: ncalls }))
}

fn strip_num_suffix(s: &str) -> String {
    // s.replace(/_\d+$/, '')
    let digits = s.chars().rev().take_while(char::is_ascii_digit).count();
    if digits > 0 && s.len() > digits && s.as_bytes().get(s.len() - digits - 1) == Some(&b'_') {
        s[..s.len() - digits - 1].to_string()
    } else {
        s.to_string()
    }
}

/// The result of an export: the text (none when the model has no surface) and its counts.
pub type Exported = Res<(Option<String>, Report)>;

fn facts(objs: &[MeshObject]) -> Report {
    Report { objects: objs.len(), triangles: objs.iter().map(|o| (o.indices.len() / 3) as f64).sum(), open: 0, calls: 0 }
}

/// `exportVrml(model, { name, up })`: metres, Y up (`up` = `z` keeps Z up with no turn).
pub fn export_vrml(model: &Model, name: &str, up: &str) -> Exported {
    let objs = mesh_objects(model, false);
    if objs.is_empty() {
        return Ok((None, facts(&objs)));
    }
    let w: Vec<WObject> = objs.iter().map(WObject::from).collect();
    let text = if up == "z" {
        vrml_text(&w, &WriteOpts { from: "m", unit: "m", up: "y", name: &format!("{name} (Z up)") })?
    } else {
        vrml_text(&w, &WriteOpts { from: "m", unit: "m", up: "z", name })?
    };
    Ok((Some(text), facts(&objs)))
}

/// `exportAmf(model, { name, up })`: millimetres.
pub fn export_amf(model: &Model, name: &str, up: &str) -> Exported {
    let y_up = to_y("amf", up);
    let objs = mesh_objects(model, y_up);
    if objs.is_empty() {
        return Ok((None, facts(&objs)));
    }
    let w: Vec<WObject> = objs.iter().map(WObject::from).collect();
    let nm = if y_up { format!("{name} (Y up)") } else { name.to_string() };
    let text = amf_text(&w, &WriteOpts { from: "m", unit: "millimeter", up: "", name: &nm })?;
    Ok((Some(text), facts(&objs)))
}

/// `exportScad(model, { name })`: millimetres, Z up always; a component placed more than once is one module called per placement.
pub fn export_scad(model: &Model, name: &str) -> Exported {
    let objs = mesh_objects(model, false);
    if objs.is_empty() {
        return Ok((None, facts(&objs)));
    }
    let root = model.def("root");
    let inst_of =
        |o: &MeshObject| if o.key.is_empty() { None } else { o.key.parse::<f64>().ok().and_then(|k| root.and_then(|d| d.insts.get(k))) };
    let mut by_def: HashMap<String, usize> = HashMap::new();
    for o in &objs {
        if let Some(i) = inst_of(o) {
            if model.def(&i.def).is_some_and(|d| d.kind == "component") {
                *by_def.entry(i.def.clone()).or_insert(0) += 1;
            }
        }
    }
    let mut out: Vec<WObject> = Vec::new();
    let mut instances: Vec<ScadInst> = Vec::new();
    let mut def_at: HashMap<String, usize> = HashMap::new();
    for o in &objs {
        let inst = inst_of(o);
        let multi = inst.filter(|i| by_def.get(&i.def).copied().unwrap_or(0) >= 2);
        let Some(inst) = multi else {
            out.push(WObject::from(o));
            continue;
        };
        if !def_at.contains_key(&inst.def) {
            let inv = invert(&inst.m);
            let flip = det3(&inst.m) < 0.0;
            let p = &o.positions;
            let mut l = vec![0.0; p.len()];
            for k in (0..p.len()).step_by(3) {
                let (x, y, z) = (p[k], p[k + 1], p[k + 2]);
                l[k] = inv[0] * x + inv[4] * y + inv[8] * z + inv[12];
                l[k + 1] = inv[1] * x + inv[5] * y + inv[9] * z + inv[13];
                l[k + 2] = inv[2] * x + inv[6] * y + inv[10] * z + inv[14];
            }
            let mut ix = o.indices.clone();
            if flip {
                for t in ix.as_chunks_mut::<3>().0 {
                    t.swap(1, 2);
                }
            }
            let nm = model.def(&inst.def).map(|d| d.name.clone()).filter(|s| !s.is_empty()).unwrap_or_else(|| o.name.clone());
            def_at.insert(inst.def.clone(), out.len());
            out.push(WObject { name: nm, color: o.color.clone().map(ColorIn::Hex), positions: l, indices: ix });
        }
        let object = def_at.get(&inst.def).copied().unwrap_or(0);
        instances.push(ScadInst { object, matrix: Some(inst.m), color: o.color.clone().map(ColorIn::Hex) });
    }
    let (text, rep) = scad_text(&out, &WriteOpts { from: "m", unit: "mm", up: "", name }, &instances)?;
    Ok((Some(text), rep))
}
