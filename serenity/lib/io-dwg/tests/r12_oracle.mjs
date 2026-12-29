// Oracle for cc-io-dwg read_r12 (port of dwg/read-r12.js of the 0.17.0 tree). Reads R10 / R12 DWG files given on the command line
// (their bytes are NOT kept: only a hash of the model and a summary are written) and builds small synthetic R10 / R12 files.
//   node r12_oracle.mjs <modelcraft-0.17.0 app folder> [file.dwg ...] > data/r12_oracle.json
import fs from 'node:fs';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = path.resolve(process.argv[2] || './app');
const load = (rel) => import(pathToFileURL(path.join(APP, rel)).href);
const { readR12 } = await load('dwg/read-r12.js');
const { readDwg } = await load('dwg/read.js');
const canon = (v) => (v === null || typeof v !== 'object' ? JSON.stringify(v) : Array.isArray(v) ? '[' + v.map(canon).join(',') + ']'
  : '{' + Object.keys(v).filter((k) => v[k] !== undefined).sort().map((k) => JSON.stringify(k) + ':' + canon(v[k])).join(',') + '}');
const fnv = (s) => { let h = 0xcbf29ce484222325n; for (const b of Buffer.from(s, 'utf8')) { h ^= BigInt(b); h = (h * 0x100000001b3n) & 0xffffffffffffffffn; } return h.toString(16).padStart(16, '0'); };
const strip = (m) => { const c = JSON.parse(JSON.stringify(m)); if (c.report) delete c.report.ms; return c; };
const summary = (m) => {
  const c = strip(m);
  return {
    version: c.version, codepage: c.codepage, header: Object.keys(c.header).length,
    tables: Object.fromEntries(Object.entries(c.tables).map(([k, v]) => [k, v.length])),
    blocks: c.blocks.map((b) => [b.name, b.entities.length]), counts: c.report.counts, unknown: c.report.unknown, notes: c.report.notes, error: c.report.error ?? null,
    r12: c.report.r12 ?? null, objects: c.report.objects ?? null,
    hash: fnv(canon(c)),
  };
};
const out = { samples: [], synthetic: [] };
// the real files (the same file given twice is read twice)
for (const f of process.argv.slice(3)) {
  const bytes = new Uint8Array(fs.readFileSync(f));
  out.samples.push({ size: bytes.length, ...summary(readR12(bytes)) });
}
// ---- synthetic files
class W {
  constructor() { this.a = []; }
  u8(x) { this.a.push(x & 255); return this; }
  u16(x) { return this.u8(x).u8(x >> 8); }
  u32(x) { return this.u16(x & 0xffff).u16(x >>> 16); }
  f64(x) { const b = Buffer.alloc(8); b.writeDoubleLE(x); this.a.push(...b); return this; }
  pt2(x, y) { return this.f64(x).f64(y); }
  pt3(x, y, z) { return this.f64(x).f64(y).f64(z); }
  str(s) { this.u16(s.length); for (const c of s) this.u8(c.charCodeAt(0)); return this; }
  name(s, n) { for (let i = 0; i < n; i++) this.u8(i < s.length ? s.charCodeAt(i) : 0); return this; }
  bytes(b) { this.a.push(...b); return this; }
  get length() { return this.a.length; }
}
// a record: type, flags, then (layer, mode, extras…) and the check word of R12
const rec = (v9, type, flags, layer, mode, body) => { const w = new W(); w.u8(type).u8(flags).u16(0); w.u16(layer).u16(mode); w.bytes(body.a); if (v9) w.u16(0xABCD); w.a[2] = w.length & 255; w.a[3] = w.length >> 8; return w; };
const make = (v9, { noEnd = false, short = false } = {}) => {
  const o9 = v9 ? 2 : 0, ents = [], blks = [];
  const R = (...a) => rec(v9, ...a);
  // main entities
  ents.push(R(1, 0, 1, 0, new W().pt3(0, 0, 0).pt3(10, 5, 2)));                       // LINE 3D, layer 1
  ents.push(R(1, 5, 0, 0, new W().u8(3).pt2(1, 2).pt2(3, 4)));                         // LINE 2D with colour 3
  ents.push(R(3, 0x20, 1, 0, new W().u8(2).u8(0x01).u8(0x2C).pt2(5, 5).f64(2.5)));   // CIRCLE with handle 0x012C
  ents.push(R(8, 8, 0, 0, new W().f64(0.5).pt2(1, 1).f64(3).f64(0).f64(1.5)));       // ARC with thickness
  ents.push(R(7, 0, 0, 9, new W().pt2(2, 2).f64(1.5).str('Hello').f64(0.25).u8(0)));  // TEXT, rotation + style 0
  ents.push(R(19, 0, 0, 1, new W().u8(1)));                                            // POLYLINE closed
  for (const [x, y, b] of [[0, 0, 0.5], [4, 0, 0], [4, 3, 0]]) ents.push(R(20, 0, 0, 4, new W().pt2(x, y).f64(b)));
  ents.push(R(17, 0, 0, 0, new W().u32(1)));                                            // SEQEND
  ents.push(R(14, 0, 0, 1 | 4, new W().u16(0).pt2(7, 8).f64(2).f64(0.7853981633974483)));   // INSERT of block 0
  ents.push(R(99, 0, 0, 0, new W().u32(0)));                                            // an unknown type
  ents.push(R(23, 0, 0, 2 | 4, (v9 ? new W().u16(0).pt3(1, 2, 0).pt2(3, 4).pt2(5, 6) : new W().u16(0).pt3(1, 2, 0).pt2(3, 4)).u8(0).str('<>')));   // DIMENSION linear
  ents.push(R(22, 0, 0, 1, new W().pt3(0, 0, 0).pt3(1, 0, 0).pt3(1, 1, 0).pt3(0, 1, 0).u16(2)));  // 3DFACE
  if (v9) {
    ents.push(R(1, 0x40, 0, 0, new W().u8(4).pt3(0, 0, 0).pt3(1, 1, 1).u16(1)));        // LINE in paper space
    ents.push(R(1, 0x40, 0, 0, new W().u8(2).u16(9).u8(1).u16(0).u8(0).u8(1).u8(0x61).u8(70).u16(7).pt3(0, 0, 0).pt3(2, 2, 2)));   // LINE with EED
  }
  // block area
  blks.push(R(12, 0, 0, 4, new W().pt2(1, 1).str('BLK')));
  blks.push(R(1, 0, 0, 0, new W().pt3(0, 0, 0).pt3(2, 0, 0)));
  blks.push(R(13, 0, 0, 0, new W()));
  const total = (l) => l.reduce((n, r) => n + r.length, 0);
  const entStart = 0x200, entEnd = entStart + total(ents), blkStart = entEnd, blkSize = total(blks);
  const blkEndAt = noEnd ? 0 : blkStart + blkSize + (v9 ? 0x20 : 0);
  let at = blkStart + blkSize + (v9 ? 0x20 : 0);
  const tables = {}; const body = new W();
  const table = (name, size, recs) => { tables[name] = { size, count: recs.length, addr: at + body.length }; for (const r of recs) { const x = r.a.slice(); while (x.length < size) x.push(0); body.bytes(x); } };
  const flagName = (flag, n) => new W().u8(flag).name(n, 32);
  table('BLOCK', 40, [flagName(0, 'BLK').u32(blkStart).u16(0)]);
  table('LAYER', 40, [flagName(0, '0').u16(0 + (v9 ? 0 : 0)), flagName(1, 'WALLS')]);
  // LAYER: colour (i16) and linetype (u16) after the name (and 2 more bytes in R12)
  tables.LAYER.count = 2;
  const layerRec = (flag, n, color, lt) => { const w = flagName(flag, n); if (v9) w.u16(0); w.u16(color).u16(lt); return w; };
  body.a.length = body.a.length - 80; tables.LAYER.addr = at + body.length;
  table('LAYER', 44, [layerRec(0, '0', 7, 0), layerRec(1 | 4, 'WALLS', -3, 0)]);
  const ltRec = () => { const w = flagName(0, 'CONTINUOUS'); if (v9) w.u16(0); w.name('Solid line', 48); w.u8(65).u8(2).f64(1.5).f64(1).f64(-0.5); return w; };
  table('LTYPE', 33 + o9 + 48 + 10 + 96, [ltRec()]);
  const stRec = () => { const w = flagName(0, 'STANDARD'); if (v9) w.u16(0); w.f64(0).f64(1).f64(0).u8(0).f64(2.5).name('txt', 64).name('', 64); return w; };
  table('STYLE', 33 + o9 + 33 + 128, [stRec()]);
  table('VIEW', 40, []);
  table('APPID', 40, [flagName(0, 'ACAD')]);
  table('VPORT', 40, [flagName(0, '*ACTIVE')]);
  const w = new W();
  w.name(v9 ? 'AC1009' : 'AC1006', 6);
  while (w.length < 0x14) w.u8(0);
  w.u32(entStart).u32(entEnd).u32(blkStart).u32(blkSize).u32(blkEndAt);
  while (w.length < 0x2C) w.u8(0);
  for (const n of ['BLOCK', 'LAYER', 'STYLE', 'LTYPE', 'VIEW']) { const t = tables[n]; w.u16(t.size).u16(t.count).u16(0).u32(t.addr); }
  while (w.length < entStart) w.u8(0);
  // header variables
  const set16 = (o, v) => { w.a[o] = v & 255; w.a[o + 1] = v >> 8; };
  const setF = (o, v) => { const b = Buffer.alloc(8); b.writeDoubleLE(v); for (let i = 0; i < 8; i++) w.a[o + i] = b[i]; };
  setF(0x5E, 1); setF(0x66, 2); setF(0x6E, 3); setF(0x78, -5); setF(0x90, 50); setF(0xA8, 0); setF(0xB8, 420);
  set16(0x128, 1); set16(0x164, 4); setF(0x132, 2.5); setF(0x1A3, 1); w.a[0x1F3] = 1;
  for (const r of ents) w.bytes(r.a);
  for (const r of blks) w.bytes(r.a);
  if (v9) while (w.length < blkStart + blkSize + 0x20) w.u8(0);
  w.bytes(body.a);
  // the copy of the header at the end of the file, with the other tables
  if (v9) {
    w.u32(entStart).u32(entEnd).u32(blkStart).u32(blkEndAt || blkStart + blkSize);
    for (let i = 0; i < 10; i++) w.u8(0);
    w.u16(2);
    for (const [id, n] of [[9, 'APPID'], [8, 'VPORT']]) { const t = tables[n]; w.u16(id).u16(t.size).u16(t.count).u32(t.addr); }
  }
  let a = w.a;
  if (short) a = a.slice(0, a.length - 130);
  return new Uint8Array(a);
};
const hex = (b) => Buffer.from(b).toString('hex');
const syn = (name, bytes, how = 'readR12') => {
  const m = how === 'readDwg' ? readDwg(bytes) : readR12(bytes);
  out.synthetic.push({ name, how, hex: hex(bytes), model: strip(m), ...summary(m) });
};
const err = (name, bytes) => { try { readR12(bytes); out.synthetic.push({ name, how: 'readR12', hex: hex(bytes), err: 'none' }); } catch (e) { out.synthetic.push({ name, how: 'readR12', hex: hex(bytes), err: e.message, unsupported: e.constructor.name }); } };
syn('r12-full', make(true));
syn('r12-no-end', make(true, { noEnd: true }));
syn('r10-full', make(false));
syn('r12-cut', make(true, { short: true }));
const full = make(true);
err('too-short', full.slice(0, 40));
err('wrong-version', new Uint8Array([...Buffer.from('AC1015'), ...full.slice(6)]));
{ const b = full.slice(); b[0x18] = 0xff; b[0x19] = 0xff; b[0x1a] = 0xff; b[0x1b] = 0x7f; err('bad-header', b); }
syn('r12-via-readDwg', make(true), 'readDwg');
{ const b = make(true).slice(); b[0x18] = 0xff; b[0x19] = 0xff; b[0x1a] = 0xff; b[0x1b] = 0x7f; syn('bad-header-via-readDwg', b, 'readDwg'); }
console.log(JSON.stringify(out));
