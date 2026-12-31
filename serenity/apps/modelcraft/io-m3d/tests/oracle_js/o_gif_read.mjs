// MC_APP=<modelcraft-0.17.0>/app node o_gif_read.mjs <out.json>
// gif-read.js (0.17.0) readGif on GIFs this script writes itself (a small GIF writer with a variable-width LZW encoder, below): one frame; three frames with a loop
// count, delays of 0, 1 and 5 hundredths, a local palette, transparency and the three disposals; an interlaced picture; seven frames thinned to three; a big picture
// scaled down; frames outside the canvas; a picture random enough to fill the LZW table (with and without clear codes); the other loop block name; and the errors
// (not a gif, truncated, bad data in four ways, no frames, too big, no palette). The data holds each file in base64 and what readGif gave, whole.
import fs from 'node:fs';
import path from 'node:path';
const A = (process.env.MC_APP || './app').replace(/\/?$/, '/');
const G = await import(path.resolve(A + 'gif-read.js'));
const rnd = (seed) => () => { seed = (Math.imul(seed, 1103515245) + 12345) >>> 0; return seed / 4294967296; };
const le = (v) => [v & 255, (v >> 8) & 255];
const palette = (n, f) => Array.from({ length: n }, (_, i) => f(i)).flat();
const lzw = (idx, minSize, { clearWhenFull = true } = {}) => {
  const clear = 1 << minSize, end = clear + 1;
  const out = []; let bits = 0, held = 0;
  const put = (code, size) => { bits |= code << held; held += size; while (held >= 8) { out.push(bits & 255); bits >>>= 8; held -= 8; } };
  let size = minSize + 1, next = end + 1, dict = new Map();
  put(clear, size);
  let cur = idx.length ? String(idx[0]) : '';
  const codeOf = (s) => (s.includes(',') ? dict.get(s) : Number(s));
  for (let i = 1; i < idx.length; i++) {
    const k = cur + ',' + idx[i];
    if (dict.has(k)) { cur = k; continue; }
    put(codeOf(cur), size);
    if (next < 4096) { dict.set(k, next++); if (next - 1 === (1 << size) && size < 12) size++; }
    else if (clearWhenFull) { put(clear, size); dict = new Map(); next = end + 1; size = minSize + 1; }
    cur = String(idx[i]);
  }
  if (idx.length) put(codeOf(cur), size);
  put(end, size);
  if (held) out.push(bits & 255);
  return out;
};
const blocks = (bytes) => { const o = []; for (let i = 0; i < bytes.length; i += 255) { const c = bytes.slice(i, i + 255); o.push(c.length, ...c); } o.push(0); return o; };
const gif = ({ w, h, gct = null, frames, loop = undefined, app = 'NETSCAPE2.0', extra = [], version = '89a' }) => {
  const o = [...Buffer.from('GIF' + version), ...le(w), ...le(h)];
  o.push(gct ? 0x80 | (Math.log2(gct.length / 3) - 1) : 0, 0, 0);
  if (gct) o.push(...gct);
  if (loop !== undefined) o.push(0x21, 0xff, 11, ...Buffer.from(app), 3, 1, ...le(loop), 0);
  o.push(...extra);
  for (const f of frames) {
    if (f.delay !== undefined || f.disposal !== undefined || f.transparent !== undefined) o.push(0x21, 0xf9, 4, ((f.disposal || 0) << 2) | (f.transparent !== undefined ? 1 : 0), ...le(f.delay || 0), f.transparent ?? 0, 0);
    const lct = f.lct || null;
    o.push(0x2c, ...le(f.x || 0), ...le(f.y || 0), ...le(f.w), ...le(f.h), (lct ? 0x80 | (Math.log2(lct.length / 3) - 1) : 0) | (f.interlace ? 0x40 : 0));
    if (lct) o.push(...lct);
    const minSize = f.minSize ?? Math.max(2, Math.ceil(Math.log2((lct || gct || [0, 0, 0, 0, 0, 0]).length / 3)));
    const px = f.interlace ? (() => { const rows = G.interlaceRows(f.h), out = new Array(f.w * f.h); rows.forEach((y, r) => { for (let x = 0; x < f.w; x++) out[r * f.w + x] = f.px[y * f.w + x]; }); return out; })() : f.px;
    o.push(minSize, ...(f.rawData || blocks(lzw(px, minSize, f.lzw))));
  }
  o.push(0x3b);
  return Uint8Array.from(o);
};
const pal4 = palette(4, (i) => [[255, 0, 0], [0, 255, 0], [0, 0, 255], [250, 250, 20]][i]);
const pal8 = palette(8, (i) => [i * 32, 255 - i * 30, (i * 77) % 256]);
const grad = (w, h, n) => Array.from({ length: w * h }, (_, i) => ((i % w) + Math.floor(i / w)) % n);
const files = {};
files.one = gif({ w: 8, h: 6, gct: pal4, frames: [{ w: 8, h: 6, px: grad(8, 6, 4) }] });
files.three = gif({ w: 16, h: 12, gct: pal4, loop: 0, frames: [
  { w: 16, h: 12, px: grad(16, 12, 4), delay: 0 },
  { x: 3, y: 2, w: 6, h: 5, lct: pal8, px: grad(6, 5, 8).map((v) => v), transparent: 3, disposal: 1, delay: 1 },
  { x: 8, y: 6, w: 7, h: 6, px: grad(7, 6, 4), transparent: 0, disposal: 2, delay: 5 },
  { x: 0, y: 0, w: 5, h: 5, px: grad(5, 5, 3), disposal: 3, delay: 7 },
  { x: 1, y: 1, w: 4, h: 4, px: grad(4, 4, 4), delay: 3 },
] });
files.interlaced = gif({ w: 10, h: 9, gct: pal8, frames: [{ w: 10, h: 9, interlace: true, px: Array.from({ length: 90 }, (_, i) => Math.floor(i / 10) % 8) }] });
files.seven = gif({ w: 4, h: 4, gct: pal4, loop: 2, frames: Array.from({ length: 7 }, (_, i) => ({ w: 4, h: 4, px: grad(4, 4, 4).map((v) => (v + i) % 4), delay: i % 4 === 0 ? 1 : i + 1 })) });
{ const r = rnd(5), w = 40, h = 30; files.big = gif({ w, h, gct: pal8, frames: [{ w, h, px: Array.from({ length: w * h }, () => Math.floor(r() * 8)), transparent: 5 }, { x: 10, y: 10, w: 20, h: 12, px: Array.from({ length: 240 }, () => Math.floor(r() * 8)), delay: 4 }] }); }
files.outside = gif({ w: 10, h: 8, gct: pal4, frames: [{ x: 6, y: 5, w: 8, h: 6, px: grad(8, 6, 4) }, { x: 12, y: 0, w: 3, h: 3, px: grad(3, 3, 4) }, { x: 0, y: 9, w: 3, h: 3, px: grad(3, 3, 4), disposal: 2 }] });
{ const r = rnd(9), w = 100, h = 80, px = Array.from({ length: w * h }, () => Math.floor(r() * 256)), g = palette(256, (i) => [i, 255 - i, (i * 7) % 256]);
  files.fullClear = gif({ w, h, gct: g, frames: [{ w, h, px, minSize: 8 }] });
  files.fullNoClear = gif({ w, h, gct: g, frames: [{ w, h, px, minSize: 8, lzw: { clearWhenFull: false } }] });
  files.minSize2Big = gif({ w, h, gct: pal4, frames: [{ w, h, px: px.map((v) => v & 3), minSize: 2 }] }); }
files.animexts = gif({ w: 4, h: 4, gct: pal4, loop: 3, app: 'ANIMEXTS1.0', extra: [0x21, 0xfe, 3, 65, 66, 67, 0, 0x21, 0x01, 12, 0, 0, 0, 0, 4, 0, 4, 0, 1, 1, 0, 0, 2, 65, 66, 0], frames: [{ w: 4, h: 4, px: grad(4, 4, 4) }] });
files.otherApp = gif({ w: 4, h: 4, gct: pal4, loop: 3, app: 'XMP DataXMP', frames: [{ w: 4, h: 4, px: grad(4, 4, 4) }] });
files.gif87 = gif({ w: 4, h: 4, gct: pal4, version: '87a', frames: [{ w: 4, h: 4, px: grad(4, 4, 4) }] });
files.emptyFrame = gif({ w: 4, h: 4, gct: pal4, frames: [{ w: 0, h: 0, px: [], rawData: [0] }, { w: 4, h: 4, px: grad(4, 4, 4) }] });
const good = files.one;
const bad = {
  notGif: Uint8Array.from(Buffer.from('PNG....not a gif')), short: Uint8Array.from([0x47, 0x49, 0x46]), shortHeader: good.slice(0, 11),
  truncatedPalette: good.slice(0, 15), truncatedData: good.slice(0, good.length - 6), noTrailer: good.slice(0, good.length - 1),
  noFrames: Uint8Array.from([...Buffer.from('GIF89a'), ...le(4), ...le(4), 0x81, 0, 0, ...pal4, 0x3b]),
  zeroSize: Uint8Array.from([...Buffer.from('GIF89a'), 0, 0, ...le(4), 0, 0, 0, 0x3b]),
  tooBig: Uint8Array.from([...Buffer.from('GIF89a'), ...le(65535), ...le(65535), 0, 0, 0, 0x3b]),
  badBlock: Uint8Array.from([...good.slice(0, 13 + 12), 0x99, 0x3b]),
  noPalette: gif({ w: 4, h: 4, gct: null, frames: [{ w: 4, h: 4, px: grad(4, 4, 4), minSize: 2 }] }),
  minSize0: gif({ w: 4, h: 4, gct: pal4, frames: [{ w: 4, h: 4, px: grad(4, 4, 4), minSize: 0 }] }),
  minSize12: gif({ w: 4, h: 4, gct: pal4, frames: [{ w: 4, h: 4, px: grad(4, 4, 4), minSize: 12 }] }),
  codeTooBig: gif({ w: 4, h: 4, gct: pal4, frames: [{ w: 4, h: 4, px: [], minSize: 2, rawData: [2, 0x04 | (7 << 3), 0xff, 0] }] }),
  noData: gif({ w: 4, h: 4, gct: pal4, frames: [{ w: 4, h: 4, px: [], minSize: 2, rawData: [0] }] }),
  tooBigFrame: Uint8Array.from([...Buffer.from('GIF89a'), ...le(10), ...le(10), 0x80, 0, 0, ...pal4, 0x2c, 0, 0, 0, 0, ...le(65535), ...le(65535), 0, 2, 0, 0x3b]),
};
const DIG = new Set(['fullClear', 'fullNoClear', 'minSize2Big']);
const dig = (a) => { let h = 0, sum = 0; for (const v of a) { h = (h * 31 + v + 1) % 1000003; sum += v; } return { len: a.length, sum, hash: h }; };
const runOpt = (bytes, opt, digest) => {
  try {
    const calls = [];
    const r = G.readGif(bytes, opt && opt.onFrame ? { ...opt, onFrame: (rgba, d, i, n, w, h) => calls.push([Array.from(rgba), d, i, n, w, h]) } : opt);
    return { r: { width: r.width, height: r.height, sourceWidth: r.sourceWidth, sourceHeight: r.sourceHeight, loop: r.loop, total: r.total, notes: r.notes, frames: r.frames.map((f) => ({ delayMs: f.delayMs, rgba: f.rgba ? (digest ? dig(f.rgba) : Array.from(f.rgba)) : null })) }, calls };
  } catch (e) { return { error: e.code || 'other', msg: e.message }; }
};
const cases = [];
const add = (name, bytes, opt = undefined) => cases.push({ name, b64: Buffer.from(bytes).toString('base64'), opt: opt ? { maxFrames: opt.maxFrames ?? null, maxSide: opt.maxSide ?? null, onFrame: !!opt.onFrame } : null, ...runOpt(bytes, opt, DIG.has(name)) });
for (const [k, v] of Object.entries(files)) add(k, v);
add('seven thinned to three', files.seven, { maxFrames: 3 });
add('seven thinned to one', files.seven, { maxFrames: 1 });
add('seven thinned to zero', files.seven, { maxFrames: 0 });
add('seven, two kept', files.seven, { maxFrames: 2 });
add('big scaled to 16', files.big, { maxSide: 16 });
add('big scaled to 7', files.big, { maxSide: 7 });
add('big scaled to 1', files.big, { maxSide: 1 });
add('big, not scaled (side as large)', files.big, { maxSide: 40 });
add('three with a callback', files.three, { onFrame: true });
add('three thinned with a callback', files.three, { onFrame: true, maxFrames: 2 });
add('three scaled and thinned', files.three, { maxSide: 5, maxFrames: 2 });
for (const [k, v] of Object.entries(bad)) add('bad ' + k, v);
const out = JSON.stringify(cases);
fs.writeFileSync(process.argv[2], out);
console.log(cases.length, out.length, cases.filter((c) => c.error).map((c) => c.name + ':' + c.error).join(' '));
