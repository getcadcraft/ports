// Node oracle for text-font-cff.js (0.17.0). The fonts are built here, byte by byte, from the CFF / Type 2 specifications
// (no font file is read); the JS reader's answers on them are the expected values.
//   node tests/oracle_js/text_font_cff.mjs <partcraft-0.17.0>/app > tests/data/text_font_cff_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const { readCff, sfntTables, flattenCubic } = await import(pathToFileURL(path.join(appDir, 'text-font-cff.js')).href);

// ---------------------------------------------------------------- encoders
const OPS = { hstem: 1, vstem: 3, vmoveto: 4, rlineto: 5, hlineto: 6, vlineto: 7, rrcurveto: 8, callsubr: 10, return: 11, endchar: 14, hstemhm: 18, hintmask: 19, cntrmask: 20,
  rmoveto: 21, hmoveto: 22, vstemhm: 23, rcurveline: 24, rlinecurve: 25, vvcurveto: 26, hhcurveto: 27, callgsubr: 29, vhcurveto: 30, hvcurveto: 31 };
const ESC = { and: 3, or: 4, not: 5, abs: 9, add: 10, sub: 11, div: 12, neg: 14, eq: 15, drop: 18, put: 20, get: 21, ifelse: 22, random: 23, mul: 24, sqrt: 26, dup: 27, exch: 28,
  index: 29, roll: 30, hflex: 34, flex: 35, hflex1: 36, flex1: 37 };
function csNum(v) {
  if (Number.isInteger(v)) {
    if (v >= -107 && v <= 107) return [v + 139];
    if (v >= 108 && v <= 1131) { const w = v - 108; return [247 + (w >> 8), w & 255]; }
    if (v >= -1131 && v <= -108) { const w = -v - 108; return [251 + (w >> 8), w & 255]; }
    if (v >= -32768 && v <= 32767) return [28, (v >> 8) & 255, v & 255];
  }
  const f = Math.round(v * 65536);
  return [255, (f >> 24) & 255, (f >> 16) & 255, (f >> 8) & 255, f & 255];
}
const cs = (...items) => {
  const out = [];
  for (const it of items) {
    if (typeof it === 'number') out.push(...csNum(it));
    else if (typeof it === 'string') { if (it in OPS) out.push(OPS[it]); else if (it in ESC) out.push(12, ESC[it]); else throw new Error('op ' + it); }
    else out.push(...it.raw);
  }
  return Uint8Array.from(out);
};
const raw = (...b) => ({ raw: b });
const be16 = (v) => [(v >> 8) & 255, v & 255];
const be32 = (v) => [(v >>> 24) & 255, (v >> 16) & 255, (v >> 8) & 255, v & 255];
function index(items, offSize = 2) {
  if (!items.length) return [0, 0];
  const out = [...be16(items.length), offSize];
  let o = 1;
  const put = (n) => { for (let k = offSize - 1; k >= 0; k--) out.push((n >> (8 * k)) & 255); };
  put(o); for (const it of items) { o += it.length; put(o); }
  for (const it of items) out.push(...it);
  return out;
}
const dInt = (v) => [29, ...be32(v)];   // always five bytes, so offsets can be laid out in one pass
const dSmall = (v) => (v >= -107 && v <= 107 ? [v + 139] : v >= 108 && v <= 1131 ? [247 + ((v - 108) >> 8), (v - 108) & 255] : v <= -108 && v >= -1131 ? [251 + ((-v - 108) >> 8), (-v - 108) & 255] : [28, ...be16(v & 0xffff)]);
function dReal(x) {
  let s = String(x).replace('e-', 'c').replace('e', 'b').replace('E-', 'c').replace('E', 'b');
  const nib = [];
  for (const ch of s) nib.push(ch === '.' ? 10 : ch === 'b' ? 11 : ch === 'c' ? 12 : ch === '-' ? 14 : Number(ch));
  nib.push(15); if (nib.length & 1) nib.push(15);
  const out = [30]; for (let i = 0; i < nib.length; i += 2) out.push((nib[i] << 4) | nib[i + 1]);
  return out;
}
const dop = (op) => (op >= 1200 ? [12, op - 1200] : [op]);

// ---------------------------------------------------------------- the font builder
function buildCff(o) {
  const glyphs = o.glyphs.map((g) => (g instanceof Uint8Array ? g : cs(...g)));
  const gsubrs = (o.gsubrs || []).map((g) => cs(...g));
  const head = [1, 0, 4, 1];
  const names = index([Uint8Array.from([84])]), strings = index([]);
  const gs = index(gsubrs);
  const csIdx = index(glyphs, 4);
  const parts = {};
  // layout: header, names, top, strings, gsubrs, [charset], charstrings, [privates and local subrs], [fdarray], [fdselect]
  const topFor = (off) => {
    const t = [];
    if (o.cid) t.push(...dSmall(391), ...dSmall(392), ...dSmall(0), ...dop(1230));
    if (o.charsetBytes) t.push(...dInt(off.charset), ...dop(15));
    else if (o.charsetPre !== undefined) t.push(...dSmall(o.charsetPre), ...dop(15));
    if (o.topMatrix) { for (const v of o.topMatrix) t.push(...dReal(v)); t.push(...dop(1207)); }
    if (o.ctype !== undefined) t.push(...dSmall(o.ctype), ...dop(1206));
    t.push(...dInt(off.cs), ...dop(17));
    if (!o.cid && o.local) t.push(...dInt(off.privSize), ...dInt(off.priv), ...dop(18));
    if (o.cid) t.push(...dInt(off.fdarray), ...dop(1236), ...dInt(off.fdselect), ...dop(1237));
    return Uint8Array.from(t);
  };
  const fixedTop = index([topFor({ charset: 0, cs: 0, privSize: 0, priv: 0, fdarray: 0, fdselect: 0 })]);
  let at = head.length + names.length + fixedTop.length + strings.length + gs.length;
  const off = {};
  if (o.charsetBytes) { off.charset = at; at += o.charsetBytes.length; }
  off.cs = at; at += csIdx.length;
  const privOf = (local, matrix) => {   // a private DICT followed by its local subroutines
    const subs = index((local || []).map((g) => cs(...g)));
    const dict = (n) => { const d = []; if (local && local.length) d.push(...dInt(n), ...dop(19)); d.push(...dSmall(500), ...dop(20)); return d; };
    const size = dict(0).length;
    return { dict: dict(size), subs, size };
  };
  const body = [];
  if (!o.cid) {
    if (o.local) { const p = privOf(o.local); off.priv = at; off.privSize = p.size; body.push(...p.dict, ...p.subs); at += p.dict.length + p.subs.length; }
  } else {
    const dicts = [];
    for (const fd of o.fds) { const p = privOf(fd.local); fd.p = p; fd.off = at; body.push(...p.dict, ...p.subs); at += p.dict.length + p.subs.length; }
    const fdDicts = o.fds.map((fd) => { const d = []; if (fd.matrix) { for (const v of fd.matrix) d.push(...dReal(v)); d.push(...dop(1207)); } d.push(...dInt(fd.p.size), ...dInt(fd.off), ...dop(18)); return Uint8Array.from(d); });
    const fdIdx = index(fdDicts);
    off.fdarray = at; body.push(...fdIdx); at += fdIdx.length;
    off.fdselect = at; body.push(...o.fdselect); at += o.fdselect.length;
  }
  const top = index([topFor(off)]);
  return Uint8Array.from([...head, ...names, ...top, ...strings, ...gs, ...(o.charsetBytes || []), ...csIdx, ...body]);
}
function cmap4(map) {   // map: [[code, gid] …] sorted; one segment per code, idRangeOffset 0
  const segs = map.map(([c, g]) => ({ s: c, e: c, d: (g - c) & 0xffff }));
  segs.push({ s: 0xffff, e: 0xffff, d: 1 });
  const n = segs.length;
  const sub = [...be16(4), ...be16(16 + 8 * n), ...be16(0), ...be16(2 * n), 0, 0, 0, 0, 0, 0];
  for (const s of segs) sub.push(...be16(s.e));
  sub.push(0, 0);
  for (const s of segs) sub.push(...be16(s.s));
  for (const s of segs) sub.push(...be16(s.d));
  for (const s of segs) sub.push(0, 0);
  return [...be16(0), ...be16(1), ...be16(3), ...be16(1), ...be32(12), ...sub];
}
function cmap4range(first, last, firstGid) {   // idRangeOffset used: a glyph id array
  const n = last - first + 1;
  const segs = [{ s: first, e: last }, { s: 0xffff, e: 0xffff }];
  const sub = [...be16(4), ...be16(16 + 8 * 2 + 2 * n), ...be16(0), ...be16(4), 0, 0, 0, 0, 0, 0];
  for (const s of segs) sub.push(...be16(s.e));
  sub.push(0, 0);
  for (const s of segs) sub.push(...be16(s.s));
  sub.push(...be16(0), ...be16(1));                 // idDelta: 0 for the run, 1 for the last
  sub.push(...be16(4), ...be16(0));                 // idRangeOffset: the run's glyph array starts 4 bytes on (2 ranges x 2 bytes), the last has none
  for (let i = 0; i < n; i++) sub.push(...be16(i + 1 < 0 ? 0 : firstGid + i));
  return [...be16(0), ...be16(1), ...be16(0), ...be16(3), ...be32(12), ...sub];
}
function cmap12(groups) {
  const sub = [...be16(12), ...be16(0), ...be32(16 + 12 * groups.length), ...be32(0), ...be32(groups.length)];
  for (const [a, z, g] of groups) sub.push(...be32(a), ...be32(z), ...be32(g));
  return [...be16(0), ...be16(1), ...be16(3), ...be16(10), ...be32(12), ...sub];
}
function sfnt(cff, o) {
  const nH = o.nH ?? 3, upem = o.upem ?? 1000;
  const head = new Array(54).fill(0); head.splice(18, 2, ...be16(upem));
  const hhea = new Array(36).fill(0); hhea.splice(34, 2, ...be16(nH));
  const maxp = [0, 0, 0x50, 0, 0, 0];
  const hmtx = []; for (let i = 0; i < nH; i++) hmtx.push(...be16(500 + 100 * i), 0, 0);
  const tabs = { head, hhea, maxp, hmtx, cmap: o.cmap, 'CFF ': [...cff] };
  if (o.extra) Object.assign(tabs, o.extra);
  for (const t of o.drop || []) delete tabs[t];
  const tags = Object.keys(tabs).sort();
  const out = [...be32(o.ver ?? 0x4f54544f), ...be16(tags.length), 0, 0, 0, 0, 0, 0];
  let at = 12 + 16 * tags.length;
  const dir = [], data = [];
  for (const tag of tags) {
    const t = tabs[tag];
    dir.push(...[...tag].map((c) => c.charCodeAt(0)), 0, 0, 0, 0, ...be32(at), ...be32(t.length));
    data.push(...t); at += t.length; while (at & 3) { data.push(0); at++; }
  }
  return Uint8Array.from([...out, ...dir, ...data]);
}

// ---------------------------------------------------------------- fonts
// glyph ids: 0 .notdef, 1 'A' (a square; charset sid 34), 2 curves, 3 acute (sid 125), 4 more curves, 5 flex, 6 subroutines, 7 arithmetic, 8 accented (seac), 9 moves and widths
const SQUARE = [650, 100, 0, 'rmoveto', 300, 'hlineto', 400, 'vlineto', -300, 'hlineto', 'endchar'];
const ACUTE = [300, 40, 500, 'rmoveto', 80, 120, 'rlineto', 60, -20, 'hlineto', -80, -120, 'rlineto', 'endchar'];
const glyphs1 = [
  [500, 'endchar'],
  SQUARE,
  [600, 30, 40, 'hstemhm', 10, 20, 'vstemhm', 'hintmask', raw(0xc0), 50, 50, 'rmoveto', 100, 0, 100, 100, 0, 100, 'rrcurveto', -100, 0, -100, -100, 'rrcurveto', 'endchar'],
  ACUTE,
  [700, 0, 0, 'rmoveto', 50, 40, 60, 70, 80, 'hhcurveto', 20, 10, 30, 40, 50, 'vvcurveto', 20, 30, 40, 50, 'hvcurveto', 20, 30, 40, 50, 15, 'vhcurveto',
    10, 20, 30, 40, 50, 60, 5, 6, 'rcurveline', 7, 8, 9, 10, 11, 12, 13, 14, 'rlinecurve', 'endchar'],
  [10, 10, 'rmoveto', 30, 5, 20, 8, 25, 'hflex'.length ? 7 : 7, 0, 'hflex', 40, 0, 'rmoveto', 10, 20, 30, 40, 50, 60, 70, 80, 90, 100, 110, 120, 'flex', 'endchar'],
  [0, 0, 'rmoveto', -107 + 0, 'callsubr', 0 - 107, 'callgsubr', 10, 'vlineto', 'endchar'],
  [100, 100, 'rmoveto', 3, 4, 'mul', 'sqrt', 'dup', 'add', 'neg', 'abs', 5, 'sub', 2, 'div', 7, 3, 'exch', 'drop', 50, 'rlineto', 0, 0, 'eq', 30, 'rlineto',
    1, 0, 'and', 1, 'or', 'not', 10, 'mul', 20, 'rlineto', 44, 3, 'put', 3, 'get', 9, 'rlineto', 11, 22, 33, 44, 2, 'index', 3, 1, 'roll', 'drop', 'drop', 'drop', 'drop', 'drop', 5, 5, 'rlineto', 'endchar'],
  [500, 10, 20, 65, 194, 'endchar'],
  [200, 10, 10, 'rmoveto', 20, 'hlineto', 20, 'vlineto', 5, 5, 'rmoveto', 7, 'hmoveto', 8, 'vmoveto', 30, 'hlineto', 30, 'vlineto', -30, 'hlineto', 'endchar'],
];
const CHARSET = Uint8Array.from([0, ...be16(34), ...be16(1), ...be16(125), ...be16(2), ...be16(3), ...be16(4), ...be16(5), ...be16(6), ...be16(7)]);
const font1 = (extra = {}) => sfnt(buildCff({ glyphs: glyphs1, gsubrs: [[100, 'hlineto', 'return']], local: [[50, 'hlineto', 'return']], charsetBytes: CHARSET, ...extra }),
  { cmap: cmap4([[65, 1], [66, 2], [0xb4, 3], [67, 4], [68, 5], [69, 6], [70, 7], [0xc1, 8], [72, 9]]), upem: 1000 });
const fontScaled = sfnt(buildCff({ glyphs: glyphs1, gsubrs: [[100, 'hlineto', 'return']], local: [[50, 'hlineto', 'return']], charsetBytes: CHARSET, topMatrix: [0.0005, 0, 0, 0.0005, 0, 0] }),
  { cmap: cmap12([[65, 66, 1], [0x1f600, 0x1f602, 3], [0x20, 0x22, 6]]), upem: 2048, nH: 2 });
const fontRanges = sfnt(buildCff({ glyphs: glyphs1, gsubrs: [[100, 'hlineto', 'return']], local: [[50, 'hlineto', 'return']],
  charsetBytes: Uint8Array.from([1, ...be16(34), 0, ...be16(125), 1, ...be16(1), 0, ...be16(100), 3]) }),
  { cmap: cmap4range(65, 70, 1), upem: 1000 });
const fontPre = sfnt(buildCff({ glyphs: glyphs1.slice(0, 7), gsubrs: [[100, 'hlineto', 'return']], local: [[50, 'hlineto', 'return']], charsetPre: 0 }), { cmap: cmap4([[65, 1], [66, 2]]) });
const fdsel3 = [3, ...be16(2), ...be16(0), 0, ...be16(2), 1, ...be16(9)];
const fdsel0 = [0, 0, 1, 0, 1, 1, 0, 1, 0, 1];
const cidGlyphs = glyphs1.slice(0, 9);
const fontCid = (sel, fdm, top) => sfnt(buildCff({ cid: true, glyphs: cidGlyphs, gsubrs: [[100, 'hlineto', 'return']], fds: [{ local: [[50, 'hlineto', 'return']], matrix: fdm?.[0] }, { local: [[-50, 'hlineto', 'return']], matrix: fdm?.[1] }], fdselect: sel, topMatrix: top }),
  { cmap: cmap4([[65, 1], [66, 2], [67, 4], [68, 5], [69, 6], [70, 7], [71, 8]]) });

// ---------------------------------------------------------------- hostile charstrings
const lines = (n) => { const a = [0, 0, 'rmoveto']; for (let i = 0; i < n; i++) a.push(1, 1, 'rlineto'); a.push('endchar'); return a; };
const hostile = {
  empty: [], noEnd: [10, 10, 'rmoveto', 5, 'hlineto', 5, 'vlineto', -5, 'hlineto'],
  underflow: ['add'], underflowDrop: ['drop'], hugePoints: [0, 0, 'rmoveto', ...Array.from({ length: 160 }, () => [-107, 'callsubr']).flat(), 'endchar'], manyPoints: [0, 0, 'rmoveto', ...Array.from({ length: 20 }, () => [-107, 'callsubr']).flat(), 'endchar'],
  tooLong: [-107, 'callsubr', 'endchar'],
  subrDeep: [0 - 107, 'callsubr'], subrBad: [100, 'callsubr'], gsubrBad: [-200, 'callgsubr'], subrFrac: [0.5, 'callsubr'],
  indexBad: [1, 2, 3, 'index'], indexNeg: [7, 8, -4, 'index', 'endchar'], rollBad: [1, 2, 9, 1, 'roll'], rollOk: [1, 2, 3, 4, 3, 1, 'roll', 1, 'rlineto'], rollNeg: [1, 2, 3, 3, -1, 'roll', 'rlineto'],
  fixed: [1.5, -2.25, 'rmoveto', 3.125, 0.5, 'rlineto', 'endchar'], shorts: [1000, 2000, 'rmoveto', 30000, -30000, 'rlineto', -1131, 1131, 'rlineto', 'endchar'],
  strayOps: [10, 10, 'rmoveto', 5, 'rlineto', 7, 'rlineto', 'endchar'], oddCurve: [0, 0, 'rmoveto', 1, 2, 3, 4, 5, 'rrcurveto', 1, 2, 3, 4, 5, 6, 7, 'rrcurveto', 'endchar'],
  flexShort: [0, 0, 'rmoveto', 1, 2, 3, 'flex', 'hflex', 'hflex1', 'flex1', 'endchar'], flex1h: [0, 0, 'rmoveto', 50, 10, 20, 5, 30, 8, 10, 4, 10, 6, 40, 'flex1', 'endchar'],
  flex1v: [0, 0, 'rmoveto', 5, 50, 8, 20, 4, 30, 6, 10, 5, 10, 40, 'flex1', 'endchar'], hflex1ok: [0, 0, 'rmoveto', 10, 5, 20, 8, 30, 40, 20, 3, 10, 'hflex1', 'endchar'],
  rlinecurve: [0, 0, 'rmoveto', 1, 2, 3, 4, 5, 6, 7, 8, 'rlinecurve', 'endchar'], vv: [0, 0, 'rmoveto', 9, 1, 2, 3, 4, 'vvcurveto', 5, 6, 7, 8, 'vvcurveto', 'endchar'],
  hh: [0, 0, 'rmoveto', 9, 1, 2, 3, 4, 'hhcurveto', 5, 6, 7, 8, 'hhcurveto', 'endchar'], hv5: [0, 0, 'rmoveto', 1, 2, 3, 4, 5, 6, 7, 8, 9, 'hvcurveto', 1, 2, 3, 4, 5, 6, 7, 8, 9, 'vhcurveto', 'endchar'],
  widthStem: [333, 10, 20, 'hstem', 5, 6, 'vstem', 'hintmask', raw(0xff), 3, 3, 'rmoveto', 4, 'hlineto', 4, 'vlineto', 'endchar'],
  maskLong: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 'hstemhm', 'hintmask', raw(1, 2, 3), 0, 0, 'rmoveto', 5, 'hlineto', 5, 'vlineto', 'endchar'],
  cntr: [10, 20, 'hstemhm', 'cntrmask', raw(0x80), 1, 1, 'rmoveto', 4, 'hlineto', 4, 'vlineto', 'endchar'],
  moveOnly: [5, 5, 'rmoveto', 6, 6, 'rmoveto', 'endchar'], twoPoint: [5, 5, 'rmoveto', 6, 'hlineto', 'endchar'], backHome: [0, 0, 'rmoveto', 5, 'hlineto', 5, 'vlineto', -5, 'hlineto', -5, 'vlineto', 'endchar'],
  divZero: [0, 0, 'rmoveto', 5, 0, 'div', 'hlineto', 7, 'hlineto', 'endchar'], logic: [0, 0, 'rmoveto', 1, 1, 'and', 0, 'or', 'not', 0, 'eq', 5, 'mul', 'hlineto', 6, 'vlineto', 'endchar'],
  ifelse: [0, 0, 'rmoveto', 10, 20, 1, 2, 'ifelse', 'hlineto', 10, 20, 3, 2, 'ifelse', 'vlineto', 5, 'hlineto', 'endchar'], randomOp: [0, 0, 'rmoveto', 'random', 20, 'mul', 'hlineto', 7, 'vlineto', 4, 'hlineto', 'endchar'],
  putRange: [0, 0, 'rmoveto', 9, 40, 'put', 40, 'get', 5, 5, 'rlineto', 2, 1.5, 'put', 1.5, 'get', 3, 3, 'rlineto', 'endchar'], sqrtNeg: [0, 0, 'rmoveto', -4, 'sqrt', 5, 'rlineto', 8, 'vlineto', 'endchar'],
  endcharSeacMissing: [10, 20, 1, 2, 'endchar'], seacBoth: [10, 20, 65, 65, 'endchar'], seacNoGlyph: [10, 20, 90, 91, 'endchar'], seacFrac: [10, 20, 65.5, 194, 'endchar'],
  stackFull: Array.from({ length: 520 }, (_, i) => i % 50), unknownOp: [1, 2, 3, raw(9), 5, 'hlineto', raw(15), raw(16), raw(17), 'endchar'], escUnknown: [1, 2, raw(12, 100), 4, 4, 'rlineto', raw(12, 2), 'endchar'],
};
const hostileFont = (code, extra = {}) => sfnt(buildCff({ glyphs: [[500, 'endchar'], code], gsubrs: [[0 - 107, 'callgsubr', 'return']], local: [[0 - 107, 'callsubr', 'return']], charsetBytes: Uint8Array.from([0, ...be16(34)]), ...extra }), { cmap: cmap4([[65, 1]]) });
const leaf = [...Array.from({ length: 256 }, () => [1, 1]).flat(), 'rlineto', 'return'];
const tree = Array.from({ length: 10 }, (_, i) => (i < 9 ? [...Array.from({ length: 4 }, () => [-106 + i, 'callsubr']).flat(), 'return'] : ['return']));

// ---------------------------------------------------------------- running the JS
const hex = (u) => Buffer.from(u).toString('hex');
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const err = (e) => ({ threw: e.code || 'other' });
function run(bytes, { full = true, tols = [1, 0.05], cps = [0, 32, 65, 66, 67, 68, 69, 70, 71, 72, 0xb4, 0xc1, 0x1f600, 0x1f601, 0x20, 0x21, 90, 0x10ffff] } = {}) {
  let f;
  try { f = readCff(bytes); } catch (e) { return err(e); }
  const out = { upem: f.unitsPerEm, ng: f.numGlyphs, glyph: cps.map((c) => f.glyph(c)), adv: [], contours: [], table: ['head', 'CFF ', 'zzzz'].map((t) => { const x = f.table(t); return x ? x.length : null; }) };
  for (const g of [0, 1, 2, 5, 9, 1000]) { try { out.adv.push(f.advance(g)); } catch (e) { out.adv.push({ threw: e.code || 'range' }); } }
  for (let g = -1; g <= f.numGlyphs; g++) for (const tol of tols) {
    let c;
    try { c = f.contours(g, tol); } catch (e) { out.contours.push({ g, tol, ...err(e) }); continue; }
    if (full) out.contours.push({ g, tol, c });
    else { let n = 0, sx = 0, sy = 0; for (const l of c) for (const p of l) { n++; sx += p[0]; sy += p[1]; } out.contours.push({ g, tol, k: c.length, n, sx, sy }); }
  }
  return out;
}
const cases = [];
const add = (name, bytes, opts) => cases.push({ name, font: hex(bytes), opts: opts || {}, want: jn(run(bytes, opts)) });
add('name-keyed', font1());
add('scaled-cmap12', fontScaled);
add('charset-ranges', fontRanges);
add('charset-predefined', fontPre);
add('cid-fdselect3', fontCid(fdsel3));
add('cid-fdselect0', fontCid(fdsel0));
add('cid-fd-matrices', fontCid(fdsel3, [[0.002, 0, 0, 0.002, 1e-3, 0], [0.001, 0, 0.0002, 0.001, 0, 0]]));
add('cid-top-and-fd-matrix', fontCid(fdsel3, [[0.002, 0, 0, 0.002, 0, 0], null], [0.0005, 0, 0, 0.0005, 0, 0]));
add('cid-bad-fdselect', fontCid([7, 0, 0]));
add('charstring-type-1', font1({ ctype: 1 }));
add('charstring-type-2-explicit', font1({ ctype: 2 }));
for (const [k, code] of Object.entries(hostile)) add('cs-' + k, hostileFont(code, /^(hugePoints|manyPoints)$/.test(k) ? { local: [leaf] } : k === 'tooLong' ? { local: tree } : {}), { cps: [65, 66], tols: [1], full: !/^(hugePoints|manyPoints)$/.test(k) });
// font container refusals
const good = font1();
const sf = (o, c = good) => { const b = Uint8Array.from(c); return b; };
add('not-a-font', Uint8Array.from([1, 2, 3]));
add('ttcf', Uint8Array.from([0x74, 0x74, 0x63, 0x66, ...new Array(20).fill(0)]));
add('truetype-no-cff', sfnt(Uint8Array.from([1]), { cmap: cmap4([[65, 1]]), ver: 0x00010000, drop: ['CFF '] }));
add('cff2-table', sfnt(Uint8Array.from([2, 0, 5, 0]), { cmap: cmap4([[65, 1]]), extra: { CFF2: [1, 2, 3, 4] } }));
add('cff-version-2', sfnt(Uint8Array.from([2, 0, 5, 0, 0, 0]), { cmap: cmap4([[65, 1]]) }));
add('cff-version-7', sfnt(Uint8Array.from([7, 0, 4, 1, 0, 0]), { cmap: cmap4([[65, 1]]) }));
add('empty-cff', sfnt(Uint8Array.from([]), { cmap: cmap4([[65, 1]]) }));
add('true-signature', (() => { const b = Uint8Array.from(good); b.set([0x74, 0x72, 0x75, 0x65], 0); return b; })());
for (const t of ['head', 'hhea', 'maxp', 'hmtx', 'cmap']) add('missing-' + t, sfnt(buildCff({ glyphs: glyphs1 }), { cmap: cmap4([[65, 1]]), drop: [t] }));
add('upem-8', sfnt(buildCff({ glyphs: glyphs1 }), { cmap: cmap4([[65, 1]]), upem: 8 }));
add('upem-20000', sfnt(buildCff({ glyphs: glyphs1 }), { cmap: cmap4([[65, 1]]), upem: 20000 }));
add('no-hmetrics', sfnt(buildCff({ glyphs: glyphs1 }), { cmap: cmap4([[65, 1]]), nH: 0 }));
add('cmap-none', sfnt(buildCff({ glyphs: glyphs1 }), { cmap: [...be16(0), ...be16(0)] }));
add('cmap-wrong-format', sfnt(buildCff({ glyphs: glyphs1 }), { cmap: [...be16(0), ...be16(1), ...be16(3), ...be16(1), ...be32(12), ...be16(6), ...new Array(20).fill(0)] }));
add('cmap12-huge', sfnt(buildCff({ glyphs: glyphs1 }), { cmap: cmap12([[0, 0x10ffff, 1], [0, 0x10ffff, 1]]) }));
add('cmap12-past-end', sfnt(buildCff({ glyphs: glyphs1 }), { cmap: cmap12([[0x10fff0, 0x200000, 3]]) }));
add('cmap12-count-lies', sfnt(buildCff({ glyphs: glyphs1 }), { cmap: (() => { const c = cmap12([[65, 66, 1]]); c.splice(12 + 12, 4, ...be32(50)); return c; })() }));
// mutations: single bytes replaced, and truncations, of the name-keyed and CID fonts (specs are stored; the Rust applies the same)
let seed = 12345;
const rnd = () => { seed = (Math.imul(seed, 1103515245) + 12345) >>> 0; return seed / 4294967296; };
const mutants = [];
for (const [bname, base] of [['name', font1()], ['cid', fontCid(fdsel3, [[0.002, 0, 0, 0.002, 0, 0], null])]]) {
  const cffAt = (() => { const t = sfntTables(base).get('CFF '); return t; })();
  for (let i = 0; i < 90; i++) {
    const pos = cffAt.off + Math.floor(rnd() * Math.min(cffAt.len, 400)), val = Math.floor(rnd() * 256);
    const b = Uint8Array.from(base); b[pos] = val;
    mutants.push({ base: bname, pos, val, want: jn(run(b, { full: false, tols: [1], cps: [65, 66] })) });
  }
  for (let i = 0; i < 15; i++) {
    const len = Math.floor(rnd() * base.length);
    mutants.push({ base: bname, cut: len, want: jn(run(base.subarray(0, len), { full: false, tols: [1], cps: [65] })) });
  }
  for (let i = 0; i < 40; i++) {   // bytes anywhere in the sfnt (directory, head, hhea, cmap)
    const pos = Math.floor(rnd() * (base.length - cffAt.len)), val = Math.floor(rnd() * 256);
    const b = Uint8Array.from(base); b[pos] = val;
    mutants.push({ base: bname, pos, val, want: jn(run(b, { full: false, tols: [1], cps: [65, 66] })) });
  }
}
const bases = { name: hex(font1()), cid: hex(fontCid(fdsel3, [[0.002, 0, 0, 0.002, 0, 0], null])) };
// sfntTables and flattenCubic on their own
const tables = [good, Uint8Array.from([0, 1, 0, 0]), Uint8Array.from([0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]), Uint8Array.from([0, 1, 0, 0, 0, 200, 0, 0, 0, 0, 0, 0])].map((b) => {
  try { return { font: hex(b), tables: [...sfntTables(b)].map(([k, v]) => [k, v.off, v.len]) }; } catch (e) { return { font: hex(b), threw: e.code }; }
});
const flats = [];
for (const [p0, p1, p2, p3, tol] of [[[0, 0], [0, 10], [10, 10], [10, 0], 0.1], [[0, 0], [100, 300], [200, -300], [300, 0], 0.5], [[0, 0], [0, 0], [0, 0], [0, 0], 1], [[0, 0], [1, 1], [2, 2], [3, 3], 0.01],
  [[0, 0], [1e6, 1e6], [-1e6, 1e6], [5, 5], 1e-3], [[0, 0], [NaN, 1], [2, 2], [3, 3], 1], [[0, 0], [1, 1], [2, 2], [3, 3], 0], [[0, 0], [30, 90], [60, -90], [90, 0], -1]]) {
  const out = []; flattenCubic(p0, p1, p2, p3, tol, out);
  flats.push({ p: jn([p0, p1, p2, p3, tol]), out: jn(out) });
}
process.stdout.write(JSON.stringify({ cases, mutants, bases, tables, flats }));
