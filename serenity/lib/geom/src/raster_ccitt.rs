//! raster/ccitt.js (0.17.0) — CCITT Group 4 (ITU-T T.6, TIFF compression 4) decoding for scanned drawings. The code tables are
//! those of ITU-T T.4 / T.6; the decoder is the JS's. 1 bit per pixel in, a row of 0/1 out.

use std::sync::OnceLock;

const WT: &str = "00110101 000111 0111 1000 1011 1100 1110 1111 10011 10100 00111 01000 001000 000011 110100 110101 101010 101011 0100111 0001100 0001000 0010111 0000011 0000100 0101000 0101011 0010011 0100100 0011000 00000010 00000011 00011010 00011011 00010010 00010011 00010100 00010101 00010110 00010111 00101000 00101001 00101010 00101011 00101100 00101101 00000100 00000101 00001010 00001011 01010010 01010011 01010100 01010101 00100100 00100101 01011000 01011001 01011010 01011011 01001010 01001011 00110010 00110011 00110100";
const WM: &str = "11011 10010 010111 0110111 00110110 00110111 01100100 01100101 01101000 01100111 011001100 011001101 011010010 011010011 011010100 011010101 011010110 011010111 011011000 011011001 011011010 011011011 010011000 010011001 010011010 011000 010011011";
const BT: &str = "0000110111 010 11 10 011 0011 0010 00011 000101 000100 0000100 0000101 0000111 00000100 00000111 000011000 0000010111 0000011000 0000001000 00001100111 00001101000 00001101100 00000110111 00000101000 00000010111 00000011000 000011001010 000011001011 000011001100 000011001101 000001101000 000001101001 000001101010 000001101011 000011010010 000011010011 000011010100 000011010101 000011010110 000011010111 000001101100 000001101101 000011011010 000011011011 000001010100 000001010101 000001010110 000001010111 000001100100 000001100101 000001010010 000001010011 000000100100 000000110111 000000111000 000000100111 000000101000 000001011000 000001011001 000000101011 000000101100 000001011010 000001100110 000001100111";
const BM: &str = "0000001111 000011001000 000011001001 000001011011 000000110011 000000110100 000000110101 0000001101100 0000001101101 0000001001010 0000001001011 0000001001100 0000001001101 0000001110010 0000001110011 0000001110100 0000001110101 0000001110110 0000001110111 0000001010010 0000001010011 0000001010100 0000001010101 0000001011010 0000001011011 0000001100100 0000001100101";
const EXT: &str = "00000001000 00000001100 00000001101 000000010010 000000010011 000000010100 000000010101 000000010110 000000010111 000000011100 000000011101 000000011110 000000011111";

/// A decoding table: a code of up to 13 bits → (length << 16 | run), indexed by the 13-bit window; −1 = no code.
fn table(term: &str, makeup: &str) -> Vec<i32> {
    let mut t = vec![-1i32; 1 << 13];
    let mut put = |code: &str, run: i32| {
        let n = code.len();
        let v = usize::from_str_radix(code, 2).unwrap_or(0) << (13 - n);
        for k in 0..(1usize << (13 - n)) {
            if let Some(c) = t.get_mut(v + k) {
                *c = ((n as i32) << 16) | run;
            }
        }
    };
    for (i, c) in term.split(' ').enumerate() {
        put(c, i as i32);
    }
    for (i, c) in makeup.split(' ').enumerate() {
        put(c, 64 * (i as i32 + 1));
    }
    for (i, c) in EXT.split(' ').enumerate() {
        put(c, 1792 + 64 * i as i32);
    }
    t
}
fn tables() -> &'static (Vec<i32>, Vec<i32>) {
    static T: OnceLock<(Vec<i32>, Vec<i32>)> = OnceLock::new();
    T.get_or_init(|| (table(WT, WM), table(BT, BM)))
}

/// What `decodeG4` returns: `data` has `width · height` cells, 1 = black (ink) unless `black_is_1` was false; `rows` is how many
/// rows were decoded (a damaged or cut-off stream gives the rows it could decode).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct G4 {
    pub data: Vec<u8>,
    pub rows: usize,
}

fn at(v: &[i64], i: usize) -> i64 {
    v.get(i).copied().unwrap_or(0)
}
fn put(v: &mut [i64], i: usize, x: i64) {
    if let Some(c) = v.get_mut(i) {
        *c = x;
    }
}

/// `decodeG4(src, width, height, {blackIs1})`.
pub fn decode_g4(src: &[u8], width: usize, height: usize, black_is_1: bool) -> G4 {
    let mut out = vec![0u8; width * height];
    let w = width as i64;
    let mut pos: usize = 0;
    let nbits = src.len() * 8;
    let peek = |pos: usize, n: usize| -> usize {
        let byte = pos >> 3;
        let b = |k: usize| usize::from(src.get(byte + k).copied().unwrap_or(0));
        let v = (b(0) << 16) | (b(1) << 8) | b(2);
        (v >> (24 - (pos & 7) - n)) & ((1usize << n) - 1)
    };
    let (white, black_t) = tables();
    let mut refl = vec![0i64; width + 3];
    let mut cur = vec![0i64; width + 3];
    put(&mut refl, 0, w);
    put(&mut refl, 1, w);
    let mut nref = 0usize;
    let mut rows = 0usize;
    let run = |pos: &mut usize, black: bool| -> i64 {
        let mut total = 0i64;
        loop {
            let e = (if black { black_t } else { white }).get(peek(*pos, 13)).copied().unwrap_or(-1);
            if e < 0 {
                return -1;
            }
            *pos += (e >> 16) as usize;
            let r = i64::from(e & 0xffff);
            total += r;
            if r < 64 {
                return total;
            }
            if *pos > nbits {
                return -1;
            }
        }
    };
    'decode: for y in 0..height {
        if pos >= nbits {
            break;
        }
        let (mut a0, mut ncur, mut black) = (-1i64, 0usize, false);
        let mut bi = 0usize;
        while a0 < w {
            // b1: the first changing element on the reference line right of a0 and of opposite colour to a0's colour
            while bi > 0 && at(&refl, bi - 1) > a0 {
                bi -= 1;
            }
            while bi < nref && (at(&refl, bi) <= a0 || ((bi & 1) == 0) == black) {
                bi += 1;
            }
            let b1 = if bi < nref { at(&refl, bi) } else { w };
            let b2 = if bi + 1 < nref { at(&refl, bi + 1) } else { w };
            let c3 = peek(pos, 3);
            if peek(pos, 1) == 1 {
                pos += 1;
                a0 = b1;
                put(&mut cur, ncur, a0);
                ncur += 1;
                black = !black;
            } else if c3 == 3 {
                pos += 3;
                a0 = b1 + 1;
                put(&mut cur, ncur, a0);
                ncur += 1;
                black = !black;
            } else if c3 == 2 {
                pos += 3;
                a0 = b1 - 1;
                put(&mut cur, ncur, a0);
                ncur += 1;
                black = !black;
            } else if c3 == 1 {
                pos += 3;
                let r1 = run(&mut pos, black);
                let r2 = run(&mut pos, !black);
                if r1 < 0 || r2 < 0 {
                    break 'decode;
                }
                let s = a0.max(0);
                put(&mut cur, ncur, w.min(s + r1));
                put(&mut cur, ncur + 1, w.min(s + r1 + r2));
                ncur += 2;
                a0 = w.min(s + r1 + r2);
            } else if peek(pos, 4) == 1 {
                pos += 4;
                a0 = b2;
            } else if peek(pos, 6) == 3 {
                pos += 6;
                a0 = b1 + 2;
                put(&mut cur, ncur, a0);
                ncur += 1;
                black = !black;
            } else if peek(pos, 6) == 2 {
                pos += 6;
                a0 = b1 - 2;
                put(&mut cur, ncur, a0);
                ncur += 1;
                black = !black;
            } else if peek(pos, 7) == 3 {
                pos += 7;
                a0 = b1 + 3;
                put(&mut cur, ncur, a0);
                ncur += 1;
                black = !black;
            } else if peek(pos, 7) == 2 {
                pos += 7;
                a0 = b1 - 3;
                put(&mut cur, ncur, a0);
                ncur += 1;
                black = !black;
            } else {
                break 'decode; // EOFB, an extension, or damage
            }
            if ncur > width + 1 || a0 < -1 {
                break 'decode;
            }
        }
        // paint the row: changes alternate white → black → white …
        let base = y * width;
        let (mut x, mut is_black) = (0usize, false);
        for k in 0..=ncur {
            let e = if k < ncur { (x as i64).max(w.min(at(&cur, k))) as usize } else { width };
            if is_black {
                for c in out.iter_mut().skip(base + x).take(e.saturating_sub(x)) {
                    *c = 1;
                }
            }
            x = e;
            is_black = !is_black;
        }
        // the coding line becomes the reference
        let mut m = 0usize;
        for k in 0..ncur {
            let v = 0i64.max(w.min(at(&cur, k)));
            if v >= w {
                break;
            }
            put(&mut cur, m, v);
            m += 1;
        }
        std::mem::swap(&mut refl, &mut cur);
        nref = m;
        put(&mut refl, nref, w);
        put(&mut refl, nref + 1, w);
        rows += 1;
    }
    if !black_is_1 {
        for c in &mut out {
            *c ^= 1;
        }
    }
    G4 { data: out, rows }
}
