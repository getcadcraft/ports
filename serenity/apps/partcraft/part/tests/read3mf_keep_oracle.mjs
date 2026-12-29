// Node oracle for meshimport.js (0.17.0) read3mf: the slicer Metadata/ keep (MW.1359).
//   node tests/read3mf_keep_oracle.mjs <partcraft-0.17.0>/app > tests/data/read3mf_keep_oracle.json
// Files are built here (3MF as a stored or deflated zip) and handed to readMeshFile; the bytes travel in the JSON as hex.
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


const meshOut = (r) => ({ positions: r.positions.length, indices: r.indices.length, objects: r.objects, notes: r.notes || [], kept: r.kept ? r.kept.map((k) => ({ name: k.name, len: k.text.length, head: k.text.slice(0, 60), tail: k.text.slice(-20) })) : null });
const read = async (name, bytes) => add('read', name, { name, hex: hex(bytes) }, async () => meshOut(await MI.readMeshFile(bytes, name)));
const NS = 'xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"';
const tri = (v, t) => `<mesh><vertices>${v.map((p) => `<vertex x="${p[0]}" y="${p[1]}" z="${p[2]}"/>`).join('')}</vertices><triangles>${t.map((q) => `<triangle v1="${q[0]}" v2="${q[1]}" v3="${q[2]}"/>`).join('')}</triangles></mesh>`;
const quad = [[0, 0, 0], [10, 0, 0], [10, 10, 0], [0, 10, 0], [5, 5, 10]];
const pyr = [[0, 2, 1], [0, 3, 2], [0, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4]];
const xml = `<?xml version="1.0"?><model unit="millimeter" ${NS}><resources><object id="1" type="model">${tri(quad, pyr)}</object></resources><build><item objectid="1"/></build></model>`;
const file = (more = [], deflate = false) => zip([['[Content_Types].xml', '<Types/>'], ['3D/3dmodel.model', xml], ...more], deflate);
const enc = new TextEncoder();
const ini = '; layer_height = 0.2\nperimeters = 3\n';
const js = '{"layer_height": "0.2", "wall_loops": "3"}';
await read('none.3mf', file());
await read('slicer.3mf', file([['Metadata/Slic3r_PE.config', ini], ['Metadata/project_settings.config', js], ['Metadata/model_settings.config', '<config><object id="1"><metadata key="name" value="a"/></object></config>']]));
await read('own and dirs.3mf', file([['Metadata/', ''], ['Metadata/cc-print.ini', 'x'], ['Metadata/cc-process.json', '{}'], ['Metadata/sub/', ''], ['Metadata/Slic3r_PE.config', ini], ['Other/x', 'y']]));
await read('left.3mf', file([['Metadata/plate_1.png', 'png'], ['Metadata/thumbnail.txt', 'x'], ['Metadata/x.gcode', 'g'], ['Metadata/Slic3r_PE.config', ini], ['Metadata/a:b', 'q'], ['Metadata/bin', new Uint8Array([97, 0, 98])], ['Metadata/bad utf8', new Uint8Array([0xff, 0xfe, 0x41])]]));
await read('only left.3mf', file([['Metadata/plate_1.png', 'png'], ['Metadata/x.gcode', 'g']]));
await read('many left.3mf', file([['Metadata/Slic3r_PE.config', ini], ...Array.from({ length: 12 }, (_, i) => [`Metadata/p${i}.png`, 'x'])]));
await read('bom.3mf', file([['Metadata/Slic3r_PE.config', new Uint8Array([0xef, 0xbb, 0xbf, ...enc.encode(ini)])], ['Metadata/b.txt', 'é ünï']]));
await read('deflated.3mf', file([['Metadata/Slic3r_PE.config', ini.repeat(50)], ['Metadata/project_settings.config', js]], true));
await read('big.3mf', file([['Metadata/a', 'x'.repeat(2 * 1024 * 1024)], ['Metadata/b', 'x'.repeat(2 * 1024 * 1024 + 1)], ['Metadata/c', 'y']], true));
await read('total.3mf', file([['Metadata/a1', 'x'.repeat(2 * 1024 * 1024)], ['Metadata/a2', 'x'.repeat(2 * 1024 * 1024)], ['Metadata/a3', 'x'.repeat(2 * 1024 * 1024)], ['Metadata/a4', 'x'.repeat(2 * 1024 * 1024)], ['Metadata/a5', 'z'], ['Metadata/a6', 'w']], true));
await read('dup names.3mf', file([['Metadata/d', 'first'], ['Metadata/e', 'e'], ['Metadata/d', 'second']]));
console.log(JSON.stringify({ cases }));
