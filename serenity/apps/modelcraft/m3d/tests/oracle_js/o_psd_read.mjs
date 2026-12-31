// node o_psd_read.mjs > ../data/psd_read_oracle.json   (CC_APP = the CadCraft 0.17.0 app folder; default ./app)
// cvt2d/psd-read.js: readPsd on files this script builds (8, 16, 32 and 1 bit; gray, indexed, RGB, CMYK, Lab, multichannel; raw, PackBits,
// zip and zip with prediction; groups, masks, hidden and clipped layers, adjustment and effect blocks; .psb), on files the JavaScript
// writer (psd-write.js) makes, and on damaged and cut files. Each file is stored as base64 with the reader's answer, pixels summarised.
import path from 'node:path'; import zlib from 'node:zlib';
const A = (process.env.CC_APP || './app').replace(/\/?$/, '/');
const R = await import(path.resolve(A + 'cvt2d/psd-read.js'));
const W = await import(path.resolve(A + 'cvt2d/psd-write.js'));
const u16 = (n) => [(n >> 8) & 255, n & 255], u32 = (n) => [(n >>> 24) & 255, (n >>> 16) & 255, (n >>> 8) & 255, n & 255], i32 = (n) => u32(n >>> 0);
const len = (n, wide) => (wide ? [...u32(0), ...u32(n)] : u32(n));
const str = (s) => [...s].map((c) => c.charCodeAt(0));
const rowBytes = (w, d) => (d === 1 ? Math.ceil(w / 8) : w * (d / 8));
let seed = 7; const rnd = () => { seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0; return seed / 4294967296; };
/** A plane of w x h samples at `depth` (random but smooth, so PackBits finds runs). */
const plane = (w, h, depth, base = 0) => {
  const stride = rowBytes(w, depth), out = new Uint8Array(stride * h);
  if (depth === 32) { const v = new DataView(out.buffer); for (let i = 0; i < w * h; i++) v.setFloat32(4 * i, Math.min(1.2, Math.max(-0.1, ((i * 7 + base) % 50) / 40)), false); }
  else for (let i = 0; i < out.length; i++) out[i] = Math.floor((i + base) / 3) % 4 === 0 ? (i * 37 + base * 11) & 255 : ((base * 50 + 20) & 255);
  return out;
};
function packbits(row) {
  const o = []; let i = 0;
  while (i < row.length) {
    let r = 1; while (i + r < row.length && r < 128 && row[i + r] === row[i]) r++;
    if (r >= 3) { o.push(257 - r, row[i]); i += r; continue; }
    let l = 1; while (i + l < row.length && l < 128 && !(i + l + 2 < row.length && row[i + l] === row[i + l + 1] && row[i + l] === row[i + l + 2])) l++;
    o.push(l - 1, ...row.slice(i, i + l)); i += l;
  }
  return o;
}
function predict(raw, w, h, depth) {
  const stride = rowBytes(w, depth), out = Uint8Array.from(raw);
  for (let y = 0; y < h; y++) {
    const at = y * stride;
    if (depth === 16) { let prev = 0; for (let x = 0; x < w; x++) { const o = at + 2 * x, s = (raw[o] << 8) | raw[o + 1]; const d = (s - prev) & 0xffff; prev = s; out[o] = d >> 8; out[o + 1] = d & 255; } }
    else {
      const row = Uint8Array.from(raw.slice(at, at + stride));
      if (depth === 32) for (let x = 0; x < w; x++) for (let k = 0; k < 4; k++) row[k * w + x] = raw[at + 4 * x + k];
      for (let x = stride - 1; x >= 1; x--) out[at + x] = (row[x] - row[x - 1]) & 255;
      out[at] = row[0];
    }
  }
  return out;
}
/** One channel's bytes, compression first. */
function enc(p, w, h, depth, comp, wide) {
  const stride = rowBytes(w, depth);
  if (comp === 0) return [...u16(0), ...p];
  if (comp === 1) { const rows = []; for (let y = 0; y < h; y++) rows.push(packbits(p.slice(y * stride, (y + 1) * stride))); return [...u16(1), ...rows.flatMap((r) => (wide ? u32(r.length) : u16(r.length))), ...rows.flat()]; }
  if (comp === 2) return [...u16(2), ...zlib.deflateSync(Buffer.from(p))];
  return [...u16(3), ...zlib.deflateSync(Buffer.from(predict(p, w, h, depth)))];
}
const WIDEKEYS = new Set(['LMsk', 'Lr16', 'Lr32', 'Layr']);
const block = (key, data, wide = false, sig = '8BIM') => { const d = [...data]; if (d.length & 1) d.push(0); return [...str(sig), ...str(key), ...len(data.length, wide && WIDEKEYS.has(key)), ...d]; };
const pascal = (s, pad) => { const b = [...Buffer.from(s, 'latin1')]; const o = [b.length, ...b]; while (o.length % pad) o.push(0); return o; };
const luni = (s) => block('luni', [...u32(s.length), ...[...s].flatMap((c) => u16(c.charCodeAt(0)))]);
/** layers: [{ top, left, w, h, chans: { id: plane }, comp, key, opacity, clip, hidden, name, uni, section, adjust: [], effects: [], mask: { top, left, w, h, def, disabled, plane } }] */
function layerInfo(layers, depth, wide, transparency) {
  const recs = [], datas = [];
  for (const L of layers) {
    const chans = Object.entries(L.chans || {}).map(([id, p]) => [Number(id), enc(p, L.w, L.h, depth, L.comp ?? 0, wide)]);
    if (L.mask) chans.push([-2, enc(L.mask.plane, L.mask.w, L.mask.h, depth, L.comp ?? 0, wide)]);
    const maskRec = L.mask ? [...i32(L.mask.top), ...i32(L.mask.left), ...i32(L.mask.top + L.mask.h), ...i32(L.mask.left + L.mask.w), L.mask.def ?? 0, L.mask.disabled ? 2 : 0, 0, 0] : [];
    const blocks = [...(L.uni ? luni(L.uni) : []), ...(L.section !== undefined ? block('lsct', u32(L.section)) : []), ...(L.adjust || []).flatMap((k) => block(k, [0, 0])), ...(L.effects || []).flatMap((k) => block(k, [0, 0, 0]))];
    const extra = [...u32(maskRec.length), ...maskRec, ...u32(0), ...pascal(L.name ?? '', 4), ...blocks];
    recs.push([...i32(L.top), ...i32(L.left), ...i32(L.top + (L.h ?? 0)), ...i32(L.left + (L.w ?? 0)), ...u16(chans.length), ...chans.flatMap(([id, d]) => [...u16(id & 0xffff), ...len(d.length, wide)]),
      ...str('8BIM'), ...str(L.key ?? 'norm'), L.opacity ?? 255, L.clip ? 1 : 0, L.hidden ? 2 : 0, 0, ...u32(extra.length), ...extra]);
    for (const [, d] of chans) datas.push(d);
  }
  const body = [...u16((transparency ? -1 : 1) * layers.length & 0xffff), ...recs.flat(), ...datas.flat()];
  if (body.length & 1) body.push(0);
  return body;
}
function build(o) {
  const wide = o.version === 2, depth = o.depth ?? 8, mode = o.mode ?? 3, w = o.w, h = o.h, nch = o.channels ?? 3;
  const head = [...str('8BPS'), ...u16(o.version ?? 1), 0, 0, 0, 0, 0, 0, ...u16(nch), ...u32(h), ...u32(w), ...u16(depth), ...u16(mode)];
  const modeData = o.palette ? [...o.palette] : [];
  const res = o.dpi ? [...block('', [], false).slice(0, 0), ...str('8BIM'), ...u16(1005), ...pascal('', 2), ...u32(16), ...u32(Math.round(o.dpi * 65536)), ...u16(1), ...u16(1), ...u32(Math.round(o.dpi * 65536)), ...u16(1), ...u16(1)] : [];
  let lm = [];
  if (o.layers || o.lr) {
    const info = o.layers ? layerInfo(o.layers, depth, wide, o.transparency) : [];
    const extraBlocks = o.lr ? block(o.lr.key, layerInfo(o.lr.layers, depth, wide, o.transparency), wide) : [];
    lm = [...len(info.length, wide), ...info, ...u32(0), ...extraBlocks];
  }
  const merged = o.merged ? (o.merged.comp === 1 ? [...u16(1), ...o.merged.planes.flatMap((p) => { const stride = rowBytes(w, depth), rows = []; for (let y = 0; y < h; y++) rows.push(packbits(p.slice(y * stride, (y + 1) * stride))); return rows.map((r) => (wide ? u32(r.length) : u16(r.length))).flat(); }),
    ...o.merged.planes.flatMap((p) => { const stride = rowBytes(w, depth); const r = []; for (let y = 0; y < h; y++) r.push(...packbits(p.slice(y * stride, (y + 1) * stride))); return r; })]
    : o.merged.comp === 0 ? [...u16(0), ...o.merged.planes.flatMap((p) => [...p])]
      : [...u16(o.merged.comp), ...zlib.deflateSync(Buffer.from(o.merged.planes.flatMap((p) => [...(o.merged.comp === 3 ? predict(p, w, h, depth) : p)])))]) : [];
  return Uint8Array.from([...head, ...u32(modeData.length), ...modeData, ...u32(res.length), ...res, ...len(lm.length, wide), ...lm, ...merged]);
}
const b64 = (b) => Buffer.from(b).toString('base64');
const sumOf = (a) => { if (!a) return null; const n = a.length; let s = 0; for (let i = 0; i < n; i++) s += a[i]; return { n, sum: s, first: Array.from(a.slice(0, 16)), last: Array.from(a.slice(-8)) }; };
const sumLayer = (l) => ({ name: l.name, left: l.left, top: l.top, width: l.width, height: l.height, opacity: l.opacity, blend: l.blend, visible: l.visible, groupPath: l.groupPath, rgba: sumOf(l.rgba) });
const summary = (r) => ({ version: r.version, width: r.width, height: r.height, depth: r.depth, mode: r.mode, dpi: r.dpi, layers: r.layers.map(sumLayer), merged: r.merged ? { width: r.merged.width, height: r.merged.height, rgba: sumOf(r.merged.rgba) } : null, report: r.report });
const out = { files: {} };
const add = async (name, bytes, opts = {}) => {
  let r; try { r = { r: summary(await R.readPsd(bytes, opts)) }; } catch (e) { r = { err: e.code, detail: e.detail, message: e.message }; }
  out.files[name] = { b64: b64(bytes), opts, ...r };
};
const P = (w, h, d, n, base = 0) => Array.from({ length: n }, (_, i) => plane(w, h, d, base + i * 13));
const LL = (w, h, d, comp, extra = {}, n = 3) => ({ top: 1, left: 2, w, h, chans: { ...Object.fromEntries(Array.from({ length: n }, (_, i) => [i, plane(w, h, d, extra.base ?? i * 5 + 3)])), [-1]: plane(w, h, d, 9) }, comp, name: 'L', ...extra });
// 1. plain files (8 bit): raw merged, no layers; with a dpi; all four compressions of the merged picture
for (const comp of [0, 1, 2, 3]) await add('merged8_comp' + comp, build({ w: 5, h: 4, dpi: 300, merged: { comp, planes: P(5, 4, 8, 3) } }));
// 2. layers: PackBits, with every feature
const w8 = 6, h8 = 5;
const featured = [
  { ...LL(6, 5, 8, 1), top: 0, left: 0, name: 'bg', uni: 'Background é' },
  { ...LL(4, 3, 8, 1, { name: 'masked', opacity: 200, key: 'mul ', mask: { top: 1, left: 1, w: 3, h: 2, def: 255, plane: plane(3, 2, 8, 77) } }) },
  { ...LL(3, 3, 8, 1, { name: 'hidden', hidden: true, key: 'xxxx' }) },
  { ...LL(3, 2, 8, 1, { name: 'clipped', clip: true, adjust: ['levl', 'curv'], effects: ['lrFX'], key: 'scrn' }) },
  { top: 0, left: 0, w: 0, h: 0, chans: {}, name: 'empty' },
  { top: 0, left: 0, w: 0, h: 0, chans: {}, name: 'end', section: 3 },
  { ...LL(2, 2, 8, 1, { name: 'inner' }) },
  { top: 0, left: 0, w: 0, h: 0, chans: {}, name: 'Folder', section: 1, hidden: false, opacity: 128, key: 'diss', uni: 'Folder ü' },
  { top: 0, left: 0, w: 0, h: 0, chans: {}, name: 'G2end', section: 3 },
  { top: 0, left: 0, w: 0, h: 0, chans: {}, name: 'end3', section: 3 },
  { ...LL(2, 3, 8, 1, { name: 'deep', opacity: 100 }) },
  { top: 0, left: 0, w: 0, h: 0, chans: {}, name: 'Inner', section: 2, hidden: true, key: 'pass' },
  { top: 0, left: 0, w: 0, h: 0, chans: {}, name: 'Outer', section: 1, key: 'norm', opacity: 255 },
  { ...LL(2, 2, 8, 1, { name: 'maskoff', mask: { top: 0, left: 0, w: 2, h: 2, def: 0, disabled: true, plane: plane(2, 2, 8, 1) } }) },
  { ...LL(2, 2, 8, 1, { name: 'maskdef', mask: { top: 5, left: 5, w: 0, h: 0, def: 100, plane: new Uint8Array(0) } }) },
];
featured.splice(11, 0); 
const f2 = build({ w: w8, h: h8, dpi: 150, transparency: true, channels: 4, layers: featured, merged: { comp: 1, planes: P(w8, h8, 8, 4) } });
await add('layers8_rle', f2);
await add('layers8_rle_nomerged', f2, { merged: false });
await add('layers8_rle_nolayers', f2, { layers: false });
await add('layers8_budget', f2, { budget: 3e6 });
await add('layers8_budget_small', f2, { budget: 40 });
const lz = (comp) => build({ w: 5, h: 4, transparency: true, channels: 4, layers: [LL(5, 4, 8, comp, { name: 'z' }), LL(3, 3, 8, comp, { name: 'z2', base: 40 })], merged: { comp, planes: P(5, 4, 8, 4, 9) } });
await add('layers8_zip', lz(2)); await add('layers8_zippred', lz(3)); await add('layers8_raw', lz(0));
// 3. other depths
const l16 = (comp, lr) => { const L = [LL(4, 3, 16, comp, { name: 'sixteen' })]; return build({ w: 4, h: 3, depth: 16, transparency: true, channels: 4, ...(lr ? { lr: { key: lr, layers: L } } : { layers: L }), merged: { comp, planes: P(4, 3, 16, 4) } }); };
await add('depth16_lr16_zippred', l16(3, 'Lr16')); await add('depth16_layr_rle', l16(1, 'Layr')); await add('depth16_inline_raw', l16(0));
await add('depth32_lr32_zippred', build({ w: 4, h: 3, depth: 32, transparency: true, channels: 4, lr: { key: 'Lr32', layers: [LL(4, 3, 32, 3, { name: 'float' })] }, merged: { comp: 3, planes: P(4, 3, 32, 4) } }));
await add('depth32_raw', build({ w: 3, h: 3, depth: 32, layers: [LL(3, 3, 32, 0, { name: 'f32' })], merged: { comp: 0, planes: P(3, 3, 32, 3) } }));
await add('depth1', build({ w: 11, h: 3, depth: 1, mode: 0, channels: 1, layers: [{ top: 0, left: 0, w: 11, h: 3, chans: { 0: plane(11, 3, 1, 5) }, comp: 1, name: 'bits' }], merged: { comp: 0, planes: P(11, 3, 1, 1) } }));
// 4. colour modes
const pal = new Uint8Array(768); for (let i = 0; i < 256; i++) { pal[i] = i; pal[256 + i] = 255 - i; pal[512 + i] = (i * 3) & 255; }
await add('mode_indexed', build({ w: 4, h: 3, mode: 2, channels: 1, palette: pal, layers: [{ top: 0, left: 0, w: 4, h: 3, chans: { 0: plane(4, 3, 8, 2) }, comp: 0, name: 'idx' }], merged: { comp: 1, planes: P(4, 3, 8, 1) } }));
await add('mode_indexed_shortpal', build({ w: 4, h: 3, mode: 2, channels: 1, palette: pal.slice(0, 100), merged: { comp: 0, planes: P(4, 3, 8, 1) } }));
await add('mode_gray', build({ w: 4, h: 3, mode: 1, channels: 1, layers: [{ top: 0, left: 0, w: 4, h: 3, chans: { 0: plane(4, 3, 8, 2), [-1]: plane(4, 3, 8, 8) }, comp: 2, name: 'gray' }], transparency: true, merged: { comp: 0, planes: P(4, 3, 8, 1) } }));
await add('mode_gray16', build({ w: 4, h: 3, depth: 16, mode: 1, channels: 1, merged: { comp: 3, planes: P(4, 3, 16, 1) } }));
await add('mode_cmyk', build({ w: 4, h: 3, mode: 4, channels: 4, layers: [{ top: 0, left: 0, w: 4, h: 3, chans: { 0: plane(4, 3, 8, 2), 1: plane(4, 3, 8, 3), 2: plane(4, 3, 8, 4), 3: plane(4, 3, 8, 5) }, comp: 1, name: 'cmyk' }], merged: { comp: 0, planes: P(4, 3, 8, 4) } }));
await add('mode_lab', build({ w: 4, h: 3, mode: 9, channels: 3, layers: [{ top: 0, left: 0, w: 4, h: 3, chans: { 0: plane(4, 3, 8, 2), 1: plane(4, 3, 8, 3), 2: plane(4, 3, 8, 4) }, comp: 0, name: 'lab' }], merged: { comp: 2, planes: P(4, 3, 8, 3) } }));
await add('mode_multichannel', build({ w: 4, h: 3, mode: 7, channels: 3, merged: { comp: 0, planes: P(4, 3, 8, 3) } }));
await add('mode_duotone', build({ w: 4, h: 3, mode: 8, channels: 1, merged: { comp: 0, planes: P(4, 3, 8, 1) } }));
await add('psb_rle', build({ version: 2, w: 6, h: 5, transparency: true, channels: 4, layers: [LL(6, 5, 8, 1, { name: 'psb' }), { top: 0, left: 0, w: 0, h: 0, chans: {}, name: 'g', section: 3 }, LL(2, 2, 8, 1, { name: 'in' }), { top: 0, left: 0, w: 0, h: 0, chans: {}, name: 'Grp', section: 1 }], merged: { comp: 1, planes: P(6, 5, 8, 4) } }));
await add('psb_lr16', build({ version: 2, w: 4, h: 3, depth: 16, transparency: true, channels: 4, lr: { key: 'Lr16', layers: [LL(4, 3, 16, 3, { name: 'wide' })] }, merged: { comp: 3, planes: P(4, 3, 16, 4) } }));
// 5. files the JavaScript writer makes
const rgba = (w, h, k) => { const a = new Uint8Array(w * h * 4); for (let i = 0; i < a.length; i++) a[i] = (i * (k + 3) + (i >> 2)) & 255; return a; };
const wr = W.writePsd({ width: 9, height: 7, dpi: 96, layers: [
  { name: 'base', left: 0, top: 0, width: 9, height: 7, rgba: rgba(9, 7, 1), opacity: 255, blend: 'normal', visible: true },
  { name: 'ünï', left: 2, top: 1, width: 5, height: 4, rgba: rgba(5, 4, 2), opacity: 128, blend: 'multiply', visible: false, groupPath: ['A', 'B'] },
  { name: 'top', left: -2, top: 3, width: 6, height: 6, rgba: rgba(6, 6, 3), opacity: 77, blend: 'soft-light', visible: true, groupPath: ['A'] }] });
await add('written', wr.bytes);
// 6. damaged and cut files
const cuts = [0, 3, 4, 5, 10, 25, 26, 30, 31, 40, 60, 100, 150, 200, 230, 260, 300, 350, 400, 450, 500, 550, 600, 700, 800, 900, 1000, 1100].filter((n) => n < f2.length);
for (const n of cuts) await add('cut_rle_' + n, f2.slice(0, n));
const zf = lz(2); for (const n of [400, 450, 500]) if (n < zf.length) await add('cut_zip_' + n, zf.slice(0, n));
const flip = (b, at, v) => { const c = Uint8Array.from(b); c[at] = v === undefined ? c[at] ^ 0xff : v; return c; };
await add('bad_sig', flip(f2, 0, 0x58)); await add('bad_version', flip(f2, 5, 3)); await add('bad_depth', flip(f2, 23, 7)); await add('bad_mode', flip(f2, 25, 5)); await add('bad_channels', flip(f2, 13, 0));
const zero = (b, off, n) => { const c = Uint8Array.from(b); for (let i = 0; i < n; i++) c[off + i] = 0; return c; };
await add('zero_width', zero(f2, 18, 4)); await add('zero_height', zero(f2, 14, 4));
const bigW = Uint8Array.from(f2); bigW.set(u32(30001), 18); await add('too_wide', bigW);
const zz = Uint8Array.from(zf), zi = zf.length - 30; zz[zi] ^= 0x55; await add('corrupt_zip_tail', zz);
const zcorr = Uint8Array.from(zf); for (let i = zf.length - 40; i < zf.length - 20; i++) zcorr[i] ^= 0xa5; await add('corrupt_zip_mid', zcorr);
await add('zip_trailing', Uint8Array.from([...zf, 1, 2, 3]));
const rc = Uint8Array.from(f2); for (let i = 300; i < 330; i++) rc[i] = 0x81; await add('corrupt_rle', rc);
await add('empty', new Uint8Array(0)); await add('four', Uint8Array.from(str('8BPS'))); await add('text', Uint8Array.from(str('hello world, this is not a psd file')));
const hugeLayers = build({ w: 4, h: 3, layers: [{ top: 0, left: 0, w: 300001, h: 2, chans: {}, name: 'big' }] }); await add('layer_too_big', hugeLayers);
await add('no_merged_data', build({ w: 3, h: 3, layers: [LL(3, 3, 8, 0, { name: 'only' })] }));
await add('no_merged_data_ok', build({ w: 3, h: 3, layers: [LL(3, 3, 8, 0, { name: 'only' })] }), { merged: false });
await add('merged_comp9', build({ w: 3, h: 3, merged: { comp: 9, planes: P(3, 3, 8, 3) } }));
// the blend table, one layer for each key
out.blend = R.BLEND_KEYS;
out.unpack = [[[1, 2, 3, 250, 9], 7], [[0, 7], 1], [[200, 5], 3], [[128, 1, 0, 9], 1], [[1, 2], 2], [[2, 1], 3]].map(([src, n]) => { try { const o = new Uint8Array(n); R.unpackBits(Uint8Array.from(src), o); return { src, n, r: Array.from(o) }; } catch (e) { return { src, n, err: e.code, detail: e.detail }; } });
console.log(JSON.stringify(out));
