// Oracle for cvt2d/cdr.js (0.17.0): readCdr(bytes) on CorelDRAW 9 files built here (rectangles, rounded rectangles, ellipses, curves open and
// closed with Bezier segments, solid and fountain fills, outlines, transforms, layers, pages, skipped kinds, the zlib-compressed "cmpr" form)
// and on damaged or hostile ones (truncations, flipped bytes, bad blocks). Output JSON [{ name, b64, out: { svg, notes, stats, empty } | { error } }].
// usage: node cdr_oracle.mjs <folder holding the 0.17.0 app/ folder> > cdr_oracle.json   (or env JSAPP)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
import zlib from 'node:zlib';
const app = process.argv[2] || process.env.JSAPP || 'cadcraft-0.17.0';
const { readCdr } = await import(pathToFileURL(path.resolve(app, 'app/cvt2d/cdr.js')).href);
const cases = [];
const U32 = (n) => { const b = Buffer.alloc(4); b.writeUInt32LE(n >>> 0); return b; };
const I32 = (n) => { const b = Buffer.alloc(4); b.writeInt32LE(n | 0); return b; };
const F64 = (n) => { const b = Buffer.alloc(8); b.writeDoubleLE(n); return b; };
const cat = (...x) => Buffer.concat(x.map((y) => (typeof y === 'string' ? Buffer.from(y, 'latin1') : y)));
const pad = (b) => (b.length & 1 ? cat(b, Buffer.alloc(1)) : b);
const chunk = (id, payload) => cat(id, U32(payload.length), pad(payload));
const list = (type, ...kids) => { const body = cat(type, ...kids); return cat('LIST', U32(body.length), pad(body)); };
function loda(kind, args) {   // args: [[type, Buffer]]
  const n = args.length, head = 20, oa = head, ta = head + n * 4; let at = ta + n * 4; const offs = [], datas = [];
  for (const [, d] of args) { offs.push(at); datas.push(d); at += d.length; }
  return cat(U32(at), U32(n), U32(oa), U32(ta), U32(kind), ...offs.map(U32), ...args.map(([t]) => U32(t)), ...datas);
}
const bgr = (r, g, b) => Buffer.from([b, g, r]);
function fild(id, kind, rgb, stops) {
  const b = Buffer.alloc(kind === 2 ? 120 : 24); b.writeUInt32LE(id, 0); b.writeUInt32LE(kind, 4);
  if (kind === 1) { b[16] = rgb[2]; b[17] = rgb[1]; b[18] = rgb[0]; }
  if (kind === 2) { b.writeUInt32LE(stops.length, 52); stops.forEach((s, i) => { b[56 + i * 16 + 8] = s[2]; b[56 + i * 16 + 9] = s[1]; b[56 + i * 16 + 10] = s[0]; }); }
  return b;
}
function outl(id, w, rgb) { const b = Buffer.alloc(92); b.writeUInt32LE(id, 0); b.writeUInt32LE(w, 12); b[84] = rgb[2]; b[85] = rgb[1]; b[86] = rgb[0]; return b; }
function curve(pts, types) { return cat(Buffer.from([pts.length & 255, pts.length >> 8, 0, 0]), ...pts.map(([x, y]) => cat(I32(x), I32(y))), Buffer.from(types)); }
const trfd = (m) => cat(Buffer.alloc(32), ...m.map(F64));
const geo2 = (w, h, ...r) => cat(U32(w), U32(h), ...r.map(U32));
function obj(kind, geo, fillId, outId, opts = {}) {
  const args = [[0x0a, geo]];
  if (fillId !== undefined) args.push([0x14, U32(fillId)]);
  if (outId !== undefined) args.push([0x1e, U32(outId)]);
  const kids = [list('lgob', chunk('loda', loda(kind, args)), ...(opts.inner ? [list('trfl', chunk('trfd', trfd(opts.inner)))] : []))];
  if (opts.m) kids.push(list('trfl', chunk('trfd', trfd(opts.m))));
  return list('obj ', chunk('flgs', Buffer.alloc(4)), ...kids);
}
const layer = (name, ...objs) => list('layr', list('lgob', chunk('loda', loda(0, name === null ? [] : [[1000, Buffer.from(name, 'latin1')]]))), ...objs);
const page = (...layers) => list('page', list('gobj', ...layers));
function doc({ fills = [], outs = [], pageW } = {}) {
  return list('doc ', ...(pageW === undefined ? [] : [chunk('mcfg', cat(Buffer.alloc(8), U32(pageW), Buffer.alloc(4)))]),
    list('filt', list('filc', ...fills.map((f) => chunk('fild', f)))), list('otlt', ...outs.map((o) => chunk('outl', o))));
}
const ID = [1, 0, 0, 0, 1, 0];
const riffOf = (kids, ver = 900, type = 'CDR9') => { const body = cat(type, chunk('vrsn', Buffer.from([ver & 255, ver >> 8])), ...kids); return cat('RIFF', U32(body.length), body); };
// the compressed form: LIST cmpr holding two zlib streams; the chunks of the first carry an index into the second's table
function compress(kids, ver = 900) {
  const table = [];
  const enc = (c) => c;   // chunks are re-walked below from a spec tree
  const walk = (spec) => {
    if (spec.kids) { const inner = cat(spec.type, ...spec.kids.map(walk)); table.push(inner.length); return cat('LIST', U32(table.length - 1), inner); }
    table.push(spec.payload.length); return cat(spec.id, U32(table.length - 1), spec.payload);
  };
  const data = cat(...kids.map(walk));
  const z1 = zlib.deflateSync(data), tab = cat(...table.map(U32)), z2 = zlib.deflateSync(tab);
  const body = cat('cmpr', U32(z1.length), U32(data.length), U32(z2.length), U32(tab.length), 'CPng', Buffer.alloc(4), z1, z2);
  const lst = cat('LIST', U32(body.length), pad(body));
  const riff = cat('CDR9', chunk('vrsn', Buffer.from([ver & 255, ver >> 8])), lst);
  return { buf: cat('RIFF', U32(riff.length), riff), table, data };
}
// spec trees for the compressed form
const sc = (id, payload) => ({ id, payload });
const sl = (type, ...kids) => ({ type, kids });
function specOf(buf) {   // parse a plain chunk buffer into a spec tree (the builders above give bytes)
  const out = []; let o = 0;
  while (o + 8 <= buf.length) {
    const id = buf.toString('latin1', o, o + 4), n = buf.readUInt32LE(o + 4);
    if (id === 'LIST') { out.push({ type: buf.toString('latin1', o + 8, o + 12), kids: specOf(buf.subarray(o + 12, o + 8 + n)) }); } else out.push({ id, payload: buf.subarray(o + 8, o + 8 + n) });
    o += 8 + n + (n & 1);
  }
  return out;
}
const run = async (name, buf) => {
  let out;
  try { const r = await readCdr(new Uint8Array(buf)); out = { svg: r.svg, notes: r.notes, stats: r.stats, empty: r.empty }; } catch (e) { out = { error: e.message }; }
  cases.push({ name, b64: Buffer.from(buf).toString('base64'), out });
};
const fills = [fild(1, 1, [255, 0, 0]), fild(2, 1, [0, 128, 255]), fild(3, 2, 0, [[255, 0, 0], [0, 0, 255], [0, 255, 0]]), fild(4, 0), fild(5, 1, [1, 2, 3]), fild(6, 2, 0, [])];
const outs = [outl(1, 100, [0, 0, 0]), outl(2, 0, [9, 9, 9]), outl(3, 2000, [200, 100, 50])];
const D = (o) => doc({ fills, outs, ...o });
const body1 = () => [D({ pageW: 2100000 }), page(layer('Base', obj(1, geo2(100000, 50000), 1, 1), obj(2, geo2(60000, 40000), 2, 3, { m: [1, 0, 20000, 0, 1, 10000] }), obj(3, curve([[0, 0], [1000, 0], [2000, 500], [3000, 1000], [3000, 3000]], [0, 0xc0, 0xc0, 0x80, 0x48]), 3, 1))), page(layer('Second', obj(1, geo2(5000, 5000), 5, 2)))];
const plain = (kids, ver, type) => riffOf(kids, ver, type);

await run('rich plain', plain(body1()));
await run('rich compressed', compress(specOf(cat(...body1()))).buf);
await run('empty doc', plain([D()]));
await run('no doc', plain([page(layer('A'))]));
await run('rect rounded', plain([D(), page(layer('R', obj(1, geo2(10000, 8000, 0, 0, 1500, 2500, 500), 1, 1)))]));
await run('rect rounded big', plain([D(), page(layer('R', obj(1, geo2(10000, 8000, 99999, 0, 0), 1, undefined)))]));
await run('rect short geo', plain([D(), page(layer('R', obj(1, cat(U32(5)), 1, 1)))]));
await run('rect 12 byte geo', plain([D(), page(layer('R', obj(1, cat(U32(5000), U32(3000), U32(700)), 1, 1)))]));
await run('ellipse', plain([D(), page(layer('E', obj(2, geo2(12345, 6789), 2, 1)))]));
await run('ellipse transform', plain([D(), page(layer('E', obj(2, geo2(12345, 6789), 2, 1, { m: [0.5, -0.25, 100.5, 0.25, 0.5, -77.125] })))]));
await run('transform inside lgob', plain([D(), page(layer('E', obj(2, geo2(1000, 600), 2, 1, { inner: [2, 0, 5, 0, 2, 5] })))]));
await run('transform nan', plain([D(), page(layer('E', obj(2, geo2(1000, 600), 2, 1, { m: [NaN, 0, 5, 0, 2, 5] })))]));
await run('transform inf', plain([D(), page(layer('E', obj(2, geo2(1000, 600), 2, 1, { m: [Infinity, 0, 5, 0, 2, 5] })))]));
await run('transform tiny', plain([D(), page(layer('E', obj(2, geo2(1000, 600), 2, 1, { m: [1e-7, 0, 1e21, 0, 1e-7, 0] })))]));
await run('curve line', plain([D(), page(layer('C', obj(3, curve([[0, 0], [100, 0], [100, 100]], [0, 0x40, 0x48]), 1, 1)))]));
await run('curve open stroke', plain([D(), page(layer('C', obj(3, curve([[0, 0], [100, 0], [100, 100]], [0, 0x40, 0x40]), 4, 1)))]));
await run('curve open fill only', plain([D(), page(layer('C', obj(3, curve([[0, 0], [100, 0], [100, 100]], [0, 0x40, 0x40]), 1, undefined)))]));
await run('curve bezier', plain([D(), page(layer('C', obj(3, curve([[0, 0], [30, 90], [60, 90], [90, 0]], [0, 0xc0, 0xc0, 0x88]), 2, 3)))]));
await run('curve bezier one control', plain([D(), page(layer('C', obj(3, curve([[0, 0], [30, 90], [90, 0]], [0, 0xc0, 0x88]), 2, 3)))]));
await run('curve three controls', plain([D(), page(layer('C', obj(3, curve([[0, 0], [1, 1], [2, 2], [3, 3], [4, 0]], [0, 0xc0, 0xc0, 0xc0, 0x88]), 2, 3)))]));
await run('curve two subpaths', plain([D(), page(layer('C', obj(3, curve([[0, 0], [10, 0], [10, 10], [50, 50], [60, 50], [60, 60]], [0, 0x40, 0x48, 0, 0x40, 0x48]), 2, 3)))]));
await run('curve negative', plain([D(), page(layer('C', obj(3, curve([[-5000, -6000], [100, -2147483648], [2147483647, 100]], [0, 0x40, 0x48]), 1, 1)))]));
await run('curve count zero', plain([D(), page(layer('C', obj(3, Buffer.alloc(40), 1, 1)))]));
await run('curve truncated', plain([D(), page(layer('C', obj(3, curve([[0, 0], [100, 0], [100, 100]], [0, 0x40, 0x48]).subarray(0, 20), 1, 1)))]));
await run('curve empty geo', plain([D(), page(layer('C', obj(3, Buffer.alloc(0), 1, 1)))]));
await run('curve closed move', plain([D(), page(layer('C', obj(3, curve([[0, 0], [5, 5]], [0x08, 0x48]), 1, 1)))]));
await run('gradient', plain([D(), page(layer('G', obj(1, geo2(100, 100), 3, undefined), obj(1, geo2(50, 50), 3, 1)))]));
await run('gradient no stops', plain([D(), page(layer('G', obj(1, geo2(100, 100), 6, 1)))]));
await run('fill none stroke', plain([D(), page(layer('G', obj(1, geo2(100, 100), 4, 1)))]));
await run('fill none stroke none', plain([D(), page(layer('G', obj(1, geo2(100, 100), 4, 2)))]));
await run('fill missing id', plain([D(), page(layer('G', obj(1, geo2(100, 100), 77, 1)))]));
await run('stroke zero width only', plain([D(), page(layer('G', obj(1, geo2(100, 100), undefined, 2)))]));
await run('no fill no outline', plain([D(), page(layer('G', obj(1, geo2(100, 100))))]));
await run('skipped kind 5', plain([D(), page(layer('S', obj(5, geo2(1, 1), 1, 1), obj(7, geo2(1, 1), 1, 1), obj(5, geo2(1, 1), 1, 1), obj(1, geo2(100, 100), 1, 1)))]));
await run('skipped kind 0', plain([D(), page(layer('S', obj(0, geo2(1, 1), 1, 1)))]));
await run('skipped only', plain([D(), page(layer('S', obj(9, geo2(1, 1), 1, 1)))]));
await run('no geometry', plain([D(), page(layer('S', list('obj ', list('lgob', chunk('loda', loda(1, [[0x14, U32(1)]]))))))]));
await run('obj without lgob', plain([D(), page(layer('S', list('obj ', chunk('flgs', Buffer.alloc(4)))))]));
await run('layer names', plain([D(), page(layer('Caf\xe9 \x80\x9f', obj(1, geo2(10, 10), 1, 1)), layer('  trim me \t', obj(1, geo2(10, 10), 2, 1)), layer('nul\0hidden', obj(1, geo2(10, 10), 5, 1)), layer('', obj(1, geo2(10, 10), 1, 1)), layer(null, obj(1, geo2(10, 10), 1, 1)), layer('Empty'))]));
await run('layer names nbsp', plain([D(), page(layer('\xa0x\xa0', obj(1, geo2(10, 10), 1, 1)))]));
await run('page width none', plain([D(), page(layer('A', obj(1, geo2(10, 10), 1, 1))), page(layer('B', obj(1, geo2(10, 10), 1, 1)))]));
await run('page width set', plain([D({ pageW: 12345 }), page(layer('A', obj(1, geo2(10, 10), 1, 1))), page(layer('B', obj(1, geo2(10, 10), 1, 1))), page(layer('C'))]));
await run('empty page between', plain([D({ pageW: 1000 }), page(layer('A')), page(layer('B', obj(1, geo2(10, 10), 1, 1)))]));
await run('page without gobj', plain([D(), list('page'), page(layer('B', obj(1, geo2(10, 10), 1, 1)))]));
await run('no pages', plain([D()]));
await run('version 1000', plain(body1(), 1000));
await run('version 950', plain(body1(), 950));
await run('version 0', plain(body1(), 0));
await run('version 12345', plain(body1(), 12345));
await run('riff type CDR8', plain(body1(), 800, 'CDR8'));
await run('riff type CDRX', plain(body1(), 900, 'CDRX'));
await run('riff type cdr9', plain(body1(), 900, 'cdr9'));
await run('riff type DXF!', plain(body1(), 900, '\0\xff\x01Z'));
await run('zip', Buffer.concat([Buffer.from('PK\x03\x04', 'latin1'), Buffer.alloc(40)]));
await run('not riff', Buffer.from('hello world, this is long enough'));
await run('short', Buffer.from('RIFF'));
await run('empty', Buffer.alloc(0));
await run('riff only', cat('RIFF', U32(8), 'CDR9', Buffer.alloc(4)));
await run('odd chunk padding', plain([chunk('abcd', Buffer.from([1, 2, 3])), D(), page(layer('A', obj(1, geo2(10, 10), 1, 1)))]));
await run('chunk over end', cat(plain(body1()).subarray(0, 60)));
await run('loda too many args', plain([D(), page(layer('A', list('obj ', list('lgob', chunk('loda', cat(U32(40), U32(65), U32(20), U32(20), U32(1), Buffer.alloc(40)))))))]));
await run('loda args out of range', plain([D(), page(layer('A', list('obj ', list('lgob', chunk('loda', cat(U32(40), U32(3), U32(1000), U32(20), U32(1), Buffer.alloc(40)))))))]));
await run('loda short', plain([D(), page(layer('A', list('obj ', list('lgob', chunk('loda', Buffer.alloc(19))))))]));
await run('loda offsets past end', plain([D(), page(layer('A', list('obj ', list('lgob', chunk('loda', cat(U32(60), U32(2), U32(20), U32(28), U32(1), U32(5000), U32(5001), U32(0x0a), U32(0x14), Buffer.alloc(8)))))))]));
await run('loda same type twice', plain([D(), page(layer('A', list('obj ', list('lgob', chunk('loda', loda(1, [[0x0a, geo2(10, 10)], [0x14, U32(1)], [0x0a, geo2(300, 200)], [0x1e, U32(1)]]))))))]));
await run('fills duplicate id', plain([doc({ fills: [fild(1, 1, [1, 2, 3]), fild(1, 0)], outs }), page(layer('A', obj(1, geo2(10, 10), 1, 1)))]));
await run('fill short', plain([doc({ fills: [fild(1, 1, [1, 2, 3]).subarray(0, 18), fild(2, 2, 0, [[1, 2, 3]]).subarray(0, 87), fild(3, 1, [4, 5, 6]).subarray(0, 7)], outs }), page(layer('A', obj(1, geo2(10, 10), 1, 1), obj(1, geo2(10, 10), 2, 1), obj(1, geo2(10, 10), 3, 1)))]));
await run('gradient 20 stops', plain([doc({ fills: [fild(1, 2, 0, Array.from({ length: 16 }, (_, i) => [i * 16, 255 - i * 16, i]))], outs }), page(layer('A', obj(1, geo2(10, 10), 1, 1)))]));
await run('gradient rounding', plain([doc({ fills: [fild(1, 2, 0, [[1, 2, 3], [2, 3, 4]])], outs }), page(layer('A', obj(1, geo2(10, 10), 1, 1)))]));
await run('outline short', plain([doc({ fills, outs: [outl(1, 5, [1, 2, 3]).subarray(0, 87)] }), page(layer('A', obj(1, geo2(10, 10), 1, 1)))]));
await run('many objects', plain([D(), page(layer('A', ...Array.from({ length: 40 }, (_, i) => obj(1 + (i % 3 ? 1 : 0), geo2(1000 + i, 500 + i), 1 + (i % 3), 1, { m: [1, 0, i * 7, 0, 1, i * 3] }))))]));
// compressed ones
const richSpec = specOf(cat(...body1()));
const cmp = compress(richSpec);
await run('compressed rich 2', cmp.buf);
await run('compressed version', compress(richSpec, 1000).buf);
{ const b = Buffer.from(cmp.buf); const at = b.indexOf('CPng'); b.write('CPnx', at, 'latin1'); await run('cmpr bad magic', b); }
{ const b = Buffer.from(cmp.buf); const at = b.indexOf('CPng') - 16; b.writeUInt32LE(b.length, at); await run('cmpr huge size', b); }
{ const b = Buffer.from(cmp.buf); const at = b.indexOf('CPng') + 8; b[at + 1] ^= 0xff; await run('cmpr flipped stream', b); }
{ const b = Buffer.from(cmp.buf); const at = b.indexOf('CPng') - 16; b.writeUInt32LE(0, at + 4); b[b.indexOf('CPng') + 9] ^= 0xff; await run('cmpr flipped, want 0', b); }
{ const b = Buffer.from(cmp.buf); b.writeUInt32LE(b.readUInt32LE(b.indexOf('CPng') - 4) + 5, b.indexOf('CPng') - 4); await run('cmpr table size off', b); }
{ const b = Buffer.from(cmp.buf); const at = b.indexOf('CPng') - 16; const cs = b.readUInt32LE(at); b.writeUInt32LE(cs - 3, at); await run('cmpr first block short', b); }
{ const a = b0(); function b0() { return Buffer.from(cmp.buf); } const at = a.indexOf('CPng') - 16; const cs = a.readUInt32LE(at); const junk = cat(a.subarray(0, at + 24 + cs), Buffer.from([0, 0, 0, 0]), a.subarray(at + 24 + cs)); junk.writeUInt32LE(cs + 4, at); await run('cmpr trailing junk in block', junk); }
{ // no cmpr tag found: LIST cmpr in a place root parse sees but with a size that breaks the scan
  const b = Buffer.from(cmp.buf); b.write('LIST', 12 + 4 + 8 + 0, 'latin1'); await run('cmpr chunk tags moved', b); }
{ const t = cat(...[0].map(U32)); const data = Buffer.from([1, 2, 3]); const z1 = zlib.deflateSync(data), z2 = zlib.deflateSync(t);
  const body = cat('cmpr', U32(z1.length), U32(data.length), U32(z2.length), U32(t.length), 'CPng', Buffer.alloc(4), z1, z2);
  await run('cmpr tiny', cat('RIFF', U32(body.length + 8 + 4), 'CDR9', 'LIST', U32(body.length), body)); }
{ const t = cat(...[0, 4].map(U32)); const data = cat('LIST', U32(0), 'abcd', 'x', U32(0)); const z1 = zlib.deflateSync(data), z2 = zlib.deflateSync(t);
  const body = cat('cmpr', U32(z1.length), U32(data.length), U32(z2.length), U32(t.length), 'CPng', Buffer.alloc(4), z1, z2);
  await run('cmpr index range', cat('RIFF', U32(body.length + 8 + 4), 'CDR9', 'LIST', U32(body.length), body)); }
{ const t = cat(...[4].map(U32)); const data = cat('LIST', U32(0), 'doc '); const z1 = zlib.deflateSync(data), z2 = zlib.deflateSync(t);
  const body = cat('cmpr', U32(z1.length), U32(data.length), U32(z2.length), U32(t.length), 'CPng', Buffer.alloc(4), z1, z2);
  await run('cmpr doc only', cat('RIFF', U32(body.length + 8 + 4), 'CDR9', 'LIST', U32(body.length), body)); }
// nested depth
{ let k = chunk('qqqq', Buffer.alloc(2)); for (let i = 0; i < 16; i++) k = list('nest', k); await run('deep nesting', plain([k, D(), page(layer('A', obj(1, geo2(10, 10), 1, 1)))])); }
// damaged: truncations and flipped bytes of the plain rich file, deterministic
const rich = plain(body1());
for (const f of [0.99, 0.9, 0.7, 0.5, 0.3, 0.1, 0.03]) await run('truncate ' + f, rich.subarray(0, Math.floor(rich.length * f)));
let seed = 12345; const rnd = () => (seed = (Math.imul(seed, 1103515245) + 12345) >>> 0) / 4294967296;
for (let i = 0; i < 30; i++) { const b = Buffer.from(rich); const n = 1 + Math.floor(rnd() * 4); for (let j = 0; j < n; j++) b[Math.floor(rnd() * b.length)] = Math.floor(rnd() * 256); await run('mutate ' + i, b); }
for (let i = 0; i < 12; i++) { const b = Buffer.from(rich); const at = 12 + Math.floor(rnd() * 100); b[at] = Math.floor(rnd() * 256); await run('mutate head ' + i, b); }
process.stdout.write(JSON.stringify(cases) + '\n');
