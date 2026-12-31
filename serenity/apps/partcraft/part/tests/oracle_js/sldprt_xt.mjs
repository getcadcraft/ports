// Node oracle for sldprt/xt.js (0.17.0): readTransmit on made-up neutral-binary transmit files (written here from the BASE table the module exports),
// on files that describe their own layouts, new node types, big pointers, and on damaged files (every kind of refusal).
//   node tests/oracle_js/sldprt_xt.mjs <partcraft-0.17.0>/app > tests/data/sldprt_xt_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const X = await import(pathToFileURL(path.join(appDir, 'sldprt', 'xt.js')).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));

let seed = 12345;
const rnd = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };
const rint = (n) => Math.floor(rnd() * n);
class W {
  constructor() { this.a = []; }
  u8(x) { this.a.push(x & 255); } u16(x) { this.u8(x >> 8); this.u8(x); } i16(x) { this.u16(x & 65535); } i32(x) { this.u16((x >> 16) & 65535); this.u16(x & 65535); }
  f64(x) { const b = Buffer.alloc(8); b.writeDoubleBE(x); this.a.push(...b); }
  str(s) { for (const ch of s) this.u8(ch.charCodeAt(0)); }
  short(s) { this.u8(s.length); this.str(s); }
  ptr(i) { if (i < 32767) this.i16(i + 1); else { const q = Math.floor(i / 32767), r = i + 1 - q * 32767; this.i16(-r); this.i16(q); } }
}
const parse = (s) => { const [name, t] = s.split(':'); return { name, type: t[0], n: t.length === 1 ? 0 : t[1] === '*' ? 1 : Number(t.slice(1)) }; };
const SIZE = { u: 1, c: 1, l: 1, n: 2, w: 2, d: 4, p: 2, f: 8, i: 16, v: 24, b: 48, h: 24 };
function writeValue(w, type, special) {
  switch (type) {
    case 'u': return w.u8(rint(256));
    case 'c': return w.u8(32 + rint(90));
    case 'l': return w.u8(rint(2));
    case 'n': return w.i16(rint(65536) - 32768);
    case 'w': return w.u16(rint(65536));
    case 'd': return w.i32(rint(2000000) - 1000000);
    case 'p': return w.ptr(rnd() < 0.2 ? 32767 + rint(100000) : rint(300));
    case 'f': return w.f64(special === 'nodata' ? -3.14158e13 : special === 'nan' ? NaN : special === 'inf' ? Infinity : Math.round((rnd() - 0.5) * 2e6) / 1000);
    case 'v': case 'h': for (let k = 0; k < 3; k++) writeValue(w, 'f', k === 0 ? special : undefined); return;
    case 'i': writeValue(w, 'f'); writeValue(w, 'f'); return;
    case 'b': for (let k = 0; k < 6; k++) writeValue(w, 'f'); return;
  }
}
function header(w, { version = 'TEST 1', schema = 'SCH_3000000_30000_13006', user = 0, high = 200 } = {}) {
  w.str('PS\0\0'); w.u16(version.length); w.str(version); w.i32(schema.length); w.str(schema); w.u16(high); w.i32(user);
}
// a node of base type `type` with all base fields (flag 255), or with diff operations ['C','D','I:name:type:n',...]
function node(w, seen, type, { ops = null, fields = null, variableLength = 3, index = null, user = 0, special = {} } = {}) {
  const base = X.BASE[type] ? X.BASE[type][1].split(' ').map(parse) : null;
  let lay;
  w.u16(type);
  if (!seen.has(type)) {
    if (base) {
      if (!ops) { w.u8(255); lay = base; } else {
        const out = []; let at = 0, count = 0;
        for (const op of ops) {
          if (op === 'C') { out.push(base[at++]); count++; } else if (op === 'D') at++;
          else { const [, name, ty, n, xmt] = op.split(':'); out.push({ name, type: ty, n: Number(n), xmt: xmt !== '0' }); if (xmt !== '0') count++; }
        }
        w.u8(count);
        for (const op of ops) {
          if (op === 'C' || op === 'D') w.u8(op.charCodeAt(0));
          else { const [k, name, ty, n, xmt] = op.split(':'); w.u8(k.charCodeAt(0)); w.short(name); w.u16(ty === 'p2' ? 5 : 0); w.ptr(Number(n)); if (ty !== 'p2') w.short(ty); if (Number(n) === 1) w.u8(xmt !== '0' ? 1 : 0); }
        }
        w.u8('Z'.charCodeAt(0));
        lay = out.filter((f) => f.xmt !== false);
      }
    } else {   // a new type
      lay = fields;
      w.u8(fields.length); w.short('NEWTYPE' + type); w.short('made up');
      for (const f of fields) { w.short(f.name); w.u16(0); w.ptr(f.n); w.short(f.type); if (f.n === 1) w.u8(f.xmt === false ? 0 : 1); }
      lay = fields.filter((f) => f.xmt !== false);
    }
    seen.set(type, lay);
  } else lay = seen.get(type);
  if (lay.some((f) => f.n === 1)) w.i32(variableLength);
  w.ptr(index ?? rint(500));
  for (const f of lay) {
    if (f.n === 0) writeValue(w, f.type, special[f.name]);
    else { const n = f.n === 1 ? variableLength : f.n; for (let k = 0; k < n; k++) writeValue(w, f.type, special[f.name]); }
  }
  for (let k = 0; k < user; k++) w.i32(k);
}
function finish(w) { w.u16(1); w.ptr(0); return Uint8Array.from(w.a); }
const hex = (b) => Buffer.from(b).toString('hex');

const cases = [];
const run = (name, bytes) => {
  let out;
  try {
    const r = X.readTransmit(bytes);
    out = { ok: jn({ version: r.version, schema: r.schema, nodes: [...r.nodes.entries()], counts: r.counts, layouts: [...r.layouts.entries()].map(([t, l]) => [t, l.name, l.variable, l.fields.map((f) => [f.name, f.type, f.n])]), end: r.end }) };
  } catch (e) { out = { threw: { code: e.code ?? null, params: jn(e.params ?? null), msg: e.code ? null : String(e.message) } }; }
  cases.push({ name, hex: hex(bytes), out });
};

// every base type once, full layout
{
  const w = new W(); header(w); const seen = new Map();
  for (const t of Object.keys(X.BASE).map(Number)) node(w, seen, t, { index: Number(t) });
  run('every base type', finish(w));
}
// repeated types, user fields, big pointers
{
  const w = new W(); header(w, { user: 3 }); const seen = new Map();
  for (let k = 0; k < 40; k++) node(w, seen, [29, 30, 50, 51, 45, 127, 128, 102][k % 8], { user: 3, variableLength: k % 6, index: k < 10 ? 40000 + k * 33000 : k });
  run('repeated, user fields 3, large pointers', finish(w));
}
{ const w = new W(); header(w, { user: 16 }); const seen = new Map(); node(w, seen, 29, { user: 16 }); run('user fields 16', finish(w)); }
{ const w = new W(); header(w, { user: 17 }); const seen = new Map(); node(w, seen, 29, { user: 17 }); run('user fields 17', finish(w)); }
{ const w = new W(); header(w, { user: -1 }); run('user fields -1', finish(w)); }
// diff layouts
{
  const w = new W(); header(w); const seen = new Map();
  const base = X.BASE[29][1].split(' ');   // POINT: node_id attributes_groups owner next previous pvec
  node(w, seen, 29, { ops: ['C', 'D', 'C', 'I:extra:d:0', 'C', 'C', 'C', 'A:tail:f:3'] });
  node(w, seen, 29, {});
  node(w, seen, 50, { ops: ['D', 'D', 'C', 'C', 'C', 'C', 'C', 'C', 'C', 'C', 'I:hidden:d:1:0', 'A:list:p:1:1'], variableLength: 4 });
  node(w, seen, 30, { ops: ['C', 'C', 'C', 'C', 'C', 'C', 'C', 'C', 'C'] });
  run('diff layouts', finish(w));
}
{ const w = new W(); header(w); const seen = new Map(); node(w, seen, 29, { ops: ['C', 'C'] }); run('diff layout with too few fields (flag mismatch)', finish(w)); }
{ const w = new W(); header(w); const seen = new Map(); node(w, seen, 29, { ops: new Array(20).fill('D') }); run('diff layout drops past the base', finish(w)); }
// new types
{
  const w = new W(); header(w); const seen = new Map();
  const f = [{ name: 'id', type: 'd', n: 0 }, { name: 'v', type: 'v', n: 0 }, { name: 'tag', type: 'c', n: 1 }, { name: 'fixed', type: 'f', n: 3 }, { name: 'box', type: 'b', n: 0 }, { name: 'skip', type: 'u', n: 1, xmt: false }, { name: 'iv', type: 'i', n: 0 }, { name: 'sh', type: 'w', n: 2 }];
  node(w, seen, 300, { fields: f, variableLength: 5 }); node(w, seen, 300, { fields: f, variableLength: 0 }); node(w, seen, 29, {});
  run('a node type the base schema lacks', finish(w));
}
{ const w = new W(); header(w); const seen = new Map(); node(w, seen, 301, { fields: [{ name: 'x', type: 'constructor', n: 0 }] }); run('field type constructor (scalar)', finish(w)); }
{ const w = new W(); header(w); const seen = new Map(); const lay = [{ name: 'x', type: 'constructor', n: 1 }];
  w.u16(302); w.u8(1); w.short('N'); w.short('d'); w.short('x'); w.u16(0); w.ptr(1); w.short('constructor'); w.u8(1); w.i32(0); w.ptr(7); run('field type constructor (variable, empty)', finish(w)); }
{ const w = new W(); header(w); w.u16(303); w.u8(1); w.short('N'); w.short('d'); w.short('x'); w.u16(0); w.ptr(0); w.short('zz'); run('field type unknown', finish(w)); }
{ const w = new W(); header(w); w.u16(303); w.u8(1); w.short('N'); w.short('d'); w.short('x'); w.u16(0); w.ptr(100001 - 1 + 0); w.short('d'); run('field count 100001', finish(w)); }
{ const w = new W(); header(w); w.u16(303); w.u8(1); w.short('N'); w.short('d'); w.short('x'); w.u16(7); w.ptr(2); w.u8(0); w.u8(0); run('field of pointer class', finish(w)); }
{ const w = new W(); header(w); w.u16(303); w.u8(201); run('too many fields', finish(w)); }
{ const w = new W(); header(w); for (let t = 400; t < 710; t++) { w.u16(t); w.u8(0); w.short('N'); w.short('d'); w.u16(1); w.ptr(0); } run('too many new types', finish(w)); }
// number specials
for (const [sp, name] of [['nodata', 'no-value double'], ['nan', 'NaN double'], ['inf', 'infinite double']]) {
  const w = new W(); header(w); const seen = new Map(); node(w, seen, 29, { special: { pvec: sp } }); node(w, seen, 12, { special: { res_size: sp } }); run(name, finish(w));
}
// refusals of the head
const good = (() => { const w = new W(); header(w); const seen = new Map(); node(w, seen, 29, {}); node(w, seen, 31, {}); node(w, seen, 50, {}); return finish(w); })();
run('good', good);
run('empty', new Uint8Array(0));
run('not binary', Uint8Array.from(Buffer.from('**ABCDEFGHIJKLMNOPQRSTUVWXYZ**\n')));
run('bad magic', Uint8Array.from([...Buffer.from('PX\0\0'), ...good.slice(4)]));
for (const [schema, name] of [['SCH_3000000_30000', 'schema without a base'], ['SCH_3000000_30000_12000', 'schema with other base'], ['SCH_3000000', 'one number'], ['SCH_3000000_30000_13006_1', 'five parts'], ['SCH_x_30000_13006', 'letters'], ['SCH__30000', 'empty number'], ['sch_1_2_3', 'lower case'], ['SCH_1_2_13006\n', 'trailing newline'], ['SCH_1_2_13006' + 'x'.repeat(100), 'long and wrong']]) {
  const w = new W(); header(w, { schema }); const seen = new Map(); node(w, seen, 29, {}); run('schema ' + name, finish(w));
}
{ const w = new W(); w.str('PS\0\0'); w.u16(5); w.str('TEST '); w.i32(-5); run('negative schema length', Uint8Array.from(w.a)); }
{ const w = new W(); w.str('PS\0\0'); w.u16(500); w.str('x'); run('version longer than the file', Uint8Array.from(w.a)); }
// the terminator and the pointer
{ const w = new W(); header(w); w.u16(1); w.i16(0); run('terminator pointer 0 (index -1)', Uint8Array.from(w.a)); }
{ const w = new W(); header(w); w.u16(1); w.i16(-1); w.i16(0); run('terminator pointer -1,0', Uint8Array.from(w.a)); }
{ const w = new W(); header(w); w.u16(1); w.i16(-3); w.i16(2); run('terminator pointer -3,2', Uint8Array.from(w.a)); }
{ const w = new W(); header(w); const seen = new Map(); node(w, seen, 102, { variableLength: 99999 }); w.u16(1); w.ptr(0); const b = Uint8Array.from(w.a); run('variable length big', b); }
{ const w = new W(); header(w); w.u16(102); w.u8(255); w.i32(-1); run('negative length', Uint8Array.from(w.a)); }
{ const w = new W(); header(w); w.u16(102); w.u8(255); w.i32(1000000); run('length beyond the file', Uint8Array.from(w.a)); }
{ const w = new W(); header(w); w.u16(29); w.u8(255); w.i16(0); run('node pointer 0', Uint8Array.from(w.a)); }
{ const w = new W(); header(w); w.u16(29); w.u8(7); w.u8('Z'.charCodeAt(0)); run('layout flag with no ops (mismatch)', Uint8Array.from(w.a)); }
{ const w = new W(); header(w); w.u16(29); w.u8(1); w.u8('Q'.charCodeAt(0)); run('unknown layout op', Uint8Array.from(w.a)); }
{ const w = new W(); header(w); w.u16(29); w.u8(1); for (let k = 0; k < 500; k++) w.u8('D'.charCodeAt(0)); run('layout never ends', Uint8Array.from(w.a)); }
{ // the same node number twice: the later one replaces the earlier
  const w = new W(); header(w); const seen = new Map(); node(w, seen, 29, { index: 5 }); node(w, seen, 30, { index: 5 }); node(w, seen, 29, { index: 5 }); run('same index three times', finish(w));
}
// every cut of a small file, a sample of cuts of a bigger one, and byte flips
for (let n = 0; n < good.length; n += 1) if (n < 80 || n % 7 === 0) run('cut at ' + n, good.slice(0, n));
{ const w = new W(); header(w); const seen = new Map(); for (const t of [45, 127, 12, 126, 136]) node(w, seen, t, { variableLength: 4 }); const big = finish(w); for (let n = 20; n < big.length; n += 53) run('big cut at ' + n, big.slice(0, n)); }
for (let k = 0; k < 40; k++) { const b = good.slice(); const at = 4 + rint(b.length - 4); b[at] = rint(256); run(`flip ${k} at ${at}`, b); }
console.log(JSON.stringify({ base: jn(X.BASE), cases }));
