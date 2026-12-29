//! `inflateZlib` and `adler32` of exr/zlib.js (the copy 3dm/zlib.js is the same bytes): a zlib stream (RFC 1950) around
//! deflate (RFC 1951), capped at the size the caller expects. The reader keeps the JavaScript's bit buffer rules, so
//! the position where it thinks the stream ends (and so whether it compares the Adler-32) is the same.

const LEN_BASE: [usize; 29] =
    [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LEN_EXTRA: [u32; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DIST_BASE: [usize; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385,
    24577,
];
const DIST_EXTRA: [u32; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];
const CL_ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
const FAST: u32 = 9;

struct Table {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

fn build_table(lengths: &[u8]) -> Result<Table, String> {
    let mut counts = [0u16; 16];
    for &l in lengths {
        counts[usize::from(l)] += 1;
    }
    counts[0] = 0;
    let mut left: i32 = 1;
    for len in 1..=15 {
        left = left * 2 - i32::from(counts[len]);
        if left < 0 {
            return Err("over-subscribed code".into());
        }
    }
    let mut offs = [0u16; 16];
    for len in 1..15 {
        offs[len + 1] = offs[len] + counts[len];
    }
    let mut symbols = vec![0u16; lengths.len()];
    for (i, &l) in lengths.iter().enumerate() {
        if l != 0 {
            let o = usize::from(offs[usize::from(l)]);
            if let Some(s) = symbols.get_mut(o) {
                *s = i as u16;
            }
            offs[usize::from(l)] += 1;
        }
    }
    Ok(Table { counts, symbols })
}

fn fixed_tables() -> Result<(Table, Table), String> {
    let mut l = [0u8; 288];
    for (i, v) in l.iter_mut().enumerate() {
        *v = if i < 144 {
            8
        } else if i < 256 {
            9
        } else if i < 280 {
            7
        } else {
            8
        };
    }
    Ok((build_table(&l)?, build_table(&[5u8; 30])?))
}

struct Bits<'a> {
    src: &'a [u8],
    pos: usize,
    buf: u64,
    cnt: u32,
}

impl Bits<'_> {
    fn need(&mut self, n: u32) -> Result<(), String> {
        while self.cnt < n {
            let Some(&b) = self.src.get(self.pos) else { return Err("cut short".into()) };
            self.pos += 1;
            self.buf |= u64::from(b) << self.cnt;
            self.cnt += 8;
        }
        Ok(())
    }
    fn bits(&mut self, n: u32) -> Result<usize, String> {
        self.need(n)?;
        let v = (self.buf & ((1u64 << n) - 1)) as usize;
        self.buf >>= n;
        self.cnt -= n;
        Ok(v)
    }
    fn decode(&mut self, t: &Table) -> Result<usize, String> {
        while self.cnt < FAST && self.pos < self.src.len() {
            self.buf |= u64::from(self.src[self.pos]) << self.cnt;
            self.pos += 1;
            self.cnt += 8;
        }
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for len in 1..=15 {
            code |= self.bits(1)? as i32;
            let count = i32::from(t.counts[len]);
            if code - count < first {
                let at = usize::try_from(index + (code - first)).map_err(|_| "bad code".to_string())?;
                return t.symbols.get(at).map(|s| usize::from(*s)).ok_or_else(|| "bad code".to_string());
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Err("bad code".into())
    }
}

/// `adler32(b)`.
pub fn adler32(b: &[u8]) -> u32 {
    let (mut a, mut s) = (1u32, 0u32);
    for chunk in b.chunks(5552) {
        for &x in chunk {
            a += u32::from(x);
            s += a;
        }
        a %= 65521;
        s %= 65521;
    }
    (s << 16) | a
}

/// `inflateRaw(src, start, out)`: the unpacked bytes and the position the reader stopped at.
fn inflate_raw(src: &[u8], start: usize, cap: usize) -> Result<(Vec<u8>, usize), String> {
    let mut out: Vec<u8> = Vec::new();
    let mut br = Bits { src, pos: start, buf: 0, cnt: 0 };
    loop {
        let last = br.bits(1)?;
        let ty = br.bits(2)?;
        if ty == 0 {
            br.buf = 0;
            br.cnt = 0;
            let p = br.pos;
            if p + 4 > src.len() {
                return Err("cut short".into());
            }
            let len = usize::from(src[p]) | (usize::from(src[p + 1]) << 8);
            let nlen = usize::from(src[p + 2]) | (usize::from(src[p + 3]) << 8);
            br.pos += 4;
            if (len ^ 0xffff) != nlen {
                return Err("stored block length".into());
            }
            if br.pos + len > src.len() {
                return Err("cut short".into());
            }
            if out.len() + len > cap {
                return Err("unpacks larger than expected".into());
            }
            out.extend_from_slice(&src[br.pos..br.pos + len]);
            br.pos += len;
        } else if ty == 1 || ty == 2 {
            let (lit, dist) = if ty == 1 {
                fixed_tables()?
            } else {
                let nlen = br.bits(5)? + 257;
                let ndist = br.bits(5)? + 1;
                let ncode = br.bits(4)? + 4;
                if nlen > 286 || ndist > 30 {
                    return Err("bad counts".into());
                }
                let mut cl = [0u8; 19];
                for &o in CL_ORDER.iter().take(ncode) {
                    cl[o] = br.bits(3)? as u8;
                }
                let clt = build_table(&cl)?;
                let mut lens = vec![0u8; nlen + ndist];
                let mut i = 0usize;
                while i < nlen + ndist {
                    let sym = br.decode(&clt)?;
                    if sym < 16 {
                        lens[i] = sym as u8;
                        i += 1;
                    } else {
                        let (rep, val) = if sym == 16 {
                            if i == 0 {
                                return Err("repeat with no length".into());
                            }
                            (3 + br.bits(2)?, lens[i - 1])
                        } else if sym == 17 {
                            (3 + br.bits(3)?, 0)
                        } else {
                            (11 + br.bits(7)?, 0)
                        };
                        if i + rep > nlen + ndist {
                            return Err("too many lengths".into());
                        }
                        for _ in 0..rep {
                            lens[i] = val;
                            i += 1;
                        }
                    }
                }
                if lens[256] == 0 {
                    return Err("no end-of-block code".into());
                }
                (build_table(&lens[..nlen])?, build_table(&lens[nlen..])?)
            };
            loop {
                let sym = br.decode(&lit)?;
                if sym < 256 {
                    if out.len() >= cap {
                        return Err("unpacks larger than expected".into());
                    }
                    out.push(sym as u8);
                } else if sym == 256 {
                    break;
                } else {
                    let li = sym - 257;
                    if li >= 29 {
                        return Err("bad length code".into());
                    }
                    let len = LEN_BASE[li] + br.bits(LEN_EXTRA[li])?;
                    let di = br.decode(&dist)?;
                    if di >= 30 {
                        return Err("bad distance code".into());
                    }
                    let d = DIST_BASE[di] + br.bits(DIST_EXTRA[di])?;
                    if d > out.len() {
                        return Err("distance too far back".into());
                    }
                    if out.len() + len > cap {
                        return Err("unpacks larger than expected".into());
                    }
                    for _ in 0..len {
                        let b = out[out.len() - d];
                        out.push(b);
                    }
                }
            }
        } else {
            return Err("bad block type".into());
        }
        if last == 1 {
            break;
        }
    }
    Ok((out, br.pos))
}

/// `inflateZlib(src, size)`: exactly `size` bytes, or the JavaScript's error text.
pub fn inflate_zlib(src: &[u8], size: usize) -> Result<Vec<u8>, String> {
    if src.len() < 6 {
        return Err("too short".into());
    }
    let (cmf, flg) = (usize::from(src[0]), usize::from(src[1]));
    if (cmf & 15) != 8 || (cmf >> 4) > 7 || ((cmf << 8) | flg) % 31 != 0 {
        return Err("not a zlib stream".into());
    }
    if flg & 0x20 != 0 {
        return Err("preset dictionary".into());
    }
    let (out, pos) = inflate_raw(src, 2, size)?;
    if out.len() != size {
        return Err(format!("unpacks to {} bytes, not {}", out.len(), size));
    }
    if pos + 4 <= src.len() {
        let want = (u32::from(src[pos]) << 24) | (u32::from(src[pos + 1]) << 16) | (u32::from(src[pos + 2]) << 8) | u32::from(src[pos + 3]);
        if adler32(&out) != want {
            return Err("checksum".into());
        }
    }
    Ok(out)
}

/// `inflateRawSized(src, size)` (3dm/zlib.js): a raw RFC 1951 stream into exactly `size` bytes, or the JavaScript's error text.
pub fn inflate_raw_sized(src: &[u8], size: usize) -> Result<Vec<u8>, String> {
    let (out, _) = inflate_raw(src, 0, size)?;
    if out.len() != size {
        return Err(format!("unpacks to {} bytes, not {}", out.len(), size));
    }
    Ok(out)
}
