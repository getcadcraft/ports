// Oracle for shx.rs (shx.js, CadCraft 0.17.0): node shx_oracle.mjs <0.17.0 app dir> > data/shx_oracle.json
// The fonts are built here from the published byte codes (no font file of another program is used).
import path from 'node:path';
const APP = process.argv[2];
const S = await import(path.join(APP, 'shx.js'));
const enc = (s) => [...s].map((c) => c.charCodeAt(0));
const u16 = (n) => [n & 255, (n >> 8) & 255];
const u32 = (n) => [n & 255, (n >> 8) & 255, (n >> 16) & 255, (n >>> 24) & 255];
const sh = (name, ops) => [...enc(name), 0, ...ops, 0];
const hdr = (kind, minor = 0) => [...enc(`AutoCAD-86 ${kind} 1.${minor}\r\n`), 0x1a];
const fhead = (name, above, below, modes, extra = []) => [...enc(name), 0, above, below, modes, ...extra];
function shapesFont(map, head = fhead('TESTFONT', 21, 7, 0)) {
  const items = [[0, head], ...Object.entries(map).map(([k, v]) => [Number(k), v])];
  return new Uint8Array([...hdr('shapes'), 0, 0, 0, 0, ...u16(items.length), ...items.flatMap(([c, d]) => [...u16(c), ...u16(d.length)]), ...items.flatMap(([, d]) => d)]);
}
function unifont(map, head = fhead('UNIFONT', 16, 4, 0), count) {
  const items = Object.entries(map).map(([k, v]) => [Number(k), v]);
  return new Uint8Array([...hdr('unifont'), ...u32(count ?? items.length), ...u16(head.length), ...head, ...items.flatMap(([c, d]) => [...u16(c), ...u16(d.length), ...d])]);
}
function bigfont(map, ranges, head, unused = 0) {
  const items = [[0, head], ...Object.entries(map).map(([k, v]) => [Number(k), v])];
  const hlen = 2 + 2 + ranges.length * 4 + (items.length + unused) * 8 + 6 - 2 - 2 + 2;
  const base = hdr('bigfont').length + 6 + ranges.length * 4 + (items.length + unused) * 8;
  let off = base; const idx = [], data = [];
  for (const [c, d] of items) { idx.push(...u16(c), ...u16(d.length), ...u32(off)); data.push(...d); off += d.length; }
  for (let i = 0; i < unused; i++) idx.push(0, 0, 0, 0, 0, 0, 0, 0);
  return new Uint8Array([...hdr('bigfont'), 0, 0, ...u16(items.length + unused), ...u16(ranges.length), ...ranges.flatMap(([a, b]) => [...u16(a), ...u16(b)]), ...idx, ...data]);
}
const V = (len, dir) => (len << 4) | dir;
const glyphs = {
  32: sh('SP', [0x2, V(8, 0)]), 33: sh('EX', [0x2, V(2, 0), 1, V(10, 4), 2, V(3, 12), 1, V(1, 4)]),
  63: sh('Q', [2, V(3, 4), 1, 0xc, 0, 0, 0x7f, V(2, 4)]),
  65: sh('A', [2, V(2, 0), 1, V(14, 2), V(14, 14), 2, V(7, 9), 1, V(5, 0), 2, V(2, 0)]),
  66: sh('B', [1, V(10, 4), 8, 6, 0xf8, 8, 0xf8, 0xfa, 9, 4, 4, 0xfc, 0xfc, 0, 0, 2, V(3, 0)]),
  67: sh('C', [1, 0x0a, 8, 0x1c, 2, V(4, 0)]), 68: sh('D', [1, 0x0b, 0, 0, 0, 12, 0x12, V(2, 4)]), 69: sh('E', [1, 0x0b, 40, 20, 0, 8, 0x93, V(2, 0)]),
  70: sh('F', [1, 0x0c, 10, 0, 100, V(2, 4), 0x0d, 5, 5, 60, 5, 0xfb, 0x20, 0, 0]), 71: sh('G', [3, 2, 1, V(8, 0), 4, 3, V(2, 4), 5, V(3, 0), 5, V(3, 4), 6, V(1, 2), 6, V(1, 6)]),
  72: sh('H', [7, 65, 2, V(3, 0), 7, 66]), 73: sh('I', [4, 2, 1, V(8, 0), 2, 3, 2, V(2, 4)]), 74: sh('J', [1, V(5, 0), 0xe, 8, 5, 6, V(5, 12), 7, 74]),
  75: sh('K', [0xe, 7, 200, 1, V(3, 0), 0xe, 0x0b, 1, 2, 3, 4, 5, 1, V(3, 4)]), 76: sh('L', [3, 0]), 77: sh('M', [5, 5, 5, 5, 5, 5, 5, 1, V(1, 0)]),
  78: sh('N', [1, 8, 127, 127, 8, 128, 129, 9, 3, 4, 0, 0]), 79: sh('O', [1, 0x0a, 4, 0x08, 0x0a, 4, 0x88, 0x0a, 7, 0x05, 0x0b, 10, 5, 0, 8, 0x12]),
  0x80: sh('EURO', [1, V(4, 0), V(4, 2), V(4, 4)]), 127: sh('DEG', [1, V(2, 1), V(2, 7)]), 128: sh('PM', [1, V(2, 3), V(2, 5)]), 129: sh('DIA', [1, V(5, 0), V(5, 4), V(5, 8)]),
  0x2300: sh('PHI', [1, V(1, 0)]), 0x61: sh('a', [1, V(6, 0)]),
};
const rnd = (() => { let s = 12345; return () => { s = (Math.imul(s, 1103515245) + 12345) >>> 0; return s / 4294967296; }; })();
const fuzz = {};
for (let i = 0; i < 160; i++) { const n = 2 + Math.floor(rnd() * 28), ops = []; for (let k = 0; k < n; k++) ops.push(Math.floor(rnd() * (rnd() < 0.5 ? 16 : 256))); fuzz[1000 + i] = [83, 0, ...ops.filter((x, j) => j < n - 1 || x !== 0), 0]; }
fuzz[2000] = sh('LOOP', [7, 0x2d]); fuzz[0x2d] = sh('LOOP2', [7, 0x2d + 0]);
Object.assign(fuzz, { 3000: sh('PUSH', [5, 5, 5, 5, 5, 5, 5]), 3001: sh('DIV0', [3, 0]), 3002: sh('LONG', [0xd, ...Array.from({ length: 2000 }, (_, i) => (i % 2 ? 1 : 3))]), 3003: sh('TRUNC', [8, 5]), 3004: sh('TRUNC2', [0xa, 4]), 3005: sh('NONAME', []) });
const fonts = {
  shapes: shapesFont({ ...glyphs, ...fuzz }), shapes2: shapesFont({ 65: sh('A', [1, V(5, 0)]), 63: sh('Q', [1, V(1, 0)]) }, fhead('NOABOVE', 0, 0, 0)),
  uni: unifont({ 0x41: sh('A', [1, V(5, 0), 7, 0x4e, 0x2d]), 0x4e2d: sh('CJK', [1, V(3, 4), V(3, 0), V(3, 12)]), 0x3f: sh('Q', [1, V(1, 0)]), 0x20: sh('SP', [2, V(4, 0)]) }),
  uni2: unifont({ 0x41: sh('A', [1, V(5, 0)]) }, fhead('UNI2', 16, 4, 0), 1000),
  big: bigfont({ 0x8140: sh('B1', [1, V(8, 0)]), 0x8141: sh('B2', [1, V(8, 4), 7, 0, 0x81, 0x40, 1, 2, 10, 12]), 0x41: sh('A', [1, V(2, 2)]) }, [[0x81, 0x9f]], fhead('BIG', 21, 3, 0, [18, 0]), 2),
  big2: bigfont({ 0x41: sh('A', [1, V(2, 2)]) }, [], fhead('BIG2', 21, 3, 0, [])),
};
const bad = {
  empty: [], junk: enc('hello there, this is not a font'), wrongVersion: [...enc('AutoCAD-86 shapes 2.0\r\n'), 0x1a, ...Array(20).fill(0)], noEOF: [...enc('AutoCAD-86 shapes 1.0\r\n'), 0x20, ...Array(20).fill(0)],
  cut1: [...fonts.shapes.slice(0, 30)], cut2: [...fonts.shapes.slice(0, fonts.shapes.length - 5)], noShapes: [...shapesFont({}).slice(0, 0), ...hdr('shapes'), 0, 0, 0, 0, 0, 0],
  tooMany: [...hdr('shapes'), 0, 0, 0, 0, ...u16(65535)], noNameEnd: [...hdr('shapes'), 0, 0, 0, 0, 1, 0, 0, 0, 3, 0, 65, 66, 67],
  uniCut: [...hdr('unifont'), ...u32(2), ...u16(50), 1, 2], bigPast: [...hdr('bigfont'), 0, 0, 1, 0, 0, 0, 0x41, 0, 5, 0, 255, 255, 0, 0], bigCut: [...hdr('bigfont'), 0, 0, 9, 0, 3, 0],
};
const out = { bad: {}, fonts: {} };
for (const [k, b] of Object.entries(bad)) { let r; try { const f = S.parseShx(new Uint8Array(b)); r = { ok: true, shapes: f.shapes.size }; } catch (e) { r = { err: e.message }; } out.bad[k] = { bytes: b, r }; }
const sg = (g) => g === null ? null : { strokes: g.strokes, endX: g.endX, endY: g.endY, bad: g.bad ?? null };
const chars = [...'AB?  ! (CDEFGHIJKLMNOabz€°±⌀∅\u00a0−中é\t'];
const strs = ['AB', 'A B?', 'a', 'HELLO', '€°±⌀', 'zz', '中A', '', ' !', '(AB)'];
const codeOf = (font, ch) => ch.codePointAt(0) + (font.shapes.has(ch.codePointAt(0) + 1) ? 1 : 0);
for (const [name, bytes] of Object.entries(fonts)) {
  const f = S.parseShx(bytes);
  const codes = [...f.shapes.keys()].sort((a, b) => a - b);
  const rec = { bytes: [...bytes], font: { kind: f.kind, name: f.name, above: f.above, below: f.below, modes: f.modes, width: f.width ?? null, ranges: f.ranges ?? [], codes } };
  rec.glyphs = codes.map((c) => sg(S.glyphStrokes(f, c))).concat([sg(S.glyphStrokes(f, 99999))]);
  rec.glyphCodes = codes.concat([99999]);
  const fb = name === 'big' ? S.parseShx(fonts.big) : null;
  const optsList = [{}, { reverse: true }, { widthOnly: true }, { codeOf }, ...(name === 'uni' ? [{ fallback: S.parseShx(fonts.shapes) }] : []), ...(name === 'shapes2' ? [{ fallback: S.parseShx(fonts.big) }] : [])];
  rec.optsNames = optsList.map((o) => Object.keys(o).join('+') || 'none');
  rec.defaultCode = chars.map((ch) => S.defaultCode(f, ch));
  rec.charGlyph = optsList.map((o) => chars.map((ch) => { const c = S.charGlyph(f, ch, o); return c === null ? null : { strokes: c.g.strokes, endX: c.g.endX, endY: c.g.endY, bad: c.g.bad ?? null, k: c.k, missing: !!c.missing }; }));
  rec.textStrokes = optsList.map((o) => strs.map((s) => S.textStrokes(f, s, 2.5, o)));
  rec.charAdvance = optsList.map((o) => chars.map((ch) => S.charAdvance(f, ch, o)));
  rec.textAdvance = optsList.map((o) => strs.map((s) => S.textAdvance(f, s, 3, o)));
  out.fonts[name] = rec;
}
out.strs = strs; out.chars = chars;
console.log(JSON.stringify(out));
