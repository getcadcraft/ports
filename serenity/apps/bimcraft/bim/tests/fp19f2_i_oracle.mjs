// The Node oracle for roofElements, runBox and splitForExplode of explode.js (BimCraft 0.17.0).
//   node tests/fp19f2_i_oracle.mjs <out-file> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const EX = await import(pathToFileURL(path.join(APP, 'explode.js')).href);
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const cases = [];
const add = (fn, args, f) => { let out; try { out = clean(f(...JSON.parse(JSON.stringify(args)))); } catch (e) { out = { $throws: true }; } cases.push({ fn, args, out }); };
// ---- batches: a plain description {positions, normals, indices, triIds, elems:{ids,t0,tn,v0,vn}, space, part, storey, color} -> typed arrays
const toB = (d) => { const b = { ...d }; b.positions = Float32Array.from(d.positions); b.normals = Float32Array.from(d.normals); b.indices = Uint32Array.from(d.indices); b.triIds = Uint32Array.from(d.triIds); if (d.elems) b.elems = Object.fromEntries(Object.entries(d.elems).map(([k, v]) => [k, Uint32Array.from(v)])); else delete b.elems; if (d.inst) b.inst = d.inst; return b; };
const fromB = (b) => { const o = { ...b }; for (const k of ['positions', 'normals', 'indices', 'triIds']) o[k] = Array.from(b[k]); if (b.elems) o.elems = Object.fromEntries(Object.entries(b.elems).map(([k, v]) => [k, Array.from(v)])); return o; };
// a batch of boxes: each [id, x0, y0, z0, x1, y1, z1]
const mkBatch = (boxes, extra = {}) => {
  const positions = [], normals = [], indices = [], triIds = [], ids = [], t0 = [], tn = [], v0 = [], vn = [];
  for (const [id, x0, y0, z0, x1, y1, z1] of boxes) {
    const v = positions.length / 3, t = indices.length / 3;
    const c = [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]];
    for (const p of c) { positions.push(...p); normals.push(0, 1, 0); }
    const f = [[0, 1, 2], [0, 2, 3], [4, 6, 5], [4, 7, 6], [0, 4, 5], [0, 5, 1], [1, 5, 6], [1, 6, 2], [2, 6, 7], [2, 7, 3], [3, 7, 4], [3, 4, 0]];
    for (const tri of f) { indices.push(...tri.map((i) => i + v)); triIds.push(id); }
    ids.push(id); t0.push(t); tn.push(12); v0.push(v); vn.push(8);
  }
  return { positions, normals, indices, triIds, elems: { ids, t0, tn, v0, vn }, ...extra };
};
// a house 10 x 3 x 8 (x, y up, z); keys 1..; walls 0.3 thick on the four sides, an inner wall, a door and a window in them, slab, roof
const H = {
  wallXm: [11, 0, 0, 0, 0.3, 3, 8], wallXp: [12, 9.7, 0, 0, 10, 3, 8], wallZm: [13, 0, 0, 0, 10, 3, 0.3], wallZp: [14, 0, 0, 7.7, 10, 3, 8], inner: [15, 5, 0, 0.5, 5.2, 3, 7.5],
  door: [16, 0, 0, 3, 0.2, 2.1, 4], win: [17, 4, 1, 7.8, 6, 2, 8], slab: [18, 0, -0.3, 0, 10, 0, 8], roof: [19, -0.5, 3, -0.5, 10.5, 4, 8.5], thick: [20, 2, 0, 2, 3, 3, 4], tiny: [21, 0.1, 0, 0.1, 0.1, 0, 0.1],
};
const CLS = { 11: 'IfcWall', 12: 'IfcWallStandardCase', 13: 'IfcCurtainWall', 14: 'IfcWall', 15: 'IfcWall', 16: 'IfcDoor', 17: 'IfcWindow', 18: 'IfcSlab', 19: 'IfcSlab', 20: 'IfcWall', 21: 'IfcWindow' };
const all = (keys) => keys.map((k) => H[k]);
const shift = (rows, d) => rows.map(([id, ...r]) => [id + d, ...r]);
const SCEN = [];
SCEN.push({ name: 'house', batches: [mkBatch(all(['wallXm', 'wallXp', 'wallZm', 'wallZp', 'inner', 'door', 'win', 'slab', 'roof']), { storey: 'a', color: '#fff' })], roof: [19] });
SCEN.push({ name: 'by class', batches: [mkBatch(all(['wallXm', 'wallXp', 'wallZm', 'wallZp']), { storey: 'a' }), mkBatch(all(['inner', 'door', 'win']), { storey: 'a' }), mkBatch(all(['slab']), { storey: 'a' }), mkBatch(all(['roof']), { storey: 'b' })], roof: [19] });
SCEN.push({ name: 'no roof ids', batches: [mkBatch(all(['wallXm', 'wallXp', 'wallZm', 'wallZp', 'inner', 'door', 'win', 'slab', 'roof']))], roof: null });
SCEN.push({ name: 'space and plain', batches: [mkBatch(all(['wallXm', 'wallXp']), { space: true }), { positions: [0, 0, 0], normals: [0, 1, 0], indices: [], triIds: [], storey: 'z' }, mkBatch(all(['wallZm', 'wallZp', 'door'])), mkBatch(all(['slab']), { part: 'old' })], roof: [] });
SCEN.push({ name: 'no walls', batches: [mkBatch(all(['door', 'win', 'slab', 'roof']))], roof: [19] });
SCEN.push({ name: 'thick', batches: [mkBatch(all(['thick', 'wallXm', 'wallXp', 'wallZm', 'wallZp', 'tiny']))], roof: [] });
SCEN.push({ name: 'only roof', batches: [mkBatch(all(['roof']), { part: 'x' })], roof: [19] });
SCEN.push({ name: 'only inner', batches: [mkBatch(all(['inner', 'slab']))], roof: [] });
SCEN.push({ name: 'empty', batches: [], roof: [] });
SCEN.push({ name: 'empty runs', batches: [{ positions: [], normals: [], indices: [], triIds: [], elems: { ids: [11, 12], t0: [0, 0], tn: [0, 0], v0: [0, 0], vn: [0, 0] } }], roof: [] });
SCEN.push({ name: 'bad runs', batches: [{ ...mkBatch(all(['wallXm', 'door'])), elems: { ids: [11, 16, 19], t0: [0, 12, 30], tn: [12, 12, 12], v0: [0, 8, 40], vn: [8, 8, 8] } }], roof: [19] });
for (const sc of SCEN) for (const keyBase of [0, 1000]) {
  const batches = sc.batches.map((b) => (keyBase ? { ...b, elems: b.elems && { ...b.elems, ids: b.elems.ids.map((i) => i + keyBase) } } : b));
  const classOf = Object.entries(CLS).map(([k, v]) => [Number(k), v]);
  add('splitForExplode', [batches, classOf, keyBase, sc.roof], (bs, co, kb, rf) => EX.splitForExplode(bs.map(toB), new Map(co), kb, rf ? new Set(rf) : null).map(fromB));
  add('splitCount', [batches, classOf, keyBase, sc.roof], (bs, co, kb, rf) => EX.splitForExplode(bs.map(toB), new Map(co), kb, rf ? new Set(rf) : null).length);
}
// a mixed-label cut with several walls in one batch and a stray class
add('splitForExplode', [[mkBatch(shift(all(['wallXm', 'wallXp', 'wallZm', 'door']), 0))], [[11, 'IfcWall'], [12, 'IfcWall'], [13, 'IfcWall'], [16, 'IfcDoor']], 0, null], (bs, co, kb, rf) => EX.splitForExplode(bs.map(toB), new Map(co), kb, rf ? new Set(rf) : null).map(fromB));
// an instanced batch throws or is handled by the JS; the port refuses it
for (const sc of SCEN.slice(0, 2)) for (const i of [0]) add('runBox', [sc.batches[0], i], (b, k) => EX.runBox(toB(b), k));
for (const i of [0, 1, 2, 8, 9]) add('runBox', [SCEN[0].batches[0], i], (b, k) => EX.runBox(toB(b), k));
add('runBox', [SCEN[9].batches[0], 0], (b, k) => EX.runBox(toB(b), k));
add('runBox', [SCEN[10].batches[0], 2], (b, k) => EX.runBox(toB(b), k));
// roofElements over a mock model
const WebIFC = { IFCROOF: 1, IFCSLAB: 2, IFCSLABSTANDARDCASE: 3, IFCSLABELEMENTEDCASE: 4, IFCRELAGGREGATES: 5, IFCRELVOIDSELEMENT: 6, IFCRELFILLSELEMENT: 7 };
const mkApi = (m) => { const lines = new Map(); const byType = new Map(); const put = (t, id, o) => { lines.set(id, o); if (!byType.has(t)) byType.set(t, []); byType.get(t).push(id); };
  m.roofs.forEach((id) => put(1, id, { type: 1 }));
  m.slabs.forEach(([id, p, t]) => put(t ?? 2, id, p === undefined ? {} : { PredefinedType: p === null ? null : (p.startsWith('v:') ? { value: p.slice(2) } : p) }));
  m.aggs.forEach(([id, whole, parts]) => put(5, id, { RelatingObject: { value: whole }, RelatedObjects: parts.map((p) => ({ value: p })) }));
  m.voids.forEach(([id, e, o]) => put(6, id, { RelatingBuildingElement: { value: e }, RelatedOpeningElement: { value: o } }));
  m.fills.forEach(([id, o, e]) => put(7, id, { RelatingOpeningElement: { value: o }, RelatedBuildingElement: { value: e } }));
  return { GetLineIDsWithType: (mid, t) => { const a = byType.get(t) || []; return { size: () => a.length, get: (i) => a[i] }; }, GetLine: (mid, id) => lines.get(id) }; };
const MODELS = [
  { roofs: [100], slabs: [], aggs: [], voids: [], fills: [] },
  { roofs: [], slabs: [[200, 'v:.ROOF.'], [201, 'v:.FLOOR.'], [202, '.ROOF.', 3], [203, 'ROOF', 4], [204, undefined], [205, null], [206, 'v:.ROOF.', 2]], aggs: [], voids: [], fills: [] },
  { roofs: [100], slabs: [], aggs: [[300, 100, [101, 102]], [301, 101, [103]], [302, 999, [104]], [303, 100, [105]]], voids: [], fills: [] },
  { roofs: [100], slabs: [[200, 'v:.ROOF.']], aggs: [[300, 100, [101]]], voids: [[400, 101, 500], [401, 77, 501], [402, 200, 502]], fills: [[600, 500, 700], [601, 501, 701], [602, 502, 702], [603, 503, 703]] },
  { roofs: [], slabs: [], aggs: [[300, 1, [2]]], voids: [[400, 1, 5]], fills: [[600, 5, 7]] },
  { roofs: [100, 100], slabs: [], aggs: [[300, 100, [100, 101]], [301, 101, [100]]], voids: [], fills: [] },
];
for (const m of MODELS) add('roofElements', [m], (mm) => [...EX.roofElements(mkApi(mm), WebIFC, 0)].sort((a, b) => a - b));
// readTrades over a small fixture model: lines, type names and the lists of relations of an IFC file (see the mock api below)
const RT = await import(pathToFileURL(path.join(APP, 'explode-trade.js')).href);
const REL = ['IFCRELASSIGNSTOGROUP', 'IFCRELDEFINESBYTYPE', 'IFCRELDEFINESBYPROPERTIES', 'IFCRELAGGREGATES', 'IFCRELCONNECTSPORTTOELEMENT', 'IFCRELNESTS', 'IFCRELCONNECTSPORTS'];
const h = (v) => ({ value: v });
const mkModel = (o) => ({ lines: o.lines, types: o.types, byType: o.byType, noClass: o.noClass || [] });
const tradeApi = (m) => ({ GetLineIDsWithType: (mid, t) => { const a = m.byType[t] || []; return { size: () => a.length, get: (i) => a[i] }; }, GetLine: (mid, id) => m.lines[id], GetLineType: (mid, id) => id, GetNameFromTypeCode: (id) => m.types[id] });
const tradeWeb = (m) => Object.fromEntries(REL.filter((k) => !m.noClass.includes(k)).map((k) => [k, k]));
const FIX = mkModel({
  types: { 1: 'IFCWALL', 2: 'IFCSLAB', 3: 'IFCSLAB', 4: 'IFCSLAB', 5: 'IFCSPACE', 6: 'IFCDUCTSEGMENT', 61: 'IFCDISTRIBUTIONPORT', 7: 'IFCDUCTFITTING', 71: 'IFCDISTRIBUTIONPORT', 8: 'IFCPIPESEGMENT', 81: 'IFCDISTRIBUTIONPORT', 9: 'IFCVALVE', 91: 'IFCDISTRIBUTIONPORT', 10: 'IFCLIGHTFIXTURE', 11: 'IFCELECTRICALCIRCUIT', 12: 'IFCCABLESEGMENT', 13: 'IFCFLOWTERMINAL', 130: 'IFCSANITARYTERMINALTYPE', 14: 'IFCELEMENTASSEMBLY', 15: 'IFCMEMBER', 16: 'IFCPLATE', 17: 'IFCFASTENER', 18: 'IFCCURTAINWALL', 19: 'IFCPLATE', 20: 'IFCFLOWFITTING', 201: 'IFCDISTRIBUTIONPORT', 21: 'IFCBUILDINGELEMENTPROXY', 22: 'IFCDISTRIBUTIONSYSTEM', 23: 'IFCGROUP', 24: 'IFCBEAM', 25: 'IFCSLAB', 26: 'IFCSANITARYTERMINAL', 27: 'IFCFLOWSEGMENT', 271: 'IFCDISTRIBUTIONPORT', 28: 'IFCFLOWTERMINAL', 281: 'IFCDISTRIBUTIONPORT', 29: 'IFCDISTRIBUTIONSYSTEM', 30: 'IFCFLOWTERMINALTYPE', 31: 'IFCAIRTERMINALTYPE', 32: 'IFCSYSTEM' },
  lines: {
    2: { PredefinedType: { value: '.ROOF.' } }, 3: { PredefinedType: { value: '.FLOOR.' } }, 4: { PredefinedType: '.BASESLAB.' }, 25: { PredefinedType: null },
    40: { RelatedObjects: [h(3)], RelatingPropertyDefinition: h(41) }, 41: { HasProperties: [h(42), h(43)] }, 42: { Name: { value: 'Other' }, NominalValue: { value: true } }, 43: { Name: { value: 'LoadBearing' }, NominalValue: { value: '.T.' } },
    44: { RelatedObjects: [h(25), h(1)], RelatingPropertyDefinition: h(45) }, 45: { HasProperties: [h(46)] }, 46: { Name: 'LoadBearing', NominalValue: { value: 'F' } },
    50: { RelatingGroup: h(22), RelatedObjects: [h(8), h(5)] }, 22: { PredefinedType: { value: '.USERDEFINED.' }, ObjectType: { value: 'Domestic cold water' }, Name: { value: 'S1' } },
    51: { RelatingGroup: h(23), RelatedObjects: [h(1)] }, 23: { Name: { value: 'ventilation' } },
    52: { RelatingGroup: h(11), RelatedObjects: [h(12), h(10)] }, 11: { Name: { value: 'C1' } },
    53: { RelatingGroup: h(29), RelatedObjects: [h(28)] }, 29: { PredefinedType: { value: '.NOTDEFINED.' }, ObjectType: null, Name: { value: 'Supply air ventilation' } },
    54: { RelatingGroup: h(32), RelatedObjects: [h(21)] }, 32: { LongName: { value: 'Fire sprinkler' } },
    60: { RelatingType: h(130), RelatedObjects: [h(13), h(1)] }, 61: { RelatingType: h(30), RelatedObjects: [h(28)] }, 62: { RelatingType: h(31), RelatedObjects: [h(26)] },
    70: { RelatingObject: h(14), RelatedObjects: [h(15), h(16)] }, 71: { RelatingObject: h(15), RelatedObjects: [h(17)] }, 72: { RelatingObject: h(18), RelatedObjects: [h(19)] }, 73: { RelatingObject: h(24), RelatedObjects: [h(1)] }, 74: { RelatingObject: h(17), RelatedObjects: [h(16)] },
    80: { RelatingPort: h(61), RelatedElement: h(6) }, 81: { RelatingPort: h(71), RelatedElement: h(7) }, 82: { RelatingPort: h(81), RelatedElement: h(8) }, 83: { RelatingPort: h(91), RelatedElement: h(9) },
    84: { RelatingObject: h(20), RelatedObjects: [h(201)] }, 85: { RelatingObject: h(27), RelatedObjects: [h(271), h(281)] },
    90: { RelatingPort: h(61), RelatedPort: h(71) }, 91: { RelatingPort: h(81), RelatedPort: h(91) }, 92: { RelatingPort: h(91), RelatedPort: h(201) }, 93: { RelatingPort: h(271), RelatedPort: h(201) }, 94: { RelatingPort: h(5), RelatedPort: h(5) },
  },
  byType: { IFCRELDEFINESBYPROPERTIES: [40, 44], IFCRELASSIGNSTOGROUP: [50, 51, 52, 53, 54], IFCRELDEFINESBYTYPE: [60, 61, 62], IFCRELAGGREGATES: [70, 71, 72, 73, 74], IFCRELCONNECTSPORTTOELEMENT: [80, 81, 82, 83], IFCRELNESTS: [84, 85], IFCRELCONNECTSPORTS: [90, 91, 92, 93, 94] },
});
const CL = [[1, 'IfcWall'], [2, 'IfcSlab'], [3, 'IfcSlab'], [4, 'IfcSlab'], [5, 'IfcSpace'], [6, 'IfcDuctSegment'], [7, 'IfcDuctFitting'], [8, 'IfcPipeSegment'], [9, 'IfcValve'], [10, 'IfcLightFixture'], [12, 'IfcCableSegment'], [13, 'IfcFlowTerminal'], [14, 'IfcElementAssembly'], [15, 'IfcMember'], [16, 'IfcPlate'], [17, 'IfcFastener'], [18, 'IfcCurtainWall'], [19, 'IfcPlate'], [20, 'IfcFlowFitting'], [21, 'IfcBuildingElementProxy'], [24, 'IfcBeam'], [25, 'IfcSlab'], [26, 'IfcSanitaryTerminal'], [27, 'IfcFlowSegment'], [28, 'IfcFlowTerminal']];
for (const [kb, roof, noClass, model] of [[0, null, [], FIX], [5000, [2], [], FIX], [0, [1, 19], ['IFCRELNESTS'], FIX], [0, [], ['IFCRELAGGREGATES', 'IFCRELCONNECTSPORTS'], FIX], [7, null, REL, FIX]]) {
  const m = { ...model, noClass };
  add('readTrades', [m, CL, kb, roof], (mm, cl, k, r) => [...RT.readTrades(tradeApi(mm), tradeWeb(mm), 0, new Map(cl), k, r ? new Set(r) : null)]);
}
add('readTrades', [FIX, [], 0, null], (mm, cl, k, r) => [...RT.readTrades(tradeApi(mm), tradeWeb(mm), 0, new Map(cl), k, r ? new Set(r) : null)]);
add('readTrades', [mkModel({ types: {}, lines: {}, byType: {} }), CL, 0, null], (mm, cl, k, r) => [...RT.readTrades(tradeApi(mm), tradeWeb(mm), 0, new Map(cl), k, r ? new Set(r) : null)]);
fs.writeFileSync(process.argv[2], JSON.stringify({ generator: 'fp19f2_i_oracle.mjs', cases }));
console.log('cases', cases.length, fs.statSync(process.argv[2]).size);
