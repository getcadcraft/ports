// Node oracle for fixedbody.js and refimport.js (0.17.0).
//   node tests/fixedbody_oracle.mjs <partcraft-0.17.0>/app > tests/data/fixedbody_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const FB = await import(url('fixedbody.js')), RI = await import(url('refimport.js')), MI = await import(url('meshimport.js')), P = await import(url('part.js'));
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (ArrayBuffer.isView(v) ? Array.from(v) : v instanceof Map ? Object.fromEntries(v) : v instanceof Set ? [...v].sort() : typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const run = (fn) => { try { const v = fn(); return { ok: J(v === undefined ? null : v) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [];
const K = (op, args, fn, name) => cases.push({ op, name, args: J(args), out: run(() => fn(J(args))) });
const reg = (r) => { const x = structuredClone(r); x.results = new Map(Object.entries(x.results || {})); return x; };
// a box lo..hi as separate solid: faces 0..5 (-x,+x,-y,+y,-z,+z), two triangles each
function box(lo, hi, base = 0) {
  const [x0, y0, z0] = lo, [x1, y1, z1] = hi;
  const pos = [x0, y0, z0, x1, y0, z0, x1, y1, z0, x0, y1, z0, x0, y0, z1, x1, y0, z1, x1, y1, z1, x0, y1, z1];
  const q = (a, b, c, d) => [a, c, b, a, d, c];
  const idx = [...q(0, 3, 7, 4), ...q(1, 5, 6, 2), ...q(0, 4, 5, 1), ...q(3, 2, 6, 7), ...q(0, 1, 2, 3), ...q(4, 7, 6, 5)].map((i) => i + base);
  return { pos, idx };
}
function boxPart(opts = {}) {
  const { pos, idx } = box([0, 0, 0], [10, 20, 30]);
  const triFace = [0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5];
  const planes = [[-1, 0, 0, 0, 0, 0], [1, 0, 0, 10, 0, 0], [0, -1, 0, 0, 0, 0], [0, 1, 0, 0, 20, 0], [0, 0, -1, 0, 0, 0], [0, 0, 1, 0, 0, 30]];
  const faces = planes.map((p, i) => ({ type: 'plane', n: p.slice(0, 3), o: p.slice(3), name: 'f1.face' + i, ...(opts.faces?.[i] || {}) }));
  const mesh = { positions: pos, indices: idx, triFace, triFeature: new Array(12).fill(0), featIds: ['f1'], ...(opts.mesh || {}) };
  const part = { format: 'x', version: 1, seq: 2, rollback: null, resolution: opts.resolution, features: [{ id: 'f1', type: opts.type || 'box', name: 'Box', ...(opts.f1 || {}) }], ...(opts.part || {}) };
  return { part, regen: { mesh, faces, results: { f1: { status: 'ok' } }, ...(opts.regen || {}) } };
}
const bodyOf = (part, regen) => { const l = FB.listBodies(part, reg(regen)); if (!l.length) console.error("NO BODY", JSON.stringify(part.features)); return l[0] || { id: "f1", name: "none", tris: [0], volume: 0, bbox: { min: [0, 0, 0], max: [1, 1, 1] } }; };
// ---------------------------------------------------------------- exactSurfaceOf
const surfs = [
  null, {}, { type: 'plane', n: [0, 0, 2], o: [1, 2, 3] }, { type: 'plane', n: [0, 0, 0], o: [1, 2, 3] }, { type: 'plane', n: [0, 0, 1], at: [4, 5, 6] }, { type: 'plane', n: [0, 0, 1] },
  { type: 'cylinder', axis: { o: [0, 0, 0], d: [0, 0, 3] }, r: 2 }, { type: 'cylinder', surf: { type: 'cylinder', o: [1, 0, 0], d: [1, 0, 0], r: 4 } }, { type: 'cylinder', axis: { o: [0, 0, 0], d: [0, 0, 3] }, r: 0 }, { type: 'cylinder', axis: { d: [0, 0, 3] }, r: 1 },
  { type: 'cylinder', axis: { o: [0, 0, 0], d: [0, 0, 3] }, surf: { r: 7 } }, { type: 'thread', surf: { type: 'cone', o: [0, 0, 0], d: [0, 0, 1], k: 1 } },
  { type: 'cone', surf: { type: 'cone', o: [0, 0, 1], d: [0, 0, 2], k: 0.5 } }, { surf: { type: 'cone', o: [0, 0, 1], d: [0, 0, 0], k: 0.5 } }, { surf: { type: 'cone', o: [0, 0, 1], d: [0, 0, 1], k: 0 } },
  { surf: { type: 'sphere', c: [1, 2, 3], r: 4 } }, { surf: { type: 'sphere', o: [1, 2, 3], r: 4 } }, { surf: { type: 'sphere', c: [1, 2, 3], r: 0 } },
  { surf: { type: 'torus', c: [1, 2, 3], d: [0, 1, 0], R: 5, r: 1 } }, { surf: { type: 'torus', o: [1, 2, 3], d: [0, 1, 0], R: 5, r: 1 } }, { surf: { type: 'torus', c: [1, 2, 3], d: [0, 1, 0], R: 1, r: 1 } }, { surf: { type: 'bspline' } },
];
surfs.forEach((s, i) => K('exact', s, (x) => FB.exactSurfaceOf(x), 'exactSurfaceOf ' + i));
// ---------------------------------------------------------------- whatGoes
const goes = [
  { features: [] }, { features: [{ type: 'sheetbase' }, { type: 'member' }, { type: 'hole' }, { type: 'thread' }, { type: 'member2' }], rollback: null },
  { features: [{ type: 'box', suppressed: true }], rollback: null }, { features: [{ type: 'box' }, { type: 'box' }], rollback: 1 }, { features: [{ type: 'box' }], rollback: 1 }, { features: [{ type: 'box' }], rollback: 0 },
  { features: [{ type: 'box' }], rollback: null, params: { vars: [1] }, configs: [], rules: {}, drawing: { a: 1 }, studies: [1], laser: 0, checks: [], annotations: [1], mate: { a: 1 } },
  { features: [{ type: 'box' }], rollback: null, params: { links: {} , vars: [] }, paramGroups: [1], picParams: 'x', configs: [1], laser: 'a', connectors: [1], decals: {}, selSets: [1] },
  { features: [], rollback: null, savedViews: [1], sheetCheck: true, makeRules: [0], folders: 'a', expects: [1], askPins: [], mate: [] },
];
goes.forEach((p, i) => K('goes', p, (x) => FB.whatGoes(x), 'whatGoes ' + i));
// ---------------------------------------------------------------- captureBody / planDrop on synthetic builds
const caps = [];
caps.push(['plain box', boxPart()]);
caps.push(['box named', boxPart({ part: { bodyInfo: { f1: { name: 'Kept', note: 'n', material: { name: 'M', density: 1 } } }, material: { name: 'Steel', density: 7.8 }, resolution: 128 } })]);
caps.push(['cylinder face lying off', boxPart({ faces: [{ type: 'cylinder', axis: { o: [0, 0, 0], d: [0, 0, 1] }, r: 5 }] })]);
caps.push(['curved face, no plane', boxPart({ faces: [{ type: 'bspline', surf: { type: 'bspline' }, name: 'f1.s' }], mesh: { positions: [0, 0, 0, 10, 0, 0, 10, 20, 5, 0, 20, 7, 0, 0, 30, 10, 0, 30, 10, 20, 30, 0, 20, 30] } })]);
caps.push(['thread face', boxPart({ faces: [{ type: 'thread', name: 'f1.t' }, , , , , ,].slice(0, 1) })]);
caps.push(['import maker', boxPart({ type: 'import', faces: [{ type: 'thread' }] })]);
caps.push(['open mesh', boxPart({ mesh: { indices: box([0, 0, 0], [10, 20, 30]).idx.slice(0, 33), triFace: [0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5], triFeature: new Array(11).fill(0) } })]);
caps.push(['coloured', boxPart({ mesh: { triStyle: [0, 0, 1, 1, -1, -1, 0, 0, 1, 1, 0, 0], styles: [{ colour: '#ff0000', feature: 'f1' }, { colour: '#00ff00', feature: 'f1' }] } })]);
caps.push(['one colour', boxPart({ mesh: { triStyle: new Array(12).fill(1), styles: [{ colour: '#ff0000', feature: 'f1' }, { colour: '#00ff00', feature: 'f1' }] } })]);
caps.push(['sphere face', boxPart({ faces: [{ type: 'face', surf: { type: 'sphere', c: [5, 5, 5], r: 3 } }] })]);
caps.push(['welded', (() => { const b = boxPart(); const s = box([0, 0, 0], [10, 20, 30]); const pos = [], idx = []; for (let t = 0; t < 12; t++) for (let k = 0; k < 3; k++) { const v = s.idx[t * 3 + k]; pos.push(s.pos[v * 3], s.pos[v * 3 + 1], s.pos[v * 3 + 2]); idx.push(t * 3 + k); } b.regen.mesh.positions = pos; b.regen.mesh.indices = idx; return b; })()]);
for (const [nm, { part, regen }] of caps) {
  const whole = nm === 'welded' ? { id: 'f1', name: 'Box', tris: Array.from({ length: 12 }, (_, i) => i), volume: 6000, bbox: { min: [0, 0, 0], max: [10, 20, 30] } } : null;
  for (const free of [false, true]) K('capture', { part, regen, free, whole }, (x) => FB.captureBody(x.part, reg(x.regen), x.whole || bodyOf(x.part, x.regen), { free: x.free }), 'captureBody ' + nm + (free ? ' free' : ''));
  K('plan', { part, regen }, (x) => FB.planDrop(x.part, reg(x.regen)), 'planDrop ' + nm);
}
{
  const { part, regen } = boxPart({ part: { material: { name: 'Steel', density: 7.8 }, bodyInfo: { f1: { name: 'Kept', note: 'n' } }, params: { vars: [1] }, junk: 1, studies: [1], features: undefined } });
  part.features = [{ id: 'f1', type: 'box', name: 'Box' }, { id: 'f2', type: 'import', reference: true, mesh: {}, name: 'Ref' }];
  K('plan', { part, regen }, (x) => FB.planDrop(x.part, reg(x.regen)), 'planDrop with reference import');
  const cap = FB.captureBody(part, reg(regen), bodyOf(part, regen));
  K('add', { part: structuredClone(part), cap, file: 'a.step', alone: false }, (x) => { const f = FB.addFixedBody(x.part, x.cap, x.file, { alone: x.alone }); return [f, x.part]; }, 'addFixedBody');
  K('add', { part: { features: [], seq: 1, rollback: null }, cap, alone: true }, (x) => { const f = FB.addFixedBody(x.part, x.cap, undefined, { alone: x.alone }); return [f, x.part]; }, 'addFixedBody alone');
  K('add', { part: { features: [{ id: 'f1', name: cap.name }, { id: 'f9', name: cap.name + ' 2' }], seq: 2, rollback: null, material: { name: 'Steel', density: 7.8 } }, cap }, (x) => { const f = FB.addFixedBody(x.part, x.cap); return [f, x.part]; }, 'addFixedBody same name, same material');
  const capN = { ...cap, name: 'x'.repeat(80) };
  K('add', { part: { features: [{ id: 'f1', name: 'x'.repeat(56) }], seq: 2, rollback: null }, cap: capN, file: 'y'.repeat(300) }, (x) => { const f = FB.addFixedBody(x.part, x.cap, x.file); return [f, x.part]; }, 'addFixedBody long names');
  K('drop', { part, regen }, (x) => { const r = reg(x.regen); const plan = FB.planDrop(x.part, r); FB.applyDrop(x.part, plan); return [plan, x.part]; }, 'applyDrop');
  const p2 = structuredClone(part); p2.features[1].reference = false; p2.features[1].lk = 'k1'; p2.features[1].id = 'f2'; p2.bodyInfo.f2 = { name: 'L' };
  K('drop', { part: p2, regen }, (x) => { const r = reg(x.regen); const plan = FB.planDrop(x.part, r); FB.applyDrop(x.part, plan); return [plan, x.part]; }, 'applyDrop with a linked step');
}
K('plan', { part: { features: [{ id: 'f1', type: 'import', fixed: true }, { id: 'f2', type: 'import', reference: true }], rollback: null }, regen: { results: { f1: {} } } }, (x) => FB.planDrop(x.part, reg(x.regen)), 'planDrop already');
K('plan', { part: { features: [{ id: 'f1', type: 'box', name: 'B' }], rollback: null }, regen: { results: { f1: { status: 'error' } } } }, (x) => FB.planDrop(x.part, reg(x.regen)), 'planDrop failing');
K('plan', { part: { features: [{ id: 'f1', type: 'box', name: 'B' }], rollback: null }, regen: {} }, (x) => FB.planDrop(x.part, reg(x.regen)), 'planDrop no results');
K('plan', { part: { features: [{ id: 'f1', type: 'box', name: 'B' }], rollback: null }, regen: { results: {} } }, (x) => FB.planDrop(x.part, reg(x.regen)), 'planDrop no mesh');
K('plan', { part: { features: [{ id: 'f1', type: 'import', name: 'I', refSolids: [0] }], rollback: null }, regen: { results: {} } }, (x) => FB.planDrop(x.part, reg(x.regen)), 'planDrop refsolids');
// ---------------------------------------------------------------- refimport.js
const tet = (extra = {}) => MI.encodeMesh({ positions: [0, 0, 0, 10, 0, 0, 0, 10, 0, 0, 0, 10, 20, 20, 20, 30, 20, 20, 20, 30, 20, 20, 20, 30], indices: [0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3, 4, 6, 5, 4, 5, 7, 4, 7, 6, 5, 6, 7], ...extra });
const imp = (id, o = {}) => ({ id, type: 'import', name: 'Imp ' + id, file: id + '.stl', mesh: tet(), units: 'mm', up: 'y', op: 'add', ...o });
const rparts = [
  { features: [] }, { features: [imp('f1'), imp('f2', { reference: true }), imp('f3', { reference: true, suppressed: true }), imp('f4', { reference: true, units: 'in', up: 'z' })] },
  { features: [imp('f1', { reference: true, place: { r: [0, -1, 0, 1, 0, 0, 0, 0, 1], t: [1, 2, 3] } })] },
  { features: [imp('f1', { solids: [{ name: 'A', tris: 4, colour: '#f00' }, { name: '', tris: 4 }], refSolids: [1, 1, 0, 5, -1, 1.5] })] }, { features: [imp('f1', { solids: [{ tris: 4 }, { tris: 4 }], refSolids: [1], op: 'cut' })] },
  { features: [imp('f1', { solids: [{ tris: 4 }, { tris: 4 }], refSolids: [1], suppressed: true }), imp('f2', { solids: [{ tris: 4, name: 'x' }, { tris: 4 }], refSolids: [0, 1] })] },
  { features: [imp('f1', { reference: true, layer: 'cuF', layerCu: 0.035, layerMask: 0.02, layerBoard: 1.6, layerColor: '#b87333' }), imp('f2', { reference: true, layer: 'maskB', layerCu: 0.035, layerMask: 0.02, layerBoard: 1.6 }), imp('f3', { reference: true, layer: 'cuB', layerHidden: true, layerCu: 0.035, layerBoard: 1.6 }), imp('f4', { reference: true, layer: 'nope' })] },
  { features: [imp('f1', { reference: true, mesh: { nv: 3 } }), imp('f2', { reference: true, mesh: null })] }, { features: [null, 5, { type: 'box' }, imp('f1', { reference: true, name: '', file: '' })] }, null, {},
];
rparts.forEach((p, i) => K('ref', p, (x) => ({ uses: RI.usesReferenceImport(x), layers: RI.boardLayers(x).map((f) => f.id), ids: RI.importReferenceIds(x), carved: RI.carvedIds(x), bodies: RI.referenceImports(x || {}) .map((b) => ({ ...b, positions: Array.from(b.positions), indices: Array.from(b.indices) })) }), 'referenceImports ' + i));
for (const f of [null, undefined, { id: 'z' }, imp('f1'), imp('f1', { reference: true }), imp('f1', { reference: true, layer: 'maskFcu' }), imp('f1', { reference: true, suppressed: true }), imp('f1', { solids: [{}, {}], refSolids: [0] }), imp('f1', { solids: [{}], refSolids: [0, 0, 3], op: undefined })]) K('feat', f, (x) => [!!RI.isBoardLayer(x), !!RI.isReferenceImport(x), x ? RI.carvedSolids(x) : (() => { try { return RI.carvedSolids(x); } catch (e) { return String(e); } })(), x ? RI.solidId(x, 0) : null, x ? RI.solidId(x, 2) : null], 'feature predicates');
const addm = [[null, []], [null, ['f1']], [{ positions: [0, 0, 0, 1, 0, 0, 0, 1, 0], indices: [0, 1, 2], triFace: [3], triFeature: [0], featIds: ['f0'], edgeSegs: [1], segEdge: [1], cornerNormals: [1], triStyle: [1], styles: [1], extra: 'kept' }, ['f1']], [{ positions: [0, 0, 0, 1, 0, 0, 0, 1, 0], indices: [0, 1, 2] }, ['f1', 'f1']], [{ positions: [], indices: [] }, []]];
addm.forEach(([mesh, ids], i) => K('addmesh', { mesh, ids, part: { features: ids.map((id, k) => imp(id + (k ? 'b' : ''), { reference: true })) } }, (x) => RI.addReferenceMeshes(x.mesh, RI.referenceImports(x.part)), 'addReferenceMeshes ' + i));
console.log(JSON.stringify({ cases }));
