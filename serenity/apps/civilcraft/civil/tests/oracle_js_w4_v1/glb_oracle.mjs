// node --import ./loader.mjs glb_oracle.mjs   (APP = the 0.17.0 app folder; default ./app)
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = resolve(process.env.APP || './app');
const G = await import(pathToFileURL(APP + '/landscape/glb.js').href);
// ---- building GLB files ----
const pad4 = (n) => (4 - (n % 4)) % 4;
function glb(json, bin, o = {}) {
  const jtxt = Buffer.from(typeof json === 'string' ? json : JSON.stringify(json), 'utf8');
  const jp = Buffer.concat([jtxt, Buffer.alloc(pad4(jtxt.length), 0x20)]);
  const bp = bin ? Buffer.concat([Buffer.from(bin), Buffer.alloc(pad4(bin.length), 0)]) : null;
  const total = 12 + 8 + jp.length + (bp ? 8 + bp.length : 0);
  const b = Buffer.alloc(total);
  b.writeUInt32LE(o.magic ?? 0x46546c67, 0); b.writeUInt32LE(o.version ?? 2, 4); b.writeUInt32LE(o.total ?? total, 8);
  b.writeUInt32LE(jp.length, 12); b.writeUInt32LE(o.jtype ?? 0x4e4f534a, 16); jp.copy(b, 20);
  if (bp) { const at = 20 + jp.length; b.writeUInt32LE(bp.length, at); b.writeUInt32LE(0x004e4942, at + 4); bp.copy(b, at + 8); }
  return b;
}
const f32 = (a) => Buffer.from(new Float32Array(a).buffer);
const u16 = (a) => Buffer.from(new Uint16Array(a).buffer);
const u32 = (a) => Buffer.from(new Uint32Array(a).buffer);
const u8 = (a) => Buffer.from(new Uint8Array(a).buffer);
const cat = (...b) => Buffer.concat(b.flatMap((x) => [x, Buffer.alloc(pad4(x.length))]));
// one mesh: positions [x,y,z...], optional indices; returns { json, bin }
function mesh(pos, idx, o = {}) {
  const parts = [f32(pos)]; if (idx) parts.push(o.idxType === 5121 ? u8(idx) : o.idxType === 5125 ? u32(idx) : u16(idx));
  const bin = cat(...parts);
  const pbytes = pos.length * 4, pLen = pbytes + pad4(pbytes);
  const json = {
    asset: { version: '2.0' }, scene: 0, scenes: [{ nodes: o.roots ?? [0] }],
    nodes: o.nodes ?? [{ mesh: 0, ...(o.node || {}) }],
    meshes: [{ primitives: [{ attributes: { POSITION: 0 }, ...(idx ? { indices: 1 } : {}), ...(o.mode !== undefined ? { mode: o.mode } : {}), ...(o.prim || {}) }] }],
    accessors: [{ bufferView: 0, componentType: 5126, count: pos.length / 3, type: 'VEC3', ...(o.pacc || {}) }, ...(idx ? [{ bufferView: 1, componentType: o.idxType ?? 5123, count: idx.length, type: 'SCALAR', ...(o.iacc || {}) }] : [])],
    bufferViews: [{ buffer: 0, byteOffset: 0, byteLength: pbytes, ...(o.pbv || {}) }, ...(idx ? [{ buffer: 0, byteOffset: pLen, byteLength: bin.length - pLen, ...(o.ibv || {}) }] : [])],
    buffers: [{ byteLength: bin.length }], ...(o.top || {}),
  };
  return { json, bin };
}
const TRI = [0, 0, 0, 1, 0, 0, 0, 1, 0];
const QUAD = [0, 0, 0, 1, 0, 0, 1, 1, 0, 0, 1, 0];
const cases = [];
const add = (name, b, limits) => cases.push({ name, bytes: b, limits });
const build = (pos, idx, o) => { const m = mesh(pos, idx, o); return glb(m.json, m.bin); };
add('triangle', build(TRI));
add('quad u16', build(QUAD, [0, 1, 2, 0, 2, 3]));
add('quad u8', build(QUAD, [0, 1, 2, 0, 2, 3], { idxType: 5121 }));
add('quad u32', build(QUAD, [0, 1, 2, 0, 2, 3], { idxType: 5125 }));
add('strip', build(QUAD, null, { mode: 5 }));
add('fan', build([0, 0, 0, 1, 0, 0, 1, 1, 0, 0, 1, 0, -1, 1, 0], null, { mode: 6 }));
add('lines only', build(TRI, null, { mode: 1 }));
add('lines and tri', (() => { const m = mesh(TRI, null); m.json.meshes[0].primitives.push({ attributes: { POSITION: 0 }, mode: 1 }); return glb(m.json, m.bin); })());
add('translate rotate scale', build(TRI, null, { node: { translation: [1, 2, 3], rotation: [0, 0.38268343236509, 0, 0.9238795325112867], scale: [2, 1, 0.5] } }));
add('matrix', build(TRI, null, { node: { matrix: [1, 0, 0, 0, 0, 0, -1, 0, 0, 1, 0, 0, 5, 6, 7, 1] } }));
add('mirrored', build(QUAD, [0, 1, 2, 0, 2, 3], { node: { scale: [-1, 1, 1] } }));
add('zero quaternion', build(TRI, null, { node: { rotation: [0, 0, 0, 0] } }));
add('bad matrix', build(TRI, null, { node: { matrix: [1, 2, 3] } }));
add('bad trs', build(TRI, null, { node: { translation: [1, 2] } }));
add('hierarchy', (() => { const m = mesh(TRI, null, { nodes: [{ children: [1, 2], translation: [10, 0, 0] }, { mesh: 0, translation: [0, 1, 0] }, { mesh: 0, scale: [2, 2, 2], children: [] }], roots: [0] }); return glb(m.json, m.bin); })());
add('no scene', (() => { const m = mesh(TRI, null, { nodes: [{ children: [1] }, { mesh: 0 }, { mesh: 0, translation: [3, 0, 0] }], top: { scene: undefined, scenes: undefined } }); return glb(m.json, m.bin); })());
add('cycle', (() => { const m = mesh(TRI, null, { nodes: [{ children: [1] }, { children: [0], mesh: 0 }] }); return glb(m.json, m.bin); })());
add('child not array', (() => { const m = mesh(TRI, null, { nodes: [{ children: 1, mesh: 0 }] }); return glb(m.json, m.bin); })());
add('depth', (() => { const nodes = Array.from({ length: 40 }, (_, i) => ({ children: i < 39 ? [i + 1] : [], ...(i === 39 ? { mesh: 0 } : {}) })); const m = mesh(TRI, null, { nodes }); return glb(m.json, m.bin); })());
add('depth ok with limit', (() => { const nodes = Array.from({ length: 40 }, (_, i) => ({ children: i < 39 ? [i + 1] : [], ...(i === 39 ? { mesh: 0 } : {}) })); const m = mesh(TRI, null, { nodes }); return glb(m.json, m.bin); })(), { depth: 50 });
add('node limit', build(TRI), { nodes: 0 });
add('tri limit', build(QUAD, [0, 1, 2, 0, 2, 3]), { tris: 1 });
add('vert limit', build(QUAD, [0, 1, 2]), { tris: 1 });
add('gpu instancing', build(TRI, null, { node: { extensions: { EXT_mesh_gpu_instancing: {} } } }));
add('other node extension', build(TRI, null, { node: { extensions: { X: {} } } }));
add('draco', build(TRI, null, { prim: { extensions: { KHR_draco_mesh_compression: {} } } }));
add('empty prim extensions', build(TRI, null, { prim: { extensions: {} } }));
add('ext required harmless', build(TRI, null, { top: { extensionsRequired: ['KHR_materials_unlit', 'KHR_texture_transform'] } }));
add('ext required other', build(TRI, null, { top: { extensionsRequired: ['KHR_mesh_quantization'] } }));
add('ext required notarray', build(TRI, null, { top: { extensionsRequired: 'x' } }));
add('sparse', build(TRI, null, { pacc: { sparse: {} } }));
add('normalized', build(TRI, null, { pacc: { normalized: true } }));
add('pos not vec3', build(TRI, null, { pacc: { type: 'VEC2' } }));
add('pos int', build(TRI, null, { pacc: { componentType: 5123 } }));
add('idx float', build(QUAD, [0, 1, 2], { iacc: { componentType: 5126 } }));
add('idx out of range', build(QUAD, [0, 1, 9]));
add('count zero', build(TRI, null, { pacc: { count: 0 } }));
add('count negative', build(TRI, null, { pacc: { count: -1 } }));
add('count too big', build(TRI, null, { pacc: { count: 99 } }));
add('no bufferView', build(TRI, null, { pacc: { bufferView: undefined } }));
add('accessor offset', build([9, 9, 9, ...TRI], null, { pacc: { byteOffset: 12, count: 3 } }));
add('accessor offset odd', build([9, 9, 9, ...TRI], null, { pacc: { byteOffset: 13, count: 3 } }));
add('stride 16', (() => { const pos = [0, 0, 0, 7, 1, 0, 0, 7, 0, 1, 0, 7]; return build(pos, null, { pbv: { byteStride: 16 }, pacc: { count: 3 } }); })());
add('stride small', build(TRI, null, { pbv: { byteStride: 8 } }));
add('stride odd', build(TRI, null, { pbv: { byteStride: 14 } }));
add('stride big', build(TRI, null, { pbv: { byteStride: 256 } }));
add('view past end', build(TRI, null, { pbv: { byteLength: 9999 } }));
add('view offset bad', build(TRI, null, { pbv: { byteOffset: -4 } }));
add('view length frac', build(TRI, null, { pbv: { byteLength: 36.5 } }));
add('buffer uri', build(TRI, null, { top: { buffers: [{ byteLength: 36, uri: 'x.bin' }] } }));
add('buffer uri null', build(TRI, null, { top: { buffers: [{ byteLength: 36, uri: null }] } }));
add('buffer shorter', build(TRI, null, { top: { buffers: [{ byteLength: 12 }] } }));
add('buffer index bad', build(TRI, null, { pbv: { buffer: 5 } }));
add('mode bad', build(TRI, null, { mode: 9 }));
add('mode float', build(TRI, null, { mode: 4.0 }));
add('no attributes', build(TRI, null, { prim: { attributes: 3 } }));
add('position missing', build(TRI, null, { prim: { attributes: {} } }));
add('node mesh bad', build(TRI, null, { node: { mesh: 4 } }));
add('node mesh null', build(TRI, null, { node: { mesh: null } }));
add('primitives not array', (() => { const m = mesh(TRI, null); m.json.meshes[0].primitives = 3; return glb(m.json, m.bin); })());
add('scene index bad', build(TRI, null, { top: { scene: 3 } }));
add('scene null', build(TRI, null, { top: { scene: null } }));
add('scene nodes missing', build(TRI, null, { top: { scenes: [{}] } }));
add('nan position', build([0, 0, 0, NaN, 0, 0, 0, 1, 0]));
add('inf position', build([0, 0, 0, 1e39, 0, 0, 0, 1, 0]));
add('big transform', build(TRI, null, { node: { scale: [1e38, 1e38, 1e38], translation: [1e38, 1e38, 1e38] } }));
add('no bin', glb({ asset: { version: '2.0' }, scene: 0, scenes: [{ nodes: [0] }], nodes: [{ mesh: 0 }], meshes: [{ primitives: [{ attributes: { POSITION: 0 } }] }], accessors: [{ bufferView: 0, componentType: 5126, count: 3, type: 'VEC3' }], bufferViews: [{ buffer: 0, byteLength: 36 }], buffers: [{ byteLength: 36 }] }, null));
add('empty scene', build(TRI, null, { roots: [] }));
// images
const png = (w, h) => { const b = Buffer.alloc(33); Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]).copy(b); b.writeUInt32BE(13, 8); b.write('IHDR', 12); b.writeUInt32BE(w, 16); b.writeUInt32BE(h, 20); return b; };
const jpg = (w, h, soi = true) => Buffer.from([0xff, 0xd8, 0xff, 0xe0, 0x00, 0x04, 0x00, 0x00, 0xff, 0xc4, 0x00, 0x04, 0x00, 0x00, 0xff, 0xc0, 0x00, 0x0b, 0x08, h >> 8, h & 255, w >> 8, w & 255, 0x01, 0x11, 0x00]);
function withImage(img, extra = {}) {
  const m = mesh(TRI, null);
  const at = m.bin.length;
  const bin = Buffer.concat([m.bin, img]);
  m.json.bufferViews.push({ buffer: 0, byteOffset: at, byteLength: img.length });
  m.json.buffers = [{ byteLength: bin.length }];
  m.json.images = [{ bufferView: 1, mimeType: 'image/png' }];
  Object.assign(m.json, extra);
  return glb(m.json, bin);
}
add('png ok', withImage(png(512, 256)));
add('png too wide', withImage(png(5000, 100)));
add('jpeg ok', withImage(jpg(300, 200)));
add('jpeg too tall', withImage(jpg(300, 9000)));
add('image unread', withImage(Buffer.from('not an image at all, plain bytes')));
add('image bytes limit', withImage(png(10, 10)), { imageBytes: 10 });
add('images limit', withImage(png(10, 10)), { images: 0 });
add('external image', (() => { const m = mesh(TRI, null); m.json.images = [{ uri: 'a.png' }]; return glb(m.json, m.bin); })());
add('image not object', (() => { const m = mesh(TRI, null); m.json.images = [5]; return glb(m.json, m.bin); })());
add('image no view', (() => { const m = mesh(TRI, null); m.json.images = [{}]; return glb(m.json, m.bin); })());
// containers
const good = build(TRI);
add('not bytes', null);
add('short', Buffer.alloc(10));
add('magic', glb({ asset: { version: '2.0' } }, null, { magic: 1 }));
add('version 1', build(TRI) && glb({ asset: { version: '2.0' } }, null, { version: 1 }));
add('total too big', glb({ asset: { version: '2.0' } }, null, { total: 99999 }));
add('total too small', glb({ asset: { version: '2.0' } }, null, { total: 8 }));
add('first chunk not json', glb({ asset: { version: '2.0' } }, null, { jtype: 0x004e4942 }));
add('json bad', glb('{not json', null));
add('json not utf8', (() => { const b = Buffer.from(good); b[20] = 0xff; return b; })());
add('json with bom', (() => { const j = '\uFEFF' + JSON.stringify(mesh(TRI, null).json); const m = mesh(TRI, null); return glb(j, m.bin); })());
add('asset missing', glb({}, null));
add('asset version 1', glb({ asset: { version: '1.0' } }, null));
add('asset version 2.1', (() => { const m = mesh(TRI, null); m.json.asset.version = '2.1'; return glb(m.json, m.bin); })());
add('json too big', build(TRI), { json: 10 });
add('file too big', build(TRI), { bytes: 50 });
add('chunk len over', (() => { const b = Buffer.from(good); b.writeUInt32LE(99999, 12); return b; })());
add('truncated', good.subarray(0, 60));
add('second bin ignored', (() => { const m = mesh(TRI, null); const base = glb(m.json, m.bin); const extra = Buffer.alloc(8 + 4); extra.writeUInt32LE(4, 0); extra.writeUInt32LE(0x004e4942, 4); const b = Buffer.concat([base, extra]); b.writeUInt32LE(b.length, 8); return b; })());
add('unknown chunk first of two', (() => { const m = mesh(TRI, null); const base = glb(m.json, m.bin); const extra = Buffer.alloc(12); extra.writeUInt32LE(4, 0); extra.writeUInt32LE(0x12345678, 4); const b = Buffer.concat([base, extra]); b.writeUInt32LE(b.length, 8); return b; })());
const out = [];
for (const c of cases) {
  let r;
  try {
    const bytes = c.bytes === null ? 'not bytes' : new Uint8Array(c.bytes);
    const v = G.readGlbModel(bytes, c.limits);
    r = { ok: { positions: Array.from(v.positions), indices: Array.from(v.indices), notes: v.notes } };
  } catch (e) { r = { err: e.message }; }
  out.push({ name: c.name, b64: c.bytes === null ? null : Buffer.from(c.bytes).toString('base64'), limits: c.limits ?? null, r });
}
const sizes = [['png', png(7, 9)], ['png short', png(7, 9).subarray(0, 23)], ['jpeg', jpg(640, 480)], ['jpeg 2', jpg(1, 65535)], ['small', Buffer.alloc(5)], ['junk', Buffer.alloc(40, 7)],
  ['jpeg no sof', Buffer.from([0xff, 0xd8, 0xff, 0xe0, 0x00, 0x04, 0, 0, 0xff, 0xd9, 0, 0, 0, 0, 0, 0])], ['jpeg ff fill', Buffer.from([0xff, 0xd8, 0xff, 0xff, 0xff, 0xc2, 0x00, 0x0b, 0x08, 0x01, 0x02, 0x03, 0x04, 0x01, 0x11, 0x00])],
  ['jpeg rst', Buffer.from([0xff, 0xd8, 0xff, 0xd0, 0xff, 0xc0, 0x00, 0x0b, 0x08, 0x00, 0x20, 0x00, 0x30, 0x01, 0x11, 0x00])], ['jpeg not ff', Buffer.from([0xff, 0xd8, 0x00, 0x01, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11])]];
const imageSizes = sizes.map(([n, b]) => ({ name: n, b64: Buffer.from(b).toString('base64'), r: G.imageSize(new Uint8Array(b)) }));
imageSizes.push({ name: 'not u8', b64: null, r: G.imageSize([1, 2, 3]) });
console.log(JSON.stringify({ cases: out, imageSizes, limits: G.GLB_LIMITS }));
