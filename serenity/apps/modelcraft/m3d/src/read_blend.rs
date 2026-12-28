//! `io/meshfmt/read-blend.js` (modelcraft 0.17.0): Blender .blend files, mesh objects (CVT.3). From the published structure of
//! the format (a header, then blocks "code, size, old address, SDNA index, count" + data, and a DNA1 block whose SDNA tables
//! describe every struct, so the layout is read from the file itself): header "BLENDER" + pointer size ('_' 4, '-' 8) +
//! endianness ('v' little, 'V' big) + version, or the 17-byte "BLENDER17-01v0405" form of newer files; gzip and zstd
//! compressed files are unpacked first.
//!
//! Read: every Object of type mesh with its Mesh (vertices from MVert or the "position" layer; faces from MPoly/MLoop, the
//! poly offsets + ".corner_vert" layers of 3.6+/4.x, or legacy MFace), the object's world matrix (obmat, else
//! loc/rot/scale), and the material colour of each face. Not read: modifiers, shape keys, curves / surfaces / text objects,
//! collection instances, parenting of files that store no obmat, UVs, textures, animation, armatures.
//!
//! `read_blend(bytes)` → a Z-up scene in metres, or the error the JS throws: a `MeshFmtError` for a file that is not usable
//! (the same text), or the runtime's own `RangeError` / `TypeError` where the JS reads outside its DataView or its SDNA
//! tables (the file's own tables are not checked beyond what the JS checks).
//!
//! Differences from the JS, in files built to exhaust memory (the JS would run out of memory or time there): more than
//! 10,000,000 SDNA names or types, and more than 100,000,000 faces of a legacy MFace mesh, end in a RangeError.
//! `readBlend` is async in the JS (the gzip inflate); this one is not. The `ptrAt` / `ptrKey` helpers are [`ptr_at`] and
//! [`ptr_key`].

use crate::fzstd;
use crate::meshfmt_core::*;
use std::collections::HashMap;

/// `ptrAt(dv, o, P, le)`: a pointer as a number (beyond 2^53 it loses precision; equality still holds for a given file).
pub fn ptr_at(dv: &Dv, o: f64, p: usize, le: bool) -> Result<f64, MfError> {
    if p == 8 { Ok(dv.get_u64(o, le)? as f64) } else { Ok(f64::from(dv.get_u32(o, le)?)) }
}
/// `ptrKey(dv, o, P, le)`: a pointer as an exact key (the JS BigInt).
pub fn ptr_key(dv: &Dv, o: f64, p: usize, le: bool) -> Result<u64, MfError> {
    if p == 8 { dv.get_u64(o, le) } else { Ok(u64::from(dv.get_u32(o, le)?)) }
}

#[derive(Clone, Debug)]
struct Blk {
    code: String,
    size: f64,
    addr: u64,
    start: f64,
}
#[derive(Clone, Debug)]
struct Field {
    off: f64,
    ty: Option<String>,
    ptr: bool,
}
struct Struct {
    size: f64,
    fields: HashMap<String, Field>,
}
#[derive(Clone)]
struct Mesh {
    name: String,
    v: Vec<f64>,
    counts: Vec<f64>,
    idx: Vec<f64>,
    mats: Vec<f64>,
    cols: Vec<Option<[f64; 4]>>,
}

fn latin1(b: &[u8]) -> String {
    b.iter().map(|c| char::from(*c)).collect()
}
/// `parseInt(s, 10)`
fn parse_int10(s: &str) -> f64 {
    let t = s.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    let (neg, rest) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return f64::NAN;
    }
    let v: f64 = digits.parse().unwrap_or(f64::NAN);
    if neg { -v } else { v }
}
fn is_line_term(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}
/// `nm.match(/\[(\d+)\]/g)` → the product of the numbers
fn dims_of(nm: &str) -> f64 {
    let c: Vec<char> = nm.chars().collect();
    let mut dims = 1.0;
    let mut i = 0;
    while i < c.len() {
        if c[i] == '[' {
            let mut j = i + 1;
            while j < c.len() && c[j].is_ascii_digit() {
                j += 1;
            }
            if j > i + 1 && c.get(j) == Some(&']') {
                let d: String = c[i + 1..j].iter().collect();
                dims *= parse_int10(&d);
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    dims
}
/// `nm.replace(/^\**/, '').replace(/\[.*$/, '').replace(/^\(\*/, '').replace(/\)\(.*$/, '')`
fn clean_name(nm: &str) -> String {
    let s = nm.trim_start_matches('*').to_string();
    let cut = |s: String, pat: &str| -> String {
        let mut from = 0;
        while let Some(p) = s[from..].find(pat) {
            let at = from + p;
            if !s[at + pat.len()..].chars().any(is_line_term) {
                return s[..at].to_string();
            }
            from = at + pat.len();
        }
        s
    };
    let s = cut(s, "[");
    let s = s.strip_prefix("(*").map(str::to_string).unwrap_or(s);
    cut(s, ")(")
}

struct Rd<'a> {
    b: &'a [u8],
    dv: Dv<'a>,
    le: bool,
    p: usize,
    structs: HashMap<String, Struct>,
    addrs: HashMap<u64, Blk>,
}
impl Rd<'_> {
    fn f(&self, st: &str, name: &str) -> Option<&Field> {
        self.structs.get(st).and_then(|s| s.fields.get(name))
    }
    fn size_of(&self, st: &str) -> Result<f64, MfError> {
        self.structs
            .get(st)
            .map(|s| s.size)
            .ok_or_else(|| MfError::new("TypeError", "Cannot read properties of undefined (reading 'size')"))
    }
    /// `cstr(at)` → (text, end + 1)
    fn cstr(&self, at: f64) -> (String, f64) {
        let ok = !at.is_nan() && at >= 0.0 && at.fract() == 0.0;
        if !ok {
            return (String::new(), at + 1.0);
        }
        let s = at as usize;
        let mut e = s;
        while self.b.get(e).is_some_and(|c| *c != 0) {
            e += 1;
        }
        (latin1(self.b.get(s..e).unwrap_or(&[])), e as f64 + 1.0)
    }
    fn find(&self, addr: u64) -> Option<&Blk> {
        if addr == 0 { None } else { self.addrs.get(&addr) }
    }
    /// `num(st, base, name, def)`: a field as a number (the default when it is missing or unreadable)
    fn num(&self, st: &str, base: f64, name: &str, def: f64) -> f64 {
        let Some(f) = self.f(st, name) else { return def };
        let at = base + f.off;
        let le = self.le;
        let r: Result<f64, MfError> = (|| {
            if f.ptr {
                return ptr_at(&self.dv, at, self.p, le);
            }
            Ok(match f.ty.as_deref() {
                Some("int") | Some("uint") => f64::from(self.dv.get_i32(at, le)?),
                Some("short") => f64::from(self.dv.get_i16(at, le)?),
                Some("ushort") => f64::from(self.dv.get_u16(at, le)?),
                Some("float") => f64::from(self.dv.get_f32(at, le)?),
                Some("char") => f64::from(self.dv.get_i8(at)?),
                Some("uchar") => f64::from(self.dv.get_u8(at)?),
                _ => def,
            })
        })();
        r.unwrap_or(def)
    }
    fn ptr_of(&self, st: &str, base: f64, name: &str) -> Result<u64, MfError> {
        match self.f(st, name) {
            Some(f) if f.ptr => ptr_key(&self.dv, base + f.off, self.p, self.le),
            _ => Ok(0),
        }
    }
    fn str_of(&self, st: &str, base: f64, name: &str) -> String {
        match self.f(st, name) {
            Some(f) => self.cstr(base + f.off).0,
            None => String::new(),
        }
    }
    fn floats(&self, st: &str, base: f64, name: &str, n: usize) -> Result<Option<Vec<f64>>, MfError> {
        let Some(f) = self.f(st, name) else { return Ok(None) };
        let mut a = Vec::with_capacity(n);
        for i in 0..n {
            a.push(f64::from(self.dv.get_f32(base + f.off + i as f64 * 4.0, self.le)?));
        }
        Ok(Some(a))
    }
    fn mat_color(&self, addr: u64) -> Option<[f64; 4]> {
        let blk = self.find(addr)?;
        let (r, g, b) = (
            self.num("Material", blk.start, "r", f64::NAN),
            self.num("Material", blk.start, "g", f64::NAN),
            self.num("Material", blk.start, "b", f64::NAN),
        );
        if r.is_finite() && g.is_finite() && b.is_finite() { Some([r, g, b, 1.0]) } else { None }
    }
    /// a CustomData's layer of `type` (and name) → its data block
    fn layer_data(&self, cd_name: &str, mb: &Blk, ty: f64, lname: Option<&str>) -> Result<Option<Blk>, MfError> {
        let Some(cf) = self.f("Mesh", cd_name) else { return Ok(None) };
        if !self.structs.contains_key("CustomData") {
            return Ok(None);
        }
        let cd = mb.start + cf.off;
        let total = self.num("CustomData", cd, "totlayer", 0.0);
        let Some(lay) = self.find(self.ptr_of("CustomData", cd, "layers")?) else { return Ok(None) };
        let ls = self.size_of("CustomDataLayer")?;
        let mut i = 0.0;
        while i < total {
            let at = lay.start + i * ls;
            if self.num("CustomDataLayer", at, "type", 0.0) == ty && lname.is_none_or(|n| self.str_of("CustomDataLayer", at, "name") == n) {
                if let Some(d) = self.find(self.ptr_of("CustomDataLayer", at, "data")?) {
                    return Ok(Some(d.clone()));
                }
            }
            // beyond the file every read falls back to its default (type 0): nothing more can match
            if !(ls > 0.0) || at > self.b.len() as f64 {
                break;
            }
            i += 1.0;
        }
        Ok(None)
    }
    fn read_mesh(&self, addr: u64) -> Result<Option<Mesh>, MfError> {
        let Some(mb) = self.find(addr) else { return Ok(None) };
        if mb.code != "ME" {
            return Ok(None);
        }
        let _ = self.str_of("Mesh", mb.start, "id");
        let idn = {
            let idf = self.f("ID", "name").ok_or_else(|| MfError::new("TypeError", "Cannot read properties of null (reading 'off')"))?;
            self.cstr(mb.start + idf.off).0.chars().skip(2).collect::<String>()
        };
        let st = mb.start;
        let nv = self.num("Mesh", st, "totvert", 0.0);
        let nl_def = self.num("Mesh", st, "corners_num", 0.0);
        let nl = self.num("Mesh", st, "totloop", nl_def);
        let np_def = self.num("Mesh", st, "faces_num", 0.0);
        let np = self.num("Mesh", st, "totpoly", np_def);
        let nfc = self.num("Mesh", st, "totface", 0.0);
        let truthy = |x: f64| x != 0.0 && !x.is_nan();
        let le = self.le;
        let mut v: Option<Vec<f64>> = None;
        let mv = self.find(self.ptr_of("Mesh", st, "mvert")?).cloned();
        if let Some(mv) = mv.filter(|_| truthy(nv)) {
            let sz = self.size_of("MVert")?;
            if mv.size >= nv * sz {
                if nv < 0.0 || nv * 3.0 > 4_294_967_295.0 {
                    return Err(MfError::new("RangeError", "Invalid typed array length"));
                }
                let mut a = vec![0.0; (nv * 3.0) as usize];
                for i in 0..nv as usize {
                    for k in 0..3 {
                        a[i * 3 + k] = f64::from(self.dv.get_f32(mv.start + i as f64 * sz + k as f64 * 4.0, le)?);
                    }
                }
                v = Some(a);
            }
        }
        if v.is_none() && truthy(nv) {
            let d = match self.layer_data("vdata", mb, 48.0, Some("position"))? {
                Some(d) => Some(d),
                None => self.layer_data("vdata", mb, 48.0, None)?,
            };
            if let Some(d) = d.filter(|d| d.size >= nv * 12.0) {
                if nv < 0.0 || nv * 3.0 > 4_294_967_295.0 {
                    return Err(MfError::new("RangeError", "Invalid typed array length"));
                }
                let n3 = (nv * 3.0) as usize;
                let mut a = vec![0.0; n3];
                for (i, x) in a.iter_mut().enumerate() {
                    *x = f64::from(self.dv.get_f32(d.start + i as f64 * 4.0, le)?);
                }
                v = Some(a);
            }
        }
        let (mut counts, mut idx, mut mats): (Vec<f64>, Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new(), Vec::new());
        let mp = self.find(self.ptr_of("Mesh", st, "mpoly")?).cloned();
        let ml = self.find(self.ptr_of("Mesh", st, "mloop")?).cloned();
        if let (Some(mp), Some(ml), true, true) = (&mp, &ml, truthy(np), truthy(nl)) {
            let ps = self.size_of("MPoly")?;
            let ls = self.size_of("MLoop")?;
            let mut i = 0.0;
            while i < np {
                let at = mp.start + i * ps;
                let s = self.num("MPoly", at, "loopstart", 0.0);
                let n = self.num("MPoly", at, "totloop", 0.0);
                counts.push(n);
                mats.push(self.num("MPoly", at, "mat_nr", 0.0));
                let mut k = 0.0;
                while k < n {
                    let voff = self
                        .f("MLoop", "v")
                        .ok_or_else(|| MfError::new("TypeError", "Cannot read properties of null (reading 'off')"))?
                        .off;
                    idx.push(f64::from(self.dv.get_u32(ml.start + (s + k) * ls + voff, le)?));
                    k += 1.0;
                }
                i += 1.0;
            }
        } else if truthy(np) && truthy(nl) {
            let a = self.find(self.ptr_of("Mesh", st, "poly_offset_indices")?).cloned();
            let off = match a {
                Some(o) => Some(o),
                None => self.find(self.ptr_of("Mesh", st, "face_offset_indices")?).cloned(),
            };
            let cv = self.layer_data("ldata", mb, 11.0, Some(".corner_vert"))?;
            if let (Some(off), Some(cv)) = (off, cv) {
                let mt = self.layer_data("pdata", mb, 11.0, Some("material_index"))?;
                let mut i = 0.0;
                while i < np {
                    let s = f64::from(self.dv.get_i32(off.start + i * 4.0, le)?);
                    let e = f64::from(self.dv.get_i32(off.start + (i + 1.0) * 4.0, le)?);
                    counts.push(e - s);
                    let m = match &mt {
                        Some(mt) if mt.size >= np * 4.0 => f64::from(self.dv.get_i32(mt.start + i * 4.0, le)?),
                        _ => 0.0,
                    };
                    mats.push(m);
                    let mut k = s;
                    while k < e {
                        idx.push(f64::from(self.dv.get_i32(cv.start + k * 4.0, le)?));
                        k += 1.0;
                    }
                    i += 1.0;
                }
            }
        } else if truthy(nfc) {
            if let Some(mf) = self.find(self.ptr_of("Mesh", st, "mface")?).cloned() {
                let fs = self.size_of("MFace")?;
                let mut i = 0.0;
                while i < nfc {
                    if counts.len() > 100_000_000 {
                        return Err(MfError::new("RangeError", "Invalid array length"));
                    }
                    let at = mf.start + i * fs;
                    let vv: Vec<f64> = ["v1", "v2", "v3", "v4"].iter().map(|n| self.num("MFace", at, n, 0.0)).collect();
                    let n = if truthy(vv[3]) { 4 } else { 3 };
                    counts.push(f64::from(n));
                    mats.push(self.num("MFace", at, "mat_nr", 0.0));
                    for x in vv.iter().take(n as usize) {
                        idx.push(*x);
                    }
                    i += 1.0;
                }
            }
        }
        match v {
            Some(v) if !counts.is_empty() => {
                let mut cols: Vec<Option<[f64; 4]>> = Vec::new();
                let ma = self.find(self.ptr_of("Mesh", st, "mat")?).cloned();
                let totcol = self.num("Mesh", st, "totcol", 0.0);
                if let Some(ma) = ma.filter(|_| truthy(totcol)) {
                    let mut i = 0.0;
                    while i < totcol {
                        let a = ptr_key(&self.dv, ma.start + i * self.p as f64, self.p, le)?;
                        cols.push(self.mat_color(a));
                        i += 1.0;
                    }
                }
                Ok(Some(Mesh { name: idn, v, counts, idx, mats, cols }))
            }
            _ => Ok(None),
        }
    }
}

/// `readBlend(input)`
pub fn read_blend(input: &[u8]) -> Result<MfScene, MfError> {
    let mut s = new_scene("Blender", "z", Some(1.0));
    let mut b: Vec<u8> = input.to_vec();
    if is_gzip(&b) {
        b = inflate_gzip(&b)?;
    } else if b.len() >= 4 && b[0] == 0x28 && b[1] == 0xb5 && b[2] == 0x2f && b[3] == 0xfd {
        b = fzstd::decompress(&b).map_err(|e| MfError { kind: e.kind, message: e.message.to_string(), code: e.code })?;
    }
    if !starts_with(&b, "BLENDER", 0) {
        return Err(bad("Blender", "it does not start with BLENDER"));
    }
    let g = |i: usize| b.get(i).copied();
    let (hdr, p, le, ver, large);
    if g(7).is_some_and(|c| (0x30..=0x39).contains(&c)) && g(9) == Some(0x2d) {
        large = true;
        hdr = 17usize;
        p = 8usize;
        le = g(12) == Some(0x76);
        ver = parse_int10(&latin1(b.get(13..17.min(b.len())).unwrap_or(&[])));
    } else {
        large = false;
        hdr = 12;
        p = if g(7) == Some(0x2d) { 8 } else { 4 };
        le = g(8) == Some(0x76);
        ver = parse_int10(&latin1(b.get(9..12.min(b.len())).unwrap_or(&[])));
    }
    s.info.insert("version".to_string(), if ver.is_nan() { serde_json::Value::Null } else { serde_json::Value::from(ver as i64) });
    let dv = dv_of(&b);
    let bh: usize = if large {
        32
    } else if p == 8 {
        24
    } else {
        20
    };
    // blocks
    let mut blocks: Vec<Blk> = Vec::new();
    let mut o = hdr;
    let mut dna: Option<Blk> = None;
    while o + bh <= b.len() {
        let code = latin1(&b[o..o + 4]).trim_end_matches('\0').to_string();
        let of = o as f64;
        let (size, addr);
        if large {
            let _sdna = dv.get_i32(of + 4.0, le)?;
            addr = dv.get_u64(of + 8.0, le)?;
            size = dv.get_i64(of + 16.0, le)? as f64;
            let _count = dv.get_i64(of + 24.0, le)?;
        } else {
            size = f64::from(dv.get_u32(of + 4.0, le)?);
            addr = ptr_key(&dv, of + 8.0, p, le)?;
            let _sdna = dv.get_u32(of + 8.0 + p as f64, le)?;
            let _count = dv.get_u32(of + 12.0 + p as f64, le)?;
        }
        let start = (o + bh) as f64;
        if size < 0.0 || start + size > b.len() as f64 {
            note(&mut s, "the file is cut short", 1.0);
            break;
        }
        if code == "ENDB" {
            break;
        }
        let blk = Blk { code: code.clone(), size, addr, start };
        if code == "DNA1" {
            dna = Some(blk.clone());
        }
        blocks.push(blk);
        o = (start + size) as usize;
    }
    let Some(dna) = dna else { return Err(bad("Blender", "no DNA1 block (the layout tables)")) };
    // SDNA
    let mut pos = dna.start + 8.0;
    let (mut names, mut types, mut tlen): (Vec<String>, Vec<String>, Vec<u16>) = (Vec::new(), Vec::new(), Vec::new());
    let mut rd = Rd { b: &b, dv: dv_of(&b), le, p, structs: HashMap::new(), addrs: HashMap::new() };
    let align = |p: f64| dna.start + (f64::from(to_i32(p - dna.start + 3.0) & !3));
    let nn = rd.dv.get_u32(pos, le)?;
    pos += 4.0;
    if nn > 10_000_000 {
        return Err(MfError::new("RangeError", "Invalid array length"));
    }
    for _ in 0..nn {
        let (t, e) = rd.cstr(pos);
        names.push(t);
        pos = e;
    }
    pos = align(pos);
    pos += 4.0;
    let nt = rd.dv.get_u32(pos, le)?;
    pos += 4.0;
    if nt > 10_000_000 {
        return Err(MfError::new("RangeError", "Invalid array length"));
    }
    for _ in 0..nt {
        let (t, e) = rd.cstr(pos);
        types.push(t);
        pos = e;
    }
    pos = align(pos);
    pos += 4.0;
    for _ in 0..nt {
        tlen.push(rd.dv.get_u16(pos, le)?);
        pos += 2.0;
    }
    pos = align(pos);
    pos += 4.0;
    let ns = rd.dv.get_u32(pos, le)?;
    pos += 4.0;
    for _ in 0..ns {
        let ti = usize::from(rd.dv.get_u16(pos, le)?);
        let nf = rd.dv.get_u16(pos + 2.0, le)?;
        pos += 4.0;
        let mut fields: HashMap<String, Field> = HashMap::new();
        let mut off = 0.0f64;
        for _ in 0..nf {
            let fty = usize::from(rd.dv.get_u16(pos, le)?);
            let fna = usize::from(rd.dv.get_u16(pos + 2.0, le)?);
            pos += 4.0;
            let Some(nm) = names.get(fna) else {
                return Err(MfError::new("TypeError", "Cannot read properties of undefined (reading '0')"));
            };
            let is_ptr = nm.starts_with('*') || nm.starts_with("(*");
            let dims = dims_of(nm);
            let esz = if is_ptr { p as f64 } else { tlen.get(fty).map_or(f64::NAN, |x| f64::from(*x)) };
            let clean = clean_name(nm);
            fields.insert(clean, Field { off, ty: types.get(fty).cloned(), ptr: is_ptr });
            off += esz * dims;
        }
        if let Some(name) = types.get(ti) {
            let size = tlen.get(ti).map_or(f64::NAN, |x| f64::from(*x));
            rd.structs.insert(name.clone(), Struct { size, fields });
        }
    }
    for x in &blocks {
        rd.addrs.insert(x.addr, x.clone());
    }
    // meshes and objects
    let mut mesh_cache: HashMap<u64, Option<Mesh>> = HashMap::new();
    let mut get_mesh = |rd: &Rd, addr: u64| -> Result<Option<Mesh>, MfError> {
        if let Some(m) = mesh_cache.get(&addr) {
            return Ok(m.clone());
        }
        let m = rd.read_mesh(addr)?;
        mesh_cache.insert(addr, m.clone());
        Ok(m)
    };
    struct Part {
        mesh: Mesh,
        m: M4,
        name: String,
    }
    let mut parts: Vec<Part> = Vec::new();
    let (mut parented, mut non_mesh) = (0.0f64, 0.0f64);
    for ob in blocks.iter().filter(|x| x.code == "OB") {
        let ty = rd.num("Object", ob.start, "type", 0.0);
        if ty != 1.0 {
            non_mesh += 1.0;
            continue;
        }
        let dp = rd.ptr_of("Object", ob.start, "data")?;
        let Some(mesh) = get_mesh(&rd, dp)? else { continue };
        if rd.f("Object", "modifiers").is_some() {
            rd.ptr_of("Object", ob.start, "modifiers")?;
        }
        // worldOf
        let obm = match rd.floats("Object", ob.start, "obmat", 16)? {
            Some(x) => Some(x),
            None => rd.floats("Object", ob.start, "object_to_world", 16)?,
        };
        let world: M4 = match obm.filter(|a| a.iter().any(|v| *v != 0.0)) {
            Some(a) => {
                let mut m = [0.0; 16];
                m.copy_from_slice(&a);
                m
            }
            None => {
                let loc = match rd.floats("Object", ob.start, "loc", 3)? {
                    Some(x) => x,
                    None => vec![0.0; 3],
                };
                let sc = match rd.floats("Object", ob.start, "scale", 3)? {
                    Some(x) => x,
                    None => match rd.floats("Object", ob.start, "size", 3)? {
                        Some(x) => x,
                        None => vec![1.0; 3],
                    },
                };
                let rot = match rd.floats("Object", ob.start, "rot", 3)? {
                    Some(x) => x,
                    None => vec![0.0; 3],
                };
                use crate::jsmath::JsMath;
                let (cx, sx, cy, sy, cz, sz) = (
                    JsMath::jcos(rot[0]),
                    JsMath::jsin(rot[0]),
                    JsMath::jcos(rot[1]),
                    JsMath::jsin(rot[1]),
                    JsMath::jcos(rot[2]),
                    JsMath::jsin(rot[2]),
                );
                let rx = [1.0, 0.0, 0.0, 0.0, 0.0, cx, sx, 0.0, 0.0, -sx, cx, 0.0, 0.0, 0.0, 0.0, 1.0];
                let ry = [cy, 0.0, -sy, 0.0, 0.0, 1.0, 0.0, 0.0, sy, 0.0, cy, 0.0, 0.0, 0.0, 0.0, 1.0];
                let rz = [cz, sz, 0.0, 0.0, -sz, cz, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
                let mut m = mmul(&sm(sc[0], sc[1], sc[2]), &mmul(&rx, &mmul(&ry, &rz)));
                m = mmul(&m, &tm(loc[0], loc[1], loc[2]));
                if rd.ptr_of("Object", ob.start, "parent")? != 0 {
                    parented += 1.0;
                }
                m
            }
        };
        let name = {
            let idf = rd.f("ID", "name").ok_or_else(|| MfError::new("TypeError", "Cannot read properties of null (reading 'off')"))?;
            rd.cstr(ob.start + idf.off).0.chars().skip(2).collect::<String>()
        };
        parts.push(Part { mesh, m: world, name });
    }
    if parts.is_empty() {
        for bl in blocks.iter().filter(|x| x.code == "ME") {
            if let Some(m) = get_mesh(&rd, bl.addr)? {
                let name = m.name.clone();
                parts.push(Part { mesh: m, m: i4(), name });
            }
        }
    }
    if parented != 0.0 {
        note(&mut s, "the parent of an object is not applied where the file stores no world matrix", parented);
    }
    if non_mesh != 0.0 {
        note(&mut s, "objects that are not meshes (curves, lamps, cameras, empties, armatures) are not read", non_mesh);
    }
    note(&mut s, "modifiers, shape keys, textures and animation are not applied", 1.0);
    for Part { mesh, m, name } in parts {
        let mut mbd = MeshBuilder::new(if name.is_empty() { &mesh.name } else { &name });
        mbd.p = mesh.v.clone();
        let any_col = mesh.cols.iter().any(Option::is_some);
        let mut at: f64 = 0.0;
        for f in 0..mesh.counts.len() {
            let n = mesh.counts[f];
            // mesh.idx.slice(at, at + n)
            let len = mesh.idx.len() as f64;
            let rel = |x: f64| -> usize {
                let t = if x.is_nan() { 0.0 } else { x.trunc() };
                (if t < 0.0 { (len + t).max(0.0) } else { t.min(len) }) as usize
            };
            let (a, e) = (rel(at), rel(at + n));
            let ids: Vec<f64> = if a < e { mesh.idx[a..e].to_vec() } else { Vec::new() };
            at += n;
            let c: Option<[f64; 4]> = if any_col {
                let mi = mesh.mats.get(f).copied().unwrap_or(f64::NAN);
                let hit = if mi.is_nan() || mi.fract() != 0.0 || mi < 0.0 { None } else { mesh.cols.get(mi as usize).copied().flatten() };
                Some(hit.unwrap_or([0.8, 0.8, 0.8, 1.0]))
            } else {
                None
            };
            mbd.f(&ids, c.as_ref());
        }
        if let Some(mm) = mbd.done(Some(&m)) {
            if let Some(sn) = sane(mm, &mut s) {
                s.meshes.push(sn);
            }
        }
    }
    if s.meshes.len() > 200 {
        let all: Vec<MfMesh> = std::mem::take(&mut s.meshes);
        s.meshes.push(merge_meshes(&all, "Blender scene", [0.8, 0.8, 0.8, 1.0]));
    }
    if s.meshes.is_empty() {
        return Err(bad("Blender", "no mesh object was found"));
    }
    Ok(s)
}
