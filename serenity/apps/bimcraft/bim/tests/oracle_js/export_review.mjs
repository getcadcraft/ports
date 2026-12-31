// The Node oracle for export-review.js (BimCraft 0.17.0). Writes <out-dir>/export_review_oracle.json.
//   node tests/oracle_js/export_review.mjs <out-dir> <bimcraft-0.17.0 release folder>
import { imp, write, release } from './pure.mjs';
import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import { pathToFileURL } from 'node:url';
const X = await imp(process.argv[3], 'export-review.js');
// toSrgb is not exported: run a copy of the module with an export line added
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'export-review-'));
fs.writeFileSync(path.join(tmp, 'export-review.js'), fs.readFileSync(path.join(release(process.argv[3]), 'app', 'export-review.js'), 'utf8') + '\nexport { toSrgb };\n');
const T = await import(pathToFileURL(path.join(tmp, 'export-review.js')).href);
fs.rmSync(tmp, { recursive: true, force: true });
const f = (a) => Array.from(a);
const out = { srgb: [], words: [], top: [], glb: [], cats: [], preview: [] };
for (const c of [-1, 0, 0.001, 0.0031308, 0.0031309, 0.2, 0.5, 0.8, 1, 2, 1e-9, 0.04045, NaN]) out.srgb.push({ c: Number.isNaN(c) ? '$NaN' : c, out: T.toSrgb(c) });
for (const w of ['IfcFurnishingElement', 'IfcWall', 'IfcBuildingElementProxy', 'Ifc4x3Thing', 'IfcSpace', '', null, undefined, 'wall', 'IFCWALL', 'IfcMEPFlow2Segment', 'Ifc']) out.words.push({ w: w === undefined ? '$undef' : w, out: X.classWords(w) });
const maps = [[['IfcWall', 5], ['IfcDoor', 5], ['IfcSlab', 9], ['IfcBeam', 1]], [], [['alpha', 2], ['Beta', 2], ['Alpha', 2]], Array.from({ length: 14 }, (_, i) => ['IfcT' + String.fromCharCode(97 + i), i % 4])];
for (const m of maps) for (const n of [0, 1, 3, 10, 20]) { const r = X.topRows(new Map(m), n); out.top.push({ m, n, rows: r.rows, more: r.more }); }
// GLB builder (what glb-bim.js writes: float positions, uint32/uint16 indices, node matrix or translation, materials)
const pad = (b, p) => { const n = (4 - (b.length % 4)) % 4; return Buffer.concat([b, Buffer.alloc(n, p)]); };
const glb = (json, bin) => { const j = pad(Buffer.from(JSON.stringify(json)), 0x20); const parts = [j]; const head = (len, type) => { const h = Buffer.alloc(8); h.writeUInt32LE(len, 0); h.writeUInt32LE(type, 4); return h; }; let body = Buffer.concat([head(j.length, 0x4e4f534a), j]); if (bin) { const b = pad(bin, 0); body = Buffer.concat([body, head(b.length, 0x004e4942), b]); } const h = Buffer.alloc(12); h.writeUInt32LE(0x46546c67, 0); h.writeUInt32LE(2, 4); h.writeUInt32LE(12 + body.length, 8); return Buffer.concat([h, body]); };
const fl = (a) => Buffer.from(new Float32Array(a).buffer); const u32 = (a) => Buffer.from(new Uint32Array(a).buffer); const u16 = (a) => { const b = Buffer.from(new Uint16Array(a).buffer); return b; };
const pos = [0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 1, 0, 0, 0, 1];
const mk = (opts = {}) => {
  const pb = fl(opts.pos || pos), ib = (opts.u16 ? pad(u16(opts.idx || [0, 1, 2, 2, 1, 3]), 0) : u32(opts.idx || [0, 1, 2, 2, 1, 3]));
  const bin = Buffer.concat([pb, ib]);
  const nPos = (opts.pos || pos).length / 3, nIdx = (opts.idx || [0, 1, 2, 2, 1, 3]).length;
  const json = { asset: { version: '2.0' }, scene: 0, scenes: [{ nodes: opts.roots || [0] }],
    nodes: opts.nodes || [{ mesh: 0, matrix: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 2, 3, 4, 1], children: [1] }, { mesh: 0, translation: [10, 0, -5] }],
    meshes: opts.meshes || [{ primitives: [{ attributes: { POSITION: 0 }, indices: opts.noIdx ? undefined : 1, material: 0, mode: opts.mode }] }],
    materials: opts.materials || [{ pbrMetallicRoughness: { baseColorFactor: [0.5, 0.2, 0.04, 1] } }, {}],
    accessors: [{ bufferView: 0, componentType: 5126, count: nPos, type: 'VEC3' }, { bufferView: 1, componentType: opts.u16 ? 5123 : 5125, count: nIdx, type: 'SCALAR', byteOffset: opts.ioff }],
    bufferViews: [{ buffer: 0, byteOffset: 0, byteLength: pb.length }, { buffer: 0, byteOffset: pb.length, byteLength: ib.length }], images: opts.images };
  return glb(json, opts.nobin ? null : bin);
};
const glbs = {
  base: mk(), u16: mk({ u16: true }), noIdx: mk({ noIdx: true, pos: [0, 0, 0, 1, 0, 0, 0, 1, 0, 5, 5, 5, 6, 6, 6, 7, 7, 7] }), nomat: mk({ materials: [] , meshes: [{ primitives: [{ attributes: { POSITION: 0 }, indices: 1 }] }] }),
  lines: mk({ meshes: [{ primitives: [{ attributes: { POSITION: 0 }, indices: 1, mode: 1 }] }] }), nobin: mk({ nobin: true }), noScene: mk({ roots: [] }), images: mk({ images: [{ uri: 'a' }, { uri: 'b' }] }),
  matNoColor: mk({ meshes: [{ primitives: [{ attributes: { POSITION: 0 }, indices: 1, material: 1 }] }] }), noMesh: mk({ nodes: [{ children: [1] }, { translation: [1, 2, 3] }] }),
  partial: mk({ idx: [0, 1, 2, 2, 1] }), nonTri: mk({ idx: [0, 1] }),
};
const trunc = glbs.base.subarray(0, glbs.base.length - 5);
const bad = Buffer.from('not a glb at all, not a glb at all');
const badJson = (() => { const b = Buffer.from(glbs.base); b[20] = 0x7b; b[21] = 0x7b; return b; })();
glbs.trunc = trunc; glbs.bad = bad; glbs.badJson = badJson; glbs.short = Buffer.alloc(10);
for (const [name, b] of Object.entries(glbs).sort()) {
  let r; try { r = X.readGlbMesh(new Uint8Array(b)); } catch (e) { r = { threw: String(e.message).slice(0, 30) }; }
  out.glb.push({ name, b64: b.toString('base64'), out: r && !r.threw ? { triangles: r.triangles, objects: r.objects, meshes: r.meshes, materials: r.materials, pictures: r.pictures, bounds: r.bounds, tris: f(r.tris), colors: f(r.colors) } : r });
}
// models for batchPreview / categoryCounts
const batch = (positions, indices, color, ids, t0, tn) => ({ positions: new Float32Array(positions), indices: new Uint32Array(indices), color, elems: { ids, t0, tn, v0: ids.map(() => 0), vn: ids.map(() => 0) } });
const models = [
  { visible: true, mi: 0, model: { keyBase: 100, classOf: new Map([[1, 'IfcWall'], [2, 'IfcSpace'], [3, 'IfcDoor'], [4, 'IfcWall'], [9, 'IfcSlab']]), batches: [batch([0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 1, 0, 2, 2, 2, 3, 3, 3], [0, 1, 2, 2, 1, 3, 3, 4, 0], [0.2, 0.4, 0.6], [101, 102, 103, 101], [0, 1, 2, 0], [1, 1, 1, 1]), batch([5, 5, 5, 6, 5, 5, 5, 6, 5], [0, 1, 2], null, [104, 150], [0, 0], [1, 1])] } },
  { visible: false, mi: 1, model: { keyBase: 0, classOf: new Map([[1, 'IfcWall']]), batches: [batch([0, 0, 0, 1, 0, 0, 0, 1, 0], [0, 1, 2], [1, 1, 1], [1], [0], [1])] } },
  { visible: true, mi: 2, model: { classOf: new Map([[7, 'IfcBeam']]), batches: [batch([0, 0, 0, 1, 0, 0, 0, 1, 0], [0, 1, 2], [2, -1, 0.5], [7, 8], [0, 0], [1, 1])] } },
];
const mats = { 2: [0, 1, 0, 0, -1, 0, 0, 0, 0, 0, 2, 0, 5, 6, 7, 1] };
const cases = [{ name: 'plain', opt: {} }, { name: 'spaces', opt: { spaces: true } }, { name: 'matrix', opt: { matrixOf: (mi) => mats[mi] || null } }, { name: 'isOut', opt: { isOut: (k, c) => (c === 'IfcDoor' || k === 8 ? 'x' : null) } }, { name: 'all', opt: { spaces: true, matrixOf: (mi) => mats[mi] || null, isOut: (k) => (k === 101 ? 1 : null) } }];
for (const c of [...cases, { name: 'none', opt: {}, ms: [] }]) {
  const ms = c.ms || models; const p = X.batchPreview(ms, c.opt); const cc = X.categoryCounts(ms, c.opt);
  out.preview.push({ name: c.name, out: { triangles: p.triangles, bounds: p.bounds, tris: f(p.tris), colors: f(p.colors) }, cats: [...cc], top: X.topRows(cc, 2) });
}
out.models = models.map((m) => ({ visible: m.visible, mi: m.mi, keyBase: m.model.keyBase ?? null, classOf: [...m.model.classOf], batches: m.model.batches.map((b) => ({ positions: f(b.positions), indices: f(b.indices), color: b.color, ids: b.elems.ids, t0: b.elems.t0, tn: b.elems.tn })) }));
out.mats = mats;
write(process.argv[2] || '.', 'export_review_oracle.json', out);
