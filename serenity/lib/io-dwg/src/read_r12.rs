//! readR12(bytes) → Model, for the DWG files of AutoCAD R10 / R11 / R12 (version strings AC1006 and AC1009): a port of
//! `dwg/read-r12.js` (cc-dwg, Apache-2.0, CLEAN ROOM: the layout comes from the bytes of the files themselves, as the JS says).
//! Whatever this reader cannot place is counted in `report.unknown` / `report.notes`, never guessed.
//!
//! The shape of the result is the JS model's (see [`crate::model::new_model`]), as a [`crate::value::Obj`].
//!
//! Offsets are checked against the file before they are used (the cursor and `get`); the arithmetic below is on offsets of a file
//! that is smaller than 4 GiB and on the small counts the format stores, so the crate-wide arithmetic and cast lints are relaxed for
//! this module only.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::too_many_lines
)]

use crate::bits::Codepage;
use crate::messages::msg;
use crate::model::new_model;
use crate::obj;
use crate::util::handle_hex;
use crate::value::{Obj, V, p3};

/// The version strings the reader takes.
pub const R12_VERSIONS: [(&str, &str); 2] = [("AC1006", "R10"), ("AC1009", "R12")];

/// What `readR12` can throw: `Unsupported` is the JS `UnsupportedDwg` (the text is the reason itself); `Other` any other error.
#[derive(Debug, Clone, PartialEq)]
pub enum R12Error {
    Unsupported(String),
    Other(String),
}

impl R12Error {
    pub fn message(&self) -> &str {
        match self {
            R12Error::Unsupported(m) | R12Error::Other(m) => m,
        }
    }
}

/// A read past the end of a cursor (the JS `RangeError('past end')`).
#[derive(Debug, Clone, Copy)]
struct Past;
type Rd<T> = Result<T, Past>;

#[derive(Clone, Copy, Debug, Default)]
struct Pt {
    x: f64,
    y: f64,
    z: f64,
}
impl Pt {
    fn v(self) -> V {
        p3(self.x, self.y, self.z)
    }
}

/// A byte cursor.
struct Cur<'a> {
    b: &'a [u8],
    p: usize,
    end: usize,
    cp: Codepage,
}
impl<'a> Cur<'a> {
    fn new(b: &'a [u8], p: usize, end: usize, cp: Codepage) -> Cur<'a> {
        Cur { b, p, end: end.min(b.len()), cp }
    }
    fn take(&mut self, n: usize) -> Rd<&'a [u8]> {
        let to = self.p.checked_add(n).ok_or(Past)?;
        if to > self.end {
            return Err(Past);
        }
        let s = self.b.get(self.p..to).ok_or(Past)?;
        self.p = to;
        Ok(s)
    }
    fn arr<const N: usize>(&mut self) -> Rd<[u8; N]> {
        self.take(N)?.try_into().map_err(|_| Past)
    }
    fn u8(&mut self) -> Rd<u8> {
        Ok(self.arr::<1>()?[0])
    }
    fn u16(&mut self) -> Rd<u16> {
        Ok(u16::from_le_bytes(self.arr()?))
    }
    fn i16(&mut self) -> Rd<i16> {
        Ok(i16::from_le_bytes(self.arr()?))
    }
    fn u32(&mut self) -> Rd<u32> {
        Ok(u32::from_le_bytes(self.arr()?))
    }
    fn f64(&mut self) -> Rd<f64> {
        Ok(f64::from_le_bytes(self.arr()?))
    }
    fn pt2(&mut self) -> Rd<Pt> {
        let x = self.f64()?;
        let y = self.f64()?;
        Ok(Pt { x, y, z: 0.0 })
    }
    fn pt3(&mut self) -> Rd<Pt> {
        let x = self.f64()?;
        let y = self.f64()?;
        let z = self.f64()?;
        Ok(Pt { x, y, z })
    }
    /// A string stored as a short length and the characters.
    fn str(&mut self) -> Rd<String> {
        let n = usize::from(self.u16()?);
        let b = self.take(n)?;
        Ok(self.cp.decode(b))
    }
}

fn rd_u16(b: &[u8], at: usize) -> Rd<u16> {
    Ok(u16::from_le_bytes(b.get(at..at + 2).ok_or(Past)?.try_into().map_err(|_| Past)?))
}
fn rd_i16(b: &[u8], at: usize) -> Rd<i16> {
    Ok(i16::from_le_bytes(b.get(at..at + 2).ok_or(Past)?.try_into().map_err(|_| Past)?))
}
fn rd_u32(b: &[u8], at: usize) -> Rd<u32> {
    Ok(u32::from_le_bytes(b.get(at..at + 4).ok_or(Past)?.try_into().map_err(|_| Past)?))
}
fn rd_f64(b: &[u8], at: usize) -> Rd<f64> {
    Ok(f64::from_le_bytes(b.get(at..at + 8).ok_or(Past)?.try_into().map_err(|_| Past)?))
}
fn byte(b: &[u8], at: usize) -> u8 {
    b.get(at).copied().unwrap_or(0)
}

/// A fixed-width, NUL-padded name field.
fn name_field(b: &[u8], at: usize, n: usize, cp: &Codepage) -> String {
    let mut e = at;
    while e < at + n && byte(b, e) != 0 {
        e += 1;
    }
    cp.decode(b.get(at..e.min(b.len())).unwrap_or(&[]))
}

/// The anomalies, in the order they first happened (a JS object's key order).
#[derive(Default)]
struct Anomalies(Vec<(String, usize)>);
impl Anomalies {
    fn add(&mut self, k: &str) {
        match self.0.iter_mut().find(|(n, _)| n == k) {
            Some(e) => e.1 += 1,
            None => self.0.push((k.to_string(), 1)),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Tbl {
    size: usize,
    count: usize,
    addr: usize,
}

struct Ctx<'a> {
    b: &'a [u8],
    v9: bool,
    crc_len: usize,
    cp: Codepage,
    an: Anomalies,
    layer_names: Vec<String>,
    ltype_names: Vec<String>,
    style_names: Vec<String>,
    app_names: Vec<String>,
    next_handle: u64,
}
impl Ctx<'_> {
    fn new_handle(&mut self) -> String {
        let h = handle_hex(self.next_handle as f64);
        self.next_handle += 1;
        h
    }
}

fn pos(x: f64) -> V {
    V::Num(x)
}
fn flags_bits(flag: u8, bits: &[u8]) -> f64 {
    f64::from(bits.iter().filter(|b| flag & **b != 0).fold(0u8, |a, b| a | b))
}

/// `readR12(bytes, opts)`.
pub fn read_r12(bytes: &[u8]) -> Result<Obj, R12Error> {
    let t0 = crate::clock::Instant::now();
    let version: String = bytes.iter().take(6).map(|&b| char::from(b)).collect();
    if !R12_VERSIONS.iter().any(|(v, _)| *v == version) {
        return Err(R12Error::Unsupported(msg("ccdwg.open.version", &[("version", &version)])));
    }
    let mut model = new_model();
    model.set("version", version.clone());
    let cp = Codepage::new(30); // ANSI_1252
    let v9 = version == "AC1009";
    let mut cx = Ctx {
        b: bytes,
        v9,
        crc_len: if v9 { 2 } else { 0 },
        cp,
        an: Anomalies::default(),
        layer_names: Vec::new(),
        ltype_names: Vec::new(),
        style_names: Vec::new(),
        app_names: Vec::new(),
        next_handle: 1,
    };
    model.set("codepage", cp.name);
    if bytes.len() < 0x80 {
        return Err(R12Error::Unsupported(msg("ccdwg.open.too_short", &[("n", &bytes.len().to_string())])));
    }
    let past = |_: Past| R12Error::Other("Offset is outside the bounds of the DataView".to_string());
    let ent_start = rd_u32(bytes, 0x14).map_err(past)? as i64;
    let ent_end = rd_u32(bytes, 0x18).map_err(past)? as i64;
    let blk_start = rd_u32(bytes, 0x1C).map_err(past)? as i64;
    let blk_end_at = rd_u32(bytes, 0x24).map_err(past)? as i64;
    let blk_size = i64::from(rd_u32(bytes, 0x20).map_err(past)? & 0x3FFF_FFFF);
    let len = bytes.len() as i64;
    let no_end = blk_end_at == 0 && blk_start + blk_size <= len;
    let blk_end = if no_end { blk_start + blk_size } else { blk_end_at };
    if blk_end_at == 0 && !no_end {
        cx.an.add("no end of the block area");
    }
    if !(ent_start >= 0x5E && ent_start <= ent_end && ent_end <= len && blk_start >= ent_end && blk_end <= len) {
        return Err(R12Error::Other(msg("ccdwg.open.r12_header", &[])));
    }

    let tables = read_table_descriptors(&mut cx, blk_end, ent_start, ent_end, blk_start, blk_end_at);
    let tbl = |n: &str| tables.iter().find(|(k, _)| k == n).map(|(_, t)| *t);

    let mut t_linetypes: Vec<V> = Vec::new();
    let mut t_layers: Vec<V> = Vec::new();
    let mut t_styles: Vec<V> = Vec::new();
    let mut t_appids: Vec<V> = Vec::new();
    let mut t_ucs: Vec<V> = Vec::new();
    let mut t_views: Vec<V> = Vec::new();
    let mut t_vports: Vec<V> = Vec::new();
    let mut t_dimstyles: Vec<V> = Vec::new();

    // `each(t, fn)`: the records of a table (a table that runs past the file stops there)
    fn each(cx: &mut Ctx<'_>, q: Option<Tbl>, name: &str, mut f: impl FnMut(&mut Ctx<'_>, usize, usize) -> Rd<()>) -> Result<(), R12Error> {
        let Some(q) = q else { return Ok(()) };
        for i in 0..q.count {
            let at = q.addr + i * q.size;
            if at + q.size > cx.b.len() {
                cx.an.add(&format!("table {name} past end"));
                break;
            }
            f(cx, at, q.size).map_err(|_| R12Error::Other("past end".to_string()))?;
        }
        Ok(())
    }
    let o9 = if v9 { 2 } else { 0 };

    each(&mut cx, tbl("LTYPE"), "LTYPE", |cx, at, _| {
        let flag = byte(cx.b, at);
        let name = name_field(cx.b, at + 1, 32, &cx.cp);
        let desc = name_field(cx.b, at + 33 + o9, 48, &cx.cp);
        let mut c = Cur::new(cx.b, at + 81 + o9, at + 81 + o9 + 10 + 8 * 12, cx.cp);
        let align = c.u8()?;
        let n = c.u8()?;
        let total = c.f64()?;
        let mut elements = Vec::new();
        for _ in 0..usize::from(n).min(12) {
            elements.push(V::Obj(obj! { "length" => c.f64()? }));
        }
        cx.ltype_names.push(name.clone());
        let h = cx.new_handle();
        t_linetypes.push(V::Obj(obj! {
            "handle" => h, "name" => name, "flags" => f64::from(flag & 16), "description" => desc, "patternLength" => total,
            "alignment" => f64::from(align), "elements" => elements
        }));
        Ok(())
    })?;
    let mut lt_handle: Vec<(String, String)> = Vec::new();
    for l in &t_linetypes {
        if let V::Obj(o) = l {
            let (n, h) = (o.str("name").unwrap_or("").to_uppercase(), o.str("handle").unwrap_or("").to_string());
            match lt_handle.iter_mut().find(|(k, _)| *k == n) {
                Some(e) => e.1 = h,
                None => lt_handle.push((n, h)),
            }
        }
    }
    each(&mut cx, tbl("LAYER"), "LAYER", |cx, at, _| {
        let flag = byte(cx.b, at);
        let name = name_field(cx.b, at + 1, 32, &cx.cp);
        let color = rd_i16(cx.b, at + 33 + o9)?;
        let lt = usize::from(rd_u16(cx.b, at + 35 + o9)?);
        cx.layer_names.push(name.clone());
        let lt_name = cx.ltype_names.get(lt).cloned();
        let h = cx.new_handle();
        let ci = i32::from(color).abs();
        let mut o = obj! { "handle" => h, "name" => name, "flags" => flags_bits(flag, &[1, 4, 16, 64]) };
        o.set("color", obj! { "index" => if ci == 0 { 7.0 } else { f64::from(ci) } });
        if let Some(n) = lt_name.as_ref().filter(|n| !n.is_empty()) {
            o.set_opt("linetype", lt_handle.iter().find(|(k, _)| *k == n.to_uppercase()).map(|(_, h)| V::Str(h.clone())));
        }
        o.set_opt("linetypeName", lt_name.map(V::Str));
        o.set("lineweight", -3.0);
        o.set("plot", true);
        o.set("off", color < 0);
        o.set("frozen", flag & 1 != 0);
        o.set("locked", flag & 4 != 0);
        o.set("frozenInNewViewports", false);
        t_layers.push(V::Obj(o));
        Ok(())
    })?;
    each(&mut cx, tbl("STYLE"), "STYLE", |cx, at, size| {
        let flag = byte(cx.b, at);
        let name = name_field(cx.b, at + 1, 32, &cx.cp);
        let mut c = Cur::new(cx.b, at + 33 + o9, at + size, cx.cp);
        let height = c.f64()?;
        let width = c.f64()?;
        let oblique = c.f64()?;
        let generation = c.u8()?;
        let last = c.f64()?;
        let font = name_field(cx.b, c.p, 64, &cx.cp);
        let big = name_field(cx.b, c.p + 64, 64, &cx.cp);
        cx.style_names.push(name.clone());
        let h = cx.new_handle();
        t_styles.push(V::Obj(obj! {
            "handle" => h, "name" => name, "flags" => flags_bits(flag, &[1, 4, 16, 64]), "height" => height, "widthFactor" => width,
            "oblique" => oblique, "generation" => f64::from(generation), "lastHeight" => last, "font" => font, "bigFont" => big, "shapeFile" => flag & 1 != 0
        }));
        Ok(())
    })?;
    each(&mut cx, tbl("APPID"), "APPID", |cx, at, _| {
        let flag = byte(cx.b, at);
        let name = name_field(cx.b, at + 1, 32, &cx.cp);
        cx.app_names.push(name.clone());
        let h = cx.new_handle();
        t_appids.push(V::Obj(obj! { "handle" => h, "name" => name, "flags" => flags_bits(flag, &[16, 64]) }));
        Ok(())
    })?;
    each(&mut cx, tbl("UCS"), "UCS", |cx, at, size| {
        let name = name_field(cx.b, at + 1, 32, &cx.cp);
        let mut c = Cur::new(cx.b, at + 33 + o9, at + size, cx.cp);
        let origin = c.pt3()?;
        let xa = c.pt3()?;
        let ya = c.pt3()?;
        let h = cx.new_handle();
        t_ucs.push(V::Obj(obj! { "handle" => h, "name" => name, "flags" => f64::from(byte(cx.b, at) & 80), "origin" => origin.v(), "xAxis" => xa.v(), "yAxis" => ya.v() }));
        Ok(())
    })?;
    each(&mut cx, tbl("VIEW"), "VIEW", |cx, at, _| {
        let name = name_field(cx.b, at + 1, 32, &cx.cp);
        let h = cx.new_handle();
        t_views.push(V::Obj(obj! { "handle" => h, "name" => name, "flags" => f64::from(byte(cx.b, at) & 80) }));
        Ok(())
    })?;
    each(&mut cx, tbl("VPORT"), "VPORT", |cx, at, _| {
        let name = name_field(cx.b, at + 1, 32, &cx.cp);
        let h = cx.new_handle();
        t_vports.push(V::Obj(obj! { "handle" => h, "name" => name, "flags" => f64::from(byte(cx.b, at) & 80) }));
        Ok(())
    })?;
    each(&mut cx, tbl("DIMSTYLE"), "DIMSTYLE", |cx, at, _| {
        let name = name_field(cx.b, at + 1, 32, &cx.cp);
        let h = cx.new_handle();
        t_dimstyles.push(V::Obj(obj! { "handle" => h, "name" => name, "flags" => f64::from(byte(cx.b, at) & 80), "vars" => Obj::new() }));
        Ok(())
    })?;

    // ---- header variables
    let mut header = read_header(bytes, ent_start as usize).map_err(past)?;
    header.set("ACADVER", version.clone());
    header.set("DWGCODEPAGE", cp.name);
    model.set("header", header);

    // ---- block table
    struct TBlock {
        flag: u8,
        name_from_table: String,
    }
    let mut tblocks: Vec<TBlock> = Vec::new();
    each(&mut cx, tbl("BLOCK"), "BLOCK", |cx, at, _| {
        let flag = byte(cx.b, at);
        let _addr = rd_u32(cx.b, at + 33 + o9)? & 0x00FF_FFFF;
        tblocks.push(TBlock { flag, name_from_table: name_field(cx.b, at + 1, 32, &cx.cp) });
        Ok(())
    })?;

    // ---- entities
    let main = walk_entities(&mut cx, ent_start, ent_end);
    let blk = walk_entities(&mut cx, blk_start, if v9 && !no_end { blk_end - 0x20 } else { blk_start.max(blk_end) });
    let n_ents = main.len() + blk.len();
    let decoded = |cx: &mut Ctx<'_>, list: &[Frame]| -> Vec<Obj> {
        list.iter()
            .map(|r| match decode_record(cx, r) {
                Ok(e) => e,
                Err(_) => {
                    cx.an.add(&format!("record {} unreadable: past end", r.type_));
                    obj! { "typeNum" => f64::from(r.type_), "type" => "UNKNOWN", "at" => r.at as f64, "layerIdx" => 0.0 }
                }
            })
            .collect()
    };
    let main_e = decoded(&mut cx, &main);
    let blk_e = decoded(&mut cx, &blk);

    // ---- assemble
    let mut counts = Obj::new();
    let mut unknown = Obj::new();
    let mut handles: Vec<String> = Vec::new();
    let ms_h = cx.new_handle();
    let ps_h = cx.new_handle();
    let mut records: Vec<V> = Vec::new();
    let mk = |name: &str, record: &str, handle: String| -> Obj {
        obj! {
            "name" => name, "handle" => handle, "record" => record, "base" => p3(0.0, 0.0, 0.0), "flags" => 0.0, "xrefPath" => "",
            "description" => "", "entities" => Vec::<V>::new()
        }
    };
    let h = cx.new_handle();
    let ms = mk("*Model_Space", &ms_h, h);
    let h = cx.new_handle();
    let ps = mk("*Paper_Space", &ps_h, h);
    records.push(V::Obj(obj! { "handle" => ms_h.clone(), "name" => "*Model_Space", "flags" => 0.0 }));
    records.push(V::Obj(obj! { "handle" => ps_h.clone(), "name" => "*Paper_Space", "flags" => 0.0 }));

    let mut named: Vec<Obj> = Vec::new();
    let mut raws: Vec<Vec<Obj>> = Vec::new();
    let mut cur: Option<usize> = None;
    let mut bi: i64 = -1;
    for e in &blk_e {
        match e.str("type") {
            Some("BLOCK") => {
                bi += 1;
                let tb = usize::try_from(bi).ok().and_then(|i| tblocks.get(i));
                let e_name = e.str("name").unwrap_or("");
                let mut name =
                    if !e_name.is_empty() { e_name.to_string() } else { tb.map(|t| t.name_from_table.clone()).unwrap_or_default() };
                let nb = name.as_bytes();
                if nb.len() == 2 && nb.first() == Some(&b'*') && nb.get(1).is_some_and(u8::is_ascii_alphabetic) {
                    name = format!("{name}{bi}");
                }
                let rec = cx.new_handle();
                let h = cx.new_handle();
                let mut blk2 = mk(&name, &rec, h);
                let base = e.obj("base").ok_or_else(|| R12Error::Other("Cannot read properties of undefined (reading 'x')".into()))?;
                blk2.set("base", p3(base.num("x").unwrap_or(f64::NAN), base.num("y").unwrap_or(f64::NAN), 0.0));
                let tf = tb.map_or(0, |t| t.flag);
                let mut fl = flags_bits(tf, &[1, 2, 4]);
                if e_name.starts_with('*') {
                    fl = f64::from(fl as u8 | 1);
                }
                blk2.set("flags", fl);
                let base_v = blk2.get("base").cloned().unwrap_or_default();
                let mut r = obj! { "handle" => rec, "name" => name, "flags" => fl };
                r.set("base", base_v);
                records.push(V::Obj(r));
                named.push(blk2);
                raws.push(Vec::new());
                cur = Some(named.len() - 1);
            }
            Some("ENDBLK") => cur = None,
            _ => {
                if let Some(r) = cur.and_then(|i| raws.get_mut(i)) {
                    r.push(e.clone());
                }
            }
        }
    }
    // names of the blocks by index (the INSERTs refer to them by the table's order)
    let block_info: Vec<(String, String)> =
        named.iter().map(|b| (b.str("name").unwrap_or("").to_string(), b.str("record").unwrap_or("").to_string())).collect();

    let mut ms = ms;
    let mut ps = ps;
    {
        let mut b = Builder { cx: &mut cx, handles: &mut handles, counts: &mut counts, unknown: &mut unknown, block_info: &block_info };
        b.build(&main_e, &mut ms, Some(&mut ps), true)?;
        for (i, bk) in named.iter_mut().enumerate() {
            let raw = raws.get(i).cloned().unwrap_or_default();
            b.build(&raw, bk, None, false)?;
        }
    }
    let mut blocks: Vec<V> = vec![V::Obj(ms), V::Obj(ps)];
    blocks.extend(named.into_iter().map(V::Obj));
    model.set("blocks", blocks);

    let mut tables = obj! {
        "layers" => t_layers, "linetypes" => t_linetypes, "styles" => t_styles, "dimstyles" => t_dimstyles, "views" => t_views,
        "ucs" => t_ucs, "vports" => t_vports, "appids" => t_appids
    };
    tables.set("blockRecords", records);
    model.set("tables", tables);

    let mut notes: Vec<V> = Vec::new();
    for (k, n) in &cx.an.0 {
        notes.push(V::Str(msg("ccdwg.read.r12_anomaly", &[("n", &n.to_string()), ("what", k)])));
    }
    let mut an = Obj::new();
    for (k, n) in &cx.an.0 {
        an.set(k.clone(), *n);
    }
    let ms_elapsed = (t0.elapsed_secs_f64() * 1000.0).round();
    if let Some(rep) = model.obj_mut("report") {
        rep.set("counts", counts);
        rep.set("unknown", unknown);
        rep.set("notes", notes);
        rep.set("r12", obj! { "version" => version, "anomalies" => an, "entities" => n_ents });
        rep.set("ms", ms_elapsed);
        rep.set("objects", n_ents);
    }
    Ok(model)
}

/// A record frame: where, its type, flags and size.
#[derive(Clone, Copy, Debug)]
struct Frame {
    at: usize,
    type_: u8,
    flags: u8,
    size: usize,
}

const TABLE_IDS: [(u16, &str); 10] = [
    (1, "BLOCK"),
    (2, "LAYER"),
    (3, "STYLE"),
    (5, "LTYPE"),
    (6, "VIEW"),
    (7, "UCS"),
    (8, "VPORT"),
    (9, "APPID"),
    (10, "DIMSTYLE"),
    (11, "VX"),
];

/// `readTableDescriptors`: the table descriptors in the first header and in its copy at the end of the file.
fn read_table_descriptors(
    cx: &mut Ctx<'_>,
    blk_end: i64,
    ent_start: i64,
    ent_end: i64,
    blk_start: i64,
    blk_end_at: i64,
) -> Vec<(String, Tbl)> {
    let b = cx.b;
    let u16at = |p: usize| rd_u16(b, p).unwrap_or(0) as usize;
    let u32at = |p: usize| rd_u32(b, p).unwrap_or(0) as i64;
    let mut out: Vec<(String, Tbl)> = Vec::new();
    let put = |out: &mut Vec<(String, Tbl)>, n: &str, t: Tbl| match out.iter_mut().find(|(k, _)| k == n) {
        Some(e) => e.1 = t,
        None => out.push((n.to_string(), t)),
    };
    for (i, n) in ["BLOCK", "LAYER", "STYLE", "LTYPE", "VIEW"].iter().enumerate() {
        let p = 0x2C + i * 10;
        put(&mut out, n, Tbl { size: u16at(p), count: u16at(p + 2), addr: u32at(p + 6) as usize });
    }
    let mut q: i64 = -1;
    let mut p = blk_end.max(0) as usize;
    while p + 16 <= b.len() {
        if u32at(p) == ent_start
            && u32at(p + 4) == ent_end
            && u32at(p + 8) == blk_start
            && [blk_end_at, blk_end, blk_end + 0x20].contains(&u32at(p + 12))
        {
            q = p as i64;
            break;
        }
        p += 1;
    }
    if q >= 0 {
        let q = q as usize;
        let n = u16at(q + 26);
        let mut i = 0;
        while i < n && q + 28 + (i + 1) * 10 <= b.len() {
            let p = q + 28 + i * 10;
            let id = u16at(p) as u16;
            match TABLE_IDS.iter().find(|(k, _)| *k == id) {
                None => cx.an.add(&format!("table id {id}")),
                Some((_, name)) => put(&mut out, name, Tbl { size: u16at(p + 2), count: u16at(p + 4), addr: u32at(p + 6) as usize }),
            }
            i += 1;
        }
    } else if cx.v9 {
        cx.an.add("no table list at the end");
    }
    for n in ["UCS", "VPORT", "APPID", "DIMSTYLE", "VX"] {
        if !out.iter().any(|(k, _)| k == n) {
            out.push((n.to_string(), Tbl::default()));
        }
    }
    let len = b.len();
    for (n, t) in out.iter_mut() {
        if t.count != 0 && (t.addr < 0x5E || t.addr + t.size * t.count > len) {
            cx.an.add(&format!("table {n} outside the file"));
            t.count = 0;
        }
    }
    out
}

/// `readHeader`: the header variables at their fixed offsets.
fn read_header(b: &[u8], lim: usize) -> Rd<Obj> {
    let mut h = Obj::new();
    let pt3 = |at: usize| -> Rd<V> { Ok(p3(rd_f64(b, at)?, rd_f64(b, at + 8)?, rd_f64(b, at + 16)?)) };
    let pt2 = |at: usize| -> Rd<V> { Ok(V::Obj(obj! { "x" => rd_f64(b, at)?, "y" => rd_f64(b, at + 8)? })) };
    if lim >= 0xC8 {
        h.set("INSBASE", pt3(0x5E)?);
        h.set("EXTMIN", pt3(0x78)?);
        h.set("EXTMAX", pt3(0x90)?);
        h.set("LIMMIN", pt2(0xA8)?);
        h.set("LIMMAX", pt2(0xB8)?);
    }
    let set = |h: &mut Obj, name: &str, v: Option<f64>| {
        if let Some(v) = v.filter(|v| v.is_finite()) {
            h.set(name.to_string(), v);
        }
    };
    let i16v = |at: usize| -> Option<f64> { if at + 2 <= lim { rd_i16(b, at).ok().map(f64::from) } else { None } };
    let f64v = |at: usize| -> Option<f64> { if at + 8 <= lim { rd_f64(b, at).ok() } else { None } };
    let u8v = |at: usize| -> Option<f64> { if at < lim { b.get(at).map(|x| f64::from(*x)) } else { None } };
    for (n, at) in [
        ("ORTHOMODE", 0x128),
        ("REGENMODE", 0x12A),
        ("FILLMODE", 0x12C),
        ("QTEXTMODE", 0x12E),
        ("LUNITS", 0x164),
        ("LUPREC", 0x166),
        ("AUNITS", 0x18A),
        ("AUPREC", 0x18C),
        ("USERI1", 0x36F),
        ("USERI2", 0x371),
        ("SPLINESEGS", 0x3D5),
        ("MAXACTVP", 0x6A9),
    ] {
        set(&mut h, n, i16v(at));
    }
    for (n, at) in [
        ("LTSCALE", 0x132),
        ("TEXTSIZE", 0x13A),
        ("TRACEWID", 0x142),
        ("SKETCHINC", 0x17A),
        ("FILLETRAD", 0x182),
        ("DIMSCALE", 0x1A3),
        ("DIMASZ", 0x1AB),
        ("DIMEXO", 0x1B3),
        ("DIMDLI", 0x1BB),
        ("DIMEXE", 0x1C3),
        ("DIMTP", 0x1CB),
        ("DIMTM", 0x1D3),
        ("DIMTXT", 0x1DB),
        ("DIMCEN", 0x1E3),
        ("DIMTSZ", 0x1EB),
        ("DIMALTF", 0x3C5),
        ("USERR1", 0x379),
    ] {
        set(&mut h, n, f64v(at));
    }
    for (n, at) in [
        ("DIMTOL", 0x1F3),
        ("DIMLIM", 0x1F4),
        ("DIMTIH", 0x1F5),
        ("DIMTOH", 0x1F6),
        ("DIMSE1", 0x1F7),
        ("DIMSE2", 0x1F8),
        ("DIMTAD", 0x1F9),
    ] {
        set(&mut h, n, u8v(at));
    }
    Ok(h)
}

/// `walkEntities`: the records from `from` to `to`, in file order.
fn walk_entities(cx: &mut Ctx<'_>, from: i64, to: i64) -> Vec<Frame> {
    let b = cx.b;
    let mut list = Vec::new();
    let mut p = from;
    while p + 4 <= to {
        let pu = p as usize;
        let type_ = byte(b, pu);
        let flags = byte(b, pu + 1);
        let size = rd_u16(b, pu + 2).unwrap_or(0) as usize;
        if size < 8 || p + size as i64 > to || type_ == 0 {
            cx.an.add("record frame at the end of an area");
            break;
        }
        list.push(Frame { at: pu, type_, flags, size });
        p += size as i64;
    }
    if p != to {
        cx.an.add("area not walked to its end");
    }
    list
}

// ---------------------------------------------------------------------------------------------- EED
/// Extended entity data: [1][appid short] then items (type byte + value). → groups of (app, items).
fn read_eed(cx: &mut Ctx<'_>, c: &mut Cur<'_>, end: usize) -> Vec<(String, Vec<V>)> {
    let mut groups: Vec<(String, Vec<V>)> = Vec::new();
    let hex = |b: &[u8]| -> String { b.iter().map(|x| format!("{x:02x}")).collect() };
    let item = |code: f64, v: V| V::Arr(vec![V::Num(code), v]);
    let run = |cx: &mut Ctx<'_>, c: &mut Cur<'_>, groups: &mut Vec<(String, Vec<V>)>| -> Rd<()> {
        while c.p < end {
            let t = c.u8()?;
            if t == 1 {
                let idx = usize::from(c.u16()?);
                let app = cx.app_names.get(idx).cloned().unwrap_or_else(|| format!("APP{idx}"));
                groups.push((app, Vec::new()));
                continue;
            }
            let Some(g) = groups.last_mut() else {
                cx.an.add("eed before an application");
                break;
            };
            match t {
                0 => {
                    let n = usize::from(c.u8()?);
                    let s = cx.cp.decode(c.take(n)?);
                    g.1.push(item(1000.0, V::Str(s)));
                }
                2 => {
                    let v = c.u8()?;
                    g.1.push(item(1002.0, V::Str(if v != 0 { "}" } else { "{" }.to_string())));
                }
                3 => g.1.push(item(1003.0, V::Num(f64::from(c.u16()?)))),
                4 => {
                    let n = usize::from(c.u8()?);
                    g.1.push(item(1004.0, V::Str(hex(c.take(n)?))));
                }
                5 => g.1.push(item(1005.0, V::Str(hex(c.take(8)?)))),
                10..=13 => g.1.push(item(1000.0 + f64::from(t), c.pt3()?.v())),
                40..=42 => g.1.push(item(1000.0 + f64::from(t), V::Num(c.f64()?))),
                70 => g.1.push(item(1070.0, V::Num(f64::from(c.i16()?)))),
                71 => {
                    let v = c.u32()? as i32;
                    g.1.push(item(1071.0, V::Num(f64::from(v))));
                }
                _ => {
                    cx.an.add(&format!("eed item type {t}"));
                    break;
                }
            }
        }
        Ok(())
    };
    if run(cx, c, &mut groups).is_err() {
        cx.an.add("eed cut short");
    }
    groups
}

/// `eedToX`: groups → `{ app: [items] }` (items of one application joined).
fn eed_to_x(groups: Vec<(String, Vec<V>)>) -> Option<Obj> {
    if groups.is_empty() {
        return None;
    }
    let mut x = Obj::new();
    for (app, items) in groups {
        match x.get_mut(&app) {
            Some(V::Arr(a)) => a.extend(items),
            _ => x.set(app, items),
        }
    }
    Some(x)
}

/// `mview(items)`: the viewport's view, from its MVIEW extended data.
fn mview(items: &[V]) -> Obj {
    let pair = |g: &V| -> Option<(f64, V)> {
        match g {
            V::Arr(a) => Some((a.first()?.as_f64()?, a.get(1).cloned().unwrap_or(V::Null))),
            _ => None,
        }
    };
    let Some(k) = items.iter().position(|g| matches!(pair(g), Some((c, V::Str(ref s))) if c == 1000.0 && s == "MVIEW")) else {
        return Obj::new();
    };
    let v: Vec<Option<V>> = items.iter().skip(k + 3).map(|g| pair(g).map(|p| p.1)).collect();
    let at = |i: usize| -> Option<V> { v.get(i).cloned().flatten() };
    let pt = |i: usize| -> V {
        match at(i) {
            Some(p @ V::Obj(_)) => p,
            _ => p3(0.0, 0.0, 0.0),
        }
    };
    let xy = |a: usize, b: usize| -> V {
        let mut o = Obj::new();
        o.set_opt("x", at(a));
        o.set_opt("y", at(b));
        V::Obj(o)
    };
    let mut o = Obj::new();
    o.set("viewTarget", pt(0));
    o.set("viewDirection", pt(1));
    o.set_opt("twist", at(2));
    o.set_opt("viewHeight", at(3));
    o.set("viewCenter", xy(4, 5));
    o.set_opt("lensLength", at(6));
    o.set_opt("frontClip", at(7));
    o.set_opt("backClip", at(8));
    o.set_opt("viewMode", at(9));
    o.set_opt("circleZoom", at(10));
    o.set_opt("snapAngle", at(17));
    o.set("snapBase", xy(18, 19));
    o.set("snapSpacing", xy(20, 21));
    o.set("gridSpacing", xy(22, 23));
    o
}

// ---------------------------------------------------------------------------------------------- one record
const FLAT_IS_4: [u8; 3] = [1, 2, 22];
const B1_OTHER: [u8; 13] = [7, 15, 16, 4, 14, 19, 20, 23, 24, 22, 12, 13, 17];

fn set_pt(e: &mut Obj, k: &'static str, p: Pt) {
    e.set(k, p.v());
}

/// `decodeRecord`: one record into the entity fields (`typeNum`, `at`, `layerIdx`, `mode`, …).
fn decode_record(cx: &mut Ctx<'_>, r: &Frame) -> Rd<Obj> {
    let b = cx.b;
    let mut c = Cur::new(b, r.at + 4, (r.at + r.size).saturating_sub(cx.crc_len), cx.cp);
    let f = r.flags;
    let mut e = obj! { "typeNum" => f64::from(r.type_), "at" => r.at as f64 };
    e.set("layerIdx", f64::from(c.u16()?));
    let mode = c.u16()?;
    e.set("mode", f64::from(mode));
    let mut a_byte = 0u8;
    if f & 0x40 != 0 {
        a_byte = c.u8()?;
        if a_byte & 2 != 0 {
            let n = usize::from(c.u16()?);
            let mut ec = Cur::new(b, c.p, c.p + n, cx.cp);
            let eed = read_eed(cx, &mut ec, c.p + n);
            c.p += n;
            e.set_opt("xdata", eed_to_x(eed).map(V::Obj));
        }
    }
    if f & 1 != 0 {
        e.set("colorByte", f64::from(c.u8()?));
    }
    if f & 2 != 0 {
        e.set("ltypeIdx", if cx.v9 { f64::from(c.u16()?) } else { f64::from(c.u8()?) });
    }
    if f & 4 != 0 && !FLAT_IS_4.contains(&r.type_) {
        e.set("elevation", c.f64()?);
    }
    if f & 8 != 0 {
        e.set("thickness", c.f64()?);
    }
    if f & 0x10 != 0 {
        set_pt(&mut e, "extrusion", c.pt3()?);
    }
    if f & 0x20 != 0 {
        let n = c.u8()?;
        let mut h = 0.0f64;
        for _ in 0..n {
            h = h * 256.0 + f64::from(c.u8()?);
        }
        e.set("handleNum", h);
    }
    if a_byte & 4 != 0 {
        e.set("paper", true);
        e.set("paperShort", f64::from(c.u16()?));
    }
    if a_byte & !6 != 0 {
        cx.an.add(&format!("A bits {:x}", a_byte & !6));
    }
    if r.type_ == 12 && mode & 6 == 0 && cx.crc_len != 0 {
        c.end = (r.at + r.size).min(b.len());
    }
    decode_body(cx, r, &mut c, &mut e, f, mode);
    if c.p != c.end {
        let d = c.p as i64 - c.end as i64;
        cx.an.add(&format!("layout {}:{:x}:{:x} {}", r.type_, f, mode, d));
    }
    Ok(e)
}

fn decode_body(cx: &mut Ctx<'_>, r: &Frame, c: &mut Cur<'_>, e: &mut Obj, f: u8, b: u16) {
    let t = r.type_;
    let res = decode_body_inner(cx, c, e, t, f, b);
    if res.is_err() {
        cx.an.add(&format!("cut short {t}"));
        if e.str("type").is_none_or(str::is_empty) {
            e.set("type", "UNKNOWN");
        }
    }
}

fn decode_body_inner(cx: &mut Ctx<'_>, c: &mut Cur<'_>, e: &mut Obj, t: u8, f: u8, b: u16) -> Rd<()> {
    let ex = |c: &mut Cur<'_>, e: &mut Obj| -> Rd<()> {
        if b & 1 != 0 && !B1_OTHER.contains(&t) {
            set_pt(e, "extrusion", c.pt3()?);
        }
        Ok(())
    };
    match t {
        1 => {
            e.set("type", "LINE");
            if f & 4 != 0 {
                set_pt(e, "start", c.pt2()?);
                set_pt(e, "end", c.pt2()?);
            } else {
                set_pt(e, "start", c.pt3()?);
                set_pt(e, "end", c.pt3()?);
            }
            ex(c, e)?;
        }
        21 => {
            e.set("type", "LINE");
            set_pt(e, "start", c.pt3()?);
            set_pt(e, "end", c.pt3()?);
            ex(c, e)?;
        }
        2 => {
            e.set("type", "POINT");
            let p = if f & 4 != 0 { c.pt2()? } else { c.pt3()? };
            set_pt(e, "position", p);
            ex(c, e)?;
            if b & 2 != 0 {
                e.set("xAxisAngle", c.f64()?);
            }
        }
        3 => {
            e.set("type", "CIRCLE");
            set_pt(e, "center", c.pt2()?);
            e.set("radius", c.f64()?);
            ex(c, e)?;
        }
        8 => {
            e.set("type", "ARC");
            set_pt(e, "center", c.pt2()?);
            e.set("radius", c.f64()?);
            e.set("startAngle", c.f64()?);
            e.set("endAngle", c.f64()?);
            ex(c, e)?;
        }
        9 | 11 => {
            e.set("type", if t == 9 { "TRACE" } else { "SOLID" });
            let ps = [c.pt2()?, c.pt2()?, c.pt2()?, c.pt2()?];
            e.set("points", ps.iter().map(|p| p.v()).collect::<Vec<_>>());
            ex(c, e)?;
        }
        22 => {
            e.set("type", "3DFACE");
            let ps = if f & 4 != 0 { [c.pt2()?, c.pt2()?, c.pt2()?, c.pt2()?] } else { [c.pt3()?, c.pt3()?, c.pt3()?, c.pt3()?] };
            e.set("points", ps.iter().map(|p| p.v()).collect::<Vec<_>>());
            e.set("invisibleEdges", if b & 1 != 0 { f64::from(c.u16()?) } else { 0.0 });
        }
        7 | 15 | 16 => {
            e.set(
                "type",
                if t == 7 {
                    "TEXT"
                } else if t == 15 {
                    "ATTDEF"
                } else {
                    "ATTRIB"
                },
            );
            set_pt(e, "insert", c.pt2()?);
            e.set("height", c.f64()?);
            e.set("value", c.str()?);
            if t == 15 {
                e.set("prompt", c.str()?);
            }
            if t != 7 {
                e.set("tag", c.str()?);
            }
            if b & 1 != 0 {
                e.set("rotation", c.f64()?);
            }
            if b & 2 != 0 {
                e.set("widthFactor", c.f64()?);
            }
            if b & 4 != 0 {
                e.set("oblique", c.f64()?);
            }
            if b & 8 != 0 {
                e.set("styleIdx", f64::from(c.u8()?));
            }
            if b & 0x10 != 0 {
                e.set("generation", f64::from(c.u8()?));
            }
            if b & 0x80 != 0 {
                if t == 7 {
                    set_pt(e, "extrusion", c.pt3()?);
                } else {
                    e.set("attFlags", f64::from(c.u8()?));
                }
            }
            if b & 0x40 != 0 {
                // DXF 72 is 0 to 5. Real files also hold records with any other byte here and a meaningless point after it: both are
                // dropped, so the text stands at its insertion point.
                let just = c.u8()?;
                let align = c.pt2()?;
                if just <= 5 && align.x.abs() < 1e20 && align.y.abs() < 1e20 {
                    e.set("justByte", f64::from(just));
                    set_pt(e, "align", align);
                }
            }
            if b & 0x100 != 0 && t != 7 {
                set_pt(e, "extrusion", c.pt3()?);
            }
            ex(c, e)?;
        }
        4 => {
            e.set("type", "SHAPE");
            set_pt(e, "insert", c.pt2()?);
            e.set("size", c.f64()?);
            e.set("shapeNumber", f64::from(c.u16()?));
            if b & 1 != 0 {
                e.set("rotation", c.f64()?);
            }
            if b & 2 != 0 {
                e.set("widthFactor", c.f64()?);
            }
            if b & 4 != 0 {
                e.set("oblique", c.f64()?);
            }
            ex(c, e)?;
        }
        14 => {
            e.set("type", "INSERT");
            e.set("blockIdx", f64::from(c.u16()?));
            set_pt(e, "insert", c.pt2()?);
            if b & 1 != 0 {
                e.set("sx", c.f64()?);
            }
            if b & 2 != 0 {
                e.set("sy", c.f64()?);
            }
            if b & 4 != 0 {
                e.set("rotation", c.f64()?);
            }
            if b & 8 != 0 {
                e.set("sz", c.f64()?);
            }
            if b & 0x10 != 0 {
                e.set("cols", f64::from(c.u16()?));
            }
            if b & 0x20 != 0 {
                e.set("rows", f64::from(c.u16()?));
            }
            if b & 0x40 != 0 {
                e.set("colSpacing", c.f64()?);
            }
            if b & 0x80 != 0 {
                e.set("rowSpacing", c.f64()?);
            }
            if b & 0x100 != 0 {
                set_pt(e, "extrusion", c.pt3()?);
            }
        }
        12 => {
            e.set("type", "BLOCK");
            set_pt(e, "base", c.pt2()?);
            if b & 4 != 0 {
                e.set("name", c.str()?);
            }
            if b & 2 != 0 {
                e.set("xrefPath", c.str()?);
            }
        }
        13 => e.set("type", "ENDBLK"),
        17 => {
            e.set("type", "SEQEND");
            e.set("parent", f64::from(c.u32()?));
        }
        19 => {
            e.set("type", "POLYLINE");
            e.set("pflags", if b & 1 != 0 { f64::from(c.u8()?) } else { 0.0 });
            if b & 2 != 0 {
                e.set("startWidth", c.f64()?);
            }
            if b & 4 != 0 {
                e.set("endWidth", c.f64()?);
            }
            if b & 8 != 0 {
                set_pt(e, "elevPt", c.pt3()?);
            }
            if b & 0x10 != 0 {
                e.set("m", f64::from(c.u16()?));
            }
            if b & 0x20 != 0 {
                e.set("n", f64::from(c.u16()?));
            }
            if b & 0x40 != 0 {
                e.set("mDensity", f64::from(c.u16()?));
            }
            if b & 0x80 != 0 {
                e.set("nDensity", f64::from(c.u16()?));
            }
            if b & 0x100 != 0 {
                e.set("curveType", f64::from(c.u16()?));
            }
        }
        20 => {
            e.set("type", "VERTEX");
            if b & 0x4000 == 0 {
                set_pt(e, "p", c.pt2()?);
            }
            if b & 1 != 0 {
                e.set("startWidth", c.f64()?);
            }
            if b & 2 != 0 {
                e.set("endWidth", c.f64()?);
            }
            if b & 4 != 0 {
                e.set("bulge", c.f64()?);
            }
            if b & 8 != 0 {
                e.set("vflags", f64::from(c.u8()?));
            }
            if b & 0x10 != 0 {
                e.set("tangent", c.f64()?);
            }
            for bit in [0x20u16, 0x40, 0x80, 0x100] {
                if b & bit != 0 {
                    let v = V::Num(f64::from(c.i16()?));
                    match e.get_mut("faceIdx") {
                        Some(V::Arr(a)) => a.push(v),
                        _ => e.set("faceIdx", vec![v]),
                    }
                }
            }
            if b & 0x4000 != 0 {
                e.set("isFace", true);
            }
        }
        24 => {
            e.set("type", "VIEWPORT");
            set_pt(e, "center", c.pt3()?);
            e.set("width", c.f64()?);
            e.set("height", c.f64()?);
            e.set("id", f64::from(c.u16()?));
        }
        23 => {
            e.set("type", "DIMENSION");
            decode_dim(cx, c, e, b)?;
        }
        _ => {
            e.set("type", "UNKNOWN");
            cx.an.add(&format!("type {t}"));
        }
    }
    let z = e.num("elevation");
    if let (true, Some(mut p), Some(z)) = (e.str("type") == Some("VERTEX"), e.obj("p").cloned(), z) {
        p.set("z", z);
        e.set("p", p);
    }
    if let Some(z) = z.filter(|z| *z != 0.0 && !z.is_nan()) {
        for k in ["center", "insert", "align"] {
            if let Some(mut p) = e.obj(k).cloned() {
                p.set("z", z);
                e.set(k, p);
            }
        }
        if let Some(V::Arr(ps)) = e.get("points").cloned() {
            let moved: Vec<V> = ps
                .into_iter()
                .map(|p| match p {
                    V::Obj(mut o) => {
                        o.set("z", z);
                        V::Obj(o)
                    }
                    other => other,
                })
                .collect();
            e.set("points", moved);
        }
    }
    Ok(())
}

/// `decodeDim`: DIMENSION: block index, definition point, text middle, insertion point (R12), then by mode bit.
fn decode_dim(cx: &mut Ctx<'_>, c: &mut Cur<'_>, e: &mut Obj, b: u16) -> Rd<()> {
    e.set("blockIdx", f64::from(c.u16()?));
    set_pt(e, "defPoint", c.pt3()?);
    set_pt(e, "textMid", c.pt2()?);
    if cx.v9 {
        set_pt(e, "insertPt", c.pt2()?);
    }
    e.set("dimTypeByte", if b & 2 != 0 { f64::from(c.u8()?) } else { 0.0 });
    e.set("text", if b & 4 != 0 { c.str()? } else { String::new() });
    if b & 8 != 0 {
        set_pt(e, "xline1", c.pt3()?);
    }
    if b & 0x10 != 0 {
        set_pt(e, "xline2", c.pt3()?);
    }
    if b & 0x20 != 0 {
        set_pt(e, "center", c.pt3()?);
    }
    if b & 0x40 != 0 {
        set_pt(e, "arcPoint", c.pt2()?);
    }
    if b & 0x80 != 0 {
        e.set("leaderLen", c.f64()?);
    }
    if b & 0x100 != 0 {
        e.set("angle", c.f64()?);
    }
    if b & 0x200 != 0 {
        e.set("obliqueAngle", c.f64()?);
    }
    if b & 0x400 != 0 {
        e.set("textRotation", c.f64()?);
    }
    if b & !0x7FF != 0 {
        cx.an.add(&format!("dimension mode bits {:x}", b & !0x7FF));
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------------- the Model
struct Builder<'a, 'b> {
    cx: &'a mut Ctx<'b>,
    handles: &'a mut Vec<String>,
    counts: &'a mut Obj,
    unknown: &'a mut Obj,
    block_info: &'a [(String, String)],
}

fn undefined_x() -> R12Error {
    R12Error::Other("Cannot read properties of undefined (reading 'x')".to_string())
}

impl Builder<'_, '_> {
    fn layer_of(&self, i: usize) -> String {
        self.cx.layer_names.get(i).cloned().unwrap_or_else(|| "0".to_string())
    }
    fn lt_of(&self, e: &Obj) -> String {
        match e.num("ltypeIdx") {
            None => "ByLayer".to_string(),
            Some(i) if i == 32766.0 || i == 255.0 => "ByBlock".to_string(),
            Some(i) => self.cx.ltype_names.get(i as usize).cloned().unwrap_or_else(|| "ByLayer".to_string()),
        }
    }
    fn handle_of(&mut self, e: &Obj) -> String {
        let n = e.num("handleNum").unwrap_or(0.0);
        let mut h;
        if n != 0.0 && !n.is_nan() {
            h = handle_hex(n);
            if self.handles.contains(&h) {
                h = self.cx.new_handle();
            }
        } else {
            h = self.cx.new_handle();
        }
        self.handles.push(h.clone());
        h
    }
    /// `common(e, owner)`.
    fn common(&mut self, e: &Obj, owner: &str) -> Obj {
        let handle = self.handle_of(e);
        let layer = self.layer_of(e.num("layerIdx").unwrap_or(0.0) as usize);
        let linetype = self.lt_of(e);
        let color = e.num("colorByte").unwrap_or(256.0);
        let mut o = obj! {
            "handle" => handle, "type" => e.str("type").unwrap_or("").to_string(), "owner" => owner, "layer" => layer, "linetype" => linetype,
            "color" => obj! { "index" => color }, "lineweight" => -1.0, "ltscale" => 1.0, "invisible" => false
        };
        o.set_opt("xdata", e.get("xdata").cloned());
        o
    }

    fn build(&mut self, list: &[Obj], owner: &mut Obj, mut paper: Option<&mut Obj>, is_main: bool) -> Result<(), R12Error> {
        let ty_at = |j: usize| list.get(j).and_then(|x| x.str("type"));
        let mut i = 0;
        while let Some(e) = list.get(i) {
            let e_paper = e.truthy("paper");
            let to_paper = paper.is_some() && e_paper;
            let record =
                if to_paper { paper.as_ref().and_then(|p| p.str("record")).unwrap_or("") } else { owner.str("record").unwrap_or("") }
                    .to_string();
            let mut o = self.common(e, &record);
            let ty = e.str("type").unwrap_or("");
            if ty == "SEQEND" || ty == "VERTEX" {
                self.cx.an.add(&format!("stray {ty}"));
                i += 1;
                continue;
            }
            if ty == "POLYLINE" {
                let mut verts: Vec<&Obj> = Vec::new();
                let mut j = i + 1;
                while let (Some(x), Some("VERTEX")) = (list.get(j), ty_at(j)) {
                    verts.push(x);
                    j += 1;
                }
                if ty_at(j) == Some("SEQEND") {
                    j += 1;
                } else {
                    self.cx.an.add("polyline without seqend");
                }
                i = j - 1;
                polyline(&mut o, e, &verts);
            } else if ty == "INSERT" && e.has("insert") {
                let mut atts: Vec<&Obj> = Vec::new();
                let mut j = i + 1;
                while let (Some(x), Some("ATTRIB")) = (list.get(j), ty_at(j)) {
                    atts.push(x);
                    j += 1;
                }
                if !atts.is_empty() && ty_at(j) == Some("SEQEND") {
                    j += 1;
                }
                i = j - 1;
                self.insert_fields(&mut o, e, &atts, &record)?;
            } else {
                self.fields(&mut o, e)?;
            }
            if let Some(bi) = o.remove("_blockIdx").and_then(|v| v.as_f64()) {
                let info = self.block_info.get(bi as usize);
                o.set("block", info.map_or("", |x| x.0.as_str()).to_string());
                o.set("blockRecord", info.map_or("", |x| x.1.as_str()).to_string());
            }
            if e.str("type") == Some("UNKNOWN") {
                let k = (e.num("typeNum").unwrap_or(0.0) as i64).to_string();
                let n = self.unknown.num(&k).unwrap_or(0.0) + 1.0;
                self.unknown.set(k, n);
            }
            let key = o.str("type").unwrap_or("").to_string();
            let n = self.counts.num(&key).unwrap_or(0.0) + 1.0;
            self.counts.set(key, n);
            if to_paper {
                o.set("space", "paper");
            } else if is_main {
                o.set("space", "model");
            }
            let target: &mut Obj = if to_paper { paper.as_deref_mut().unwrap_or(owner) } else { owner };
            if let Some(V::Arr(ents)) = target.get_mut("entities") {
                ents.push(V::Obj(o));
            }
            i += 1;
        }
        Ok(())
    }

    fn insert_fields(&mut self, o: &mut Obj, e: &Obj, atts: &[&Obj], target_record: &str) -> Result<(), R12Error> {
        let info = e.num("blockIdx").and_then(|i| self.block_info.get(i as usize));
        o.set("block", info.map_or("", |x| x.0.as_str()).to_string());
        o.set("blockRecord", info.map_or("", |x| x.1.as_str()).to_string());
        let ins = e.obj("insert").ok_or_else(undefined_x)?;
        o.set("insert", p3(ins.num("x").unwrap_or(f64::NAN), ins.num("y").unwrap_or(f64::NAN), 0.0));
        let sx = e.num("sx").unwrap_or(1.0);
        o.set("scale", p3(sx, e.num("sy").unwrap_or(1.0), e.num("sz").unwrap_or(1.0)));
        o.set("rotation", e.num("rotation").unwrap_or(0.0));
        let (cols, rows) = (e.num("cols"), e.num("rows"));
        if cols.is_some_and(|x| x != 0.0) || rows.is_some_and(|x| x != 0.0) {
            o.set("type", "MINSERT");
            o.set("cols", cols.filter(|x| *x != 0.0).unwrap_or(1.0));
            o.set("rows", rows.filter(|x| *x != 0.0).unwrap_or(1.0));
            o.set("colSpacing", e.num("colSpacing").filter(|x| *x != 0.0).unwrap_or(0.0));
            o.set("rowSpacing", e.num("rowSpacing").filter(|x| *x != 0.0).unwrap_or(0.0));
        }
        let mut list = Vec::new();
        for a in atts {
            let mut x = self.common(a, target_record);
            self.fields(&mut x, a)?;
            list.push(V::Obj(x));
        }
        o.set("attribs", list);
        Ok(())
    }

    /// `fields(ctx, o, e)`.
    fn fields(&mut self, o: &mut Obj, e: &Obj) -> Result<(), R12Error> {
        for k in [
            "start",
            "end",
            "position",
            "center",
            "radius",
            "startAngle",
            "endAngle",
            "points",
            "insert",
            "height",
            "value",
            "tag",
            "prompt",
            "thickness",
            "extrusion",
            "invisibleEdges",
            "size",
            "shapeNumber",
            "width",
            "widthFactor",
            "oblique",
            "rotation",
            "align",
        ] {
            if let Some(v) = e.get(k) {
                o.set(k, v.clone());
            }
        }
        let ty = o.str("type").unwrap_or("").to_string();
        if ty == "TEXT" || ty == "ATTRIB" || ty == "ATTDEF" {
            let si = e.num("styleIdx").unwrap_or(0.0) as usize;
            o.set("style", self.cx.style_names.get(si).cloned().unwrap_or_else(|| "STANDARD".to_string()));
            if !o.has("rotation") {
                o.set("rotation", 0.0);
            }
            if !o.has("widthFactor") {
                o.set("widthFactor", 1.0);
            }
            if !o.has("oblique") {
                o.set("oblique", 0.0);
            }
            o.set("generation", e.num("generation").unwrap_or(0.0));
            o.set("hAlign", 0.0);
            o.set("vAlign", 0.0);
            if let Some(j) = e.num("justByte") {
                o.set("hAlign", j);
                o.set("vAlign", 0.0);
            }
            if let Some(a) = e.num("attFlags") {
                o.set("flags", a);
            }
        }
        if ty == "SHAPE" {
            o.set_opt("style", self.cx.style_names.first().cloned().map(V::Str));
        }
        if ty == "VIEWPORT" {
            o.set_opt("center", e.get("center").cloned());
            o.set_opt("width", e.get("width").cloned());
            o.set_opt("height", e.get("height").cloned());
            if let Some(V::Arr(items)) = e.obj("xdata").and_then(|x| x.get("ACAD")) {
                o.assign(mview(items));
            }
        }
        if ty == "DIMENSION" {
            let dtb = e.num("dimTypeByte").unwrap_or(0.0) as u32;
            let base = dtb & 7;
            let names = [
                "DIMENSION_LINEAR",
                "DIMENSION_ALIGNED",
                "DIMENSION_ANG2LN",
                "DIMENSION_DIAMETER",
                "DIMENSION_RADIUS",
                "DIMENSION_ANG3PT",
                "DIMENSION_ORDINATE",
            ];
            o.set("type", names.get(base as usize).copied().unwrap_or("DIMENSION_LINEAR"));
            o.set("dimType", f64::from(base));
            o.set("flags", f64::from(dtb | 32));
            o.set_opt("defPoint", e.get("defPoint").cloned());
            let tm = e.obj("textMid").ok_or_else(undefined_x)?;
            o.set("textMid", p3(tm.num("x").unwrap_or(f64::NAN), tm.num("y").unwrap_or(f64::NAN), 0.0));
            if let Some(ip) = e.obj("insertPt") {
                o.set("insert", p3(ip.num("x").unwrap_or(f64::NAN), ip.num("y").unwrap_or(f64::NAN), 0.0));
            }
            for k in ["xline1", "xline2", "center", "arcPoint", "leaderLen", "angle", "obliqueAngle", "textRotation"] {
                if let Some(v) = e.get(k) {
                    o.set(k, v.clone());
                }
            }
            o.set_opt("text", e.get("text").cloned());
            o.set("style", "Standard");
            o.set_opt("_blockIdx", e.get("blockIdx").cloned());
        }
        Ok(())
    }
}

/// `polyline(ctx, o, e, verts)`.
fn polyline(o: &mut Obj, e: &Obj, verts: &[&Obj]) {
    let pf = e.num("pflags").unwrap_or(0.0) as u32;
    o.set("flags", f64::from(pf));
    o.set("closed", pf & 1 != 0);
    let elev = e.obj("elevPt").and_then(|p| p.num("z")).unwrap_or(0.0);
    o.set("elevation", elev);
    if e.has("m") {
        o.set_opt("m", e.get("m").cloned());
        o.set_opt("n", e.get("n").cloned());
        o.set_opt("mDensity", e.get("mDensity").cloned());
        o.set_opt("nDensity", e.get("nDensity").cloned());
    }
    let ty = if pf & 64 != 0 {
        "POLYLINE_PFACE"
    } else if pf & 16 != 0 {
        "POLYLINE_MESH"
    } else if pf & 8 != 0 {
        "POLYLINE_3D"
    } else {
        "POLYLINE_2D"
    };
    o.set("type", ty);
    o.set("startWidth", e.num("startWidth").unwrap_or(0.0));
    o.set("endWidth", e.num("endWidth").unwrap_or(0.0));
    o.set("curveType", e.num("curveType").unwrap_or(0.0));
    if ty == "POLYLINE_PFACE" {
        o.set("numVertices", e.num("m").unwrap_or(0.0));
        o.set("numFaces", e.num("n").unwrap_or(0.0));
        let faces: Vec<V> = verts
            .iter()
            .filter(|v| v.truthy("isFace"))
            .map(|v| {
                let mut f: Vec<V> = v.arr("faceIdx").map(|a| a.iter().take(4).cloned().collect()).unwrap_or_default();
                while f.len() < 4 {
                    f.push(V::Num(0.0));
                }
                V::Arr(f)
            })
            .collect();
        o.set("faces", faces);
    }
    let vs: Vec<V> = verts
        .iter()
        .filter_map(|v| {
            let p = v.obj("p")?;
            let z = match v.num("elevation") {
                Some(z) => z,
                None if ty == "POLYLINE_2D" => elev,
                None => 0.0,
            };
            Some(V::Obj(obj! {
                "x" => p.num("x").unwrap_or(f64::NAN), "y" => p.num("y").unwrap_or(f64::NAN), "z" => z,
                "flags" => v.num("vflags").unwrap_or(0.0), "startWidth" => v.num("startWidth").unwrap_or(0.0),
                "endWidth" => v.num("endWidth").unwrap_or(0.0), "bulge" => v.num("bulge").unwrap_or(0.0), "tangent" => v.num("tangent").unwrap_or(0.0)
            }))
        })
        .collect();
    o.set("vertices", vs);
}

#[allow(dead_code)]
fn unused(_: V) -> V {
    pos(0.0)
}
