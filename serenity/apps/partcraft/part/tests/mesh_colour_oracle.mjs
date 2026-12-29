// Node oracle for meshimport.js (0.17.0): the PLY reader, the 3MF colour and see-through layer, ownColour (through stepStyles).
//   node tests/mesh_colour_oracle.mjs <partcraft-0.17.0>/app > tests/data/mesh_colour_oracle.json
// Files are built here (PLY text and binary; 3MF as a stored zip) and handed to readMeshFile; the Rust test rebuilds nothing: the bytes
// travel in the JSON as hex.
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import { deflateRawSync } from 'node:zlib';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const MI = await import(url('meshimport.js'));

const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : ArrayBuffer.isView(v) ? Array.from(v) : v))));
const S = (a) => { const v = Array.from(a), f = v.filter((x) => Number.isFinite(x)); let sum = 0, w = 0; v.forEach((x, i) => { if (Number.isFinite(x)) { sum += x; w += x * ((i % 7) + 1); } });
  return { n: v.length, nan: v.length - f.length, sum, wsum: w, min: f.length ? f.reduce((a, b) => Math.min(a, b)) : null, max: f.length ? f.reduce((a, b) => Math.max(a, b)) : null, first: v.slice(0, 5), last: v.slice(-5) }; };
const run = async (fn) => { try { const v = await fn(); return { ok: J(v === undefined ? null : v) }; } catch (e) { return { err: String(e && e.code ? e.code + ' ' + JSON.stringify(e.vars || {}) : e && e.message) }; } };
const hex = (u8) => Buffer.from(u8).toString('hex');
const cases = [];
const add = async (op, name, input, fn) => cases.push({ op, name, input: J(input), out: await run(fn) });

// ---- a stored zip ----
const crcT = new Int32Array(256).map((_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; return c; });
const crc32 = (b) => { let c = -1; for (const x of b) c = crcT[(c ^ x) & 255] ^ (c >>> 8); return (c ^ -1) >>> 0; };
const zip = (files, deflate = false) => {
  const enc = new TextEncoder(), parts = [], cd = [];
  let at = 0;
  for (const [name, text] of files) {
    const n = enc.encode(name), raw = typeof text === 'string' ? enc.encode(text) : text, crc = crc32(raw), d = deflate ? deflateRawSync(raw) : raw, m = deflate ? 8 : 0;
    const lh = new DataView(new ArrayBuffer(30)); lh.setUint32(0, 0x04034b50, true); lh.setUint16(4, 20, true); lh.setUint16(8, m, true); lh.setUint32(14, crc, true); lh.setUint32(18, d.length, true); lh.setUint32(22, raw.length, true); lh.setUint16(26, n.length, true);
    parts.push(new Uint8Array(lh.buffer), n, d);
    const ch = new DataView(new ArrayBuffer(46)); ch.setUint32(0, 0x02014b50, true); ch.setUint16(4, 20, true); ch.setUint16(6, 20, true); ch.setUint16(10, m, true); ch.setUint32(16, crc, true); ch.setUint32(20, d.length, true); ch.setUint32(24, raw.length, true); ch.setUint16(28, n.length, true); ch.setUint32(42, at, true);
    cd.push(new Uint8Array(ch.buffer), n);
    at += 30 + n.length + d.length;
  }
  const cdSize = cd.reduce((s, x) => s + x.length, 0), eo = new DataView(new ArrayBuffer(22));
  eo.setUint32(0, 0x06054b50, true); eo.setUint16(8, files.length, true); eo.setUint16(10, files.length, true); eo.setUint32(12, cdSize, true); eo.setUint32(16, at, true);
  const all = [...parts, ...cd, new Uint8Array(eo.buffer)], out = new Uint8Array(all.reduce((s, x) => s + x.length, 0));
  let p = 0; for (const x of all) { out.set(x, p); p += x.length; }
  return out;
};

// ---- readMeshFile output ----
const meshOut = (r) => ({ format: r.format, positions: S(r.positions), indices: S(r.indices), unit: r.unit ?? null, objects: r.objects ?? null, notes: r.notes || [],
  colours: r.colours ? { p: r.colours.p, t: S(r.colours.t) } : null, see: r.see || null });
const read = async (name, bytes) => add('read', name, { name, hex: hex(bytes) }, async () => meshOut(await MI.readMeshFile(bytes, name.endsWith('.ply') || name.endsWith('.3mf') ? name : name)));

// ---- PLY ----
const enc = new TextEncoder();
const asciiPly = (extra = '', body = '', head = 'ply\nformat ascii 1.0\n') => enc.encode(`${head}element vertex 4\nproperty float x\nproperty float y\nproperty float z\n${extra}element face 2\nproperty list uchar int vertex_indices\nend_header\n${body || '0 0 0\n1 0 0\n1 1 0\n0 1 0\n3 0 1 2\n3 0 2 3\n'}`);
await read('quad.ply', asciiPly());
await read('crlf.ply', enc.encode('ply\r\nformat ascii 1.0\r\nelement vertex 3\r\nproperty float x\r\nproperty float y\r\nproperty float z\r\nelement face 1\r\nproperty list uchar int vertex_indices\r\nend_header \r\n0 0 0\r\n2 0 0\r\n0 2 0\r\n3 0 1 2\r\n'));
await read('poly.ply', asciiPly('', '0 0 0\n1 0 0\n1 1 0\n0 1 0\n4 0 1 2 3\n3 0 1 2\n'));
await read('colour.ply', enc.encode('ply\nformat ascii 1.0\ncomment made here\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nproperty uchar red\nproperty uchar green\nproperty uchar blue\nelement face 1\nproperty uchar flag\nproperty list uchar uint vertex_index\nproperty list uchar float other\nend_header\n0 0 0 255 0 0\n1 0 0 0 255 0\n0 1 0 0 0 255\n7 3 0 1 2 2 1.5 2.5\n'));
await read('faces first.ply', enc.encode('ply\nformat ascii 1.0\nelement face 1\nproperty list uchar int vertex_indices\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nend_header\n3 0 1 2\n0 0 0\n1 0 0\n0 1 0\n'));
await read('hex numbers.ply', asciiPly('', '0x0 0 0\n1e0 0 0\n1 1. 0\n.0 1 0\n3 0 1 2\n3 0 2 3\n'));
const bin = (little, types = ['float', 'uchar', 'int']) => {
  const [ft, ct, it] = types, sz = { float: 4, uchar: 1, int: 4, double: 8, short: 2, ushort: 2, uint: 4, char: 1 };
  const head = `ply\nformat ${little ? 'binary_little_endian' : 'binary_big_endian'} 1.0\nelement vertex 4\nproperty ${ft} x\nproperty ${ft} y\nproperty ${ft} z\nelement face 2\nproperty list ${ct} ${it} vertex_indices\nend_header\n`;
  const hb = enc.encode(head), v = [[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0]], f = [[0, 1, 2], [0, 2, 3]];
  const len = hb.length + 12 * (sz[ft] / 4) * 4 + f.length * (sz[ct] + 3 * sz[it]), out = new Uint8Array(len), dv = new DataView(out.buffer);
  out.set(hb); let p = hb.length;
  const put = (t, x) => { ({ float: () => dv.setFloat32(p, x, little), double: () => dv.setFloat64(p, x, little), uchar: () => dv.setUint8(p, x), char: () => dv.setInt8(p, x), int: () => dv.setInt32(p, x, little), uint: () => dv.setUint32(p, x, little), short: () => dv.setInt16(p, x, little), ushort: () => dv.setUint16(p, x, little) })[t](); p += sz[t]; };
  for (const q of v) for (const x of q) put(ft, x);
  for (const q of f) { put(ct, q.length); for (const x of q) put(it, x); }
  return out;
};
await read('little.ply', bin(true));
await read('big.ply', bin(false));
await read('double.ply', bin(true, ['double', 'uchar', 'int']));
await read('short.ply', bin(false, ['float', 'uchar', 'short']));
await read('ushort.ply', bin(true, ['float', 'ushort', 'ushort']));
const cut = bin(true); await read('cut.ply', cut.subarray(0, cut.length - 5));
const nanb = bin(true); new DataView(nanb.buffer).setFloat32(nanb.length - 2 * 13 - 48, NaN, true); await read('nan.ply', nanb);
await read('no header end.ply', enc.encode('ply\nformat ascii 1.0\nelement vertex 3\n'));
await read('not ply.ply', enc.encode('plx\nformat ascii 1.0\nend_header\n'));
await read('format.ply', asciiPly('', '', 'ply\nformat ebcdic 1.0\n'));
await read('no format.ply', asciiPly('', '', 'ply\n'));
await read('bad type.ply', enc.encode('ply\nformat ascii 1.0\nelement vertex 1\nproperty quad x\nproperty float y\nproperty float z\nend_header\n0 0 0\n'));
await read('bad count.ply', enc.encode('ply\nformat ascii 1.0\nelement vertex -1\nproperty float x\nend_header\n'));
await read('fraction count.ply', enc.encode('ply\nformat ascii 1.0\nelement vertex 1.5\nproperty float x\nend_header\n'));
await read('huge count.ply', enc.encode('ply\nformat ascii 1.0\nelement vertex 99999\nproperty float x\nend_header\n'));
await read('no props.ply', enc.encode('ply\nformat ascii 1.0\nelement vertex 1\nend_header\n'));
await read('bad list type.ply', enc.encode('ply\nformat ascii 1.0\nelement face 1\nproperty list nope int vertex_indices\nend_header\n'));
await read('not a number.ply', asciiPly('', '0 0 0\n1 0 x\n1 1 0\n0 1 0\n3 0 1 2\n3 0 2 3\n'));
await read('infinite.ply', asciiPly('', '0 0 0\n1 0 Infinity\n1 1 0\n0 1 0\n3 0 1 2\n3 0 2 3\n'));
await read('too few numbers.ply', asciiPly('', '0 0 0\n1 0 0\n1 1 0\n0 1 0\n3 0 1\n'));
await read('index out.ply', asciiPly('', '0 0 0\n1 0 0\n1 1 0\n0 1 0\n3 0 1 9\n3 0 2 3\n'));
await read('negative index.ply', asciiPly('', '0 0 0\n1 0 0\n1 1 0\n0 1 0\n3 0 1 -1\n3 0 2 3\n'));
await read('fraction index.ply', asciiPly('', '0 0 0\n1 0 0\n1 1 0\n0 1 0\n3 0 1 1.5\n3 0 2 3\n'));
await read('list too long.ply', asciiPly('', '0 0 0\n1 0 0\n1 1 0\n0 1 0\n1001 ' + Array.from({ length: 1001 }, () => 0).join(' ') + '\n3 0 2 3\n'));
await read('list negative.ply', asciiPly('', '0 0 0\n1 0 0\n1 1 0\n0 1 0\n-1\n3 0 2 3\n'));
await read('no faces.ply', enc.encode('ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nend_header\n0 0 0\n1 0 0\n0 1 0\n'));
await read('two corners.ply', asciiPly('', '0 0 0\n1 0 0\n1 1 0\n0 1 0\n2 0 1\n2 0 2\n'));
await read('missing z.ply', enc.encode('ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0\n1 0\n0 1\n3 0 1 2\n'));
await read('tabs in header.ply', enc.encode('ply\nformat\tascii 1.0\nelement\tvertex 3\nproperty float\tx\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\t\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n'));
await read('header before format.ply', enc.encode('ply\nproperty float x\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n'));
await add('format', 'names', null, () => ['a.PLY', 'a.ply', 'a.stl', 'a.3MF', 'a.obj', 'a.txt', ''].map((n) => MI.meshFormat(n, null)));

// ---- 3MF ----
const NS = 'xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"';
const tri = (v, t, extra = '') => `<mesh><vertices>${v.map((p) => `<vertex x="${p[0]}" y="${p[1]}" z="${p[2]}"/>`).join('')}</vertices><triangles>${t.map((q, i) => `<triangle v1="${q[0]}" v2="${q[1]}" v3="${q[2]}"${typeof extra === 'function' ? extra(i) : extra}/>`).join('')}</triangles></mesh>`;
const quad = [[0, 0, 0], [10, 0, 0], [10, 10, 0], [0, 10, 0], [5, 5, 10]];
const pyr = [[0, 2, 1], [0, 3, 2], [0, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4]];
const model = (res, objects, build, unit = 'millimeter', ns = NS) => `<?xml version="1.0"?><model unit="${unit}" ${ns}><resources>${res}${objects}</resources><build>${build}</build></model>`;
const file = (xml, more = [], deflate = false) => zip([['[Content_Types].xml', '<Types/>'], ['3D/3dmodel.model', xml], ...more], deflate);
const obj = (id, body, a = '') => `<object id="${id}" type="model"${a ? ' ' + a : ''}>${body}</object>`;
const item = (id, extra = '') => `<item objectid="${id}"${extra}/>`;
const C = (n) => `#${[...Array(6)].map((_, i) => ((n * 37 + i * 11) % 16).toString(16)).join('')}`;
await read('plain.3mf', file(model('', obj(1, tri(quad, pyr)), item(1))));
await read('base materials.3mf', file(model('<basematerials id="5"><base name="a" displaycolor="#FF0000"/><base name="b" displaycolor="#00ff00"/><base name="c" displaycolor="#0000FF80"/></basematerials>', obj(1, tri(quad, pyr, (i) => ` pid="5" p1="${i % 3}"`)), item(1))));
await read('object colour.3mf', file(model('<basematerials id="5"><base name="a" displaycolor="#FF0000"/><base name="b" displaycolor="#00ff00"/></basematerials>', obj(1, tri(quad, pyr), 'pid="5" pindex="1"') + obj(2, tri(quad, pyr, (i) => (i % 2 ? ' p1="0"' : '')), 'pid="5" pindex="0"'), item(1) + item(2, ' transform="1 0 0 0 1 0 0 0 1 20 0 0"'))));
await read('colour group across.3mf', file(model('<colorgroup id="7"><color color="#112233"/><color color="#445566"/><color color="#778899"/></colorgroup>', obj(1, tri(quad, pyr, (i) => ` pid="7" p1="${i % 3}" p2="${(i + 1) % 3}" p3="${i % 3}"`)), item(1))));
await read('same corners.3mf', file(model('<colorgroup id="7"><color color="#112233"/><color color="#445566"/></colorgroup>', obj(1, tri(quad, pyr, (i) => ` pid="7" p1="${i % 2}" p2="${i % 2}" p3="${i % 2}"`)), item(1))));
await read('textures and mixed.3mf', file(model('<texture2dgroup id="2" texid="1"><tex2coord u="0" v="0"/></texture2dgroup><compositematerials id="3" matid="5" matindices="0 1"><composite values="0.5 0.5"/></compositematerials><multiproperties id="4" pids="2 3"><multi pindices="0 0"/></multiproperties><basematerials id="5"><base name="a" displaycolor="#FF0000"/></basematerials>', obj(1, tri(quad, pyr, (i) => [' pid="2" p1="0"', ' pid="3" p1="0"', ' pid="4" p1="0"', ' pid="5" p1="0"', ' pid="9" p1="0"', ' pid="5" p1="3"'][i])), item(1))));
await read('bad references.3mf', file(model('<basematerials id="5"><base name="a" displaycolor="red"/><base name="b" displaycolor="#00ff00"/></basematerials>', obj(1, tri(quad, pyr, (i) => [' pid="5" p1="0"', ' pid="5" p1="x"', ' pid="5" p1="-1"', ' pid="5" p1="9"', ' pid="5" p1="1"', ''][i])), item(1))));
await read('namespaced.3mf', file(model('<m:basematerials id="5"><m:base name="a" displaycolor="#AABBCC"/></m:basematerials>', obj(1, tri(quad, pyr, ' pid="5" p1="0"')), item(1), 'millimeter', `${NS} xmlns:m="http://schemas.microsoft.com/3dmanufacturing/material/2015/02"`)));
await read('quoted gt.3mf', file(model('<basematerials id="5"><base name="a > b" displaycolor="#AABBCC"/><base name=\'x>\' displaycolor=\'#010203\'/></basematerials>', obj(1, tri(quad, pyr, (i) => ` pid="5" p1="${i % 2}"`)), item(1))));
await read('self closing group.3mf', file(model('<basematerials id="5"/><base displaycolor="#AABBCC"/><colorgroup id="6"><color color="#102030"/></colorgroup><color color="#999999"/>', obj(1, tri(quad, pyr, ' pid="6" p1="0"')), item(1))));
await read('duplicate id.3mf', file(model('<colorgroup id="6"><color color="#102030"/></colorgroup><colorgroup id="6"><color color="#a0b0c0"/><color color="#a1b1c1"/></colorgroup>', obj(1, tri(quad, pyr, (i) => ` pid="6" p1="${i % 2}"`)), item(1))));
await read('see through.3mf', file(model('<colorgroup id="6"><color color="#ff000080"/><color color="#00ff00ff"/><color color="#0000ff10"/></colorgroup>', obj(1, tri(quad, pyr, ' pid="6" p1="0"')) + obj(2, tri(quad, pyr), 'pid="6" pindex="1"') + obj(3, tri(quad, pyr), 'pid="6" pindex="2"'), item(1) + item(2) + item(3))));
await read('see mixed faces.3mf', file(model('<colorgroup id="6"><color color="#ff000040"/><color color="#00ff0080"/></colorgroup>', obj(1, tri([[0, 0, 0], [20, 0, 0], [0, 20, 0], [0, 0, 5], [1, 0, 5], [0, 1, 5]], [[0, 1, 2], [3, 4, 5]], (i) => ` pid="6" p1="${i}"`)), item(1))));
await read('see all alike.3mf', file(model('<colorgroup id="6"><color color="#ff000080"/></colorgroup>', obj(1, tri(quad, pyr), 'pid="6" pindex="0"') + obj(2, tri(quad, pyr), 'pid="6" pindex="0"'), item(1) + item(2))));
await read('see clear.3mf', file(model('<colorgroup id="6"><color color="#ff000000"/></colorgroup>', obj(1, tri(quad, pyr), 'pid="6" pindex="0"'), item(1))));
await read('skipped and components.3mf', file(model('<colorgroup id="6"><color color="#102030"/></colorgroup>', obj(1, tri(quad, pyr), 'pid="6" pindex="0"') + `<object id="2" type="support">${tri(quad, pyr)}</object><object id="3"><components><component objectid="1" transform="1 0 0 0 1 0 0 0 1 30 0 0"/><component objectid="1"/></components></object>`, item(3) + item(2))));
await read('colour then none.3mf', file(model('<colorgroup id="6"><color color="#102030"/></colorgroup>', obj(1, tri(quad, pyr, (i) => (i < 2 ? ' pid="6" p1="0"' : ''))), item(1))));
await read('unused object colours.3mf', file(model('<colorgroup id="6"><color color="#102030"/><color color="#405060"/></colorgroup>', obj(1, tri(quad, pyr, ' pid="6" p1="0"')) + obj(2, tri(quad, pyr, ' pid="6" p1="1"')), item(2))));
const many = Array.from({ length: 4200 }, (_, i) => `<color color="#${(i + 0x100000).toString(16).slice(-6)}"/>`).join('');
const strip = Array.from({ length: 4200 }, (_, i) => [i % 4, (i + 1) % 4, 4 + (i % 3)]);
await read('many colours.3mf', file(model(`<colorgroup id="6">${many}</colorgroup>`, obj(1, tri([[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0], [0, 0, 1], [1, 0, 1], [1, 1, 1]], strip, (i) => ` pid="6" p1="${i}"`)), item(1)), [], true));
await read('part file.3mf', zip([['[Content_Types].xml', '<Types/>'], ['_rels/.rels', '<Relationships><Relationship Target="/3D/top.model" Id="r" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>'],
  ['3D/top.model', model('<colorgroup id="1"><color color="#aa0000"/></colorgroup>', obj(1, '<components><component objectid="1" p:path="/3D/part.model"/></components>'), item(1), 'centimeter')],
  ['3D/part.model', model('<colorgroup id="1"><color color="#00bb00"/></colorgroup>', obj(1, tri(quad, pyr, ' pid="1" p1="0"')), '', 'millimeter')]]));

// ---- the pure helpers ----
const pk = (all, t, max) => ({ p: null, ...MI.packColours(all, Int32Array.from(t), max) });
await add('pack', 'unused removed', null, () => { const r = MI.packColours(['#a', '#b', '#c', '#d'], Int32Array.from([3, -1, 3, 1, -1]), 10); return { ...r, t: Array.from(r.t) }; });
await add('pack', 'cut to max', null, () => { const r = MI.packColours(['#a', '#b', '#c', '#d', '#e'], Int32Array.from([0, 1, 1, 2, 2, 2, 3, 4, 4, 4, 4]), 3); return { ...r, t: Array.from(r.t) }; });
await add('pack', 'ties go to the lower index', null, () => { const r = MI.packColours(['#a', '#b', '#c', '#d'], Int32Array.from([0, 1, 2, 3]), 3); return { ...r, t: Array.from(r.t) }; });
await add('pack', 'none painted', null, () => { const r = MI.packColours(['#a'], Int32Array.from([-1, -2, -3]), 4); return { ...r, t: Array.from(r.t) }; });
const col = { p: ['#111111', '#222222', '#333333'], t: [0, 0, 1, -1, 2, 2, 2] };
const runs = (colours, indices, from) => MI.meshColourRuns(colours, { indices: Uint32Array.from(indices), ...(from ? { from: Int32Array.from(from) } : {}) });
await add('runs', 'no from', { col }, () => runs(col, new Array(21).fill(0)));
await add('runs', 'wrong size without from', { col }, () => runs(col, new Array(18).fill(0)));
await add('runs', 'with from', { col }, () => runs(col, new Array(30).fill(0), [0, 1, 2, -1, 3, 4, 5, 6, -1, 2]));
await add('runs', 'from beyond', { col }, () => runs(col, new Array(12).fill(0), [0, 99, 6, -1]));
await add('runs', 'nothing painted', { col }, () => runs({ p: ['#111111'], t: [-1, -1] }, new Array(6).fill(0)));
await add('runs', 'no colours', null, () => runs(null, [0, 0, 0]));
await add('runs', 'no fixed', { col }, () => MI.meshColourRuns(col, null));
const sees = (see, indices, from, max) => { const r = MI.meshSeeThrough(see, { indices: Uint32Array.from(indices), ...(from ? { from: Int32Array.from(from) } : {}) }, max ? { max } : undefined); return r && { indices: Array.from(r.fixed.indices), from: r.fixed.from ? Array.from(r.fixed.from) : null, sizes: r.sizes, alphas: r.alphas }; };
const idx6 = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17];
await add('see', 'nothing see-through', null, () => sees([{ tris: 3, alpha: 1 }, { tris: 3, alpha: 1 }], idx6));
await add('see', 'empty', null, () => sees([], idx6));
await add('see', 'all alike', null, () => sees([{ tris: 3, alpha: 0.5 }, { tris: 3, alpha: 0.5 }], idx6));
await add('see', 'two alphas no from', null, () => sees([{ tris: 4, alpha: 0.5 }, { tris: 2, alpha: 1 }], idx6));
await add('see', 'count mismatch', null, () => sees([{ tris: 4, alpha: 0.5 }, { tris: 1, alpha: 1 }], idx6));
await add('see', 'too many objects', null, () => sees([{ tris: 4, alpha: 0.5 }, { tris: 2, alpha: 1 }], idx6, null, 1));
await add('see', 'from reorders', null, () => sees([{ tris: 2, alpha: 1 }, { tris: 4, alpha: 0.3 }], idx6, [4, 0, 5, 1, 3, 2]));
await add('see', 'repair made triangles', null, () => sees([{ tris: 2, alpha: 1 }, { tris: 2, alpha: 0.3 }], [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 2, 3, 4, 20, 21, 22], [0, 2, 3, 1, -1, -1]));
await add('see', 'object left nothing', null, () => sees([{ tris: 2, alpha: 1 }, { tris: 2, alpha: 0.3 }, { tris: 2, alpha: 0.6 }], idx6, [0, 1, 4, 5, 5, 4]));
await add('see', 'from wrong length', null, () => sees([{ tris: 2, alpha: 1 }, { tris: 4, alpha: 0.3 }], idx6, [0, 1, 2]));
// ownColour through stepStyles / stepColourRuns
const st = (solids) => ({ solids: solids.map((s) => ({ name: 'n', indices: [0, 1, 2], ...s })) });
await add('own', 'styles', null, () => MI.stepStyles(st([{ colour: [0.784, 0.808, 0.839], alpha: 0.5 }, { colour: [0.784, 0.808, 0.839] }, { colour: [0.784, 0.808, 0.839], alpha: 1 }, { colour: [0.1, 0.2, 0.3], alpha: 0.5 }, { colour: [0.784, 0.808, 0.839], alpha: null }, { colour: [0.784, 0.808, 0.839], alpha: '0.5' }, { colour: [1, 1] }])));
await add('own', 'runs', null, () => MI.stepColourRuns(st([{ colour: [0.784, 0.808, 0.839], alpha: 0.5 }, { colour: [0.784, 0.808, 0.839] }, { colour: [0.1, 0.2, 0.3], alpha: 0.5 }])));
await add('own', 'runs none', null, () => MI.stepColourRuns(st([{ colour: [0.784, 0.808, 0.839], alpha: 0 }])));
console.log(JSON.stringify({ cases }));
