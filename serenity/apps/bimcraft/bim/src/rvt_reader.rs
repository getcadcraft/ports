//! rvt-reader.js (BimCraft's and TakeoffCraft's identical 0.17.0 copies): what can honestly be read from a Revit file (.rvt, .rfa, .rte, .rft)
//! without Autodesk software. The file is an OLE compound file ([MS-CFB], an open specification); its model data is an undocumented,
//! compressed format that is not touched. Read: BasicFileInfo (UTF-16 "Key: value" lines), ProjectInformation (a one-entry zip of Atom
//! XML), PartAtom (Atom XML of a family), TransmissionData (UTF-16 XML list of external references) and RevitPreview4.0 (a PNG after a
//! small header).
//!
//! The JS reads byte ranges of a File / Blob asynchronously; here the source is the bytes themselves (the JS's Uint8Array form) and
//! every read is counted exactly as the JS counts it (`bytesRead`). The words (`t(key, fills)`) come from `words`: the oracle pins the
//! JS run under node without a catalog, where `t` answers the key itself (see [`key_words`]).
//!
//! One deliberate difference: a numeric entity above U+10FFFF raises the JS's RangeError; one that is a lone surrogate is kept by JS
//! as a lone surrogate and becomes U+FFFD here (a Rust `String` cannot hold it).

use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use fancy_regex::Regex as FRegex;
use regex::Regex;
use serde_json::{Map, Value as J, json};

use crate::js::{locale_cmp, to_fixed};

/// `t(key, fills)`.
pub type Words<'a> = &'a dyn Fn(&str, &[(&str, &str)]) -> String;

/// The words of a node run without a catalog: the key itself.
pub fn key_words(key: &str, _fills: &[(&str, &str)]) -> String {
    key.to_string()
}

const OLE_MAGIC: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
const ENDOFCHAIN: f64 = 4294967294.0;
const FREESECT: f64 = 4294967295.0;
const MAXREGSECT: f64 = 4294967290.0;
const NOSTREAM: f64 = 4294967295.0;

/// An error as the JS throws it: the message, and `code` / `expectedAtLeast` / `sizeText` / `needText` / `unreadable` where it sets them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RvtError {
    pub message: String,
    pub code: Option<String>,
    pub expected_at_least: Option<f64>,
    pub size_text: Option<String>,
    pub need_text: Option<String>,
    pub unreadable: bool,
}
impl RvtError {
    fn msg(m: impl Into<String>) -> RvtError {
        RvtError { message: m.into(), ..RvtError::default() }
    }
}
type R<T> = Result<T, RvtError>;

fn outside() -> RvtError {
    RvtError::msg("Offset is outside the bounds of the DataView")
}

/// `isOleFile(bytes)`.
pub fn is_ole_file(bytes: &[u8]) -> bool {
    bytes.len() >= 8 && OLE_MAGIC.iter().enumerate().all(|(i, b)| bytes.get(i) == Some(b))
}

/// The byte source with the JS's `read(offset, n)` and its running count.
struct Src<'a> {
    data: &'a [u8],
    read_total: Cell<usize>,
}
impl<'a> Src<'a> {
    fn size(&self) -> f64 {
        self.data.len() as f64
    }
    /// `src.read(o, n)`: `subarray(o, min(o + n, length))`, counted.
    fn read(&self, o: f64, n: f64) -> &'a [u8] {
        let len = self.data.len() as f64;
        let a = o.clamp(0.0, len) as usize;
        let b = (o + n).min(len).clamp(0.0, len) as usize;
        let s = self.data.get(a..b.max(a)).unwrap_or(&[]);
        self.read_total.set(self.read_total.get() + s.len());
        s
    }
}

/// A DataView over the first bytes.
struct Dv<'a>(&'a [u8]);
impl Dv<'_> {
    fn u16(&self, o: usize) -> R<u16> {
        Ok(u16::from_le_bytes(self.0.get(o..o + 2).ok_or_else(outside)?.try_into().map_err(|_| outside())?))
    }
    fn u32(&self, o: usize) -> R<u32> {
        Ok(u32::from_le_bytes(self.0.get(o..o + 4).ok_or_else(outside)?.try_into().map_err(|_| outside())?))
    }
    fn u32be(&self, o: usize) -> R<u32> {
        Ok(u32::from_be_bytes(self.0.get(o..o + 4).ok_or_else(outside)?.try_into().map_err(|_| outside())?))
    }
}

/// `new TextDecoder('utf-16le').decode(bytes)`: a leading byte order mark is dropped, an odd last byte becomes U+FFFD.
fn utf16le(b: &[u8]) -> String {
    let mut units: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    if units.first() == Some(&0xFEFF) {
        units.remove(0);
    }
    let mut s = String::from_utf16_lossy(&units);
    if b.len() % 2 == 1 {
        s.push('\u{FFFD}');
    }
    s
}

/// `new TextDecoder('utf-8').decode(bytes)`: a leading byte order mark is dropped.
fn utf8(b: &[u8]) -> String {
    let b = b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b);
    String::from_utf8_lossy(b).into_owned()
}

fn is_js_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{B}' | '\u{C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}' | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}' | '\u{FEFF}'
    )
}
fn js_trim(s: &str) -> &str {
    s.trim_matches(is_js_space)
}

/// `utf16(bytes, offset)`.
fn utf16_at(bytes: &[u8], offset: usize) -> String {
    let len = bytes.len().saturating_sub(offset) & !1usize;
    utf16le(bytes.get(offset..offset + len).unwrap_or(&[]))
}

/// `utf16Find(bytes, needle)`: decode at whichever alignment contains `needle`; `None` when neither does.
pub fn utf16_find(bytes: &[u8], needle: &str) -> Option<String> {
    for off in [0, 1] {
        let t = utf16_at(bytes, off);
        if let Some(i) = t.find(needle) {
            return t.get(i..).map(str::to_string);
        }
    }
    None
}

fn mb(n: f64) -> String {
    format!("{} MB", to_fixed(n / 1048576.0, 1))
}

// ---------------------------------------------------------------------------------------------- the compound file
/// One directory entry of the full reader.
#[derive(Clone, Debug, Default)]
struct Entry {
    /// 0 = unused (`{ type: 0 }`).
    ty: u8,
    name: String,
    start: f64,
    size: f64,
}

/// What `openCompoundFile` hands back.
pub struct Cfb<'a> {
    src: &'a Src<'a>,
    entries: Vec<Entry>,
    ss: usize,
    mini_size: usize,
    fat: Vec<u32>,
    cutoff: f64,
    first_mini_fat: f64,
    n_mini_fat: f64,
    max_sectors: f64,
    root_start: f64,
    root_type: u8,
    mini_state: Option<(Vec<u32>, Vec<f64>)>,
}

fn chain(start: f64, table: &[u32], limit: f64) -> R<Vec<f64>> {
    let mut out: Vec<f64> = Vec::new();
    let mut s = start;
    while s != ENDOFCHAIN && s != FREESECT {
        if s >= table.len() as f64 || out.len() as f64 > limit {
            return Err(RvtError::msg("rvt.err.broken_chain_PLACEHOLDER"));
        }
        out.push(s);
        s = f64::from(table[s as usize]);
    }
    Ok(out)
}

impl Cfb<'_> {
    fn offset_of(&self, sec: f64) -> f64 {
        (sec + 1.0) * self.ss as f64
    }
    /// `readSectors(list)`: whole sectors in order, one read per run of neighbouring sectors.
    fn read_sectors(&self, list: &[f64]) -> Vec<u8> {
        let ss = self.ss;
        let mut out = vec![0u8; list.len() * ss];
        let mut i = 0;
        while i < list.len() {
            let mut j = i + 1;
            while j < list.len() && list[j] == list[j - 1] + 1.0 {
                j += 1;
            }
            let b = self.src.read(self.offset_of(list[i]), ((j - i) * ss) as f64);
            let n = b.len().min(out.len() - i * ss);
            out[i * ss..i * ss + n].copy_from_slice(&b[..n]);
            i = j;
        }
        out
    }
    fn chain(&self, start: f64, table: &[u32], limit: f64) -> R<Vec<f64>> {
        chain(start, table, limit).map_err(|_| RvtError::msg("Broken sector chain in the compound file."))
    }
    fn read_chain(&self, start: f64, size: f64) -> R<Vec<u8>> {
        let mut sectors = self.chain(start, &self.fat, self.max_sectors)?;
        sectors.truncate((size / self.ss as f64).ceil() as usize);
        let mut b = self.read_sectors(&sectors);
        b.truncate(size as usize);
        Ok(b)
    }
    /// `cfb.stream(name)`: the bytes of a stream by name, `None` when it is not there (or empty).
    pub fn stream(&mut self, name: &str) -> R<Option<Vec<u8>>> {
        let Some(d) = self.entries.iter().find(|e| e.ty == 2 && e.name == name).cloned() else { return Ok(None) };
        if d.size == 0.0 {
            return Ok(None);
        }
        if d.size >= self.cutoff {
            return Ok(Some(self.read_chain(d.start, d.size)?));
        }
        if self.mini_state.is_none() {
            let n = self.n_mini_fat;
            let mini_fat: Vec<u32> = if n != 0.0 {
                // `new Uint32Array((await readChain(firstMiniFat, n * ss)).buffer.slice(0))`: the whole buffer of the sectors read
                let mut sectors = self.chain(self.first_mini_fat, &self.fat, self.max_sectors)?;
                sectors.truncate(((n * self.ss as f64) / self.ss as f64).ceil() as usize);
                let b = self.read_sectors(&sectors);
                b.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
            } else {
                Vec::new()
            };
            let root_chain = if self.root_type == 5 { self.chain(self.root_start, &self.fat, self.max_sectors)? } else { Vec::new() };
            self.mini_state = Some((mini_fat, root_chain));
        }
        let (mini_fat, root_chain) = self.mini_state.clone().unwrap_or_default();
        let per_sector = (self.ss / self.mini_size) as f64;
        let mut minis = self.chain(d.start, &mini_fat, root_chain.len() as f64 * per_sector + 1.0)?;
        minis.truncate((d.size / self.mini_size as f64).ceil() as usize);
        let root_of = |m: f64| -> Option<f64> { root_chain.get((m / per_sector).floor() as usize).copied() };
        let mut need: Vec<f64> = Vec::new();
        for m in &minis {
            match root_of(*m) {
                None => {
                    need.push(f64::NAN);
                }
                Some(s) => {
                    if !need.contains(&s) {
                        need.push(s);
                    }
                }
            }
        }
        if need.iter().any(|s| s.is_nan()) {
            return Err(RvtError::msg("Broken mini stream in the compound file."));
        }
        let got = self.read_sectors(&need);
        let mut out = vec![0u8; d.size as usize];
        let mut w = 0usize;
        for m in &minis {
            let sec = root_of(*m).unwrap_or(0.0);
            let idx = need.iter().position(|s| *s == sec).unwrap_or(0);
            let base = idx * self.ss + ((*m % per_sector) as usize) * self.mini_size;
            let n = self.mini_size.min(out.len() - w);
            let piece = got.get(base..(base + n).min(got.len())).unwrap_or(&[]);
            out[w..w + piece.len()].copy_from_slice(piece);
            w += n;
        }
        Ok(Some(out))
    }
    /// The number of streams in the directory.
    pub fn stream_count(&self) -> usize {
        self.entries.iter().filter(|e| e.ty == 2).count()
    }
}

fn truncated_error(src_size: f64, ss: f64, sector: f64) -> RvtError {
    let need = (sector + 1.0) * ss + ss;
    RvtError {
        message: format!(
            "This file is incomplete: it is {}, but its own index points to data at least {} in. It was probably cut off while being copied, uploaded or synced (a cloud-drive \"online-only\" file does this too). Copy the original again and reopen it.",
            mb(src_size),
            mb(need)
        ),
        code: Some("truncated".into()),
        expected_at_least: Some(need),
        size_text: Some(mb(src_size)),
        need_text: Some(mb(need)),
        unreadable: false,
    }
}

/// `openCompoundFile(src, head, { headerOnly })`.
fn open_compound_file<'a>(src: &'a Src<'a>, head: &[u8], header_only: bool) -> R<Cfb<'a>> {
    let hv = Dv(head);
    let u32h = |o: usize| -> R<f64> { Ok(f64::from(hv.u32(o)?)) };
    let sector_shift = hv.u16(0x1e)?;
    let mini_shift = hv.u16(0x20)?;
    if sector_shift != 9 && sector_shift != 12 {
        return Err(RvtError::msg("Unsupported compound file sector size."));
    }
    let ss = 1usize << sector_shift;
    let mini_size = 1usize << mini_shift;
    let size = src.size();
    let max_sectors = (size / ss as f64).ceil() + 1.0;
    let offset_of = |sec: f64| (sec + 1.0) * ss as f64;
    let fits = |sec: f64| offset_of(sec) + ss as f64 <= size;
    let truncated = |sector: f64| truncated_error(size, ss as f64, sector);

    let mut fat_sectors: Vec<f64> = Vec::new();
    for i in 0..109 {
        let s = u32h(0x4c + i * 4)?;
        if s == FREESECT || s == ENDOFCHAIN {
            break;
        }
        fat_sectors.push(s);
    }
    let first_mini_fat = u32h(0x3c)?;
    let mut header_index = fat_sectors.clone();
    header_index.push(u32h(0x30)?);
    if u32h(0x40)? != 0.0 && first_mini_fat != ENDOFCHAIN {
        header_index.push(first_mini_fat);
    }
    let furthest = header_index.iter().fold(f64::NEG_INFINITY, |m, x| m.max(*x));
    if !fits(furthest) {
        return Err(truncated(furthest));
    }
    let mut dif = u32h(0x44)?;
    let mut guard = 0.0;
    while dif != ENDOFCHAIN && dif != FREESECT && guard < max_sectors {
        if !fits(dif) {
            return Err(truncated(dif));
        }
        let b = src.read(offset_of(dif), ss as f64);
        let dv = Dv(b);
        for i in 0..(ss / 4 - 1) {
            let s = f64::from(dv.u32(i * 4)?);
            if s == FREESECT || s == ENDOFCHAIN {
                continue;
            }
            if !fits(s) {
                return Err(truncated(s));
            }
            fat_sectors.push(s);
        }
        dif = f64::from(dv.u32(ss - 4)?);
        guard += 1.0;
    }
    let mut cfb = Cfb {
        src,
        entries: Vec::new(),
        ss,
        mini_size,
        fat: Vec::new(),
        cutoff: 0.0,
        first_mini_fat,
        n_mini_fat: 0.0,
        max_sectors,
        root_start: 0.0,
        root_type: 0,
        mini_state: None,
    };
    if header_only {
        return Ok(cfb);
    }
    let fat_bytes = cfb.read_sectors(&fat_sectors);
    cfb.fat = fat_bytes.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    // The index can fit while the data does not (cut off after the FAT)
    for s in (0..cfb.fat.len()).rev() {
        if f64::from(cfb.fat[s]) == FREESECT {
            continue;
        }
        if !fits(s as f64) {
            return Err(truncated(s as f64));
        }
        break;
    }
    // Directory: 128-byte entries along the directory chain.
    let dir_chain = cfb.chain(u32h(0x30)?, &cfb.fat, max_sectors)?;
    let dir_bytes = cfb.read_sectors(&dir_chain);
    let dv = Dv(&dir_bytes);
    let mut o = 0;
    while o + 128 <= dir_bytes.len() {
        let name_len = usize::from(dv.u16(o + 0x40)?);
        let ty = dir_bytes[o + 0x42];
        if ty == 0 || name_len < 2 || name_len > 64 {
            cfb.entries.push(Entry { ty: 0, ..Entry::default() });
        } else {
            let name = utf16le(&dir_bytes[o..o + name_len - 2]);
            cfb.entries.push(Entry { ty, name, start: f64::from(dv.u32(o + 0x74)?), size: f64::from(dv.u32(o + 0x78)?) });
        }
        o += 128;
    }
    if let Some(root) = cfb.entries.first() {
        cfb.root_start = root.start;
        cfb.root_type = root.ty;
    }
    cfb.cutoff = match u32h(0x38)? {
        0.0 => 4096.0,
        c => c,
    };
    cfb.n_mini_fat = u32h(0x40)?;
    Ok(cfb)
}

// ---------------------------------------------------------------------------------------------- the partial reader
#[derive(Clone, Debug, Default)]
struct PEntry {
    name: String,
    ty: u8,
    left: f64,
    right: f64,
    child: f64,
    start: f64,
    size: f64,
}

struct Walk {
    list: Vec<f64>,
    known: bool,
}

/// `walk(start, want, nextOf, limit)`: follow a chain for up to `want` entries. `known` false = it goes on, but we can't see where.
fn walk(start: f64, want: f64, next_of: &dyn Fn(f64) -> Option<f64>, limit: f64) -> Walk {
    let mut list: Vec<f64> = Vec::new();
    let mut seen: HashSet<u64> = HashSet::new();
    let mut s = start;
    while (list.len() as f64) < want {
        if s == ENDOFCHAIN || s == FREESECT {
            return Walk { list, known: true };
        }
        if s > MAXREGSECT || list.len() as f64 > limit || seen.contains(&(s as u64)) {
            return Walk { list, known: false };
        }
        list.push(s);
        seen.insert(s as u64);
        if list.len() as f64 == want {
            break;
        }
        match next_of(s) {
            None => return Walk { list, known: false },
            Some(n) => s = n,
        }
    }
    Walk { list, known: true }
}

/// What `openPartialCompoundFile` hands back.
pub struct PartialCfb<'a> {
    src: &'a Src<'a>,
    /// `[{path, size}]` every byte present.
    pub recovered: Vec<(String, f64)>,
    /// `[{path, size, why}]`.
    pub missing: Vec<(String, f64, String)>,
    pub directory_complete: bool,
    pub directory_entries: usize,
    where_: HashMap<String, Vec<(f64, f64)>>,
}
impl PartialCfb<'_> {
    /// `cfb.read(path)`: the bytes of a recovered stream.
    fn read(&self, path: &str, words: Words<'_>) -> R<Option<Vec<u8>>> {
        let Some(parts) = self.where_.get(path) else { return Ok(None) };
        let total: f64 = parts.iter().map(|p| p.1).sum();
        let mut out = vec![0u8; total as usize];
        let mut w = 0usize;
        let mut i = 0;
        while i < parts.len() {
            let mut j = i + 1;
            let mut end = parts[i].0 + parts[i].1;
            while j < parts.len() && parts[j].0 == end {
                end += parts[j].1;
                j += 1;
            }
            let b = self.src.read(parts[i].0, end - parts[i].0);
            if b.len() as f64 != end - parts[i].0 {
                return Err(RvtError::msg(words("rvt.err.changed", &[])));
            }
            out[w..w + b.len()].copy_from_slice(b);
            w += b.len();
            i = j;
        }
        Ok(Some(out))
    }
}

/// `openPartialCompoundFile(src, head, cut)`: the same structures, read from a file that was cut off.
fn open_partial_compound_file<'a>(src: &'a Src<'a>, head: &[u8], cut: Option<&RvtError>, words: Words<'_>) -> R<PartialCfb<'a>> {
    let hv = Dv(head);
    let u32h = |o: usize| -> R<f64> { Ok(f64::from(hv.u32(o)?)) };
    let sector_shift = hv.u16(0x1e)?;
    if sector_shift != 9 && sector_shift != 12 {
        return Err(RvtError::msg(words("rvt.err.sector_size", &[])));
    }
    let ss = 1usize << sector_shift;
    let mini_size = 1usize << hv.u16(0x20)?;
    let per = ss / 4;
    let size = src.size();
    let offset_of = |sec: f64| (sec + 1.0) * ss as f64;
    let has_n = |sec: f64, n: f64| sec <= MAXREGSECT && offset_of(sec) + n <= size;
    let has = |sec: f64| has_n(sec, ss as f64);

    let mut fat_sectors: Vec<f64> = Vec::new();
    for i in 0..109 {
        let s = u32h(0x4c + i * 4)?;
        if s == FREESECT || s == ENDOFCHAIN {
            break;
        }
        fat_sectors.push(s);
    }
    let mut dif = u32h(0x44)?;
    let mut guard = 0u32;
    while dif != ENDOFCHAIN && dif != FREESECT && has(dif) && guard < 1 << 20 {
        let b = src.read(offset_of(dif), ss as f64);
        let dv = Dv(b);
        for i in 0..per - 1 {
            let s = f64::from(dv.u32(i * 4)?);
            if s != FREESECT && s != ENDOFCHAIN {
                fat_sectors.push(s);
            }
        }
        dif = f64::from(dv.u32(ss - 4)?);
        guard += 1;
    }
    // Links of FAT sectors beyond the cut stay unknown, never guessed.
    let mut fat = vec![0u32; fat_sectors.len() * per];
    let mut fat_known = vec![false; fat_sectors.len()];
    for (i, fs) in fat_sectors.iter().enumerate() {
        if !has(*fs) {
            continue;
        }
        let b = src.read(offset_of(*fs), ss as f64);
        for (k, c) in b.as_chunks::<4>().0.iter().enumerate() {
            if let Some(slot) = fat.get_mut(i * per + k) {
                *slot = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
            }
        }
        fat_known[i] = true;
    }
    let next = |s: f64| -> Option<f64> {
        if s < fat.len() as f64 && fat_known[(s / per as f64).floor() as usize] { Some(f64::from(fat[s as usize])) } else { None }
    };
    let limit = fat.len() as f64 + 1.0;

    // Directory: every sector of its chain that we can locate and that is in the file.
    let dir_chain = walk(u32h(0x30)?, f64::INFINITY, &next, limit);
    let mut entries: Vec<Option<PEntry>> = Vec::new();
    let mut dir_present = 0usize;
    for (k, sec) in dir_chain.list.iter().enumerate() {
        let base = k * (ss / 128);
        if !has(*sec) {
            continue;
        }
        dir_present += 1;
        let b = src.read(offset_of(*sec), ss as f64);
        let dv = Dv(b);
        let mut o = 0;
        while o + 128 <= b.len() {
            let name_len = usize::from(dv.u16(o + 0x40)?);
            let ty = b[o + 0x42];
            if ty == 0 || name_len < 2 || name_len > 64 {
                o += 128;
                continue;
            }
            let at = base + o / 128;
            if entries.len() <= at {
                entries.resize(at + 1, None);
            }
            entries[at] = Some(PEntry {
                name: utf16le(&b[o..o + name_len - 2]),
                ty,
                left: f64::from(dv.u32(o + 0x44)?),
                right: f64::from(dv.u32(o + 0x48)?),
                child: f64::from(dv.u32(o + 0x4c)?),
                start: f64::from(dv.u32(o + 0x74)?),
                size: f64::from(dv.u32(o + 0x78)?),
            });
            o += 128;
        }
    }
    let root = entries.first().cloned().flatten();
    let root = match root {
        Some(r) if r.ty == 5 => r,
        _ => {
            let msg = match cut {
                Some(c) if c.size_text.is_some() => words(
                    "rvt.err.truncated.unreadable",
                    &[("size", c.size_text.as_deref().unwrap_or("")), ("need", c.need_text.as_deref().unwrap_or(""))],
                ),
                _ => words("rvt.err.incomplete.unreadable", &[]),
            };
            return Err(RvtError {
                message: msg,
                code: Some("truncated".into()),
                expected_at_least: cut.and_then(|c| c.expected_at_least),
                unreadable: true,
                ..RvtError::default()
            });
        }
    };

    // Paths: walk the red-black trees from the root.
    let mut paths: HashMap<usize, String> = HashMap::new();
    let mut seen: HashSet<u64> = HashSet::new();
    let mut stack: Vec<(f64, String)> = vec![(root.child, String::new())];
    while let Some((id, prefix)) = stack.pop() {
        if id == NOSTREAM || seen.contains(&(id as u64)) {
            continue;
        }
        seen.insert(id as u64);
        let Some(Some(e)) = entries.get(id as usize) else { continue };
        paths.insert(id as usize, format!("{prefix}{}", e.name));
        stack.push((e.left, prefix.clone()));
        stack.push((e.right, prefix.clone()));
        if e.ty == 1 {
            stack.push((e.child, format!("{prefix}{}/", e.name)));
        }
    }

    // Mini stream: the mini FAT sectors in the file, and the root chain as far as its links are known.
    let cutoff = match u32h(0x38)? {
        0.0 => 4096.0,
        c => c,
    };
    let mini_chain = walk(u32h(0x3c)?, u32h(0x40)?, &next, limit);
    let mut mini_fat = vec![0u32; mini_chain.list.len() * per];
    let mut mini_known = vec![false; mini_chain.list.len()];
    for (k, sec) in mini_chain.list.iter().enumerate() {
        if !has(*sec) {
            continue;
        }
        let b = src.read(offset_of(*sec), ss as f64);
        for (i, c) in b.as_chunks::<4>().0.iter().enumerate() {
            if let Some(slot) = mini_fat.get_mut(k * per + i) {
                *slot = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
            }
        }
        mini_known[k] = true;
    }
    let next_mini = |m: f64| -> Option<f64> {
        if m < mini_fat.len() as f64 && mini_known[(m / per as f64).floor() as usize] {
            Some(f64::from(mini_fat[m as usize]))
        } else {
            None
        }
    };
    let root_chain = walk(root.start, (root.size / ss as f64).ceil(), &next, limit).list;
    let per_mini = (ss / mini_size) as f64;

    // Where every byte of a stream lies: `Ok(parts)`, or `Err(why)`.
    let locate = |e: &PEntry| -> Result<Vec<(f64, f64)>, String> {
        if e.size == 0.0 {
            return Ok(Vec::new());
        }
        if e.size >= cutoff {
            let want = (e.size / ss as f64).ceil();
            let c = walk(e.start, want, &next, limit);
            if (c.list.len() as f64) < want {
                return Err(if c.known { words("rvt.why.chain_short", &[]) } else { words("rvt.why.index_missing", &[]) });
            }
            let parts: Vec<(f64, f64)> =
                c.list.iter().enumerate().map(|(i, s)| (offset_of(*s), (ss as f64).min(e.size - i as f64 * ss as f64))).collect();
            return if parts.iter().all(|(o, n)| o + n <= size) { Ok(parts) } else { Err(words("rvt.why.data_missing", &[])) };
        }
        let want = (e.size / mini_size as f64).ceil();
        let c = walk(e.start, want, &next_mini, mini_fat.len() as f64 + 1.0);
        if (c.list.len() as f64) < want {
            return Err(words("rvt.why.index_missing", &[]));
        }
        let mut parts = Vec::new();
        for i in 0..want as usize {
            let m = c.list[i];
            let Some(sec) = root_chain.get((m / per_mini).floor() as usize) else { return Err(words("rvt.why.data_missing", &[])) };
            let o = offset_of(*sec) + (m % per_mini) * mini_size as f64;
            if o + mini_size as f64 > size {
                return Err(words("rvt.why.data_missing", &[]));
            }
            parts.push((o, (mini_size as f64).min(e.size - i as f64 * mini_size as f64)));
        }
        Ok(parts)
    };

    let mut recovered: Vec<(String, f64)> = Vec::new();
    let mut missing: Vec<(String, f64, String)> = Vec::new();
    let mut where_: HashMap<String, Vec<(f64, f64)>> = HashMap::new();
    for (id, e) in entries.iter().enumerate() {
        let Some(e) = e else { continue };
        if e.ty != 2 {
            continue;
        }
        match paths.get(&id) {
            None => missing.push((format!("…/{}", e.name), e.size, words("rvt.why.place_missing", &[]))),
            Some(p) => match locate(e) {
                Ok(parts) => {
                    recovered.push((p.clone(), e.size));
                    where_.insert(p.clone(), parts);
                }
                Err(why) => missing.push((p.clone(), e.size, why)),
            },
        }
    }
    recovered.sort_by(|a, b| locale_cmp(&a.0, &b.0));
    // `a.path.startsWith('…') - b.path.startsWith('…') || byPath(a, b)`: the unplaced ones last (a stable sort)
    missing.sort_by(|a, b| a.0.starts_with('…').cmp(&b.0.starts_with('…')).then_with(|| locale_cmp(&a.0, &b.0)));
    Ok(PartialCfb {
        src,
        recovered,
        missing,
        directory_complete: dir_chain.known && dir_present == dir_chain.list.len(),
        directory_entries: entries.iter().filter(|e| e.is_some()).count(),
        where_,
    })
}

// ---------------------------------------------------------------------------------------------- the readers
/// `kindOf(ext, hasPartAtom)`.
fn kind_of(ext: &str, has_part_atom: bool, words: Words<'_>) -> String {
    let key = match ext {
        "rvt" => "rvt.kind.project",
        "rte" => "rvt.kind.project_template",
        "rfa" => "rvt.kind.family",
        "rft" => "rvt.kind.family_template",
        _ if has_part_atom => "rvt.kind.family",
        _ => "rvt.kind.project",
    };
    words(key, &[])
}

fn ext_of(file_name: &str) -> String {
    file_name.rsplit('.').next().unwrap_or("").to_lowercase()
}

/// What `readRevit` returns, as JSON in the JS's shape; `preview.png` is the PNG as lower-case hex.
pub type Info = J;

/// `readRevit(input, fileName, { partial })`.
pub fn read_revit(input: &[u8], file_name: &str, partial: bool, words: Words<'_>) -> R<Info> {
    let src = Src { data: input, read_total: Cell::new(0) };
    let head = src.read(0.0, 512.0);
    if !is_ole_file(head) {
        return Err(RvtError::msg("This is not a Revit file: it is not an OLE compound file."));
    }
    let mut cfb = match open_compound_file(&src, head, false) {
        Ok(c) => c,
        Err(e) => {
            if partial && e.code.as_deref() == Some("truncated") {
                return read_revit_partial(&src, head, file_name, &e, words);
            }
            return Err(e);
        }
    };
    let Some(basic_bytes) = cfb.stream("BasicFileInfo")? else {
        return Err(RvtError::msg("This compound file has no BasicFileInfo stream, so it is not a Revit file."));
    };
    let ext = ext_of(file_name);
    let basic = parse_basic_file_info(&basic_bytes);
    let part_atom = cfb.stream("PartAtom")?;
    let proj = cfb.stream("ProjectInformation")?;
    let trans = cfb.stream("TransmissionData")?;
    let preview = cfb.stream("RevitPreview4.0")?;
    let mut project = J::Null;
    if let Some(p) = &proj {
        project = unzip_first(p, words).and_then(|x| parse_atom(&x)).unwrap_or(J::Null);
    }
    let family = match &part_atom {
        Some(b) => parse_atom(&utf8(b))?,
        None => J::Null,
    };
    Ok(json!({
        "fileName": file_name,
        "size": src.size(),
        "kind": kind_of(&ext, part_atom.is_some(), words),
        "release": basic.get("release").cloned().unwrap_or(J::Null),
        "basic": basic,
        "project": project,
        "family": family,
        "references": match &trans { Some(t) => parse_transmission(t)?, None => J::Array(vec![]) },
        "preview": match &preview { Some(p) => extract_png(p)?, None => J::Null },
        "streams": cfb.stream_count(),
        "bytesRead": src.read_total.get(),
        "partial": false,
    }))
}

/// `readRevitPartial(src, head, fileName, cut)`: a cut-off file: read only what is in it.
fn read_revit_partial(src: &Src<'_>, head: &[u8], file_name: &str, cut: &RvtError, words: Words<'_>) -> R<Info> {
    // the partial reader's own count: the head, and what it (and its stream reads) read since; the failed full open's reads are not in it
    let base = src.read_total.get();
    let cfb = open_partial_compound_file(src, head, Some(cut), words)?;
    let ext = ext_of(file_name);
    let notes: std::cell::RefCell<Vec<J>> = std::cell::RefCell::new(Vec::new());
    let get =
        |name: &str| -> R<Option<Vec<u8>>> { if cfb.recovered.iter().any(|s| s.0 == name) { cfb.read(name, words) } else { Ok(None) } };
    let basic_bytes = get("BasicFileInfo")?;
    let part_atom = get("PartAtom")?;
    let proj = get("ProjectInformation")?;
    let trans = get("TransmissionData")?;
    let preview = get("RevitPreview4.0")?;
    let parse = |name: &str, f: &dyn Fn() -> R<J>| -> Option<J> {
        match f() {
            Ok(v) => Some(v),
            Err(e) => {
                notes.borrow_mut().push(J::String(words("rvt.note.unreadable", &[("stream", name), ("error", &e.message)])));
                None
            }
        }
    };
    let basic = match &basic_bytes {
        Some(b) => parse("BasicFileInfo", &|| Ok(parse_basic_file_info(b))),
        None => None,
    }
    .unwrap_or_else(|| json!({ "lines": [], "release": null }));
    let mut project = J::Null;
    if let Some(p) = &proj {
        match unzip_first(p, words).and_then(|x| parse_atom(&x)) {
            Ok(v) => project = v,
            Err(e) => {
                notes.borrow_mut().push(J::String(words("rvt.note.unreadable", &[("stream", "ProjectInformation"), ("error", &e.message)])))
            }
        }
    }
    let family = match &part_atom {
        Some(b) => parse("PartAtom", &|| parse_atom(&utf8(b))).unwrap_or(J::Null),
        None => J::Null,
    };
    let references = match &trans {
        Some(b) => parse("TransmissionData", &|| parse_transmission(b)).unwrap_or_else(|| J::Array(vec![])),
        None => J::Array(vec![]),
    };
    let preview = match &preview {
        Some(b) => parse("RevitPreview4.0", &|| extract_png(b)).unwrap_or(J::Null),
        None => J::Null,
    };
    Ok(json!({
        "fileName": file_name,
        "size": src.size(),
        "kind": kind_of(&ext, part_atom.is_some(), words),
        "release": basic.get("release").cloned().unwrap_or(J::Null),
        "basic": basic,
        "project": project,
        "family": family,
        "references": references,
        "preview": preview,
        "streams": cfb.recovered.len() + cfb.missing.len(),
        "bytesRead": head.len() + src.read_total.get() - base,
        "partial": true,
        "incomplete": { "message": cut.message, "size": src.size(), "expectedAtLeast": cut.expected_at_least },
        "recovered": cfb.recovered.iter().map(|(p, s)| json!({ "path": p, "size": s })).collect::<Vec<_>>(),
        "missing": cfb.missing.iter().map(|(p, s, w)| json!({ "path": p, "size": s, "why": w })).collect::<Vec<_>>(),
        "directory": { "complete": cfb.directory_complete, "entries": cfb.directory_entries },
        "notes": notes.into_inner(),
    }))
}

/// What `checkCompoundFile` says.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub ok: bool,
    pub code: Option<String>,
    pub message: Option<String>,
    pub expected_at_least: Option<f64>,
}

/// `checkCompoundFile(input)`: header-only health check (512 bytes).
pub fn check_compound_file(input: &[u8], words: Words<'_>) -> Check {
    let src = Src { data: input, read_total: Cell::new(0) };
    let head = src.read(0.0, 512.0);
    if !is_ole_file(head) {
        return Check { ok: false, code: Some("not_ole".into()), message: Some(words("rvt.err.not_ole", &[])), expected_at_least: None };
    }
    match open_compound_file(&src, head, true) {
        Ok(_) => Check { ok: true, code: None, message: None, expected_at_least: None },
        Err(e) => Check {
            ok: false,
            code: Some(e.code.unwrap_or_else(|| "error".into())),
            message: Some(e.message),
            expected_at_least: e.expected_at_least,
        },
    }
}

// ---------------------------------------------------------------------------------------------- the streams
fn basic_key(k: &str) -> Option<&'static str> {
    Some(match k {
        "Worksharing" => "worksharing",
        "Username" => "username",
        "Central Model Path" => "centralPath",
        "Format" => "format",
        "Build" => "build",
        "Revit Build" => "product",
        "Last Save Path" => "lastSavePath",
        "Locale when saved" => "locale",
        "Unique Document GUID" => "documentGuid",
        "Unique Document Increments" => "increments",
        "All Local Changes Saved To Central" => "savedToCentral",
        _ => return None,
    })
}

/// `parseBasicFileInfo(bytes)`.
pub fn parse_basic_file_info(bytes: &[u8]) -> J {
    let mut out = Map::new();
    let mut lines: Vec<J> = Vec::new();
    let strip = Regex::new(r"[\p{C}\x{FFFD}]").ok();
    if let Some(text) = utf16_find(bytes, "Worksharing:") {
        for raw in text.split('\n') {
            let raw = raw.strip_suffix('\r').unwrap_or(raw);
            // /^([^:\r\n]{2,80}):\s?(.*)$/
            let Some(ci) = raw.find(':') else { continue };
            let key_raw = &raw[..ci];
            if key_raw.contains('\r') {
                continue;
            }
            let units = key_raw.encode_utf16().count();
            if !(2..=80).contains(&units) {
                continue;
            }
            let rest = &raw[ci + 1..];
            if rest.chars().any(|c| matches!(c, '\r' | '\n' | '\u{2028}' | '\u{2029}')) {
                continue;
            }
            let rest = match rest.chars().next() {
                Some(c) if is_js_space(c) => &rest[c.len_utf8()..],
                _ => rest,
            };
            let key = js_trim(key_raw).to_string();
            let cleaned = match &strip {
                Some(r) => r.replace_all(rest, "").into_owned(),
                None => rest.to_string(),
            };
            let value = js_trim(&cleaned).to_string();
            lines.push(json!({ "key": key, "value": value }));
            if let Some(k) = basic_key(&key) {
                if !out.contains_key(k) {
                    out.insert(k.to_string(), J::String(value));
                }
            }
        }
    }
    out.insert("lines".into(), J::Array(lines));
    // Release year: "Format: 2025" (2019 and later) or "Revit Build: Autodesk Revit 2017 (Build: …)".
    let fmt = out.get("format").and_then(|v| v.as_str()).map(str::to_string);
    let product = out.get("product").and_then(|v| v.as_str()).map(str::to_string);
    let year = |re: &str, s: &Option<String>| -> Option<String> {
        let r = Regex::new(re).ok()?;
        r.captures(s.as_deref()?).and_then(|c| c.get(1)).map(|m| m.as_str().to_string())
    };
    let from_format = year(r"(?-u:\b)(20[0-9][0-9])(?-u:\b)", &fmt);
    let from_product = year(r"Revit[^(]*?(?-u:\b)(20[0-9][0-9])(?-u:\b)", &product);
    let release = from_format.or(from_product);
    out.insert("release".into(), release.map_or(J::Null, J::String));
    let has_build = out.get("build").is_some_and(|v| v.as_str().is_some_and(|s| !s.is_empty()));
    if !has_build {
        if let Some(p) = &product {
            if let Some(m) = Regex::new(r"\(Build:\s*(.+)\)\s*$").ok().and_then(|r| r.captures(p)) {
                out.insert("build".into(), J::String(js_trim(&m[1]).to_string()));
            }
        }
    }
    J::Object(out)
}

/// A raw deflate stream inflated whole (Node's `DecompressionStream('deflate-raw')`): `Err` for a broken or cut-off stream.
fn inflate_raw(data: &[u8]) -> R<Vec<u8>> {
    use zlib_rs::{Inflate, InflateFlush, Status};
    let mut z = Inflate::new(false, 15);
    let mut out: Vec<u8> = Vec::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let pos = usize::try_from(z.total_in()).unwrap_or(usize::MAX);
        let before = z.total_out();
        let input = data.get(pos..).unwrap_or(&[]);
        let r = z.decompress(input, &mut buf, InflateFlush::NoFlush);
        let made = usize::try_from(z.total_out().saturating_sub(before)).unwrap_or(0);
        out.extend_from_slice(buf.get(..made).unwrap_or(&[]));
        if out.len() > (1 << 28) {
            return Err(RvtError::msg("too large"));
        }
        let consumed = usize::try_from(z.total_in()).unwrap_or(usize::MAX).saturating_sub(pos);
        match r {
            Ok(Status::StreamEnd) => {
                if usize::try_from(z.total_in()).unwrap_or(usize::MAX) < data.len() {
                    return Err(RvtError::msg("Trailing junk found after the end of the compressed stream"));
                }
                return Ok(out);
            }
            Ok(_) => {
                if made == 0 && consumed == 0 {
                    return Err(RvtError::msg("The compressed data is incomplete"));
                }
            }
            Err(_) => return Err(RvtError::msg("invalid deflate data")),
        }
    }
}

/// `unzipFirst(bytes)`: ProjectInformation is a zip with one deflated entry. Read its local header and inflate.
fn unzip_first(bytes: &[u8], words: Words<'_>) -> R<String> {
    let dv = Dv(bytes);
    if dv.u32(0)? != 0x04034b50 {
        return Err(RvtError::msg(words("rvt.zip.not_zip", &[])));
    }
    let flags = dv.u16(6)?;
    let method = dv.u16(8)?;
    let mut comp_size = dv.u32(18)? as usize;
    let start = 30 + usize::from(dv.u16(26)?) + usize::from(dv.u16(28)?);
    if flags & 0x08 != 0 || comp_size == 0 {
        // Sizes live in the central directory when bit 3 is set.
        let mut i = start;
        while i + 46 < bytes.len() {
            if dv.u32(i)? == 0x02014b50 {
                comp_size = dv.u32(i + 20)? as usize;
                break;
            }
            i += 1;
        }
    }
    let data = bytes.get(start.min(bytes.len())..(start + comp_size).min(bytes.len())).unwrap_or(&[]);
    if method == 0 {
        return Ok(utf8(data));
    }
    if method != 8 {
        return Err(RvtError::msg(words("rvt.zip.method", &[("method", &method.to_string())])));
    }
    Ok(utf8(&inflate_raw(data)?))
}

fn unxml(s: &str) -> R<String> {
    thread_local! { static RE: Regex = Regex::new(r"(?i)&(#x[0-9a-f]+|#[0-9]+|[A-Za-z0-9_]+);").unwrap_or_else(|_| Regex::new("a^").unwrap_or_else(|_| unreachable!())); }
    let mut err: Option<RvtError> = None;
    let out = RE.with(|re| {
        re.replace_all(s, |c: &regex::Captures<'_>| {
            let m = c.get(0).map_or("", |m| m.as_str());
            let e = c.get(1).map_or("", |m| m.as_str());
            if e.starts_with('#') {
                let n = if e.as_bytes().get(1).is_some_and(|b| *b == b'x' || *b == b'X') {
                    f64::from_str_radix_lossy(&e[2..], 16)
                } else {
                    f64::from_str_radix_lossy(&e[1..], 10)
                };
                if n > 1114111.0 {
                    err = Some(RvtError::msg(format!("Invalid code point {}", crate::js::num_str(n))));
                    return String::new();
                }
                return char::from_u32(n as u32).unwrap_or('\u{FFFD}').to_string();
            }
            match e {
                "amp" => "&".to_string(),
                "lt" => "<".to_string(),
                "gt" => ">".to_string(),
                "quot" => "\"".to_string(),
                "apos" => "'".to_string(),
                _ => m.to_string(),
            }
        })
        .into_owned()
    });
    if let Some(e) = err {
        return Err(e);
    }
    Ok(js_trim(&out).to_string())
}

/// `parseInt(digits, radix)` for digit strings only (as a double: long strings lose precision as in JS).
trait FromStrRadixLossy {
    fn from_str_radix_lossy(s: &str, radix: u32) -> f64;
}
impl FromStrRadixLossy for f64 {
    fn from_str_radix_lossy(s: &str, radix: u32) -> f64 {
        s.chars().fold(0.0, |a, c| a * f64::from(radix) + f64::from(c.to_digit(radix).unwrap_or(0)))
    }
}

const JS_S: &str = r"[\t\n\x0B\x0C\r \x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}]";

fn attrs_of(s: &str) -> Vec<(String, String)> {
    thread_local! { static RE: Regex = Regex::new(r#"([A-Za-z0-9_:-]+)="([^"]*)""#).unwrap_or_else(|_| unreachable!()); }
    let mut out: Vec<(String, String)> = Vec::new();
    RE.with(|re| {
        for m in re.captures_iter(s) {
            let (k, v) = (m[1].to_string(), m[2].to_string());
            match out.iter_mut().find(|(kk, _)| *kk == k) {
                Some(e) => e.1 = v,
                None => out.push((k, v)),
            }
        }
    });
    out
}

/// The `<name attrs>text</name>` elements of a body, as `[(name, attrs, text)]`.
fn elements(body: &str) -> Vec<(String, String, String)> {
    let pat = format!(r#"<([A-Za-z_][A-Za-z0-9_.-]*)((?:{JS_S}+[A-Za-z0-9_:-]+="[^"]*")*){JS_S}*>([^<]*)</\1>"#);
    let Ok(re) = FRegex::new(&pat) else { return Vec::new() };
    let mut out = Vec::new();
    for m in re.captures_iter(body).flatten() {
        out.push((m[1].to_string(), m[2].to_string(), m[3].to_string()));
    }
    out
}

/// `parseAtom(xml)`: Autodesk "partatom" Atom XML (PartAtom stream and ProjectInformation's project.xml).
pub fn parse_atom(xml: &str) -> R<J> {
    let one = |re: &str| -> R<J> {
        match Regex::new(re).ok().and_then(|r| r.captures(xml).map(|c| c[1].to_string())) {
            Some(s) => Ok(J::String(unxml(&s)?)),
            None => Ok(J::Null),
        }
    };
    let title = one(r"<title>([^<]*)</title>")?;
    let updated = one(r"<updated>([^<]*)</updated>")?;
    let product = one(r"<A:product>([^<]*)</A:product>")?;
    let version = one(r"<A:product-version>([^<]*)</A:product-version>")?;
    let mut categories: Vec<J> = Vec::new();
    let mut groups: Vec<J> = Vec::new();
    let mut types: Vec<J> = Vec::new();
    let params_in = |body: &str, with_units: bool, skip_title: bool| -> R<Vec<J>> {
        let mut params = Vec::new();
        for (name, attrs, text) in elements(body) {
            if skip_title && name == "title" {
                continue;
            }
            let attrs = attrs_of(&attrs);
            let get = |k: &str| attrs.iter().find(|(kk, _)| kk == k).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty());
            let mut p = Map::new();
            p.insert(
                "name".into(),
                J::String(match get("displayName") {
                    Some(d) => d.to_string(),
                    None => name.replace('_', " "),
                }),
            );
            p.insert("value".into(), J::String(unxml(&text)?));
            p.insert("type".into(), get("typeOfParameter").map_or(J::Null, |v| J::String(v.to_string())));
            if with_units {
                if let Some(u) = get("units") {
                    p.insert("units".into(), J::String(u.to_string()));
                }
            }
            params.push(J::Object(p));
        }
        Ok(params)
    };
    // the attribute values are `unxml`-ed in the JS: do it here, after the lookup
    let un_attr = |params: Vec<J>| -> R<Vec<J>> { Ok(params) };
    let _ = &un_attr;
    let part_re = Regex::new(r"<A:part(?-u:\b)[^>]*>").map_err(|e| RvtError::msg(e.to_string()))?;
    for part in part_re.split(xml).skip(1) {
        let body = part.split("</A:part>").next().unwrap_or("");
        let name = Regex::new(r"<title>([^<]*)</title>").ok().and_then(|r| r.captures(body).map(|c| c[1].to_string()));
        if types.len() < 500 {
            let nm = match name.as_deref() {
                Some(n) if !n.is_empty() => unxml(n)?,
                _ => format!("Type {}", types.len() + 1),
            };
            types.push(json!({ "name": nm, "params": params_in_unattr(body, true, true)? }));
        }
    }
    if let Ok(re) = Regex::new(&format!(r"<category>{JS_S}*<term>([^<]*)</term>")) {
        for m in re.captures_iter(xml) {
            categories.push(J::String(unxml(&m[1])?));
        }
    }
    for g in xml.split("<A:group>").skip(1) {
        let body = g.split("</A:group>").next().unwrap_or("");
        let title = Regex::new(r"<A:title>([^<]*)</A:title>").ok().and_then(|r| r.captures(body).map(|c| c[1].to_string()));
        let params = params_in_unattr(body, false, false)?;
        let has_title = title.as_deref().is_some_and(|t| !t.is_empty());
        if has_title || !params.is_empty() {
            groups.push(
                json!({ "title": if has_title { unxml(title.as_deref().unwrap_or(""))? } else { "Other".to_string() }, "params": params }),
            );
        }
    }
    let _ = params_in;
    Ok(
        json!({ "title": title, "updated": updated, "product": product, "version": version, "categories": categories, "groups": groups, "types": types }),
    )
}

/// `paramsIn(body)` of parseAtom: the elements of a body as parameters (attribute values `unxml`-ed).
fn params_in_unattr(body: &str, with_units: bool, skip_title: bool) -> R<Vec<J>> {
    let mut params = Vec::new();
    for (name, attrs, text) in elements(body) {
        if skip_title && name == "title" {
            continue;
        }
        let mut at: Vec<(String, String)> = Vec::new();
        for (k, v) in attrs_of(&attrs) {
            at.push((k, unxml(&v)?));
        }
        let get = |k: &str| at.iter().find(|(kk, _)| kk == k).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty());
        let mut p = Map::new();
        p.insert(
            "name".into(),
            J::String(match get("displayName") {
                Some(d) => d.to_string(),
                None => name.replace('_', " "),
            }),
        );
        p.insert("value".into(), J::String(unxml(&text)?));
        p.insert("type".into(), get("typeOfParameter").map_or(J::Null, |v| J::String(v.to_string())));
        if with_units {
            if let Some(u) = get("units") {
                p.insert("units".into(), J::String(u.to_string()));
            }
        }
        params.push(J::Object(p));
    }
    Ok(params)
}

/// `parseTransmission(bytes)`: external references: links, imports, keynote tables… `[{type, path, absolute, element}]`.
pub fn parse_transmission(bytes: &[u8]) -> R<J> {
    let Some(text) = utf16_find(bytes, "<?xml") else { return Ok(J::Array(vec![])) };
    if text.is_empty() {
        return Ok(J::Array(vec![]));
    }
    let mut refs: Vec<J> = Vec::new();
    let Ok(re) = Regex::new(r"(?s)<ExternalFileReference>(.*?)</ExternalFileReference>") else { return Ok(J::Array(refs)) };
    for m in re.captures_iter(&text) {
        let body = &m[1];
        let pick = |tag: &str| -> R<String> {
            match Regex::new(&format!("<{tag}>([^<]*)</{tag}>")).ok().and_then(|r| r.captures(body).map(|c| c[1].to_string())) {
                Some(x) => unxml(&x),
                None => Ok(String::new()),
            }
        };
        let ty = pick("ExternalFileReferenceType")?;
        let ty = if ty.is_empty() { "Reference".to_string() } else { ty };
        let mut path = pick("LastSavedPath")?;
        if path.is_empty() {
            path = pick("LastSavedAbsolutePath")?;
        }
        if path.is_empty() {
            path = pick("Path")?;
        }
        refs.push(json!({ "type": ty, "path": path, "absolute": pick("LastSavedAbsolutePath")?, "element": pick("ElementId")? }));
    }
    Ok(J::Array(refs))
}

/// `extractPng(bytes)`: the PNG inside RevitPreview4.0 (after a short header), walked chunk by chunk to IEND: `{png (hex), width, height}`.
pub fn extract_png(bytes: &[u8]) -> R<J> {
    let mut i: Option<usize> = None;
    for k in 0..bytes.len().saturating_sub(8) {
        if bytes[k] == 0x89 && bytes[k + 1] == 0x50 && bytes[k + 2] == 0x4e && bytes[k + 3] == 0x47 {
            i = Some(k);
            break;
        }
    }
    let Some(i) = i else { return Ok(J::Null) };
    let dv = Dv(bytes);
    let mut p = i + 8;
    let (mut width, mut height) = (0u32, 0u32);
    while p + 12 <= bytes.len() {
        let len = dv.u32be(p)? as usize;
        let ty: String = bytes[p + 4..p + 8].iter().map(|b| char::from(*b)).collect();
        if ty == "IHDR" {
            width = dv.u32be(p + 8)?;
            height = dv.u32be(p + 12)?;
        }
        p += 12 + len;
        if ty == "IEND" {
            let end = p.min(bytes.len());
            let hex: String = bytes[i..end].iter().map(|b| format!("{b:02x}")).collect();
            return Ok(json!({ "png": hex, "width": width, "height": height }));
        }
    }
    Ok(J::Null)
}
