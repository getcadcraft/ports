//! io/tga.js: Truevision TGA pictures (common in FBX and OBJ material folders) turned into PNG, from the published
//! "Truevision TGA File Format Specification" (version 2.0): an 18-byte header, the id, the colour map, the pixels.

use cc_m3d::pt_output::{crc32, deflate_zlib};

/// Most pixels a TGA may have (`MAX`).
const MAX: usize = 1 << 26;

/// A decoded picture: `rgba` holds `width * height * 4` bytes.
#[derive(Clone, Debug, PartialEq)]
pub struct Rgba {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// `colour(b, p, bits)`: BGR(A) at `p` in `bits` → [r, g, b, a]; 15 / 16 bits are x RRRRR GGGGG BBBBB.
fn colour(b: &[u8], p: usize, bits: u8) -> [u8; 4] {
    let g = |k: usize| b.get(p + k).copied().unwrap_or(0);
    if bits == 24 {
        return [g(2), g(1), g(0), 255];
    }
    if bits == 32 {
        return [g(2), g(1), g(0), g(3)];
    }
    let v = u32::from(g(0)) | (u32::from(g(1)) << 8);
    let c = |s: u32| u8::try_from(((v >> s) & 31) * 255 / 31).unwrap_or(255);
    [c(10), c(5), c(0), 255]
}

/// `decodeTga(bytes)` → the picture, or None when it is not a TGA this reads.
pub fn decode_tga(b: &[u8]) -> Option<Rgba> {
    if b.len() < 18 {
        return None;
    }
    let id_len = usize::from(b[0]);
    let cm_type = b[1];
    let ty = b[2];
    let cm_first = usize::from(b[3]) | (usize::from(b[4]) << 8);
    let cm_len = usize::from(b[5]) | (usize::from(b[6]) << 8);
    let cm_bits = b[7];
    let w = usize::from(b[12]) | (usize::from(b[13]) << 8);
    let h = usize::from(b[14]) | (usize::from(b[15]) << 8);
    let bpp = b[16];
    let desc = b[17];
    if ![1, 2, 3, 9, 10, 11].contains(&ty) || w == 0 || h == 0 || w * h > MAX || cm_type > 1 {
        return None;
    }
    let rle = ty >= 9;
    let kind = ty & 3;
    if kind == 2 && ![15, 16, 24, 32].contains(&bpp) {
        return None;
    }
    if kind == 3 && ![8, 16].contains(&bpp) {
        return None;
    }
    if kind == 1 && ((bpp != 8 && bpp != 16) || cm_type != 1) {
        return None;
    }
    let mut p = 18 + id_len;
    let mut map: Vec<[u8; 4]> = Vec::new();
    if cm_type == 1 {
        let eb = usize::from(cm_bits).div_ceil(8);
        if p + cm_len * eb > b.len() {
            return None;
        }
        for i in 0..cm_len {
            map.push(colour(b, p + i * eb, cm_bits));
        }
        p += cm_len * eb;
    }
    let pb = usize::from(bpp).div_ceil(8);
    let n = w * h;
    let mut px = vec![0u8; n * pb];
    if !rle {
        if p + n * pb > b.len() {
            return None;
        }
        px.copy_from_slice(b.get(p..p + n * pb)?);
    } else {
        let mut o = 0usize;
        while o < n * pb {
            let c = *b.get(p)?;
            p += 1;
            let count = usize::from(c & 0x7f) + 1;
            if o + count * pb > n * pb {
                return None;
            }
            if c & 0x80 != 0 {
                let src = b.get(p..p + pb)?;
                for _ in 0..count {
                    px.get_mut(o..o + pb)?.copy_from_slice(src);
                    o += pb;
                }
                p += pb;
            } else {
                let src = b.get(p..p + count * pb)?;
                px.get_mut(o..o + count * pb)?.copy_from_slice(src);
                o += count * pb;
                p += count * pb;
            }
        }
    }
    let mut rgba = vec![0u8; n * 4];
    let top = desc & 0x20 != 0;
    let right = desc & 0x10 != 0;
    for y in 0..h {
        for x in 0..w {
            let sx = if right { w - 1 - x } else { x };
            let sy = if top { y } else { h - 1 - y };
            let s = (sy * w + sx) * pb;
            let c: [u8; 4] = if kind == 2 {
                colour(&px, s, bpp)
            } else if kind == 3 {
                let g = px.get(s).copied().unwrap_or(0);
                [g, g, g, if bpp == 16 { px.get(s + 1).copied().unwrap_or(0) } else { 255 }]
            } else {
                let raw = if bpp == 16 {
                    usize::from(px.get(s).copied().unwrap_or(0)) | (usize::from(px.get(s + 1).copied().unwrap_or(0)) << 8)
                } else {
                    usize::from(px.get(s).copied().unwrap_or(0))
                };
                // `map[i] || [0, 0, 0, 255]`: an index below the first entry or past the map
                raw.checked_sub(cm_first).and_then(|i| map.get(i)).copied().unwrap_or([0, 0, 0, 255])
            };
            let o = (y * w + x) * 4;
            rgba.get_mut(o..o + 4)?.copy_from_slice(&c);
        }
    }
    Some(Rgba { width: w, height: h, rgba })
}

fn chunk(ty: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + data.len());
    out.extend_from_slice(&u32::try_from(data.len()).unwrap_or(u32::MAX).to_be_bytes());
    out.extend_from_slice(ty);
    out.extend_from_slice(data);
    let crc = crc32(out.get(4..).unwrap_or(&[]));
    out.extend_from_slice(&crc.to_be_bytes());
    out
}

/// `encodePng(width, height, rgba)`: 8-bit RGBA, one IDAT, filter 0 rows.
pub fn encode_png(w: usize, h: usize, rgba: &[u8]) -> Vec<u8> {
    let stride = w * 4;
    let mut raw = vec![0u8; h * (stride + 1)];
    for y in 0..h {
        if let (Some(dst), Some(src)) = (raw.get_mut(y * (stride + 1) + 1..(y + 1) * (stride + 1)), rgba.get(y * stride..(y + 1) * stride))
        {
            dst.copy_from_slice(src);
        }
    }
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&u32::try_from(w).unwrap_or(0).to_be_bytes());
    ihdr.extend_from_slice(&u32::try_from(h).unwrap_or(0).to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut out = vec![0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
    out.extend(chunk(b"IHDR", &ihdr));
    out.extend(chunk(b"IDAT", &deflate_zlib(&raw, 1)));
    out.extend(chunk(b"IEND", &[]));
    out
}

/// `tgaToPng(bytes)` → the PNG, or None when it is not a TGA this reads.
pub fn tga_to_png(bytes: &[u8]) -> Option<Vec<u8>> {
    decode_tga(bytes).map(|img| encode_png(img.width, img.height, &img.rgba))
}
