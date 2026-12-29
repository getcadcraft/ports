//! exr/piz.js, the decoding side — OpenEXR's PIZ compression: a 16-bit range table (bitmap + LUT), a 2D Haar-like wavelet per
//! channel plane, then a canonical Huffman coder with a run-length pseudo-symbol. The encoder is `exr_write::piz_encode`. Ported
//! from `modelcraft-v0.17.0/app/exr/piz.js`: `piz_decode`, `huf_decode`, `unpack_table`, `reverse_lut`, `wav2d_decode`, `wdec14`,
//! `wdec16` (and the helper `canonical`). Errors are the JavaScript's `Error` texts.

const USHORT_RANGE: usize = 65536;
const BITMAP_SIZE: usize = 8192;
const HUF_ENCSIZE: usize = USHORT_RANGE + 1;
const SHORT_ZEROCODE_RUN: u32 = 59;
const LONG_ZEROCODE_RUN: u32 = 63;
const SHORTEST_LONG_RUN: u32 = 2 + LONG_ZEROCODE_RUN - SHORT_ZEROCODE_RUN;
const MAX_LEN: usize = 52;
const FAST: usize = 12;

/// One channel plane to fill: `data` holds `nx × ny × w` 16-bit words (w = 1 for HALF, 2 for FLOAT/UINT), in file order.
#[derive(Debug)]
pub struct PizPlaneMut<'a> {
    pub data: &'a mut [u16],
    pub nx: usize,
    pub ny: usize,
    pub w: usize,
}

type R<T> = Result<T, String>;

/// `reverseLut(bitmap)`: the table back from the compact range, and the largest value in it.
pub fn reverse_lut(bitmap: &[u8]) -> (Vec<u16>, i64) {
    let mut lut = vec![0u16; USHORT_RANGE];
    let mut k = 0usize;
    for i in 0..USHORT_RANGE {
        if i == 0 || (bitmap.get(i >> 3).copied().unwrap_or(0) & (1 << (i & 7))) != 0 {
            lut[k] = i as u16;
            k += 1;
        }
    }
    (lut, k as i64 - 1)
}

fn s16(v: u16) -> i32 {
    (((v as u32) << 16) as i32) >> 16
}

/// `wdec14(l, h)` → [a, b].
pub fn wdec14(l: u16, h: u16) -> (u16, u16) {
    let ls = s16(l);
    let hs = s16(h);
    let ai = ls + (hs & 1) + (hs >> 1);
    ((ai & 0xffff) as u16, ((ai - hs) & 0xffff) as u16)
}

/// `wdec16(l, h)` → [a, b].
pub fn wdec16(l: u16, h: u16) -> (u16, u16) {
    let bb = (l as i32 - (h as i32 >> 1)) & 0xffff;
    let aa = (h as i32 + bb - 0x8000) & 0xffff;
    (aa as u16, bb as u16)
}

/// `wav2dDecode(a, base, nx, ox, ny, oy, mx)`: in place, words at `a[base + x*ox + y*oy]`.
pub fn wav2d_decode(a: &mut [u16], base: usize, nx: usize, ox: usize, ny: usize, oy: usize, mx: i64) -> R<()> {
    let w14 = mx < (1 << 14);
    let dec: fn(u16, u16) -> (u16, u16) = if w14 { wdec14 } else { wdec16 };
    let (nx, ox, ny, oy, base) = (nx as i64, ox as i64, ny as i64, oy as i64, base as i64);
    let n = nx.min(ny);
    let mut p: i64 = 1;
    while p <= n {
        p <<= 1;
    }
    p >>= 1;
    let mut p2 = p;
    p >>= 1;
    let oob = || "index out of range".to_string();
    macro_rules! at {
        ($i:expr) => {
            *a.get(usize::try_from($i).map_err(|_| oob())?).ok_or_else(oob)?
        };
    }
    macro_rules! put {
        ($i:expr, $v:expr) => {{
            let ix = usize::try_from($i).map_err(|_| oob())?;
            *a.get_mut(ix).ok_or_else(oob)? = $v;
        }};
    }
    while p >= 1 {
        let oy1 = oy * p;
        let oy2 = oy * p2;
        let ox1 = ox * p;
        let ox2 = ox * p2;
        let ey = base + oy * (ny - p2);
        let mut py = base;
        while py <= ey {
            let mut px = py;
            let ex = py + ox * (nx - p2);
            while px <= ex {
                let p01 = px + ox1;
                let p10 = px + oy1;
                let p11 = p10 + ox1;
                let (i00, i10) = dec(at!(px), at!(p10));
                let (i01, i11) = dec(at!(p01), at!(p11));
                let (r00, r01) = dec(i00, i01);
                let (r10, r11) = dec(i10, i11);
                put!(px, r00);
                put!(p01, r01);
                put!(p10, r10);
                put!(p11, r11);
                px += ox2;
            }
            if nx & p != 0 {
                let p10 = px + oy1;
                let (i00, i10) = dec(at!(px), at!(p10));
                put!(px, i00);
                put!(p10, i10);
            }
            py += oy2;
        }
        if ny & p != 0 {
            let mut px = py;
            let ex = py + ox * (nx - p2);
            while px <= ex {
                let p01 = px + ox1;
                let (i00, i01) = dec(at!(px), at!(p01));
                put!(px, i00);
                put!(p01, i01);
                px += ox2;
            }
        }
        p2 = p;
        p >>= 1;
    }
    Ok(())
}

/// `canonical(lengths, im, iM)`: codes from lengths (shorter codes are numerically higher; same length → in symbol order).
fn canonical(lengths: &[u8], im: usize, i_max: usize) -> Vec<u64> {
    let mut n = vec![0u64; MAX_LEN + 8];
    for &l in &lengths[im..=i_max] {
        n[l as usize] += 1;
    }
    let mut c: u64 = 0;
    for i in (1..=58usize).rev() {
        let cnt = if i <= MAX_LEN { n[i] } else { 0 };
        let nc = (c + cnt) / 2;
        n[i] = c;
        c = nc;
    }
    let mut codes = vec![0u64; HUF_ENCSIZE];
    for i in im..=i_max {
        let l = lengths[i] as usize;
        if l > 0 {
            codes[i] = n[l];
            n[l] += 1;
        }
    }
    codes
}

/// `unpackTable(src, pos, end, im, iM)`: the 6-bit code lengths and the position after them.
pub fn unpack_table(src: &[u8], pos: usize, end: usize, im: usize, i_max: usize) -> R<(Vec<u8>, usize)> {
    let mut lengths = vec![0u8; HUF_ENCSIZE];
    let mut pos = pos;
    let mut c: u32 = 0;
    let mut lc: u32 = 0;
    let mut get = |nb: u32, pos: &mut usize| -> R<u32> {
        while lc < nb {
            if *pos >= end {
                return Err("code table cut short".into());
            }
            c = (c << 8) | src.get(*pos).copied().unwrap_or(0) as u32;
            *pos += 1;
            lc += 8;
        }
        lc -= nb;
        let v = (c >> lc) & ((1u32 << nb) - 1);
        c &= (1u32 << lc) - 1;
        Ok(v)
    };
    let mut i = im;
    while i <= i_max {
        let l = get(6, &mut pos)?;
        if l == LONG_ZEROCODE_RUN {
            let run = (get(8, &mut pos)? + SHORTEST_LONG_RUN) as usize;
            if i + run > i_max + 1 {
                return Err("code table run too long".into());
            }
            i += run - 1;
        } else if l >= SHORT_ZEROCODE_RUN {
            let run = (l - SHORT_ZEROCODE_RUN + 2) as usize;
            if i + run > i_max + 1 {
                return Err("code table run too long".into());
            }
            i += run - 1;
        } else {
            if l as usize > MAX_LEN {
                return Err(format!("code longer than {MAX_LEN} bits"));
            }
            lengths[i] = l as u8;
        }
        i += 1;
    }
    Ok((lengths, pos))
}

fn u32_le(src: &[u8], at: usize) -> u32 {
    let b = |k: usize| src.get(at + k).copied().unwrap_or(0) as u32;
    b(0) | (b(1) << 8) | (b(2) << 16) | (b(3) << 24)
}

/// `hufDecode(src, start, nCompressed, out)`: fills `out` with the decoded 16-bit symbols.
pub fn huf_decode(src: &[u8], start: usize, n_compressed: usize, out: &mut [u16]) -> R<()> {
    if n_compressed < 20 {
        if !out.is_empty() {
            return Err("Huffman data too short".into());
        }
        return Ok(());
    }
    if start + n_compressed > src.len() {
        return Err("Offset is outside the bounds of the DataView".into());
    }
    let im = u32_le(src, start) as usize;
    let i_max = u32_le(src, start + 4) as usize;
    let n_bits = u32_le(src, start + 12) as u64;
    if im >= HUF_ENCSIZE || i_max >= HUF_ENCSIZE || im > i_max {
        return Err("bad symbol range".into());
    }
    let end = start + n_compressed;
    let (lengths, data_start) = unpack_table(src, start + 20, end, im, i_max)?;
    if data_start as u64 + n_bits.div_ceil(8) > end as u64 {
        return Err("codes cut short".into());
    }
    let codes = canonical(&lengths, im, i_max);
    let mut fast = vec![-1i32; 1 << FAST];
    let mut fast_len = vec![0u8; 1 << FAST];
    let mut first = vec![0u64; MAX_LEN + 1];
    let mut count = vec![0u32; MAX_LEN + 1];
    let mut by_sym: Vec<Vec<usize>> = vec![Vec::new(); MAX_LEN + 1];
    for i in im..=i_max {
        let l = lengths[i] as usize;
        if l == 0 {
            continue;
        }
        let code = codes[i];
        if l <= FAST {
            let lo = (code as usize) << (FAST - l);
            let hi = lo + (1usize << (FAST - l));
            if hi > (1 << FAST) {
                return Err("bad code table".into());
            }
            for j in lo..hi {
                if fast[j] != -1 {
                    return Err("codes overlap".into());
                }
                fast[j] = i as i32;
                fast_len[j] = l as u8;
            }
        } else {
            if by_sym[l].is_empty() {
                first[l] = code;
            }
            by_sym[l].push(i);
            count[l] += 1;
        }
    }
    let rlc = i_max;
    let no = out.len();
    let mut op = 0usize;
    let mut bit: u64 = 0;
    let byte_at = |b: u64| -> u32 { src.get(data_start + (b >> 3) as usize).copied().unwrap_or(0) as u32 };
    let peek = |bit: u64, n: usize| -> u64 {
        let mut v: u64 = 0;
        let mut k = 0usize;
        while k < n {
            let b = bit + k as u64;
            if b >= n_bits {
                v *= 1u64 << (n - k);
                break;
            }
            let off = (b & 7) as usize;
            let take = (8 - off).min(n - k);
            v = v * (1u64 << take) + ((byte_at(b) >> (8 - off - take)) & ((1u32 << take) - 1)) as u64;
            k += take;
        }
        v
    };
    while bit < n_bits {
        let sym: usize;
        let j = peek(bit, FAST) as usize;
        if fast[j] != -1 {
            if bit + fast_len[j] as u64 > n_bits {
                return Err("code past the end".into());
            }
            sym = fast[j] as usize;
            bit += fast_len[j] as u64;
        } else {
            let mut v = j as u64;
            let mut l = FAST;
            let mut b = bit + FAST as u64;
            let mut found: Option<usize> = None;
            loop {
                l += 1;
                if l > MAX_LEN || b >= n_bits {
                    break;
                }
                v = v * 2 + ((byte_at(b) >> (7 - (b & 7))) & 1) as u64;
                b += 1;
                if count[l] > 0 && v >= first[l] && v < first[l] + count[l] as u64 {
                    found = Some(by_sym[l][(v - first[l]) as usize]);
                    break;
                }
            }
            let Some(s) = found else { return Err("bad code".into()) };
            sym = s;
            bit = b;
        }
        if sym == rlc {
            if bit + 8 > n_bits {
                return Err("run past the end".into());
            }
            let cs = peek(bit, 8) as usize;
            bit += 8;
            if op == 0 {
                return Err("run with nothing before it".into());
            }
            if op + cs > no {
                return Err("decodes to too many values".into());
            }
            let s = out[op - 1];
            for _ in 0..cs {
                out[op] = s;
                op += 1;
            }
        } else {
            if op >= no {
                return Err("decodes to too many values".into());
            }
            out[op] = sym as u16;
            op += 1;
        }
    }
    if op != no {
        return Err(format!("decodes to {op} values, not {no}"));
    }
    Ok(())
}

/// `pizDecode(src, planes)`: fills the planes' data or says why the block is damaged.
pub fn piz_decode(src: &[u8], planes: &mut [PizPlaneMut]) -> R<()> {
    let total: usize = planes.iter().map(|p| p.data.len()).sum();
    if src.len() < 4 {
        return Err("block too short".into());
    }
    let min_nz = (src[0] as usize) | ((src[1] as usize) << 8);
    let max_nz = (src[2] as usize) | ((src[3] as usize) << 8);
    if max_nz >= BITMAP_SIZE {
        return Err("bad bitmap range".into());
    }
    let mut bitmap = vec![0u8; BITMAP_SIZE];
    let mut pos = 4usize;
    if min_nz <= max_nz {
        let n = max_nz - min_nz + 1;
        if pos + n > src.len() {
            return Err("bitmap cut short".into());
        }
        bitmap[min_nz..min_nz + n].copy_from_slice(&src[pos..pos + n]);
        pos += n;
    }
    let (lut, max) = reverse_lut(&bitmap);
    if pos + 4 > src.len() {
        return Err("length cut short".into());
    }
    let huf_bytes = u32_le(src, pos) as usize;
    pos += 4;
    if pos + huf_bytes > src.len() {
        return Err("Huffman data cut short".into());
    }
    let mut all = vec![0u16; total];
    huf_decode(src, pos, huf_bytes, &mut all)?;
    let mut off = 0usize;
    for p in planes.iter() {
        for j in 0..p.w {
            wav2d_decode(&mut all, off + j, p.nx, p.w, p.ny, p.w * p.nx, max)?;
        }
        off += p.data.len();
    }
    off = 0;
    for p in planes.iter_mut() {
        for i in 0..p.data.len() {
            p.data[i] = lut[all[off + i] as usize];
        }
        off += p.data.len();
    }
    Ok(())
}
