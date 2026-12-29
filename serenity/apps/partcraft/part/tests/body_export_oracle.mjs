// Node oracle for the bodies of a built part (0.17.0): bodies.js (exportBodies, exportRegen, exportMesh, referenceMesh, bodyMesh, paintRemoved,
// meshWhere through them), refimport.js addReferenceMeshes, body-shells.js (listBodies), body-material.js (bodyRows, materialOfBody, weighPart,
// weightMaterial, ownMaterial) and drawing-body-list.js (bodyGroups, bodyCount, bodyListRows, bodyNumbers, bodyPointFor, bodyHit, bodyPointInView).
// The rebuilds are made by hand (boxes as closed meshes, in Float32Array as the kernel gives them); no import is a reference body,
// because referenceImports needs meshimport.js, import-place.js and kicad-layers.js (not ported): `apart` is [] in every case.
//   for s in 0 1 2 3 4 5 6 7 8 9; do node tests/body_export_oracle.mjs /path/to/partcraft-0.17.0/app $s > tests/data/body_export_${s}_oracle.json; done   (case n goes to file n % 10)
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const B = await import(url('bodies.js'));
const BS = await import(url('body-shells.js'));
const BM = await import(url('body-material.js'));
const BL = await import(url('drawing-body-list.js'));
const RI = await import(url('refimport.js'));

const plain = (x) => JSON.parse(JSON.stringify(x, (k, v) => {
  if (ArrayBuffer.isView(v)) return Array.from(v);
  if (v instanceof Map) return Object.fromEntries(v);
  if (v instanceof Set) return [...v];
  if (typeof v === 'number' && !Number.isFinite(v)) return null;
  return v;
}));
// ---- boxes as closed meshes
const FACES = [[[0, 4, 6], [0, 6, 2]], [[1, 3, 7], [1, 7, 5]], [[0, 1, 5], [0, 5, 4]], [[2, 6, 7], [2, 7, 3]], [[0, 2, 3], [0, 3, 1]], [[4, 5, 7], [4, 7, 6]]];
const build = (boxes, { styles = null } = {}) => {
  const pos = [], idx = [], triFace = [], triFeature = [], triStyle = [], faceBody = [];
  for (const b of boxes) {
    const base = pos.length / 3;
    for (let i = 0; i < 8; i++) pos.push(i & 1 ? b.hi[0] : b.lo[0], i & 2 ? b.hi[1] : b.lo[1], i & 4 ? b.hi[2] : b.lo[2]);
    FACES.forEach((tris, f) => {
      faceBody.push(b.body);
      for (const t of tris) {
        const tr = b.flip ? [t[0], t[2], t[1]] : t;
        idx.push(base + tr[0], base + tr[1], base + tr[2]);
        triFace.push(faceBody.length - 1); triFeature.push(b.feat ?? 0); triStyle.push(b.style ?? -1);
      }
    });
  }
  return { mesh: { positions: Float32Array.from(pos), indices: Uint32Array.from(idx), triFace: Int32Array.from(triFace), triFeature: Int32Array.from(triFeature), featIds: ['f1', 'f2', 'f3', 'f4'], edgeSegs: new Float32Array([1, 2]), segEdge: new Int32Array([0]), ...(styles ? { triStyle: Int32Array.from(triStyle), styles } : {}) }, faceBody };
};
const A = { lo: [0, 0, 0], hi: [10, 10, 10] }, Bx = { lo: [20, 0, 0], hi: [30, 20, 10] }, C = { lo: [0, 30, 0], hi: [5, 40, 5] }, D = { lo: [50, 0, 0], hi: [70, 20, 20] }, Dvoid = { lo: [55, 5, 5], hi: [60, 10, 10] };
const vol = (b) => (b.hi[0] - b.lo[0]) * (b.hi[1] - b.lo[1]) * (b.hi[2] - b.lo[2]);
const bodyInfo = (id, b) => ({ id, volume: vol(b), bbox: { min: [...b.lo], max: [...b.hi] } });
const resultsOf = (o) => new Map(Object.entries(o));
// A mesh kernel's rebuild: one mesh, its shells are the bodies (no faceBody)
const meshKernel = (variant) => {
  const boxes = [{ ...A, feat: 0 }, { ...Bx, feat: 1 }, { ...C, feat: 2 }, { ...D, feat: 0 }, { ...Dvoid, flip: true, feat: 0 }];
  if (variant === 'join') boxes[2] = { ...C, feat: 1 };
  const styled = variant === 'styled' ? [{ feature: 'f3', body: 0 }, { feature: 'f3', body: 1 }, { feature: 'f9' }] : null;
  if (styled) { boxes[0].style = 0; boxes[1].style = 1; boxes[2].style = 2; }
  const { mesh } = build(boxes.map((b) => ({ ...b, body: 'x' })), { styles: styled });
  return { mesh, bodies: variant === 'import' ? [{ id: 'f3', volume: 1000 }, { id: 'f3:2', volume: 3000 }] : [], results: resultsOf({}), stats: { volume: vol(A) + vol(Bx) + vol(C) + vol(D) - vol(Dvoid), bbox: { min: [0, 0, 0], max: [70, 40, 20] } } };
};
// An exact rebuild: faceBody names the body of each face
const exact = (variant) => {
  const bs = [{ ...A, body: 'f1' }, { ...Bx, body: 'f2' }, { ...C, body: 'f2:2' }, { ...D, body: 'f4' }];
  const { mesh, faceBody } = build(bs, { styles: variant === 'styled' ? [] : null });
  const bodies = [bodyInfo('f1', A), bodyInfo('f2', Bx), bodyInfo('f2:2', C), bodyInfo('f4', D)];
  if (variant === 'copies') { bodies.push({ id: 'f1@f5#1', volume: 5 }); }
  return { mesh, faceBody, faces: faceBody.map((b, i) => ({ name: `${b.split(/[:@]/)[0]}.face${i}` })), bodies, results: resultsOf({ f1: { status: 'ok', bodies: ['f1'] }, f2: { status: 'ok', bodies: ['f1', 'f2', 'f2:2'] }, f4: { status: 'ok', bodies: ['f1', 'f2', 'f2:2', 'f4'] } }), stats: { volume: vol(A) + vol(Bx) + vol(C) + vol(D), bbox: { min: [0, 0, 0], max: [70, 40, 20] }, area: 1 } };
};
const feats = () => [{ id: 'f1', type: 'extrude', name: 'Base', op: 'add' }, { id: 'f2', type: 'extrude', name: 'Boss', op: 'new' }, { id: 'f3', type: 'import', file: 'a.step', solids: [{ tris: 12, name: 'S1' }, { tris: 12, name: 'S2' }], mesh: { v: 1, i: 1 }, op: 'add' }, { id: 'f4', type: 'extrude', op: 'new' }, { id: 'f5', type: 'extrude', op: 'cut', keepRemoved: true }, { id: 'f6', type: 'extrude', op: 'cut', keepRemoved: true }];
const partOf = (o = {}) => ({ name: 'P', features: feats(), ...o });
const steel = { name: 'Steel', density: 7.85 }, alu = { name: 'Aluminium', density: 2.7 }, bad = { name: 'Odd', density: 0 };
const parts = {
  plain: partOf(),
  material: partOf({ material: steel }),
  own: partOf({ material: steel, bodyInfo: { f2: { material: alu }, f1: { name: 'Plate' } } }),
  ownBad: partOf({ material: steel, bodyInfo: { f2: { material: bad } , 'f1@f5#1': {} } }),
  noMaterial: partOf({ bodyInfo: { f2: { material: alu } } }),
  ref: partOf({ bodyInfo: { f2: { ref: true } } }),
  refJoin: partOf({ bodyInfo: { 'f2:2': { ref: true }, f4: { ref: true } }, features: [...feats(), { id: 'f7', type: 'combine', op: 'join', target: 'f2', tools: ['f2:2'] }] }),
  hidden: partOf({ exportVisibleOnly: true, bodyInfo: { f1: { hidden: true }, f2: { hidden: true } } }),
  hiddenOff: partOf({ bodyInfo: { f1: { hidden: true } } }),
  view: partOf({ exportSavedView: 'v1', savedViews: [{ id: 'v1', hide: { bodies: ['f2:2', 'f4'] } }, { id: 'v2', hide: { bodies: ['f1'] } }], exportVisibleOnly: true, bodyInfo: { f1: { hidden: true } } }),
  kept: partOf({ bodyInfo: { f5: { name: 'cut piece' } } }),
  named: partOf({ bodyInfo: { f1: { name: 'Same' }, f2: { name: 'Same' }, f4: { name: 'Other' } } }),
  mixed: partOf({ material: steel, bodyInfo: { f1: { name: 'Pl' }, f2: { material: steel } } }),
};
const cases = [];
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : plain(v) }; } catch (e) { return { err: String(e.message) }; } };
const regens = {};
const mkRegen = { mk0: () => meshKernel('plain'), mk1: () => meshKernel('join'), mk2: () => meshKernel('styled'), mk3: () => meshKernel('import'), ex0: () => exact('plain'), ex1: () => exact('copies'), ex2: () => exact('styled') };
for (const [k, f] of Object.entries(mkRegen)) regens[k] = plain(f());
const C1 = (op, part, regen, args, fn) => cases.push({ op, part, regen, args: plain(args || {}), out: run(fn) });
const P = (n) => structuredClone(parts[n]);
const dirs = [[0, 0, 1], [0, 0, -1], [1, 0, 0], [0, 1, 0], [0.3, 0.4, 0.5]];
for (const [pn] of Object.entries(parts)) for (const rn of Object.keys(mkRegen)) {
  const part = () => P(pn), regen = () => mkRegen[rn]();
  C1('listBodies', pn, rn, {}, () => BS.listBodies(part(), regen()));
  C1('bodyRows', pn, rn, {}, () => BM.bodyRows(part(), regen()).map(({ mesh, ...r }) => ({ ...r, meshTris: (mesh()?.indices?.length ?? null), meshPos: mesh()?.positions?.length ?? null })));
  const ids = ['f1', 'f2', 'f2:2', 'f4', 'f3', 'f1@f5#1', 'x'];
  C1('materialOfBody', pn, rn, { ids }, () => ids.map((id) => BM.materialOfBody(part(), regen(), id)));
  C1('weighPart', pn, rn, {}, () => BM.weighPart(part(), regen()));
  C1('weighPart', pn, rn, { other: bad }, () => BM.weighPart(part(), regen(), bad));
  C1('weighPart', pn, rn, { other: null }, () => BM.weighPart(part(), regen(), null));
  C1('weightMaterial', pn, rn, {}, () => BM.weightMaterial(part(), regen()));
  for (const opts of [{}, { includeReference: true }, { hidden: false }, { hidden: false, includeReference: true }, { savedView: 'v2' }, { savedView: null }, { savedView: 'zz' }, { only: ['f1', 'f4'] }, { only: [] }, { only: ['f9'] }, { only: ['f1'], includeReference: true }]) {
    C1('exportBodies', pn, rn, { opts }, () => B.exportBodies(part(), regen(), opts));
    C1('exportMesh', pn, rn, { opts }, () => B.exportMesh(part(), regen(), opts));
    if (pn === 'view' || pn === 'hidden' || pn === 'ref' || rn === 'ex0') C1('exportRegen', pn, rn, { opts }, () => B.exportRegen(part(), regen(), opts));
  }
  C1('referenceMesh', pn, rn, {}, () => B.referenceMesh(part(), regen()));
  C1('referenceIds', pn, rn, {}, () => B.referenceIds(part(), regen()));
  C1('bodyGroups', pn, rn, {}, () => BL.bodyGroups(part(), regen()));
  C1('bodyCount', pn, rn, {}, () => BL.bodyCount(part(), regen()));
  C1('bodyListRows', pn, rn, {}, () => BL.bodyListRows(part(), regen()));
  C1('bodyNumbers', pn, rn, {}, () => [...BL.bodyNumbers(part(), regen())]);
  for (const id of ['f1', 'f2', 'f2:2', 'f4', 'f3', 'x']) {
    C1('bodyPointFor', pn, rn, { id }, () => BL.bodyPointFor(part(), regen(), id));
    C1('bodyMesh', pn, rn, { id }, () => B.bodyMesh(regen(), id));
  }
  if (pn === 'plain' || pn === 'hidden' || pn === 'ref') {
    for (const [o, d] of [[[5, 5, 50], [0, 0, -1]], [[5, -50, 5], [0, 1, 0]], [[25, 10, 50], [0, 0, -1]], [[-5, 5, 5], [1, 0, 0]], [[5, 5, 5], [0, 0, 1]], [[100, 100, 100], [0, 0, 1]], [[57, 7, 50], [0, 0, -1]], [[2, 35, 50], [0, 0, -1]]]) {
      C1('bodyHit', pn, rn, { o, d }, () => BL.bodyHit(part(), regen(), o, d));
      C1('bodyHit', pn, rn, { o, d, only: 'f2' }, () => BL.bodyHit(part(), regen(), o, d, 'f2'));
    }
    for (const basis of [{ right: [1, 0, 0], up: [0, 1, 0], dir: [0, 0, 1] }, { right: [1, 0, 0], up: [0, 0, 1], dir: [0, -1, 0] }, { right: [0, 0, -1], up: [0, 1, 0], dir: [1, 0, 0] }]) for (const id of ['f1', 'f2', 'f2:2', 'f4', 'x']) C1('bodyPointInView', pn, rn, { id, basis }, () => BL.bodyPointInView(part(), regen(), id, basis));
  }
}
// paintRemoved: only an exact rebuild, only with kept cuts (the rebuild it was given is in the case, it is changed in place)
for (const pn of ['kept', 'plain']) for (const rn of ['ex0', 'ex1', 'ex2', 'mk0']) {
  const r = mkRegen[rn]();
  if (rn.startsWith('ex')) { r.bodies = r.bodies.map((b) => (b.id === 'f2:2' ? { ...b, id: 'f5' } : b)); r.faceBody = r.faceBody.map((b) => (b === 'f2:2' ? 'f5' : b)); r.bodies.push({ id: 'f6:2@f1#1', volume: 1 }); r.faceBody[0] = 'f6:2@f1#1'; if (rn === 'ex2') r.mesh.triStyle = new Int32Array(r.mesh.indices.length / 3).fill(-1); }
  C1('paintRemoved', pn, 'given', { regen: plain(r) }, () => B.paintRemoved(P(pn), r));
}
// the same where nothing is kept
{ const part = P('plain'); part.features = part.features.map((f) => ({ ...f, keepRemoved: undefined })); const r = mkRegen.ex0(); C1('paintRemoved', 'plain', 'given', { regen: plain(r), nokeep: true }, () => B.paintRemoved(part, r)); }
// addReferenceMeshes (refimport.js)
const refBody = (n, off) => ({ id: 'r' + n, positions: Float32Array.from([off, 0, 0, off + 1, 0, 0, off, 1, 0, off, 0, 1]), indices: Uint32Array.from([0, 1, 2, 0, 2, 3]), volume: 1 / 6, bbox: { min: [off, 0, 0], max: [off + 1, 1, 1] } });
for (const rn of ['mk0', 'ex0', 'ex1']) {
  C1('addReferenceMeshes', 'plain', rn, { n: 2 }, () => RI.addReferenceMeshes(mkRegen[rn]().mesh, [refBody(1, 100), refBody(2, 200)]));
  C1('addReferenceMeshes', 'plain', rn, { n: 0 }, () => RI.addReferenceMeshes(mkRegen[rn]().mesh, []));
}
C1('addReferenceMeshes', 'plain', 'none', { n: 1, nomesh: true }, () => RI.addReferenceMeshes(null, [refBody(1, 100)]));
C1('addReferenceMeshes', 'plain', 'none', { n: 0, nomesh: true }, () => RI.addReferenceMeshes(null, []));
const shard = Number(process.argv[3] || 0), n = 10;
console.error(`cases: ${cases.length}`);
console.log(JSON.stringify({ parts, regens, refs: { r1: plain(refBody(1, 100)), r2: plain(refBody(2, 200)) }, cases: cases.filter((_, i) => i % n === shard) }));
