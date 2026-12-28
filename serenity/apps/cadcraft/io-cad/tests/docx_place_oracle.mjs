// Oracle for docx_place.rs `place_docx` (docx-place.js placeDocx; CadCraft 0.17.0):
//   node docx_place_oracle.mjs <0.17.0 app dir> > data/docx_place_oracle.json
// The documents are the cases of data/docx_read_oracle.json (generated first by docx_read_oracle.mjs).
// Not covered: table blocks (tables.js / tables-cad.js have no Rust port yet) and .emf / .wmf pictures.
import fs from 'node:fs';
import path from 'node:path';
import url from 'node:url';
import zlib from 'node:zlib';
const APP = process.argv[2];
const here = path.dirname(url.fileURLToPath(import.meta.url));
const src = JSON.parse(fs.readFileSync(path.join(here, 'data/docx_read_oracle.json'), 'utf8'));
const { readDocx } = await import(path.join(APP, 'docx-read.js'));
const { placeDocx } = await import(path.join(APP, 'docx-place.js'));
const { Doc } = await import(path.join(APP, 'doc.js'));
const { picturesOf } = await import(path.join(APP, 'pictures.js'));
const u16 = (n) => [n & 255, (n >> 8) & 255], u32 = (n) => [n & 255, (n >> 8) & 255, (n >> 16) & 255, (n >>> 24) & 255];
function zipOf(parts) {
  const out = [], cd = [];
  for (const [name, v] of Object.entries(parts)) {
    const data = typeof v === 'string' ? Buffer.from(v, 'utf8') : Buffer.from(v.hex, 'hex');
    const nb = Buffer.from(name), crc = zlib.crc32(data), off = out.length;
    out.push(...u32(0x04034b50), ...u16(20), ...u16(0x0800), ...u16(0), ...u16(0), ...u16(0x21), ...u32(crc), ...u32(data.length), ...u32(data.length), ...u16(nb.length), ...u16(0), ...nb, ...data);
    cd.push(...u32(0x02014b50), ...u16(20), ...u16(20), ...u16(0x0800), ...u16(0), ...u16(0), ...u16(0x21), ...u32(crc), ...u32(data.length), ...u32(data.length), ...u16(nb.length), ...u16(0), ...u16(0), ...u16(0), ...u16(0), ...u32(0), ...u32(off), ...nb);
  }
  const n = Object.keys(parts).length, start = out.length;
  return new Uint8Array([...out, ...cd, ...u32(0x06054b50), ...u16(0), ...u16(0), ...u16(n), ...u16(n), ...u32(cd.length), ...u32(start), ...u16(0)]);
}
const S = [
  ['basic', { at: { x: 0, y: 0 } }], ['basic', { at: { x: 10, y: -5 }, h: 3, width: 80, perPara: true }], ['basic', { at: { x: 0, y: 0 }, side: true }], ['basic', { at: { x: 0, y: 0 }, h: -1, width: -1 }],
  ['styles', { at: { x: 0, y: 0 } }], ['styles', { at: { x: 0, y: 0 }, perPara: true, h: 5 }], ['numbering', { at: { x: 0, y: 0 } }], ['numbering', { at: { x: 1, y: 1 }, perPara: true, side: true }],
  ['pictures', { tables: false, at: { x: 0, y: 0 }, stem: 'my:doc' }], ['pictures', { tables: false, at: { x: 0, y: 0 }, pictures: false }], ['pictures', { tables: false, at: { x: 0, y: 0 }, text: false, h: 4 }], ['pictures', { tables: false, at: { x: 0, y: 0 }, width: 20 }],
  ['parts', { tables: false, at: { x: 0, y: 0 }, headers: true, footnotes: true, textboxes: true }], ['parts', { tables: false, at: { x: 0, y: 0 } }], ['parts', { tables: false, at: { x: 0, y: 0 }, headers: true, side: true, perPara: true }],
  ['sizes', { tables: false, at: { x: 0, y: 0 } }], ['sizes', { tables: false, at: { x: 0, y: 0 }, perPara: true }], ['tables', { at: { x: 0, y: 0 }, tables: false }], ['xml-edge', { at: { x: 0, y: 0 } }], ['nopage', { at: { x: 0, y: 0 } }], ['blank-doc', { at: { x: 0, y: 0 } }],
];
const strip = (e) => { const o = { ...e }; delete o.key; return o; };
const out = [];
for (const [name, opts] of S) {
  const data = await readDocx(zipOf(src.cases[name].parts));
  const doc = new Doc();
  doc.current.color = null;
  const r = placeDocx(doc, data, { ...opts, at: { ...opts.at } });
  out.push({
    name, opts, r,
    ents: doc.all().map(strip), blocks: [...doc.blocks.values()].map((b) => ({ ...b, entities: b.entities.map(strip) })),
    styles: [...doc.textStyles.entries()], pictures: [...picturesOf(doc).entries()].map(([k, v]) => [k, v.name, v.w, v.h, v.mime, Buffer.from(v.bytes).toString('hex')]),
  });
}
console.log(JSON.stringify({ runs: out }));
