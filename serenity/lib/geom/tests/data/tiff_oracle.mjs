// Oracle for raster/tiff.js + raster/ccitt.js: builds small TIFF files (every kind the reader takes, plus damaged ones), runs the
// 0.17.0 JS on them and writes a line-based text file. usage: JSAPP=<folder holding the 0.17.0 app/> node tiff_oracle.mjs > tiff_oracle.txt
import { pathToFileURL } from 'node:url';
import path from 'node:path';
import fs from 'node:fs';
const app = process.env.JSAPP || 'modelcraft-0.17.0';
const dir = path.resolve(app, 'app/raster');
const T = await import(pathToFileURL(path.join(dir, 'tiff.js')).href);
const ccSrc = fs.readFileSync(path.join(dir, 'ccitt.js'), 'utf8');
const list = (n) => ccSrc.match(new RegExp(`const ${n} = '([^']*)'`))[1].split(' ');
const [WT, WM, BT, BM, EXT] = ['WT', 'WM', 'BT', 'BM', 'EXT'].map(list);

let seed = 99;
const rnd = () => { seed = (Math.imul(seed, 1103515245) + 12345) & 0x7fffffff; return seed / 0x7fffffff; };

// ---- encoders
function g4encode(bm, w, h) {
  let s = '';
  const run = (color, n) => {
    const term = color ? BT : WT, mk = color ? BM : WM;
    while (n >= 2560) { s += EXT[12]; n -= 2560; }
    if (n >= 1792) { const k = Math.floor((n - 1792) / 64); s += EXT[k]; n -= 1792 + 64 * k; }
    else if (n >= 64) { const k = Math.floor(n / 64); s += mk[k - 1]; n -= 64 * k; }
    s += term[n];
  };
  let ref = new Uint8Array(w);
  for (let y = 0; y < h; y++) {
    const cur = bm.subarray(y * w, (y + 1) * w);
    let a0 = -1, color = 0;
    while (a0 < w) {
      let a1 = a0 < 0 ? 0 : a0 + 1; if (a0 < 0) { while (a1 < w && cur[a1] === color) a1++; } else { a1 = a0; while (a1 < w && cur[a1] === color) a1++; if (a1 === a0) a1 = a0; }
      if (a0 >= 0) { a1 = a0 + 0; while (a1 < w && cur[a1] === color) a1++; }
      let a2 = a1; while (a2 < w && cur[a2] !== color) a2++;
      let b1 = w; for (let x = a0 + 1; x < w; x++) { const prev = x === 0 ? 0 : ref[x - 1]; if (ref[x] !== prev && ref[x] === 1 - color) { b1 = x; break; } }
      if (a0 < 0) { b1 = w; for (let x = 0; x < w; x++) { const prev = x === 0 ? 0 : ref[x - 1]; if (ref[x] !== prev && ref[x] === 1 - color && x > a0) { b1 = x; break; } } }
      let b2 = w; for (let x = b1 + 1; x < w; x++) { if (ref[x] !== ref[x - 1]) { b2 = x; break; } }
      if (b2 < a1) { s += '0001'; a0 = b2; }
      else if (Math.abs(a1 - b1) <= 3) { s += { 0: '1', 1: '011', 2: '000011', 3: '0000011', '-1': '010', '-2': '000010', '-3': '0000010' }[a1 - b1]; a0 = a1; color = 1 - color; }
      else { s += '001'; run(color, a1 - (a0 < 0 ? 0 : a0)); run(1 - color, a2 - a1); a0 = a2; }
    }
    ref = Uint8Array.from(cur);
  }
  s += '000000000001000000000001';
  while (s.length % 8) s += '0';
  return Uint8Array.from(s.match(/.{8}/g).map((b) => parseInt(b, 2)));
}
function packbits(b) {
  const out = []; let i = 0;
  while (i < b.length) {
    let r = 1; while (i + r < b.length && b[i + r] === b[i] && r < 128) r++;
    if (r >= 3) { out.push(257 - r, b[i]); i += r; continue; }
    let j = i; while (j < b.length && j - i < 128 && !(j + 2 < b.length && b[j] === b[j + 1] && b[j] === b[j + 2])) j++;
    if (j === i) j = i + 1;
    out.push(j - i - 1, ...b.subarray(i, j)); i = j;
  }
  return Uint8Array.from(out);
}
function lzwEncode(data, lateBy) {
  const out = []; let acc = 0, nb = 0, width = 9;
  const emit = (c) => { acc = (acc << width) | c; nb += width; while (nb >= 8) { out.push((acc >> (nb - 8)) & 255); nb -= 8; } acc &= (1 << nb) - 1; };
  let table = new Map(), next = 258;
  emit(256);
  let w = [];
  const key = (a) => a.join(',');
  for (const byte of data) {
    const wc = [...w, byte];
    if (wc.length === 1 || table.has(key(wc))) { w = wc; continue; }
    emit(w.length === 1 ? w[0] : table.get(key(w)));
    table.set(key(wc), next++);
    if (next + lateBy > 2047) width = 12; else if (next + lateBy > 1023) width = 11; else if (next + lateBy > 511) width = 10; else width = 9;
    if (next >= 4093) { emit(256); table = new Map(); next = 258; width = 9; }
    w = [byte];
  }
  if (w.length) emit(w.length === 1 ? w[0] : table.get(key(w)));
  emit(257);
  if (nb) out.push((acc << (8 - nb)) & 255);
  return Uint8Array.from(out);
}

// ---- TIFF builder
function build(pages, { le = true, big = false } = {}) {
  const parts = []; let pos = big ? 16 : 8;
  const put = (bytes) => { const at = pos; parts.push([at, bytes]); pos += bytes.length; if (pos & 1) { parts.push([pos, Uint8Array.of(0)]); pos++; } return at; };
  const u16 = (v) => (le ? [v & 255, v >> 8] : [v >> 8, v & 255]);
  const u32 = (v) => (le ? [v & 255, (v >> 8) & 255, (v >> 16) & 255, (v >>> 24) & 255] : [(v >>> 24) & 255, (v >> 16) & 255, (v >> 8) & 255, v & 255]);
  const u64 = (v) => { const lo = v % 4294967296, hi = Math.floor(v / 4294967296); return le ? [...u32(lo), ...u32(hi)] : [...u32(hi), ...u32(lo)]; };
  const SZ = { 1: 1, 2: 1, 3: 2, 4: 4, 5: 8, 7: 1, 16: 8 };
  const enc = (type, v) => type === 3 ? u16(v) : type === 4 ? u32(v) : type === 16 ? u64(v) : type === 5 ? [...u32(v[0]), ...u32(v[1])] : [v];
  const ifds = [];
  function writeIfd(entries) {
    entries.sort((a, b) => a.tag - b.tag);
    const n = entries.length, esz = big ? 20 : 12, inl = big ? 8 : 4, head = (big ? 8 : 2) + n * esz + (big ? 8 : 4);
    const base = pos, bytes = [];
    bytes.push(...(big ? u64(n) : u16(n)));
    const extra = []; let extraPos = base + head;
    for (const e of entries) {
      const vals = e.vals, size = SZ[e.type] * vals.length;
      bytes.push(...u16(e.tag), ...u16(e.type), ...(big ? u64(vals.length) : u32(vals.length)));
      const data = vals.flatMap((v) => enc(e.type, v));
      if (size <= inl) { bytes.push(...data); for (let i = size; i < inl; i++) bytes.push(0); }
      else { bytes.push(...(big ? u64(extraPos) : u32(extraPos))); extra.push(...data); extraPos += data.length; if (extraPos & 1) { extra.push(0); extraPos++; } }
    }
    const nextAt = base + bytes.length;
    bytes.push(...(big ? u64(0) : u32(0)));
    const all = Uint8Array.from([...bytes, ...extra]);
    put(all);
    const rec = { at: base, nextAt };
    ifds.push(rec);
    return rec;
  }
  function pageIfd(p) {
    const w = p.w, h = p.h, bits = p.bits ?? 8, samples = p.samples ?? 1, comp = p.comp ?? 1, planar = !!p.planar, photo = p.photo ?? 1, pred = p.pred ?? 1;
    const gen = p.gen;
    const px = (x, y, s) => (x < w && y < h ? gen(x, y, s) & ((1 << bits) - 1) : 0);
    const [tw, th] = p.tile ? p.tile : [w, Math.min(h, p.rps ?? h)];
    const nx = Math.ceil(w / tw), ny = Math.ceil(h / th), planes = planar ? samples : 1, spp = planar ? 1 : samples;
    const segs = [];
    for (let pl = 0; pl < planes; pl++) for (let ty = 0; ty < ny; ty++) for (let tx = 0; tx < nx; tx++) {
      const rows = p.tile ? th : Math.min(th, h - ty * th);
      const rowBytes = Math.ceil(tw * spp * bits / 8), raw = new Uint8Array(rowBytes * rows);
      for (let y = 0; y < rows; y++) {
        const vals = [];
        for (let x = 0; x < tw; x++) for (let s = 0; s < spp; s++) vals.push(px(tx * tw + x, ty * th + y, planar ? pl : s));
        if (pred === 2) { for (let k = vals.length - 1; k >= spp; k--) vals[k] = (vals[k] - vals[k - spp]) & ((1 << bits) - 1); }
        if (bits === 8) vals.forEach((v, k) => { raw[y * rowBytes + k] = v; });
        else if (bits === 16) vals.forEach((v, k) => { const o = y * rowBytes + k * 2; if (le) { raw[o] = v & 255; raw[o + 1] = v >> 8; } else { raw[o] = v >> 8; raw[o + 1] = v & 255; } });
        else vals.forEach((v, k) => { const bp = k * bits; raw[y * rowBytes + (bp >> 3)] |= v << (8 - bits - (bp & 7)); });
      }
      let data = raw;
      if (comp === 32773) data = packbits(raw);
      else if (comp === 5) data = lzwEncode(raw, p.lzwLate ?? 0);
      else if (comp === 4) { const bm = new Uint8Array(tw * rows); for (let y = 0; y < rows; y++) for (let x = 0; x < tw; x++) bm[y * tw + x] = px(tx * tw + x, ty * th + y, 0) ? 1 : 0; data = g4encode(bm, tw, rows); }
      if (p.fill === 2) { data = Uint8Array.from(data, (v) => { let r = 0; for (let k = 0; k < 8; k++) { r = (r << 1) | ((v >> k) & 1); } return r; }); }
      segs.push(data);
    }
    const offs = segs.map((d) => put(d));
    const subs = (p.subs || []).map((sp) => writeIfd(pageIfd(sp)).at);
    const E = (tag, type, vals) => ({ tag, type, vals });
    const e = [E(256, p.wType ?? 4, [w]), E(257, p.wType ?? 4, [h]), E(258, 3, Array(samples).fill(bits)), E(259, 3, [comp]), E(262, 3, [photo]), E(277, 3, [samples])];
    e.push(...(p.tile ? [E(322, 4, [tw]), E(323, 4, [th]), E(324, big ? 16 : 4, offs), E(325, big ? 16 : 4, segs.map((s) => s.length))] : [E(273, big ? 16 : 4, offs), E(278, 4, [th]), E(279, big ? 16 : 4, segs.map((s) => s.length))]));
    if (planar) e.push(E(284, 3, [2]));
    if (pred !== 1) e.push(E(317, 3, [pred]));
    if (p.fill) e.push(E(266, 3, [p.fill]));
    if (p.cm) e.push(E(320, 3, p.cm));
    if (p.extra !== undefined) e.push(E(338, 3, [p.extra]));
    if (p.res) { e.push(E(282, 5, [[p.res[0], 1]]), E(283, 5, [[p.res[1], 1]]), E(296, 3, [p.res[2]])); }
    if (p.sub) e.push(E(254, 4, [1]));
    if (subs.length) e.push(E(330, big ? 16 : 4, subs));
    if (p.tweak) p.tweak(e);
    return e;
  }
  const recs = [];
  for (const p of pages) { const r = writeIfd(pageIfd(p)); recs.push(r); }
  const total = pos, out = new Uint8Array(total);
  out[0] = out[1] = le ? 0x49 : 0x4d;
  const hd = big ? [...u16(43), ...u16(8), ...u16(0), ...u64(recs[0].at)] : [...u16(42), ...u32(recs[0].at)];
  out.set(hd, 2);
  for (const [at, bytes] of parts) out.set(bytes, at);
  recs.forEach((r, i) => { if (i + 1 < recs.length) out.set(big ? u64(recs[i + 1].at) : u32(recs[i + 1].at), r.nextAt); });
  return out;
}

// ---- cases
const cases = [];
const add = (name, bytes) => cases.push({ name, bytes });
const grad = (x, y, s) => (x * 9 + y * 5 + s * 70 + ((x * y) >> 2));
const block = (x, y) => (((x >> 2) + (y >> 1)) % 3 === 0 ? 1 : 0);
const flat = (x, y) => ((y >> 2) & 1 ? 200 : 40);
for (const le of [true, false]) {
  const t = le ? 'le' : 'be';
  const o = { le };
  add(`${t}-grey8`, build([{ w: 21, h: 13, gen: grad }], o));
  add(`${t}-grey8-white0`, build([{ w: 17, h: 9, photo: 0, gen: grad, res: [300, 300, 2] }], o));
  add(`${t}-grey8-strips`, build([{ w: 19, h: 23, rps: 5, gen: grad, res: [100, 200, 3] }], o));
  add(`${t}-rgb8`, build([{ w: 15, h: 11, samples: 3, photo: 2, gen: grad }], o));
  add(`${t}-rgb8-planar`, build([{ w: 15, h: 11, samples: 3, photo: 2, planar: true, rps: 4, gen: grad }], o));
  add(`${t}-rgba`, build([{ w: 9, h: 7, samples: 4, photo: 2, extra: 2, gen: grad }], o));
  add(`${t}-greya`, build([{ w: 9, h: 7, samples: 2, photo: 1, extra: 1, gen: grad }], o));
  add(`${t}-bits1`, build([{ w: 27, h: 10, bits: 1, gen: block }], o));
  add(`${t}-bits1-white0`, build([{ w: 27, h: 10, bits: 1, photo: 0, gen: block }], o));
  add(`${t}-bits2`, build([{ w: 13, h: 6, bits: 2, gen: grad }], o));
  add(`${t}-bits4`, build([{ w: 13, h: 6, bits: 4, gen: grad }], o));
  add(`${t}-bits16`, build([{ w: 11, h: 5, bits: 16, gen: (x, y) => x * 4000 + y * 300 }], o));
  add(`${t}-bits16-pred`, build([{ w: 11, h: 5, bits: 16, pred: 2, gen: (x, y) => x * 4000 + y * 300 }], o));
  add(`${t}-pal4`, build([{ w: 12, h: 5, bits: 4, photo: 3, cm: [...Array(16).keys()].map((i) => i * 4000).concat([...Array(16).keys()].map((i) => 65535 - i * 4000), [...Array(16).keys()].map((i) => (i * 977) & 0xffff)), gen: (x, y) => x + y }], o));
  add(`${t}-pal8`, build([{ w: 12, h: 5, bits: 8, photo: 3, cm: [...Array(768).keys()].map((i) => (i * 257) & 0xffff), gen: (x, y) => x * 20 + y }], o));
  add(`${t}-packbits`, build([{ w: 30, h: 12, comp: 32773, gen: flat, rps: 3 }], o));
  add(`${t}-packbits-rgb`, build([{ w: 14, h: 9, samples: 3, photo: 2, comp: 32773, gen: (x, y, s) => (y < 4 ? 77 : x * 3 + s) }], o));
  add(`${t}-lzw`, build([{ w: 40, h: 30, comp: 5, gen: flat }], o));
  add(`${t}-lzw-grad`, build([{ w: 40, h: 30, comp: 5, gen: grad, rps: 8 }], o));
  add(`${t}-lzw-pred`, build([{ w: 40, h: 30, comp: 5, pred: 2, gen: grad }], o));
  add(`${t}-lzw-rgb-pred`, build([{ w: 30, h: 20, samples: 3, photo: 2, comp: 5, pred: 2, gen: grad }], o));
  add(`${t}-lzw-big`, build([{ w: 120, h: 60, comp: 5, gen: (x, y) => ((x * 31 + y * 17) ^ (x >> 1)) & 255 }], o));
  add(`${t}-tiled`, build([{ w: 37, h: 29, tile: [16, 16], gen: grad }], o));
  add(`${t}-tiled-rgb-lzw`, build([{ w: 37, h: 29, samples: 3, photo: 2, tile: [16, 16], comp: 5, gen: grad }], o));
  add(`${t}-tiled-planar`, build([{ w: 20, h: 18, samples: 3, photo: 2, planar: true, tile: [16, 16], gen: grad }], o));
  add(`${t}-g4`, build([{ w: 53, h: 24, bits: 1, comp: 4, photo: 0, gen: block }], o));
  add(`${t}-g4-white0`, build([{ w: 53, h: 24, bits: 1, comp: 4, photo: 1, gen: block, rps: 7 }], o));
  add(`${t}-g4-tiled`, build([{ w: 53, h: 24, bits: 1, comp: 4, photo: 0, tile: [32, 16], gen: (x, y) => ((x + y) % 7 < 2 || x === 30 ? 1 : 0) }], o));
  add(`${t}-fill2`, build([{ w: 27, h: 10, bits: 1, fill: 2, gen: block }], o));
  add(`${t}-multi`, build([{ w: 10, h: 8, gen: grad }, { w: 6, h: 5, gen: grad, bits: 4 }, { w: 5, h: 5, sub: true, gen: grad }], o));
  add(`${t}-pyramid`, build([{ w: 64, h: 48, tile: [16, 16], gen: grad, subs: [{ w: 32, h: 24, tile: [16, 16], gen: grad }, { w: 16, h: 12, tile: [16, 16], gen: grad }] }, { w: 8, h: 8, gen: grad }], o));
  add(`${t}-pyramid-flat`, build([{ w: 64, h: 48, gen: grad, rps: 10 }, { w: 32, h: 24, sub: true, gen: grad }, { w: 40, h: 30, sub: true, gen: grad }], o));
}
add('big-grey8', build([{ w: 21, h: 13, gen: grad, wType: 16 }], { big: true }));
add('big-lzw-tiled', build([{ w: 40, h: 30, comp: 5, tile: [16, 16], gen: grad }], { big: true }));
add('big-be', build([{ w: 40, h: 30, comp: 32773, gen: flat }], { big: true, le: false }));
add('lzw-wrong-width', build([{ w: 120, h: 60, comp: 5, lzwLate: 1, gen: (x, y) => ((x * 31 + y * 17) ^ (x >> 1)) & 255 }], {}));
add('jpeg-listed', build([{ w: 8, h: 8, comp: 7, gen: grad, samples: 3, photo: 2 }], {}));
add('jpeg-empty', build([{ w: 8, h: 8, comp: 7, gen: grad, samples: 1, tweak: (e) => { for (const x of e) if (x.tag === 279) x.vals = x.vals.map(() => 0); } }], {}));
add('deflate', build([{ w: 8, h: 8, comp: 8, gen: grad }], {}));
add('bits3', build([{ w: 8, h: 8, bits: 3, gen: grad }], {}));
add('samples5', build([{ w: 8, h: 8, samples: 5, gen: grad }], {}));
add('photo5', build([{ w: 8, h: 8, photo: 5, gen: grad }], {}));
add('pred3', build([{ w: 8, h: 8, pred: 3, gen: grad }], {}));
add('pal-rgb', build([{ w: 8, h: 8, samples: 3, photo: 3, gen: grad }], {}));
add('g4-bad-bits', build([{ w: 8, h: 8, bits: 8, comp: 4, gen: grad }], {}));
add('nostrips', build([{ w: 8, h: 8, gen: grad, tweak: (e) => { const i = e.findIndex((x) => x.tag === 273); e.splice(i, 1); } }], {}));
add('short-offsets', build([{ w: 8, h: 8, rps: 2, gen: grad, tweak: (e) => { for (const x of e) if (x.tag === 273) x.vals = x.vals.slice(0, 2); } }], {}));
add('no-counts', build([{ w: 8, h: 8, rps: 2, gen: grad, tweak: (e) => { const i = e.findIndex((x) => x.tag === 279); e.splice(i, 1); } }], {}));
add('huge-w', build([{ w: 8, h: 8, gen: grad, tweak: (e) => { for (const x of e) if (x.tag === 256) x.vals = [2000000]; } }], {}));
add('zero-w', build([{ w: 8, h: 8, gen: grad, tweak: (e) => { for (const x of e) if (x.tag === 256) x.vals = [0]; } }], {}));
add('bits-empty', build([{ w: 8, h: 8, gen: grad, tweak: (e) => { for (const x of e) if (x.tag === 258) x.vals = []; } }], {}));
add('offsets-beyond', build([{ w: 8, h: 8, rps: 4, gen: grad, tweak: (e) => { for (const x of e) if (x.tag === 273) x.vals = [x.vals[0], 100000]; } }], {}));
add('counts-beyond', build([{ w: 8, h: 8, rps: 4, gen: grad, tweak: (e) => { for (const x of e) if (x.tag === 279) x.vals = [100000, 100000]; } }], {}));
add('tile-huge', build([{ w: 8, h: 8, tile: [16, 16], gen: grad, tweak: (e) => { for (const x of e) if (x.tag === 322) x.vals = [5000]; } }], {}));
// loops and cut-off files
{ const b = build([{ w: 10, h: 8, gen: grad }, { w: 6, h: 5, gen: grad }], {}); const c = Uint8Array.from(b); const dv = new DataView(c.buffer); const n = dv.getUint16(dv.getUint32(4, true), true); const at = dv.getUint32(4, true) + 2 + n * 12; dv.setUint32(at, dv.getUint32(4, true), true); add('loop', c); }
{ const b = build([{ w: 40, h: 30, comp: 5, gen: grad }], {}); add('cut-half', b.subarray(0, b.length >> 1)); add('cut-dir', b.subarray(0, b.length - 20)); add('cut-8', b.subarray(0, 8)); add('cut-9', b.subarray(0, 9)); add('cut-16', b.subarray(0, 16)); }
add('not-tiff', Uint8Array.from([1, 2, 3, 4, 5, 6, 7, 8, 9, 10]));
add('empty', new Uint8Array(0));
// flips of valid files
{
  const bases = [build([{ w: 21, h: 13, gen: grad, rps: 4 }], {}), build([{ w: 37, h: 29, samples: 3, photo: 2, tile: [16, 16], comp: 5, gen: grad }], {}), build([{ w: 53, h: 24, bits: 1, comp: 4, photo: 0, gen: block }], { le: false }), build([{ w: 40, h: 30, comp: 32773, gen: flat, rps: 7 }], { big: true })];
  for (let i = 0; i < 48; i++) {
    const b = Uint8Array.from(bases[i % bases.length]);
    const hits = 1 + (i % 3);
    for (let k = 0; k < hits; k++) b[Math.floor(rnd() * Math.min(b.length, i % 2 ? 200 : b.length))] = Math.floor(rnd() * 256);
    add(`flip-${i}`, b);
  }
}

// ---- run
const hex = (u) => Buffer.from(u.buffer, u.byteOffset, u.byteLength).toString('hex');
// outputs are written as length:hash (two FNV-1a 32-bit hashes, the second seeded differently) to keep the file small
const sum = (u) => { let a = 0x811c9dc5, b = 0x12345678; for (const v of u) { a = Math.imul(a ^ v, 16777619) >>> 0; b = Math.imul(b ^ v, 0x01000193 + 2) >>> 0; b = (b + a) >>> 0; } return `${u.length}:${a.toString(16)}-${b.toString(16)}`; };
const dp = (d) => (d ? `${d.x} ${d.y}` : '- -');
const errLine = (e) => `ERR ${e && e.constructor && e.constructor.name === 'RasterError' ? e.message : '*'}`;
const out = [];
for (const c of cases) {
  out.push(`case ${c.name}`);
  out.push(`bytes ${hex(c.bytes)}`);
  out.push(`istiff ${T.isTiff(c.bytes) ? 1 : 0}`);
  let info = null;
  try { info = T.tiffInfo(c.bytes); out.push(`INFO ${info.pages.length}`); for (const p of info.pages) out.push(`i ${p.w} ${p.h} ${p.bits} ${p.samples} ${p.compression} ${p.photometric} ${dp(p.dpi)}`); } catch (e) { out.push(errLine(e)); }
  try { const l = T.tiffLayout(c.bytes); out.push(`LAYOUT ${l.pages.length}`); for (const p of l.pages) out.push(`l ${p.w} ${p.h} ${p.tileW} ${p.tileH} ${p.tiled ? 1 : 0} ${p.bits} ${p.kind} ${dp(p.dpi)} ${p.levels.map((v) => `${v.w}x${v.h}`).join(',')}`); } catch (e) { out.push(errLine(e)); }
  const np = info ? Math.min(info.pages.length, 3) : 1;
  for (let pg = 0; pg < np + (info ? 1 : 0); pg++) {
    try { const r = T.readTiff(c.bytes, pg); out.push(`IMG ${pg} ${r.w} ${r.h} ${r.channels} ${r.bilevel ? 1 : 0} ${dp(r.dpi)} ${sum(r.data)}`); } catch (e) { out.push(`IMG ${pg} ${errLine(e)}`); }
  }
  for (const cacheBytes of [undefined, 300]) {
    try {
      const src = T.bytesSource(c.bytes);
      const f = await T.openTiff(src, cacheBytes === undefined ? {} : { cacheBytes });
      out.push(`OPEN ${cacheBytes ?? 'default'} ${f.pages.length}`);
      f.pages.forEach((p, k) => out.push(p ? `p ${k} ${p.w} ${p.h} ${p.tileW} ${p.tileH} ${p.tiled ? 1 : 0} ${p.bits} ${p.kind} ${dp(p.dpi)} ${p.levels.map((v) => `${v.w}x${v.h}`).join(',')}` : `p ${k} none`));
      const p0 = f.pages[0];
      const wins = [[0, 0, p0.w, p0.h], [Math.floor(p0.w / 3), Math.floor(p0.h / 4), Math.floor(p0.w / 2), Math.floor(p0.h / 2)], [p0.w - 3, p0.h - 2, 50, 50], [-5, -5, 4, 4], [2, 2, 0, 3]];
      for (const [x, y, w, h] of wins) {
        try { const r = await f.readRegion(0, 0, x, y, w, h); out.push(`REG ${x} ${y} ${w} ${h} -> ${r.w} ${r.h} ${sum(r.rgb)} ${r.alpha ? sum(r.alpha) : '-'}`); } catch (e) { out.push(`REG ${x} ${y} ${w} ${h} ${errLine(e)}`); }
      }
      if (p0.levels.length > 1) { const lv = p0.levels[1]; try { const r = await f.readRegion(0, 1, 0, 0, lv.w, lv.h); out.push(`REG L1 ${r.w} ${r.h} ${sum(r.rgb)} ${r.alpha ? sum(r.alpha) : '-'}`); } catch (e) { out.push(`REG L1 ${errLine(e)}`); } }
      if (f.pages.length > 1) { try { const r = await f.readRegion(1, 0, 0, 0, 100, 100); out.push(`REG P1 ${r.w} ${r.h} ${sum(r.rgb)}`); } catch (e) { out.push(`REG P1 ${errLine(e)}`); } }
      try { await f.readRegion(9, 0, 0, 0, 1, 1); } catch (e) { out.push(`REG P9 ${errLine(e)}`); }
      out.push(`STATS ${f.stats.reads} ${f.stats.bytes} ${f.stats.tiles} ${f.cached} ${src.reads} ${src.bytesRead}`);
    } catch (e) { out.push(`OPEN ${cacheBytes ?? 'default'} ${errLine(e)}`); }
  }
}
// ccitt directly: the encoder's streams, then cut and damaged ones
{
  const { decodeG4 } = await import(pathToFileURL(path.join(dir, 'ccitt.js')).href);
  for (let k = 0; k < 12; k++) {
    const w = 8 + k * 9, h = 5 + k;
    const bm = new Uint8Array(w * h); for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) bm[y * w + x] = k % 3 === 0 ? block(x, y) : ((x * (k + 1) + y * 3) % 11 < 3 ? 1 : 0);
    let s = g4encode(bm, w, h);
    for (const mode of ['ok', 'cut', 'flip']) {
      let b = s; if (mode === 'cut') b = s.subarray(0, s.length >> 1); if (mode === 'flip') { b = Uint8Array.from(s); b[Math.floor(rnd() * b.length)] ^= 1 << Math.floor(rnd() * 8); }
      for (const black of [true, false]) { const r = decodeG4(b, w, h, { blackIs1: black }); out.push(`G4 ${k} ${mode} ${black ? 1 : 0} ${w} ${h} ${hex(b)} ${r.rows} ${sum(r.data)}`); }
    }
  }
}
console.log(out.join('\n'));
