// CC_APP=<0.17.0 app folder> node thumbnail_oracle.mjs > thumbnail_oracle.json
// Runs app/thumbnail.js (CadCraft 0.17.0): fitSize, dibFromRGBA, pngFromRGBA, previewOf, the DXF thumbnail section (write, replace, read, hostile
// text), readDwgPreview on built files (all three kinds, damaged), toImage and previewOfFile.
const A = process.env.CC_APP || 'cadcraft-0.17.0/app';
const T = await import(A + '/thumbnail.js');
const J = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x)));
const hex = (b) => Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
// a byte array: whole as hex when short, else count, a position-weighted sum, the head and the tail
const summ = (b) => { if (b === null) return null; let s = 0; for (let i = 0; i < b.length; i++) s = (s + b[i] * ((i % 251) + 1)) % 4294967296; return b.length <= 400 ? { hex: hex(b) } : { n: b.length, sum: s, head: hex(b.subarray(0, 64)), tail: hex(b.subarray(b.length - 32)) }; };
let seed = 99; const rnd = () => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return seed & 255; };
const pic = (w, h, n = w * h * 4) => Uint8Array.from({ length: n }, (_, i) => (n > 400 ? (i * 7 + (i >> 8)) & 255 : rnd()));
const out = {};
out.fit = [[100, 50], [1000, 500], [500, 1000], [256, 256], [10, 10], [1, 1000], [0, 5], [5, -1], [NaN, 5], [3000, 1], [1e9, 1e9]].flatMap(([w, h]) => [undefined, 64].map((m) => ({ w: J(w), h: J(h), max: m ?? null, r: J(m === undefined ? T.fitSize(w, h) : T.fitSize(w, h, m)) })));
out.pics = [];
for (const [w, h, n] of [[1, 1], [3, 2], [5, 5], [2, 3, 5], [7, 1], [0, 0], [4, 0], [0, 4], [100, 40], [300, 300], [257, 3], [1, 1, 0]]) {
  const rgba = pic(w, h, n ?? w * h * 4);
  const r = { w, h, n: rgba.length, seed: [...rgba.subarray(0, 8)] };
  out.pics.push({ ...r, rgba: rgba.length <= 400 ? hex(rgba) : null, dib: summ(T.dibFromRGBA(rgba, w, h)), png: summ(T.pngFromRGBA(rgba, w, h)) });
}
out.pics.push({ w: -2, h: 3, n: 0, rgba: '', dibThrows: (() => { try { T.dibFromRGBA(new Uint8Array(0), -2, 3); return false; } catch { return true; } })() });
out.pics.push({ w: -2, h: -3, n: 0, rgba: '', dib: summ(T.dibFromRGBA(new Uint8Array(0), -2, -3)) });
const dibs = [new Uint8Array(0), pic(0, 0, 1), pic(0, 0, 40), pic(0, 0, 300), pic(0, 0, 129), pic(0, 0, 128), pic(0, 0, 256)];
const dxf = (nl, extra = []) => ['  0', 'SECTION', '  2', 'HEADER', '  9', '$ACADVER', '  1', 'AC1015', '  0', 'ENDSEC', ...extra, '  0', 'EOF'].join(nl) + nl;
out.dxfLines = dibs.map((d) => ({ n: d.length, dib: hex(d), r: T.dxfThumbnailLines(d) }));
out.dxf = [];
for (const d of dibs) for (const [name, text] of [['lf', dxf('\n')], ['crlf', dxf('\r\n')], ['replace', T.addThumbnailToDxf(dxf('\n'), pic(0, 0, 50))], ['noeof', '  0\nSECTION\n  2\nHEADER\n  0\nENDSEC\n'], ['empty', ''], ['eof only', '0\nEOF'], ['spaced', ' 0 \n SECTION \n 2 \n THUMBNAILIMAGE \n 90\n3\n310\nAABBCC\n 0\n ENDSEC \n  0\n EOF \n'],
  ['unclosed', '  0\nSECTION\n  2\nTHUMBNAILIMAGE\n 90\n4\n310\nAABB\n  0\nEOF\n']]) {
  const r = T.addThumbnailToDxf(text, d);
  const back = T.readDxfThumbnail(r);
  out.dxf.push({ name, dib: hex(d), text, r, back: back === null ? null : hex(back) });
}
out.read = ['', '  0\nSECTION\n  2\nTHUMBNAILIMAGE\n 90\n3\n310\nAABBCC\n  0\nENDSEC\n', '0\nSECTION\n2\nTHUMBNAILIMAGE\n90\n2\n310\nAABBCCDD\n0\nENDSEC', '0\nSECTION\n2\nTHUMBNAILIMAGE\n310\nAABBCC\n0\nENDSEC', '0\nSECTION\n2\nTHUMBNAILIMAGE\n90\n9\n310\nAABB\n0\nENDSEC',
  '0\nSECTION\n2\nTHUMBNAILIMAGE\n90\n-1\n310\nAABBCC\n0\nENDSEC', '0\nSECTION\n2\nTHUMBNAILIMAGE\n90\nxyz\n310\nAABBCCDD\n0\nENDSEC', '0\nSECTION\n2\nTHUMBNAILIMAGE\n90\n2\n310\nGGHH11\n0\nENDSEC', '0\nSECTION\n2\nTHUMBNAILIMAGE\n90\n3\n310\nAAB\n310\nBCC\n0\nENDSEC', '0\r\nSECTION\r\n2\r\nTHUMBNAILIMAGE\r\n90\r\n2\r\n310\r\nAABB\r\n0\r\nENDSEC',
  '0\nSECTION\n2\nTHUMBNAILIMAGE\n90\n 2 \n310\n 0x1F-1 \n0\nENDSEC', '0\nSECTION\n2\nTHUMBNAILIMAGE\n', '0\nSECTION\n2\nTHUMBNAILIMAGE\n90', '0\nSECTION\n2\nHEADER\n0\nENDSEC', '0\nSECTION\n2\nTHUMBNAILIMAGE\n90\n2\n310\n\u00e9\u00e9AABB\n0\nENDSEC', '0\nSECTION\n2\nTHUMBNAILIMAGE\n90\n0\n310\nAABB\n0\nENDSEC'].map((t) => { const r = T.readDxfThumbnail(t); return { t, r: r === null ? null : hex(r) }; });
// built DWG-like files
const le = (n) => [n & 255, (n >> 8) & 255, (n >> 16) & 255, (n >>> 24) & 255];
const SEN = [0x1F, 0x25, 0x6D, 0x07, 0xD4, 0x36, 0x28, 0x28, 0x9D, 0x57, 0xCA, 0x3F, 0x9D, 0x44, 0x10, 0x2B];
const dwg = (entries, { pre = 20, tail = 5, size4 = 0, cut = 0 } = {}) => {
  const head = Array.from({ length: pre }, (_, i) => (i * 7) & 0x1e), data = [];
  const table = []; for (const e of entries) { table.push(e.code, ...le(0), ...le(e.data.length)); data.push(...e.data); }
  const all = [...head, ...SEN, ...le(size4), entries.length, ...table, ...data, ...Array(tail).fill(9)];
  return Uint8Array.from(all.slice(0, all.length - cut));
};
const dib24 = (hdr = 40, bpp = 24, used = 0) => { const b = new Uint8Array(Math.max(hdr, 40) + 16); const v = new DataView(b.buffer); v.setUint32(0, hdr, true); v.setUint16(14, bpp, true); if (hdr >= 36) v.setUint32(32, used, true); return b; };
const png = Uint8Array.from([137, 80, 78, 71, 13, 10, 26, 10, 1, 2, 3]), wmf = Uint8Array.from([1, 2, 3, 4, 5]);
const cases = {
  bmp: dwg([{ code: 2, data: [...dib24()] }]), png: dwg([{ code: 6, data: [...png] }]), wmf: dwg([{ code: 3, data: [...wmf] }]), 'bmp then png': dwg([{ code: 2, data: [...dib24()] }, { code: 6, data: [...png] }]),
  'unknown then png': dwg([{ code: 1, data: [1, 2, 3] }, { code: 6, data: [...png] }]), 'header only': dwg([{ code: 1, data: [1, 2, 3] }]), 'zero count': dwg([]), 'cut data': dwg([{ code: 2, data: [...dib24()] }], { cut: 12, tail: 0 }), 'cut table': dwg([{ code: 6, data: [...png] }], { cut: 40, tail: 0 }),
  'no sentinel': Uint8Array.from({ length: 80 }, (_, i) => i), 'sentinel at end': Uint8Array.from([...Array(10).fill(0), ...SEN]), 'sentinel too near end': Uint8Array.from([...Array(10).fill(0), ...SEN, 0, 0, 0, 0]), 'nine entries': (() => { const b = dwg([{ code: 6, data: [1] }]); b[20 + 16 + 4] = 9; return b; })(),
  'no pre': dwg([{ code: 6, data: [...png] }], { pre: 0 }), 'double sentinel': Uint8Array.from([...SEN.slice(0, 5), ...dwg([{ code: 6, data: [...png] }])]),
  'huge size': (() => { const b = dwg([{ code: 6, data: [...png] }]); const o = 20 + 16 + 4 + 1 + 5; b.set([255, 255, 255, 255], o); return b; })(), 'bmp 12 header': dwg([{ code: 2, data: [...dib24(12)] }]), 'bmp 8 bit': dwg([{ code: 2, data: [...dib24(40, 8, 0)] }]), 'bmp 8 bit used': dwg([{ code: 2, data: [...dib24(40, 8, 16)] }]),
  'bmp hdr 130': dwg([{ code: 2, data: [...dib24(130)] }]), 'bmp hdr 8': dwg([{ code: 2, data: [...dib24(8)] }]), 'bmp short': dwg([{ code: 2, data: [1, 2, 3] }]), 'bmp 4 bytes': dwg([{ code: 2, data: [40, 0, 0, 0] }]), 'bmp 20 bytes': dwg([{ code: 2, data: [40, 0, 0, 0, ...Array(16).fill(0)] }]), 'bmp 1 bit': dwg([{ code: 2, data: [...dib24(40, 1, 0)] }]),
};
out.dwg = Object.entries(cases).map(([name, b]) => { let pv, img, err = null; try { pv = T.readDwgPreview(b); } catch (e) { pv = null; err = String(e).slice(0, 30); } let ie = null; try { img = T.toImage(pv); } catch (e) { img = null; ie = 1; } return { name, bytes: hex(b), pv: pv ? { kind: pv.kind, bytes: hex(pv.bytes) } : null, readThrows: err !== null, img: img ? { type: img.type, bytes: hex(img.bytes) } : null, imgThrows: ie !== null }; });
out.image = [null, { kind: 'png', bytes: png }, { kind: 'png', bytes: new Uint8Array(0) }, { kind: 'wmf', bytes: wmf }, { kind: 'bmp', bytes: dib24() }, { kind: 'bmp', bytes: dib24(12) }, { kind: 'bmp', bytes: dib24(40, 4, 0) }, { kind: 'bmp', bytes: dib24(124, 24) }, { kind: 'bmp', bytes: dib24(125, 24) }, { kind: 'bmp', bytes: new Uint8Array(2) }, { kind: 'bmp', bytes: new Uint8Array(35).fill(40) }, { kind: 'bmp' }].map((pv) => { let r, thr = false; try { r = T.toImage(pv); } catch { thr = true; } return { pv: pv ? { kind: pv.kind, bytes: pv.bytes ? hex(pv.bytes) : null } : null, thr, r: r ? { type: r.type, bytes: hex(r.bytes) } : null }; });
const bom = (s) => Uint8Array.from([0xEF, 0xBB, 0xBF, ...new TextEncoder().encode(s)]);
const dxfText = T.addThumbnailToDxf(dxf('\n'), dib24());
const files = { 'dxf lf': [new TextEncoder().encode(dxfText), 'a.dxf'], 'dxf upper name': [new TextEncoder().encode(dxfText), 'A.DXF'], 'dxf bom': [bom(dxfText), 'a.dxf'], 'dxf no ext': [new TextEncoder().encode(' ' + dxfText), 'drawing'], 'dxf starts 0': [new TextEncoder().encode(dxfText.trimStart()), ''],
  'dxf none': [new TextEncoder().encode(dxf('\n')), 'a.dxf'], 'dxf crlf': [new TextEncoder().encode(T.addThumbnailToDxf(dxf('\r\n'), dib24())), 'a.dxf'], 'dwg': [cases.bmp, 'a.dwg'], 'dwg png': [cases.png, ''], 'short': [new Uint8Array(15), 'a.dwg'], 'null': [null, 'a.dwg'], 'dwg named dxf': [cases.png, 'x.dxf'], 'binary dxf': [Uint8Array.from([...new TextEncoder().encode('AutoCAD Binary DXF\r\n\x1a\0'), 1, 2, 3, 4, 5]), 'a.dxf'] };
out.file = Object.entries(files).map(([name, [b, n]]) => { let r; try { r = T.previewOfFile(b, n); } catch { r = 'threw'; } return { name, n, bytes: b ? hex(b) : null, r: r === 'threw' ? 'threw' : r ? { type: r.type, bytes: hex(r.bytes) } : null }; });
console.log(JSON.stringify(out));
