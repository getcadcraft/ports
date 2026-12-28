//! `io/meshfmt/fzstd.js` (modelcraft 0.17.0): fzstd 0.1.1 (MIT, Copyright (c) 2020 Arjun Barrett), a small Zstandard decoder,
//! as ModelCraft and BimCraft read Blender files saved with zstd compression. Ported for output parity with the JS,
//! including what the JS does on damaged input: a typed-array read beyond the end is `undefined` (0 under `|` and `<<`, NaN
//! under `-`, false under `<`), a write beyond the end is dropped, `set` beyond the end throws a RangeError, and `subarray`
//! views share their buffer. Typed arrays here are [`U8`] views over one shared buffer; the places where the JS goes on with
//! NaN (an FSE or Huffman table that names a symbol the fixed tables have no row for) use `f64`.
//!
//! `decompress(dat)` ([`decompress`]): the output buffer is always the JS's own (the optional `buf` argument is not used
//! by the app and not ported). The streaming `Decompress` class is not ported (the app does not use it).
//!
//! Differences from the JS: a frame that declares more than 1 GiB of output (the JS allocates up to 2 GiB) fails with a
//! RangeError instead of allocating; error objects are [`ZstdError`] (`code` is the JS `e.code`, set for the library's own
//! errors; `kind` is the JS error's `name`).

use std::cell::RefCell;
use std::rc::Rc;

/// What the JS throws: the library's `Error` with `code` 0–5, or a typed-array `RangeError`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZstdError {
    pub kind: &'static str,
    pub code: Option<u8>,
    pub message: &'static str,
}
const EC: [&str; 6] = [
    "invalid zstd data",
    "window size too large (>2046MB)",
    "invalid block type",
    "FSE accuracy too high",
    "match distance too far back",
    "unexpected EOF",
];
type R<T> = Result<T, ZstdError>;
fn err<T>(i: u8) -> R<T> {
    Err(ZstdError { kind: "Error", code: Some(i), message: EC.get(usize::from(i)).copied().unwrap_or("") })
}
fn range<T>() -> R<T> {
    Err(ZstdError { kind: "RangeError", code: None, message: "offset is out of bounds" })
}

const ALLOC_CAP: f64 = 1_073_741_824.0;

/// `ToIntegerOrInfinity` of a relative index (`subarray`, `slice`, `fill`, `copyWithin`): NaN is 0, negatives count from the end.
fn rel(x: f64, len: usize) -> usize {
    let l = len as f64;
    let t = if x.is_nan() { 0.0 } else { x.trunc() };
    let r = if t < 0.0 { (l + t).max(0.0) } else { t.min(l) };
    r as usize
}
/// `ToInt32`
fn i32_of(x: f64) -> i32 {
    if !x.is_finite() {
        return 0;
    }
    let m = x.trunc().rem_euclid(4294967296.0);
    (if m >= 2147483648.0 { m - 4294967296.0 } else { m }) as i32
}
fn shl(a: i32, k: i64) -> i32 {
    a.wrapping_shl((k & 31) as u32)
}

/// A `Uint8Array` view: shared storage, offset and length.
#[derive(Clone, Debug)]
pub struct U8 {
    b: Rc<RefCell<Vec<u8>>>,
    o: usize,
    n: usize,
}
impl U8 {
    /// `new Uint8Array(n)` (RangeError for a negative or absurd length)
    fn alloc(n: f64) -> R<U8> {
        if n.is_nan() {
            return Ok(U8::from_vec(Vec::new()));
        }
        if n < 0.0 || n > ALLOC_CAP {
            return Err(ZstdError { kind: "RangeError", code: None, message: "Invalid typed array length" });
        }
        Ok(U8::from_vec(vec![0; n as usize]))
    }
    pub fn from_vec(v: Vec<u8>) -> U8 {
        let n = v.len();
        U8 { b: Rc::new(RefCell::new(v)), o: 0, n }
    }
    pub fn len(&self) -> usize {
        self.n
    }
    pub fn is_empty(&self) -> bool {
        self.n == 0
    }
    pub fn to_vec(&self) -> Vec<u8> {
        self.b.borrow().get(self.o..self.o + self.n).map(|s| s.to_vec()).unwrap_or_default()
    }
    /// `v[i]` (None = undefined)
    fn get(&self, i: i64) -> Option<u8> {
        if i < 0 || i as u64 >= self.n as u64 {
            return None;
        }
        self.b.borrow().get(self.o + i as usize).copied()
    }
    /// `v[i]` read under `|` / `<<`: undefined is 0
    fn rd(&self, i: i64) -> i32 {
        i32::from(self.get(i).unwrap_or(0))
    }
    fn getf(&self, x: f64) -> Option<u8> {
        if x.is_nan() || x.fract() != 0.0 || x < 0.0 || x >= self.n as f64 { None } else { self.get(x as i64) }
    }
    /// `v[i] = x` (dropped beyond the end; stored mod 256)
    fn set1(&self, i: i64, v: i32) {
        if i >= 0 && (i as u64) < self.n as u64 {
            if let Some(s) = self.b.borrow_mut().get_mut(self.o + i as usize) {
                *s = (v & 255) as u8;
            }
        }
    }
    fn set1f(&self, x: f64, v: Option<u8>) {
        if !x.is_nan() && x.fract() == 0.0 && x >= 0.0 && x < self.n as f64 {
            self.set1(x as i64, i32::from(v.unwrap_or(0)));
        }
    }
    /// `v.subarray(s, e)`
    fn sub(&self, s: i64, e: Option<i64>) -> U8 {
        self.subf(s as f64, e.map(|x| x as f64))
    }
    fn subf(&self, s: f64, e: Option<f64>) -> U8 {
        let a = rel(s, self.n);
        let b = e.map_or(self.n, |e| rel(e, self.n));
        U8 { b: self.b.clone(), o: self.o + a, n: b.saturating_sub(a) }
    }
    /// `v.slice(s, e)` (a copy)
    fn slice(&self, s: f64, e: Option<f64>) -> U8 {
        U8::from_vec(self.subf(s, e).to_vec())
    }
    /// `v.set(src, off)`: RangeError when it does not fit
    fn set_arr(&self, src: &U8, off: f64) -> R<()> {
        let off = if off.is_nan() { 0.0 } else { off.trunc() };
        if off < 0.0 || off + src.n as f64 > self.n as f64 {
            return range();
        }
        let tmp = src.to_vec();
        let mut b = self.b.borrow_mut();
        let at = self.o + off as usize;
        if let Some(d) = b.get_mut(at..at + tmp.len()) {
            d.copy_from_slice(&tmp);
        }
        Ok(())
    }
    /// `v.fill(x, s, e)`
    fn fill(&self, x: Option<f64>, s: Option<f64>, e: Option<f64>) {
        let v = x.map_or(0, |x| (i32_of(x) & 255) as u8);
        let a = s.map_or(0, |s| rel(s, self.n));
        let b = e.map_or(self.n, |e| rel(e, self.n));
        if a < b {
            if let Some(d) = self.b.borrow_mut().get_mut(self.o + a..self.o + b) {
                d.fill(v);
            }
        }
    }
    /// `v.copyWithin(t, s)`
    fn copy_within(&self, t: f64, s: f64) {
        let to = rel(t, self.n);
        let from = rel(s, self.n);
        let count = (self.n - from).min(self.n - to);
        let tmp: Vec<u8> = self.b.borrow().get(self.o + from..self.o + from + count).map(|x| x.to_vec()).unwrap_or_default();
        if let Some(d) = self.b.borrow_mut().get_mut(self.o + to..self.o + to + count) {
            d.copy_from_slice(&tmp);
        }
    }
}

fn rb(d: &U8, b: i64, n: i64) -> i32 {
    let mut o = 0i32;
    for i in 0..n {
        o |= shl(d.rd(b + i), i << 3);
    }
    o
}
fn b4(d: &U8, b: i64) -> i64 {
    i64::from((d.rd(b) | (d.rd(b + 1) << 8) | (d.rd(b + 2) << 16) | d.rd(b + 3).wrapping_shl(24)) as u32)
}
fn msb(val: i32) -> i32 {
    let mut bits = 0i32;
    while shl(1, i64::from(bits)) <= val {
        bits += 1;
        if bits > 4096 {
            break;
        }
    }
    bits - 1
}
fn rd16(d: &U8, p: i64) -> i32 {
    d.rd(p) | (d.rd(p + 1) << 8)
}
fn rd24(d: &U8, p: i64) -> i32 {
    d.rd(p) | (d.rd(p + 1) << 8) | (d.rd(p + 2) << 16)
}

/// A finite state entropy table.
#[derive(Debug)]
struct Fse {
    b: i32,
    s: Vec<u8>,
    n: Vec<u8>,
    t: Vec<u16>,
}
/// A Huffman table.
#[derive(Debug)]
struct Hu {
    n: Vec<u8>,
    b: i32,
    s: Vec<u8>,
}

fn rfse(dat: &U8, bt: i64, mal: i32) -> R<(i64, Fse)> {
    let mut tpos = (bt << 3) + 4;
    let al = (dat.rd(bt) & 15) + 5;
    if al > mal {
        return err(3);
    }
    let sz = 1usize << al;
    let szi = sz as i64;
    let (mut probs, mut sym, mut ht) = (szi, -1i64, szi);
    let mut freq = vec![0u16; 256];
    let mut syms = vec![0u8; sz];
    let mut nbits = vec![0u8; sz];
    let mut nstate = vec![0u16; sz];
    while sym < 255 && probs > 0 {
        let bits = msb((probs + 1) as i32);
        let cbt = tpos >> 3;
        let msk = (1i32 << (bits + 1)) - 1;
        let mut val = (rd24(dat, cbt) >> (tpos & 7)) & msk;
        let msk1fb = (1i32 << bits) - 1;
        let msv = msk - probs as i32 - 1;
        let sval = val & msk1fb;
        if sval < msv {
            tpos += i64::from(bits);
            val = sval;
        } else {
            tpos += i64::from(bits) + 1;
            if val > msk1fb {
                val -= msv;
            }
        }
        sym += 1;
        val -= 1;
        if let Some(f) = usize::try_from(sym).ok().and_then(|k| freq.get_mut(k)) {
            *f = (val as i16) as u16;
        }
        if val == -1 {
            probs += i64::from(val);
            ht -= 1;
            if let Some(s) = usize::try_from(ht).ok().and_then(|k| syms.get_mut(k)) {
                *s = (sym & 255) as u8;
            }
        } else {
            probs -= i64::from(val);
        }
        if val == 0 {
            loop {
                let rbt = tpos >> 3;
                let re = (rd16(dat, rbt) >> (tpos & 7)) & 3;
                tpos += 2;
                sym += i64::from(re);
                if re != 3 {
                    break;
                }
            }
        }
    }
    if sym > 255 || probs != 0 {
        return err(0);
    }
    let mut sympos = 0i64;
    let sstep = (szi >> 1) + (szi >> 3) + 3;
    let smask = szi - 1;
    for s in 0..=sym {
        let sf = freq.get(s as usize).copied().map_or(0, |v| i32::from(v as i16));
        if sf < 1 {
            if let Some(f) = freq.get_mut(s as usize) {
                *f = (-sf) as u16;
            }
            continue;
        }
        for _ in 0..sf {
            if let Some(x) = syms.get_mut(sympos as usize) {
                *x = (s & 255) as u8;
            }
            let mut guard = 0;
            loop {
                sympos = (sympos + sstep) & smask;
                guard += 1;
                if sympos < ht || guard > 1 << 20 {
                    break;
                }
            }
        }
    }
    if sympos != 0 {
        return err(0);
    }
    for i in 0..sz {
        let k = usize::from(syms.get(i).copied().unwrap_or(0));
        let ns = i32::from(freq.get(k).copied().unwrap_or(0));
        if let Some(f) = freq.get_mut(k) {
            *f = f.wrapping_add(1);
        }
        let nb = al - msb(ns);
        if let Some(x) = nbits.get_mut(i) {
            *x = (nb & 255) as u8;
        }
        if let Some(x) = nstate.get_mut(i) {
            *x = (shl(ns, i64::from(nb)).wrapping_sub(sz as i32)) as u16;
        }
    }
    Ok(((tpos + 7) >> 3, Fse { b: al, s: syms, n: nbits, t: nstate }))
}

fn rhu(dat: &U8, mut bt: i64) -> R<(i64, Hu)> {
    let mut hw = vec![0u8; 256];
    let mut rc = [0u8; 12];
    let mut ri = [0u16; 12];
    let hb = dat.get(bt);
    let mut wc: i64;
    if let Some(hb) = hb.filter(|h| *h < 128) {
        let (ebt, fdt) = rfse(dat, bt + 1, 6)?;
        bt += i64::from(hb);
        let epos = ebt << 3;
        let lb = dat.rd(bt);
        if lb == 0 {
            return err(0);
        }
        let (mut st1, mut st2) = (0i32, 0i32);
        let mut btr1 = fdt.b;
        let mut btr2 = btr1;
        bt += 1;
        let mut fpos = (bt << 3) - 8 + i64::from(msb(lb));
        wc = -1;
        let wset = |hw: &mut Vec<u8>, i: i64, v: u8| {
            if let Some(x) = usize::try_from(i).ok().and_then(|k| hw.get_mut(k)) {
                *x = v;
            }
        };
        let at = |v: &Vec<u8>, i: i32| usize::try_from(i).ok().and_then(|k| v.get(k)).copied().unwrap_or(0);
        loop {
            fpos -= i64::from(btr1);
            if fpos < epos {
                break;
            }
            let cbt = fpos >> 3;
            st1 += (rd16(dat, cbt) >> (fpos & 7)) & (shl(1, i64::from(btr1)) - 1);
            wc += 1;
            wset(&mut hw, wc, at(&fdt.s, st1));
            fpos -= i64::from(btr2);
            if fpos < epos {
                break;
            }
            let cbt = fpos >> 3;
            st2 += (rd16(dat, cbt) >> (fpos & 7)) & (shl(1, i64::from(btr2)) - 1);
            wc += 1;
            wset(&mut hw, wc, at(&fdt.s, st2));
            btr1 = i32::from(at(&fdt.n, st1));
            st1 = usize::try_from(st1).ok().and_then(|k| fdt.t.get(k)).copied().map_or(0, i32::from);
            btr2 = i32::from(at(&fdt.n, st2));
            st2 = usize::try_from(st2).ok().and_then(|k| fdt.t.get(k)).copied().map_or(0, i32::from);
        }
        wc += 1;
        if wc > 255 {
            return err(0);
        }
    } else if let Some(hb) = hb {
        wc = i64::from(hb) - 127;
        let mut i = 0i64;
        while i < wc {
            bt += 1;
            let byte = dat.rd(bt);
            if let Some(x) = hw.get_mut(i as usize) {
                *x = (byte >> 4) as u8;
            }
            if let Some(x) = hw.get_mut(i as usize + 1) {
                *x = (byte & 15) as u8;
            }
            i += 2;
        }
        bt += 1;
    } else {
        // hb undefined: wc is NaN, no weight is read and the table check below fails
        return err(0);
    }
    let mut wes = 0i32;
    for i in 0..wc {
        let wt = i32::from(hw.get(i as usize).copied().unwrap_or(0));
        if wt > 11 {
            return err(0);
        }
        wes = wes.wrapping_add(if wt != 0 { shl(1, i64::from(wt - 1)) } else { 0 });
    }
    let mb = msb(wes) + 1;
    let ts = shl(1, i64::from(mb));
    let rem = ts.wrapping_sub(wes);
    if rem & rem.wrapping_sub(1) != 0 {
        return err(0);
    }
    if let Some(x) = hw.get_mut(wc as usize) {
        *x = (msb(rem) + 1) as u8;
    }
    wc += 1;
    for i in 0..wc {
        let wt = i32::from(hw.get(i as usize).copied().unwrap_or(0));
        let v = if wt != 0 { (mb + 1 - wt) & 255 } else { 0 };
        if let Some(x) = hw.get_mut(i as usize) {
            *x = v as u8;
        }
        if let Some(c) = rc.get_mut(v as usize) {
            *c = c.wrapping_add(1);
        }
    }
    let tsn = ts.max(0) as usize;
    let mut syms = vec![0u8; tsn];
    let mut nb = vec![0u8; tsn];
    // fill(view, value, start, end) over a table of ts entries
    fn fill_tab(t: &mut [u8], v: u8, start: Option<u16>, end: f64) {
        let len = t.len();
        let a = start.map_or(0, |s| rel(f64::from(s), len));
        let b = rel(end, len);
        if a < b {
            if let Some(d) = t.get_mut(a..b) {
                d.fill(v);
            }
        }
    }
    let u16_of = |x: f64| -> u16 { (i32_of(x) & 0xFFFF) as u16 };
    if let Some(r) = ri.get_mut(mb.max(0) as usize) {
        *r = 0;
    }
    let mut i = mb;
    while i > 0 {
        let pv = ri.get(i as usize).copied();
        let val =
            pv.map_or(f64::NAN, f64::from) + rc.get(i as usize).map_or(f64::NAN, |c| f64::from(*c)) * f64::from(shl(1, i64::from(mb - i)));
        if let Some(r) = ri.get_mut((i - 1) as usize) {
            *r = u16_of(val);
        }
        fill_tab(&mut nb, (i & 255) as u8, pv, val);
        i -= 1;
    }
    if i32::from(ri.first().copied().unwrap_or(0)) != ts {
        return err(0);
    }
    for i in 0..wc {
        let bits = i32::from(hw.get(i as usize).copied().unwrap_or(0));
        if bits != 0 {
            let code = ri.get(bits as usize).copied();
            let val = code.map_or(f64::NAN, f64::from) + f64::from(shl(1, i64::from(mb - bits)));
            if let Some(r) = ri.get_mut(bits as usize) {
                *r = u16_of(val);
            }
            fill_tab(&mut syms, (i & 255) as u8, code, val);
        }
    }
    Ok((bt, Hu { n: nb, b: mb, s: syms }))
}

fn defaults() -> &'static (Fse, Fse, Fse, Vec<u8>, Vec<i32>, Vec<u8>, Vec<i32>) {
    static D: std::sync::OnceLock<(Fse, Fse, Fse, Vec<u8>, Vec<i32>, Vec<u8>, Vec<i32>)> = std::sync::OnceLock::new();
    D.get_or_init(|| {
        let mk = |bytes: &[u8], mal: i32| -> Fse {
            match rfse(&U8::from_vec(bytes.to_vec()), 0, mal) {
                Ok((_, f)) => f,
                Err(_) => Fse { b: 0, s: vec![0], n: vec![0], t: vec![0] },
            }
        };
        let dllt = mk(&[81, 16, 99, 140, 49, 198, 24, 99, 12, 33, 196, 24, 99, 102, 102, 134, 70, 146, 4], 6);
        let dmlt = mk(&[33, 20, 196, 24, 99, 140, 33, 132, 16, 66, 8, 33, 132, 16, 66, 8, 33, 68, 68, 68, 68, 68, 68, 68, 68, 36, 9], 6);
        let doct = mk(&[32, 132, 16, 66, 102, 70, 68, 68, 68, 68, 36, 73, 2], 5);
        let bytes = |v: &[i32], n: usize| -> Vec<u8> { v.iter().flat_map(|x| x.to_le_bytes()).take(n).collect() };
        let llb = bytes(&[0, 0, 0, 0, 16843009, 50528770, 134678020, 202050057, 269422093], 36);
        let mlb = bytes(&[0, 0, 0, 0, 0, 0, 0, 0, 16843009, 50528770, 117769220, 185207048, 252579084, 16], 53);
        let b2bl = |b: &[u8], mut s: i32| -> Vec<i32> {
            b.iter()
                .map(|x| {
                    let r = s;
                    s = s.wrapping_add(shl(1, i64::from(*x)));
                    r
                })
                .collect()
        };
        let llbl = b2bl(&llb, 0);
        let mlbl = b2bl(&mlb, 3);
        (dllt, dmlt, doct, llb, llbl, mlb, mlbl)
    })
}
/// `b2bl(b, s)`: baselines from bit counts.
pub fn b2bl(b: &[u8], mut s: i32) -> Vec<i32> {
    b.iter()
        .map(|x| {
            let r = s;
            s = s.wrapping_add(shl(1, i64::from(*x)));
            r
        })
        .collect()
}

fn dhu(dat: &U8, out: &U8, hu: &Hu) -> R<()> {
    let len = dat.len() as i64;
    let ss = out.len() as i64;
    let lb = dat.rd(len - 1);
    let msk = shl(1, i64::from(hu.b)).wrapping_sub(1);
    let eb = -i64::from(hu.b);
    if lb == 0 {
        return err(0);
    }
    let (mut st, mut btr) = (0i32, hu.b);
    let mut pos = (len << 3) - 8 + i64::from(msb(lb)) - i64::from(btr);
    let mut i = -1i64;
    while pos > eb && i < ss {
        let cbt = pos >> 3;
        let val = rd24(dat, cbt) >> (pos & 7);
        st = (shl(st, i64::from(btr)) | val) & msk;
        i += 1;
        let k = usize::try_from(st).unwrap_or(usize::MAX);
        out.set1(i, hu.s.get(k).copied().map_or(0, i32::from));
        btr = hu.n.get(k).copied().map_or(0, i32::from);
        pos -= i64::from(btr);
    }
    if pos != eb || i + 1 != ss {
        return err(0);
    }
    Ok(())
}
fn dhu4(dat: &U8, out: &U8, hu: &Hu) -> R<()> {
    let mut bt = 6i64;
    let ss = out.len() as i64;
    let sz1 = (ss + 3) >> 2;
    let sz2 = sz1 << 1;
    let sz3 = sz1 + sz2;
    let s0 = bt;
    bt += i64::from(dat.rd(0) | (dat.rd(1) << 8));
    dhu(&dat.sub(s0, Some(bt)), &out.sub(0, Some(sz1)), hu)?;
    let s1 = bt;
    bt += i64::from(dat.rd(2) | (dat.rd(3) << 8));
    dhu(&dat.sub(s1, Some(bt)), &out.sub(sz1, Some(sz2)), hu)?;
    let s2 = bt;
    bt += i64::from(dat.rd(4) | (dat.rd(5) << 8));
    dhu(&dat.sub(s2, Some(bt)), &out.sub(sz2, Some(sz3)), hu)?;
    dhu(&dat.sub(bt, None), &out.sub(sz3, None), hu)
}

/// The frame state `rzfh` makes.
struct St {
    b: i64,
    y: f64,
    l: bool,
    w: U8,
    e: f64,
    o: [i32; 3],
    u: i64,
    c: i32,
    m: f64,
    h: Option<Rc<Hu>>,
    t: Option<[Rc<Fse>; 3]>,
}
enum Hdr {
    Frame(Box<St>),
    Skip(i64),
}
fn rzfh(dat: &U8) -> R<Hdr> {
    let n3 = rd24(dat, 0);
    if n3 == 0x2FB528 && dat.get(3) == Some(253) {
        let flg = dat.rd(4);
        let ss = (flg >> 5) & 1;
        let cc = (flg >> 2) & 1;
        let df = flg & 3;
        let fcf = flg >> 6;
        if flg & 8 != 0 {
            return err(0);
        }
        let mut bt = i64::from(6 - ss);
        let db = if df == 3 { 4 } else { i64::from(df) };
        let _di = rb(dat, bt, db);
        bt += db;
        let fsb = if fcf != 0 { i64::from(1 << fcf) } else { i64::from(ss) };
        let fss = i64::from(rb(dat, bt, fsb)) + if fcf == 1 { 256 } else { 0 };
        let mut ws = fss;
        if ss == 0 {
            let wb = shl(1, i64::from(10 + (dat.rd(5) >> 3)));
            ws = i64::from(wb) + i64::from(wb >> 3) * i64::from(dat.rd(5) & 7);
        }
        if ws > 2145386496 {
            return err(1);
        }
        let size = (if fss != 0 { fss } else { ws }) as f64 + 12.0;
        let buf = U8::alloc(size)?;
        buf.set1(0, 1);
        buf.set1(4, 4);
        buf.set1(8, 8);
        return Ok(Hdr::Frame(Box::new(St {
            b: bt + fsb,
            y: 0.0,
            l: false,
            w: buf.sub(12, None),
            e: ws as f64,
            o: [1, 4, 8],
            u: fss,
            c: cc,
            m: (131072i64.min(ws)) as f64,
            h: None,
            t: None,
        })));
    } else if ((n3 >> 4) | (dat.rd(3) << 20)) == 0x184D2A5 {
        return Ok(Hdr::Skip(b4(dat, 4) + 8));
    }
    err(0)
}

fn getf_i(v: &[i32], x: f64) -> Option<i32> {
    if x.is_nan() || x.fract() != 0.0 || x < 0.0 { None } else { v.get(x as usize).copied() }
}

/// `rzb(dat, st, out)`: one block. `Ok(None)` is the JS `return;` (the data ends inside the block).
fn rzb(dat: &U8, st: &mut St, out: Option<&U8>) -> R<Option<U8>> {
    let mut bt = st.b;
    let b0 = dat.rd(bt);
    let btype = (b0 >> 1) & 3;
    st.l = b0 & 1 != 0;
    let sz = i64::from((b0 >> 3) | (dat.rd(bt + 1) << 5) | (dat.rd(bt + 2) << 13));
    bt += 3;
    let ebt = bt + sz;
    let dlen = dat.len() as i64;
    if btype == 1 {
        if bt >= dlen {
            return Ok(None);
        }
        st.b = bt + 1;
        let v = dat.get(bt).map(f64::from);
        if let Some(out) = out {
            out.fill(v, Some(st.y), Some(st.y + sz as f64));
            st.y += sz as f64;
            return Ok(Some(out.clone()));
        }
        let a = U8::alloc(sz as f64)?;
        a.fill(v, None, None);
        return Ok(Some(a));
    }
    if ebt > dlen {
        return Ok(None);
    }
    if btype == 0 {
        st.b = ebt;
        if let Some(out) = out {
            out.set_arr(&dat.sub(bt, Some(ebt)), st.y)?;
            st.y += sz as f64;
            return Ok(Some(out.clone()));
        }
        return Ok(Some(dat.slice(bt as f64, Some(ebt as f64))));
    }
    if btype == 2 {
        let b3 = dat.rd(bt);
        let lbt = b3 & 3;
        let sf = (b3 >> 2) & 3;
        let mut lss = i64::from(b3 >> 4);
        let mut lcs = 0i64;
        let mut s4 = 0i32;
        if lbt < 2 {
            if sf & 1 != 0 {
                bt += 1;
                let a = i64::from(dat.rd(bt) << 4);
                let b = if sf & 2 != 0 {
                    bt += 1;
                    i64::from(dat.rd(bt) << 12)
                } else {
                    0
                };
                lss |= a | b;
            } else {
                lss = i64::from(b3 >> 3);
            }
        } else {
            s4 = sf;
            if sf < 2 {
                bt += 1;
                lss |= i64::from((dat.rd(bt) & 63) << 4);
                let lo = i64::from(dat.rd(bt) >> 6);
                bt += 1;
                lcs = lo | i64::from(dat.rd(bt) << 2);
            } else if sf == 2 {
                bt += 1;
                let a = i64::from(dat.rd(bt) << 4);
                bt += 1;
                lss |= a | i64::from((dat.rd(bt) & 3) << 12);
                let lo = i64::from(dat.rd(bt) >> 2);
                bt += 1;
                lcs = lo | i64::from(dat.rd(bt) << 6);
            } else {
                bt += 1;
                let a = i64::from(dat.rd(bt) << 4);
                bt += 1;
                lss |= a | i64::from((dat.rd(bt) & 63) << 12);
                let lo = i64::from(dat.rd(bt) >> 6);
                bt += 1;
                let m1 = i64::from(dat.rd(bt) << 2);
                bt += 1;
                lcs = lo | m1 | i64::from(dat.rd(bt) << 10);
            }
        }
        bt += 1;
        let mut buf = match out {
            Some(o) => o.subf(st.y, Some(st.y + st.m)),
            None => U8::alloc(st.m)?,
        };
        let mut spl = buf.len() as f64 - lss as f64;
        if lbt == 0 {
            let src = dat.sub(bt, Some(bt + lss));
            bt += lss;
            buf.set_arr(&src, spl)?;
        } else if lbt == 1 {
            let v = dat.get(bt).map(f64::from);
            bt += 1;
            buf.fill(v, Some(spl), None);
        } else {
            let mut hu = st.h.clone();
            if lbt == 2 {
                let (nb, h) = rhu(dat, bt)?;
                lcs += bt - nb;
                bt = nb;
                let h = Rc::new(h);
                st.h = Some(h.clone());
                hu = Some(h);
            } else if hu.is_none() {
                return err(0);
            }
            let Some(hu) = hu else { return err(0) };
            let src = dat.sub(bt, Some(bt + lcs));
            bt += lcs;
            let dst = buf.subf(spl, None);
            if s4 != 0 { dhu4(&src, &dst, &hu)? } else { dhu(&src, &dst, &hu)? }
        }
        let mut ns = i64::from(dat.rd(bt));
        bt += 1;
        if ns != 0 {
            if ns == 255 {
                let a = dat.rd(bt);
                bt += 1;
                let b = dat.rd(bt);
                bt += 1;
                ns = i64::from(a | (b << 8)) + 0x7F00;
            } else if ns > 127 {
                let a = dat.rd(bt);
                bt += 1;
                ns = i64::from(((ns as i32 - 128) << 8) | a);
            }
            let scm = dat.rd(bt);
            bt += 1;
            if scm & 3 != 0 {
                return err(0);
            }
            let d = defaults();
            let mut dts: [Option<Rc<Fse>>; 3] = [None, None, None];
            let dflt = |i: usize| -> Rc<Fse> {
                let f = match i {
                    0 => &d.1,
                    1 => &d.2,
                    _ => &d.0,
                };
                Rc::new(Fse { b: f.b, s: f.s.clone(), n: f.n.clone(), t: f.t.clone() })
            };
            for i in (0..3usize).rev() {
                let md = (scm >> ((i << 1) + 2)) & 3;
                let cur: Rc<Fse> = if md == 1 {
                    let v = dat.rd(bt) as u8;
                    bt += 1;
                    Rc::new(Fse { b: 0, s: vec![v], n: vec![0], t: vec![0] })
                } else if md == 2 {
                    let (nb, f) = rfse(dat, bt, 9 - (i as i32 & 1))?;
                    bt = nb;
                    Rc::new(f)
                } else if md == 3 {
                    match &st.t {
                        Some(t) => t[i].clone(),
                        None => return err(0),
                    }
                } else {
                    dflt(i)
                };
                dts[i] = Some(cur);
            }
            let (Some(mlt), Some(oct), Some(llt)) = (dts[0].clone(), dts[1].clone(), dts[2].clone()) else { return err(0) };
            st.t = Some([mlt.clone(), oct.clone(), llt.clone()]);
            let lb = dat.rd(ebt - 1);
            if lb == 0 {
                return err(0);
            }
            let mut spos = ((ebt << 3) - 8 + i64::from(msb(lb)) - i64::from(llt.b)) as f64;
            let mut oubt = 0.0f64;
            let sh = |spos: f64| i64::from(i32_of(spos));
            let mut cbt = sh(spos) >> 3;
            let mut lst = ((rd16(dat, cbt) >> (sh(spos) & 7)) & (shl(1, i64::from(llt.b)) - 1)) as usize;
            spos -= f64::from(oct.b);
            cbt = sh(spos) >> 3;
            let mut ost = ((rd16(dat, cbt) >> (sh(spos) & 7)) & (shl(1, i64::from(oct.b)) - 1)) as usize;
            spos -= f64::from(mlt.b);
            cbt = sh(spos) >> 3;
            let mut mst = ((rd16(dat, cbt) >> (sh(spos) & 7)) & (shl(1, i64::from(mlt.b)) - 1)) as usize;
            let (llb, llbl, mlb, mlbl) = (&d.3, &d.4, &d.5, &d.6);
            let mut remaining = ns + 1;
            loop {
                remaining -= 1;
                if remaining == 0 {
                    break;
                }
                let llc = llt.s.get(lst).copied().map(usize::from);
                let lbtr = i64::from(llt.n.get(lst).copied().unwrap_or(0));
                let mlc = mlt.s.get(mst).copied().map(usize::from);
                let mbtr = i64::from(mlt.n.get(mst).copied().unwrap_or(0));
                let ofc = i64::from(oct.s.get(ost).copied().unwrap_or(0));
                let obtr = i64::from(oct.n.get(ost).copied().unwrap_or(0));
                spos -= ofc as f64;
                cbt = sh(spos) >> 3;
                let ofp = i64::from(shl(1, ofc));
                let w32 = (rd24(dat, cbt) | dat.rd(cbt + 3).wrapping_shl(24)) as u32;
                let mut off = (ofp + i64::from(((w32 >> (sh(spos) & 7)) as i32) & i32_of((ofp - 1) as f64))) as f64;
                // match length
                let mlbv = mlc.and_then(|c| mlb.get(c).copied());
                match mlbv {
                    Some(v) => spos -= f64::from(v),
                    None => spos = f64::NAN,
                }
                cbt = sh(spos) >> 3;
                let mut ml = match (mlc.and_then(|c| mlbl.get(c).copied()), mlbv) {
                    (Some(base), Some(v)) => f64::from(base) + f64::from((rd24(dat, cbt) >> (sh(spos) & 7)) & (shl(1, i64::from(v)) - 1)),
                    _ => f64::NAN,
                };
                // literal length
                let llbv = llc.and_then(|c| llb.get(c).copied());
                match llbv {
                    Some(v) => spos -= f64::from(v),
                    None => spos = f64::NAN,
                }
                cbt = sh(spos) >> 3;
                let ll = match (llc.and_then(|c| llbl.get(c).copied()), llbv) {
                    (Some(base), Some(v)) => f64::from(base) + f64::from((rd24(dat, cbt) >> (sh(spos) & 7)) & (shl(1, i64::from(v)) - 1)),
                    _ => f64::NAN,
                };
                spos -= lbtr as f64;
                cbt = sh(spos) >> 3;
                lst =
                    usize::from(llt.t.get(lst).copied().unwrap_or(0)) + ((rd16(dat, cbt) >> (sh(spos) & 7)) & (shl(1, lbtr) - 1)) as usize;
                spos -= mbtr as f64;
                cbt = sh(spos) >> 3;
                mst =
                    usize::from(mlt.t.get(mst).copied().unwrap_or(0)) + ((rd16(dat, cbt) >> (sh(spos) & 7)) & (shl(1, mbtr) - 1)) as usize;
                spos -= obtr as f64;
                cbt = sh(spos) >> 3;
                ost =
                    usize::from(oct.t.get(ost).copied().unwrap_or(0)) + ((rd16(dat, cbt) >> (sh(spos) & 7)) & (shl(1, obtr) - 1)) as usize;
                if off > 3.0 {
                    st.o[2] = st.o[1];
                    st.o[1] = st.o[0];
                    off -= 3.0;
                    st.o[0] = i32_of(off);
                } else {
                    let idx = off - if ll != 0.0 { 1.0 } else { 0.0 };
                    if idx != 0.0 && !idx.is_nan() {
                        off = if idx == 3.0 { f64::from(st.o[0]) - 1.0 } else { getf_i(&st.o, idx).map_or(f64::NAN, f64::from) };
                        if idx > 1.0 {
                            st.o[2] = st.o[1];
                        }
                        st.o[1] = st.o[0];
                        st.o[0] = i32_of(off);
                    } else {
                        off = f64::from(st.o[0]);
                    }
                }
                // copy the literals
                let mut i = 0.0f64;
                while i < ll {
                    let v = buf.getf(spl + i);
                    buf.set1f(oubt + i, v);
                    i += 1.0;
                }
                oubt += ll;
                spl += ll;
                let mut stin = oubt - off;
                if stin < 0.0 {
                    let mut len = -stin;
                    let bs = st.e + stin;
                    if len > ml {
                        len = ml;
                    }
                    let mut i = 0.0f64;
                    while i < len {
                        let v = st.w.getf(bs + i);
                        buf.set1f(oubt + i, v);
                        i += 1.0;
                    }
                    oubt += len;
                    ml -= len;
                    stin = 0.0;
                }
                let mut i = 0.0f64;
                while i < ml {
                    let v = buf.getf(stin + i);
                    buf.set1f(oubt + i, v);
                    i += 1.0;
                }
                oubt += ml;
            }
            if oubt != spl {
                while spl < buf.len() as f64 {
                    let v = buf.getf(spl);
                    buf.set1f(oubt, v);
                    oubt += 1.0;
                    spl += 1.0;
                }
            } else {
                oubt = buf.len() as f64;
            }
            if out.is_some() {
                st.y += oubt;
            } else {
                buf = buf.slice(0.0, Some(oubt));
            }
        } else if out.is_some() {
            st.y += lss as f64;
            if spl != 0.0 {
                for i in 0..lss {
                    let v = buf.getf(spl + i as f64);
                    buf.set1f(i as f64, v);
                }
            }
        } else if spl != 0.0 {
            buf = buf.slice(spl, None);
        }
        st.b = ebt;
        return Ok(Some(buf));
    }
    err(2)
}

/// `decompress(dat)`: Zstandard data (any number of frames, skippable frames skipped) to bytes.
pub fn decompress(input: &[u8]) -> Result<Vec<u8>, ZstdError> {
    let mut dat = U8::from_vec(input.to_vec());
    let mut bufs: Vec<U8> = Vec::new();
    let mut ol = 0.0f64;
    while !dat.is_empty() {
        let bt;
        match rzfh(&dat)? {
            Hdr::Frame(mut st) => {
                let mut buf: Option<U8> = None;
                if st.w.len() as i64 == st.u {
                    bufs.push(st.w.clone());
                    buf = Some(st.w.clone());
                    ol += st.u as f64;
                }
                while !st.l {
                    let blk = rzb(&dat, &mut st, buf.as_ref())?;
                    let Some(blk) = blk else { return err(5) };
                    if buf.is_some() {
                        st.e = st.y;
                    } else {
                        ol += blk.len() as f64;
                        st.w.copy_within(0.0, blk.len() as f64);
                        let at = st.w.len() as f64 - blk.len() as f64;
                        st.w.set_arr(&blk, at)?;
                        bufs.push(blk);
                    }
                }
                bt = st.b + i64::from(st.c) * 4;
            }
            Hdr::Skip(n) => bt = n,
        }
        dat = dat.sub(bt, None);
    }
    if bufs.len() == 1 {
        return Ok(bufs[0].to_vec());
    }
    let out = U8::alloc(ol)?;
    let mut b = 0.0f64;
    for chk in &bufs {
        out.set_arr(chk, b)?;
        b += chk.len() as f64;
    }
    Ok(out.to_vec())
}
