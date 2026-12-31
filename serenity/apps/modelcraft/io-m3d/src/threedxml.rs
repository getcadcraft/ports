//! convert/threedxml.js (CVT.3): 3D XML (.3dxml) read — a zip archive of a manifest, a product-structure document and one document
//! per representation. A small tag reader (not a DOM parser). Polygonal representations only (`Face` with `triangles`, `strips`,
//! `fans` over `VertexBuffer/Positions`); every occurrence of a part is written out placed; the archive is untrusted: member sizes,
//! counts and index values are checked and capped.
//!
//!   [`read_3dxml`] bytes → [`Read3dxml`] `{ parts, notes, counts }`, or a [`ThreeDxmlError`] `{ code, vars }`
//!
//! Differences from the JS, all in archives the JS reads by luck: a deflated member is unpacked to exactly the size its directory
//! entry names (the JS's stream takes whatever it holds, with no cap): a member that holds more or fewer bytes is the error
//! `3dxml.inflate` here. The archive is read at once, not as a promise.

use cc_m3d::js;
use serde_json::{Value, json};

use crate::inflate::inflate_raw_sized;

pub const MAX_MEMBER: usize = 400 * 1024 * 1024;
pub const MAX_TRIANGLES: usize = 1_500_000;

/// `ThreeDxmlError`: a code (a key of the app's words) and its variables.
#[derive(Debug, Clone, PartialEq)]
pub struct ThreeDxmlError {
    pub code: String,
    pub vars: Value,
}

fn bad(code: &str) -> ThreeDxmlError {
    ThreeDxmlError { code: code.to_string(), vars: json!({}) }
}
fn bad_v(code: &str, vars: Value) -> ThreeDxmlError {
    ThreeDxmlError { code: code.to_string(), vars }
}

type Res<T> = Result<T, ThreeDxmlError>;

fn u16le(b: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(*b.get(at)?) | (usize::from(*b.get(at + 1)?) << 8))
}
fn u32le(b: &[u8], at: usize) -> Option<usize> {
    Some(u16le(b, at)? | (u16le(b, at + 2)? << 16))
}

/// One member of the archive.
#[derive(Debug, Clone)]
pub struct Member {
    pub name: String,
    method: usize,
    csize: usize,
    usize_: usize,
    lho: usize,
}

fn utf8(b: &[u8]) -> String {
    let s = String::from_utf8_lossy(b).into_owned();
    s.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(s)
}

/// `zipMembers(bytes)`: the members of a zip archive in directory order (lower-cased name → member); central directory only.
pub fn zip_members(bytes: &[u8]) -> Res<Vec<(String, Member)>> {
    let len = bytes.len();
    let mut e: Option<usize> = None;
    if len >= 22 {
        let lo = (len - 22).saturating_sub(65535);
        let mut i = len - 22;
        loop {
            if u32le(bytes, i) == Some(0x0605_4b50) {
                e = Some(i);
                break;
            }
            if i <= lo {
                break;
            }
            i -= 1;
        }
    }
    let Some(e) = e else { return Err(bad("3dxml.not_zip")) };
    let n = u16le(bytes, e + 10).ok_or_else(|| bad("3dxml.not_zip"))?;
    let mut p = u32le(bytes, e + 16).ok_or_else(|| bad("3dxml.not_zip"))?;
    let mut out: Vec<(String, Member)> = Vec::new();
    for _ in 0..n {
        if p + 46 > len || u32le(bytes, p) != Some(0x0201_4b50) {
            return Err(bad("3dxml.zip_damaged"));
        }
        let g = |o: usize, w: u8| if w == 2 { u16le(bytes, p + o) } else { u32le(bytes, p + o) };
        let (method, csize, usize_) = (g(10, 2).unwrap_or(0), g(20, 4).unwrap_or(0), g(24, 4).unwrap_or(0));
        let (nl, xl, cl, lho) = (g(28, 2).unwrap_or(0), g(30, 2).unwrap_or(0), g(32, 2).unwrap_or(0), g(42, 4).unwrap_or(0));
        let a = (p + 46).min(len);
        let b = (p + 46 + nl).min(len);
        let name = utf8(bytes.get(a..b).unwrap_or(&[]));
        p += 46 + nl + xl + cl;
        let key = name.to_lowercase();
        let m = Member { name, method, csize, usize_, lho };
        match out.iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => slot.1 = m,
            None => out.push((key, m)),
        }
    }
    Ok(out)
}

/// `member.read()`: the member's bytes (stored or deflated).
pub fn read_member(bytes: &[u8], m: &Member) -> Res<Vec<u8>> {
    if m.usize_ > MAX_MEMBER {
        return Err(bad_v("3dxml.member_too_big", json!({ "name": m.name })));
    }
    if m.lho + 30 > bytes.len() || u32le(bytes, m.lho) != Some(0x0403_4b50) {
        return Err(bad("3dxml.zip_damaged"));
    }
    let start = m.lho + 30 + u16le(bytes, m.lho + 26).unwrap_or(0) + u16le(bytes, m.lho + 28).unwrap_or(0);
    let a = start.min(bytes.len());
    let b = (start + m.csize).min(bytes.len());
    let raw = bytes.get(a..b).unwrap_or(&[]);
    match m.method {
        0 => Ok(raw.to_vec()),
        8 => inflate_raw_sized(raw, m.usize_).map_err(|_| bad("3dxml.inflate")),
        method => Err(bad_v("3dxml.zip_method", json!({ "name": m.name, "method": method }))),
    }
}

/// An element of the small XML reader.
#[derive(Debug, Clone, Default)]
pub struct El {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub children: Vec<El>,
    pub text: String,
}

impl El {
    pub fn attr(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
    }
}

fn unent(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let hit =
            [("&amp;", '&'), ("&lt;", '<'), ("&gt;", '>'), ("&quot;", '"'), ("&apos;", '\'')].iter().find(|(k, _)| tail.starts_with(k));
        match hit {
            Some((k, c)) => {
                out.push(*c);
                rest = &tail[k.len()..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn is_w(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}
fn is_name(c: char) -> bool {
    is_w(c) || matches!(c, ':' | '.' | '-')
}
fn skip_ws(s: &[char], mut i: usize) -> usize {
    while s.get(i).is_some_and(|c| js::is_ws(*c)) {
        i += 1;
    }
    i
}
fn find_seq(s: &[char], from: usize, pat: &[char]) -> Option<usize> {
    if pat.is_empty() || s.len() < pat.len() {
        return None;
    }
    (from..=s.len() - pat.len()).find(|i| s.get(*i..*i + pat.len()) == Some(pat))
}

/// The attribute list of an opening tag at `i` (after the tag name): `(\s+name\s*=\s*("…"|'…'))*` → pairs and the end index.
fn attr_run(s: &[char], mut i: usize) -> (Vec<(String, String)>, usize) {
    let mut out = Vec::new();
    loop {
        let j = skip_ws(s, i);
        if j == i {
            break;
        }
        let n0 = j;
        let mut k = j;
        while s.get(k).is_some_and(|c| is_name(*c)) {
            k += 1;
        }
        if k == n0 {
            break;
        }
        let k2 = skip_ws(s, k);
        if s.get(k2) != Some(&'=') {
            break;
        }
        let k3 = skip_ws(s, k2 + 1);
        let q = match s.get(k3) {
            Some('"') => '"',
            Some('\'') => '\'',
            _ => break,
        };
        let mut e = k3 + 1;
        while s.get(e).is_some_and(|c| *c != q) {
            e += 1;
        }
        if s.get(e) != Some(&q) {
            break;
        }
        let name: String = s[n0..k].iter().collect();
        let val: String = s[k3 + 1..e].iter().collect();
        out.push((name, val));
        i = e + 1;
    }
    (out, i)
}

fn local(name: &str) -> String {
    name.rsplit_once(':').map_or(name, |(_, l)| l).to_string()
}

/// `parseXml(text)`: elements with attributes, text and children (no DTD, the five entity names). The tag reader tries, at each
/// place, a comment, a processing instruction, CDATA, a tag, then plain text; a `<` that starts none of them is skipped.
pub fn parse_xml(text: &str) -> Res<El> {
    let s: Vec<char> = text.chars().collect();
    // a stack of open elements, each owning its children until closed
    let mut stack: Vec<El> = vec![El { tag: "#root".into(), ..El::default() }];
    let mut depth = 0usize;
    let mut i = 0usize;
    let close_top = |stack: &mut Vec<El>| {
        if let Some(done) = stack.pop() {
            if let Some(parent) = stack.last_mut() {
                parent.children.push(done);
            }
        }
    };
    while i < s.len() {
        let c = s[i];
        if c != '<' {
            let mut j = i;
            while j < s.len() && s[j] != '<' {
                j += 1;
            }
            if stack.len() > 1 {
                let t: String = s[i..j].iter().collect();
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(&unent(&t));
                }
            }
            i = j;
            continue;
        }
        // <!-- ... -->
        if s.get(i + 1) == Some(&'!') && s.get(i + 2) == Some(&'-') && s.get(i + 3) == Some(&'-') {
            if let Some(k) = find_seq(&s, i + 4, &['-', '-', '>']) {
                i = k + 3;
                continue;
            }
        }
        // <? ... ?>
        if s.get(i + 1) == Some(&'?') {
            if let Some(k) = find_seq(&s, i + 2, &['?', '>']) {
                i = k + 2;
                continue;
            }
        }
        // <![CDATA[ ... ]]>
        if s.get(i + 1..i + 9) == Some(&['!', '[', 'C', 'D', 'A', 'T', 'A', '['][..]) {
            if let Some(k) = find_seq(&s, i + 9, &[']', ']', '>']) {
                let t: String = s[i + 9..k].iter().collect();
                if let Some(top) = stack.last_mut() {
                    top.text.push_str(&t);
                }
                i = k + 3;
                continue;
            }
        }
        // a tag
        let mut j = i + 1;
        let closing = s.get(j) == Some(&'/');
        if closing {
            j += 1;
        }
        if s.get(j).is_some_and(|c| c.is_ascii_alphabetic() || *c == '_') {
            let n0 = j;
            while s.get(j).is_some_and(|c| is_name(*c)) {
                j += 1;
            }
            let name: String = s[n0..j].iter().collect();
            let (attrs, k) = attr_run(&s, j);
            let k = skip_ws(&s, k);
            let (selfc, k) = if s.get(k) == Some(&'/') { (true, k + 1) } else { (false, k) };
            if s.get(k) == Some(&'>') {
                let tag = local(&name);
                if closing {
                    if stack.len() > 1 {
                        close_top(&mut stack);
                        depth = depth.saturating_sub(1);
                    }
                } else {
                    let attrs: Vec<(String, String)> =
                        attrs.into_iter().map(|(a, v)| (local(&a), unent(&v))).fold(Vec::new(), |mut acc, (a, v)| {
                            match acc.iter_mut().find(|(k, _)| *k == a) {
                                Some(slot) => slot.1 = v,
                                None => acc.push((a, v)),
                            }
                            acc
                        });
                    let el = El { tag, attrs, children: Vec::new(), text: String::new() };
                    if selfc {
                        if let Some(top) = stack.last_mut() {
                            top.children.push(el);
                        }
                    } else {
                        depth += 1;
                        if depth > 200 {
                            return Err(bad("3dxml.xml_too_deep"));
                        }
                        stack.push(el);
                    }
                }
                i = k + 1;
                continue;
            }
        }
        // nothing matches at this `<`: the scan goes on one place further
        i += 1;
    }
    while stack.len() > 1 {
        close_top(&mut stack);
    }
    Ok(stack.pop().unwrap_or_default())
}

fn find<'a>(el: &'a El, tag: &str) -> Option<&'a El> {
    for c in &el.children {
        if c.tag == tag {
            return Some(c);
        }
        if let Some(d) = find(c, tag) {
            return Some(d);
        }
    }
    None
}
fn find_all<'a>(el: &'a El, tag: &str, out: &mut Vec<&'a El>) {
    for c in &el.children {
        if c.tag == tag {
            out.push(c);
        }
        find_all(c, tag, out);
    }
}
fn kid<'a>(el: &'a El, tag: &str) -> Option<&'a El> {
    el.children.iter().find(|c| c.tag == tag)
}
fn nums(s: &str) -> Vec<f64> {
    s.split(|c: char| js::is_ws(c) || c == ',').filter(|t| !t.is_empty()).map(js::str_num).collect()
}

fn face_triangles(face: &El) -> Vec<[f64; 3]> {
    let mut t = Vec::new();
    let tri = nums(face.attr("triangles").unwrap_or(""));
    let mut i = 0;
    while i + 2 < tri.len() {
        t.push([tri[i], tri[i + 1], tri[i + 2]]);
        i += 3;
    }
    for (attr, strip) in [("strips", true), ("fans", false)] {
        let src = match face.attr(attr) {
            Some(s) if !s.is_empty() => s,
            _ => "",
        };
        for list in src.split(',') {
            let v = nums(list);
            for k in 2..v.len() {
                if strip {
                    t.push(if k % 2 == 0 { [v[k - 2], v[k - 1], v[k]] } else { [v[k - 1], v[k - 2], v[k]] });
                } else {
                    t.push([v[0], v[k - 1], v[k]]);
                }
            }
        }
    }
    t
}

type M12 = [f64; 12];
type Tri = ([[f64; 3]; 3], Option<[f64; 3]>);
type Kid = (Option<String>, M12, String);

/// One representation's triangles: three points and the colour of each.
#[derive(Debug, Clone)]
struct RepTris {
    tris: Vec<Tri>,
    solid: bool,
}

fn read_rep(xml: &str, notes: &mut Vec<String>) -> Res<Vec<RepTris>> {
    let doc = parse_xml(xml)?;
    let mut out = Vec::new();
    let mut reps = Vec::new();
    find_all(&doc, "Rep", &mut reps);
    for rep in reps {
        if !rep.attr("type").unwrap_or("").contains("PolygonalRep") {
            continue;
        }
        let pos = nums(&find(rep, "Positions").map(|p| p.text.clone()).unwrap_or_default());
        let point = |i: f64| -> Option<[f64; 3]> {
            if i >= 0.0 && 3.0 * i + 2.0 < pos.len() as f64 {
                // a fractional index names no element: the JS reads `undefined` there, and arithmetic on it is NaN
                if i.fract() != 0.0 {
                    return Some([f64::NAN; 3]);
                }
                let k = i as usize * 3;
                Some([pos[k], pos[k + 1], pos[k + 2]])
            } else {
                None
            }
        };
        let rc = |a: Option<&El>| -> Option<[f64; 3]> {
            let c = a.and_then(|a| find(a, "Color"))?;
            let g = |k: &str| c.attr(k).map_or(0.8, js::str_num);
            Some([g("red"), g("green"), g("blue")])
        };
        let rep_colour = rc(kid(rep, "SurfaceAttributes"));
        let mut tris = Vec::new();
        let mut faces = Vec::new();
        find_all(rep, "Face", &mut faces);
        for face in faces {
            let colour = rc(Some(face)).or(rep_colour);
            for t in face_triangles(face) {
                let (a, b, c) = (point(t[0]), point(t[1]), point(t[2]));
                let (Some(a), Some(b), Some(c)) = (a, b, c) else {
                    notes.push("a triangle names a position that is not in the vertex buffer".to_string());
                    continue;
                };
                tris.push(([a, b, c], colour));
            }
        }
        if !tris.is_empty() {
            out.push(RepTris { tris, solid: rep.attr("solid") == Some("1") });
        }
    }
    Ok(out)
}

const IDENT: M12 = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];

/// `mulRow(m, p)`: a row vector through a placement (three rows of the 3x3 part, then the translation).
pub fn mul_row(m: &M12, p: [f64; 3]) -> [f64; 3] {
    [
        p[0] * m[0] + p[1] * m[3] + p[2] * m[6] + m[9],
        p[0] * m[1] + p[1] * m[4] + p[2] * m[7] + m[10],
        p[0] * m[2] + p[1] * m[5] + p[2] * m[8] + m[11],
    ]
}
/// `compose(a, b)`: a then b (a point goes through a, then b): row-vector convention.
pub fn compose(a: &M12, b: &M12) -> M12 {
    let mut r = [0.0; 12];
    for i in 0..3 {
        for j in 0..3 {
            r[3 * i + j] = a[3 * i] * b[j] + a[3 * i + 1] * b[3 + j] + a[3 * i + 2] * b[6 + j];
        }
    }
    for j in 0..3 {
        r[9 + j] = a[9] * b[j] + a[10] * b[3 + j] + a[11] * b[6 + j] + b[9 + j];
    }
    r
}

/// One placed representation.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub name: String,
    pub solid: bool,
    pub colour: Option<[f64; 3]>,
    /// One loop of three points per triangle.
    pub faces: Vec<[[f64; 3]; 3]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Counts {
    pub parts: usize,
    pub occurrences: usize,
    pub triangles: usize,
}

/// What `read3dxml` returns.
#[derive(Debug, Clone, PartialEq)]
pub struct Read3dxml {
    pub parts: Vec<Part>,
    pub notes: Vec<String>,
    pub counts: Counts,
}

/// A key of the JS `Map`s: the `id` attribute, `undefined` when it is missing.
fn key_of(el: &El) -> Option<String> {
    el.attr("id").map(str::to_string)
}

struct Walker<'a> {
    refs: Vec<(Option<String>, String)>,
    kids: Vec<(Option<String>, Vec<Kid>)>,
    part_reps: Vec<(Option<String>, Vec<String>)>,
    bytes: &'a [u8],
    z: Vec<(String, Member)>,
    cache: Vec<(String, Vec<RepTris>)>,
    notes: Vec<String>,
    parts: Vec<Part>,
    occurrences: usize,
    triangles: usize,
}

impl Walker<'_> {
    fn get(&self, name: &str) -> Res<String> {
        let mut want = name.to_string();
        if want.len() >= 10 && want.get(..10).is_some_and(|p| p.eq_ignore_ascii_case("urn:3dxml:")) {
            want = want[10..].to_string();
        }
        let want = want.split('#').next().unwrap_or("").to_lowercase();
        let suffix = format!("/{want}");
        let m = self.z.iter().find(|(k, _)| *k == want).or_else(|| self.z.iter().find(|(k, _)| k.ends_with(&suffix)));
        let Some((_, m)) = m else { return Err(bad_v("3dxml.member_missing", json!({ "name": want }))) };
        Ok(utf8(&read_member(self.bytes, m)?))
    }
    fn reps_of(&mut self, file: &str) -> Vec<RepTris> {
        let f = file.split('#').next().unwrap_or("").to_string();
        if let Some((_, v)) = self.cache.iter().find(|(k, _)| *k == f) {
            return v.clone();
        }
        let r = match self.get(&f).and_then(|x| read_rep(&x, &mut self.notes)) {
            Ok(v) => v,
            Err(e) => {
                self.notes.push(format!("{f}: {}", e.code));
                Vec::new()
            }
        };
        self.cache.push((f, r.clone()));
        r
    }
    fn name_of(&self, id: &Option<String>) -> String {
        self.refs.iter().find(|(k, _)| k == id).map(|(_, n)| n.clone()).unwrap_or_default()
    }
    fn walk(&mut self, id: &Option<String>, m: &M12, path: &[String], depth: usize) -> Res<()> {
        if depth > 64 {
            self.notes.push("the structure nests too deeply; cut off".to_string());
            return Ok(());
        }
        self.occurrences += 1;
        let files: Vec<String> = self.part_reps.iter().find(|(k, _)| k == id).map(|(_, v)| v.clone()).unwrap_or_default();
        for file in files {
            for rep in self.reps_of(&file) {
                self.triangles += rep.tris.len();
                if self.triangles > MAX_TRIANGLES {
                    return Err(bad_v("3dxml.too_many_triangles", json!({ "n": MAX_TRIANGLES })));
                }
                let colour = rep.tris.first().and_then(|t| t.1);
                let faces = rep.tris.iter().map(|(p, _)| [mul_row(m, p[0]), mul_row(m, p[1]), mul_row(m, p[2])]).collect();
                self.parts.push(Part { name: path.join(" / "), solid: rep.solid, colour, faces });
            }
        }
        let kids: Vec<Kid> = self.kids.iter().find(|(k, _)| k == id).map(|(_, v)| v.clone()).unwrap_or_default();
        for (child, km, kname) in kids {
            let mut p = path.to_vec();
            p.push(if kname.is_empty() { self.name_of(&child) } else { kname });
            self.walk(&child, &compose(&km, m), &p, depth + 1)?;
        }
        Ok(())
    }
}

fn set<T>(v: &mut Vec<(Option<String>, T)>, k: Option<String>, x: T) {
    match v.iter_mut().find(|(a, _)| *a == k) {
        Some(slot) => slot.1 = x,
        None => v.push((k, x)),
    }
}

/// `read3dxml(bytes)`.
pub fn read_3dxml(bytes: &[u8]) -> Res<Read3dxml> {
    let z = zip_members(bytes)?;
    let mut w = Walker {
        refs: Vec::new(),
        kids: Vec::new(),
        part_reps: Vec::new(),
        bytes,
        z,
        cache: Vec::new(),
        notes: Vec::new(),
        parts: Vec::new(),
        occurrences: 0,
        triangles: 0,
    };
    let manifest = w.z.iter().find(|(k, _)| k == "manifest.xml").map(|(_, m)| m.clone()).ok_or_else(|| bad("3dxml.no_manifest"))?;
    let root_name = {
        let doc = parse_xml(&utf8(&read_member(bytes, &manifest)?))?;
        find(&doc, "Root").map(|r| js::trim(&r.text).to_string()).unwrap_or_default()
    };
    if root_name.is_empty() {
        return Err(bad("3dxml.no_root"));
    }
    let doc = parse_xml(&w.get(&root_name)?)?;
    let ps = find(&doc, "ProductStructure").ok_or_else(|| bad("3dxml.no_structure"))?;
    let mut rep_file: Vec<(Option<String>, String)> = Vec::new();
    for n in &ps.children {
        if n.tag == "Reference3D" {
            let k = key_of(n);
            set(&mut w.refs, k.clone(), n.attr("name").filter(|s| !s.is_empty()).unwrap_or("Part").to_string());
            set(&mut w.kids, k.clone(), Vec::new());
            set(&mut w.part_reps, k, Vec::new());
        } else if n.tag == "ReferenceRep" {
            if let Some(f) = n.attr("associatedFile").filter(|s| !s.is_empty()) {
                set(&mut rep_file, key_of(n), f.to_string());
            }
        }
    }
    for n in &ps.children {
        let by = Some(kid(n, "IsAggregatedBy").map(|k| js::trim(&k.text).to_string()).unwrap_or_default());
        let of = Some(kid(n, "IsInstanceOf").map(|k| js::trim(&k.text).to_string()).unwrap_or_default());
        if n.tag == "InstanceRep" && w.part_reps.iter().any(|(k, _)| *k == by) && rep_file.iter().any(|(k, _)| *k == of) {
            let f = rep_file.iter().find(|(k, _)| *k == of).map(|(_, f)| f.clone()).unwrap_or_default();
            if let Some(slot) = w.part_reps.iter_mut().find(|(k, _)| *k == by) {
                slot.1.push(f);
            }
        } else if n.tag == "Instance3D" && w.kids.iter().any(|(k, _)| *k == by) && w.refs.iter().any(|(k, _)| *k == of) {
            let mv = nums(&kid(n, "RelativeMatrix").map(|k| k.text.clone()).unwrap_or_default());
            let m: M12 = if mv.len() == 12 && mv.iter().all(|v| v.is_finite()) {
                let mut a = [0.0; 12];
                a.copy_from_slice(&mv);
                a
            } else {
                w.notes.push("an instance has no usable placement matrix; placed at the origin".to_string());
                IDENT
            };
            if let Some(slot) = w.kids.iter_mut().find(|(k, _)| *k == by) {
                slot.1.push((of, m, n.attr("name").unwrap_or("").to_string()));
            }
        }
    }
    let root_attr = ps.attr("root").filter(|s| !s.is_empty()).map(str::to_string);
    let root_id: Option<String> = match root_attr {
        Some(r) if w.refs.iter().any(|(k, _)| *k == Some(r.clone())) => Some(r),
        _ => {
            let found = w.refs.iter().map(|(k, _)| k.clone()).find(|id| !w.kids.iter().any(|(_, l)| l.iter().any(|k| k.0 == *id)));
            match found {
                Some(f) => f.or_else(|| Some(String::new())).filter(|_| true),
                None => return Err(bad("3dxml.no_root_part")),
            }
        }
    };
    let root_key = if w.refs.iter().any(|(k, _)| *k == root_id) { root_id } else { None };
    let root_name = w.name_of(&root_key);
    w.walk(&root_key, &IDENT, &[root_name], 0)?;
    if w.parts.is_empty() {
        return Err(bad("3dxml.no_tessellation"));
    }
    let counts = Counts { parts: w.parts.len(), occurrences: w.occurrences, triangles: w.triangles };
    Ok(Read3dxml { parts: w.parts, notes: w.notes, counts })
}
