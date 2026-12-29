// node acis_cad_oracle.mjs > acis_cad_oracle.json
// Runs app/acis-cad.js (keptFromDwg, keptFromDxf, cleanSolids, placedSolids, solidMeshes, solidShown, itemsForDwg, solidsSaved) of CadCraft 0.17.0.
const A = process.env.CC_APP || 'cadcraft-0.17.0/app';
const C = await import(A + '/acis-cad.js');
const norm = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x instanceof Float64Array || x instanceof Uint32Array ? Array.from(x) : typeof x === 'number' && !Number.isFinite(x) ? String(x) : x instanceof Map ? { $map: [...x] } : x)));
const out = {};
// --- keptFromDwg
const dwg = [
  null, 5, { type: 'LINE' }, { type: '3DSOLID', layer: 'S', acis: { format: 'sat', version: 2, data: 'abc' } },
  { type: 'REGION', acis: { format: 'sab', data: 'x' } }, { type: 'BODY', layer: '', acis: { data: 'y' } }, { type: '3DSOLID', acis: {} }, { type: '3DSOLID' },
  { type: 'SURFACE', layer: 'U', acis: { data: 'surf' } }, { type: 'PLANESURFACE', acis: { format: 'sat', data: 12 } },
  { type: 'POLYLINE_MESH', layer: 'M', m: 2, n: 2, flags: 1, vertices: [{ x: 0, y: 0, z: 0 }, { x: 1, y: 0, z: 0 }, { x: 0, y: 1, z: 1 }, { x: 1, y: 1, z: 1 }] },
  { type: 'POLYLINE_MESH', m: 3, n: 3, vertices: [{ x: 0, y: 0, z: 0 }, { x: 1, y: 0 }, { x: 0, y: 1, z: NaN }, { x: 1, y: 1, z: 1 }] },
  { type: 'POLYLINE_MESH', m: 2, n: 2, vertices: [{ x: 0, y: 0, z: 0 }, { x: 1, y: 0, z: 0 }] },
  { type: 'POLYLINE_PFACE', layer: 'P', vertices: [{ x: 0, y: 0, z: 0 }, { x: 1, y: 0, z: 0 }, { x: 0, y: 1, z: 1 }, { x: 1, y: 1, z: 1 }], faces: [{ indices: [1, 2, 3, 4, 5] }, [1, 2.7, -3], { indices: [4, 3, 2, 1] }] },
  { type: 'POLYLINE_PFACE', vertices: [{ x: 0, y: 0, z: 0 }, { x: 1, y: 0, z: 0 }, { x: 0, y: 1, z: 1 }], faces: [] },
];
const colorOf = (e) => (e && e.type === 'REGION' ? 'bad' : e && e.type === '3DSOLID' ? 300 : e && e.type === 'BODY' ? '#AbCdEf' : e && e.type === 'PLANESURFACE' ? 256 : e && e.type === 'SURFACE' ? 3.5 : null);
const used = new Set();
const kd = C.keptFromDwg(dwg, colorOf, used);
out.dwg = { in: norm(dwg), kept: norm(kd), used: dwg.map((e, i) => (used.has(e) ? i : -1)).filter((i) => i >= 0) };
// --- keptFromDxf
const enc = (s) => [...s].map((c) => { const k = c.charCodeAt(0); return k >= 0x21 && k <= 0x7e ? String.fromCharCode(0x9f - k) : c; }).join('');
const pr = (c, v) => [c, v];
const solid = (type, handle, layer, extra = []) => [pr(0, type), pr(5, handle), pr(8, layer), ...extra, pr(100, 'AcDbModelerGeometry'), pr(70, '1'), pr(1, enc('400 0 1 0 ')), pr(1, enc('body $-1 -1 $-1 $1')), pr(3, enc('xyz')), pr(1, enc('last line'))];
const vert = (flag, x, y, z, extra = []) => [pr(0, 'VERTEX'), pr(8, '0'), pr(70, String(flag)), pr(10, String(x)), pr(20, String(y)), pr(30, String(z)), ...extra];
const dxf = [
  pr(0, 'SECTION'), pr(2, 'HEADER'), pr(9, '$ACADVER'), pr(1, 'AC1027'), pr(0, 'ENDSEC'),
  pr(0, 'SECTION'), pr(2, 'BLOCKS'),
  pr(0, 'BLOCK'), pr(2, '*Model_Space'), pr(0, 'ENDBLK'),
  pr(0, 'BLOCK'), pr(2, 'B1'), ...solid('3DSOLID', '1A', '0', [pr(62, '1')]), ...solid('SURFACE', '1B', 'S2'), pr(0, 'ENDBLK'),
  pr(0, 'BLOCK'), pr(2, 'B2'), pr(0, 'POLYLINE'), pr(8, 'PL'), pr(70, '16'), pr(71, '2'), pr(72, '2'), pr(75, '6'), pr(73, '3'), pr(74, '4'), ...vert(64, 0, 0, 0), ...vert(64, 1, 0, 0), ...vert(64, 0, 1, 1), ...vert(64, 1, 1, 1), pr(0, 'SEQEND'), pr(0, 'ENDBLK'),
  pr(0, 'BLOCK'), pr(2, '*Paper_Space1'), ...solid('BODY', '1C', '0'), pr(0, 'ENDBLK'),
  pr(0, 'BLOCK'), pr(0, 'ENDBLK'),
  pr(0, 'ENDSEC'),
  pr(0, 'SECTION'), pr(2, 'ENTITIES'),
  ...solid('3DSOLID', '2A', 'TOP', [pr(62, '5')]),
  ...solid('REGION', '2B', '', [pr(62, '256')]),
  ...solid('BODY', '2C', 'TC', [pr(420, '16711680'), pr(62, '3')]),
  ...solid('3DSOLID', '2D', 'PS', [pr(67, '1')]),
  ...solid('3DSOLID', '2E', 'NEG', [pr(62, '-7')]),
  ...solid('3DSOLID', '2F', 'BIGTC', [pr(420, '4294967295')]),
  ...solid('3DSOLID', '2G', 'JUNK', [pr(62, 'abc')]),
  ...solid('3DSOLID', '2H', 'OVER', [pr(62, '999')]),
  ...solid('NURBSURFACE', '2I', 'SURF'),
  pr(0, 'POLYLINE'), pr(8, 'PF'), pr(70, '64'), pr(62, '2'), ...vert(192, 0, 0, 0), ...vert(192, 1, 0, 0), ...vert(192, 0, 1, 1), ...vert(192, 1, 1, 2), ...vert(128, 0, 0, 0, [pr(71, '1'), pr(72, '2'), pr(73, '3'), pr(74, '4')]), ...vert(128, 0, 0, 0, [pr(71, '4'), pr(72, '-3')]), pr(0, 'SEQEND'),
  pr(0, 'POLYLINE'), pr(8, 'PM'), pr(70, '16'), pr(71, '2'), pr(72, '2'), ...vert(64, '1.5e1x', 2, 'q'), ...vert(64, 1, 0, 0), ...vert(64, 0, 1, 1), ...vert(64, 1, 1, 1), ...vert(0, 9, 9, 9), pr(0, 'SEQEND'),
  pr(0, 'POLYLINE'), pr(8, 'BAD'), pr(70, '16'), pr(71, '3'), pr(72, '3'), ...vert(64, 0, 0, 0), ...vert(64, 1, 0, 0), ...vert(64, 0, 1, 1), ...vert(64, 1, 1, 1), pr(0, 'SEQEND'),
  pr(0, 'POLYLINE'), pr(8, 'FEW'), pr(70, '16'), pr(71, '1'), pr(72, '1'), ...vert(64, 0, 0, 0), pr(0, 'SEQEND'),
  pr(0, 'POLYLINE'), pr(8, 'FLAT'), pr(70, '1'), ...vert(32, 0, 0, 0), pr(0, 'SEQEND'),
  pr(0, '3DSOLID'), pr(5, '00ABC'), pr(8, 'DS'), pr(70, '1'),
  pr(0, 'LINE'), pr(8, 'L'),
  pr(0, 'ENDSEC'),
  pr(0, 'SECTION'), pr(2, 'ACDSDATA'), pr(0, 'ACDSSCHEMA'), pr(0, 'ACDSRECORD'), pr(320, '00ABC'), pr(2, 'ASM_Data'), pr(94, '8'), pr(310, '414349532042696e'), pr(310, '61727946696c65'), pr(0, 'ENDSEC'),
  pr(0, 'EOF'),
];
out.dxf = { in: dxf, r: norm(C.keptFromDxf(dxf)) };
// a drawing with its own 3D model block: CadCraft's own solids are not kept
const dxf2 = [pr(0, 'SECTION'), pr(2, 'BLOCKS'), pr(0, 'BLOCK'), pr(2, 'CADCRAFT_3D'), pr(0, 'ENDBLK'), pr(0, 'ENDSEC'), pr(0, 'SECTION'), pr(2, 'ENTITIES'),
  ...solid('3DSOLID', '3A', 'OWN', [pr(1000, 'CC3DSOLID')]), ...solid('3DSOLID', '3B', 'OTHER'), pr(0, 'ENDSEC')];
out.dxf2 = { in: dxf2, r: norm(C.keptFromDxf(dxf2)) };
out.dxf3 = { in: [], r: norm(C.keptFromDxf([])) };
// --- cleanSolids
const bigData = 'x'.repeat(10);
const clean = [
  null, 5, {}, { type: 'LINE' }, { type: '3DSOLID', acis: { data: 'a', format: 'sab', version: 3 } }, { type: 'REGION', layer: null, color: 7, acis: { data: 'a', version: NaN } },
  { type: 'BODY', layer: 'L'.repeat(300), color: '#00ff00', acis: { data: bigData, version: '2' } }, { type: 'BODY', color: 'red', acis: { data: 'a' } }, { type: 'BODY', color: 256.5, acis: { data: 'a' } },
  { type: '3DSOLID', acis: { data: '' } }, { type: '3DSOLID', acis: { data: 5 } }, { type: '3DSOLID', layer: 12, acis: { data: 'z' } },
  { type: 'SURFACE', acis: { data: 's' } },
  { type: 'POLYLINE_MESH', mesh: { vertices: [0, 0, 0, 1, 0, 0, 0, 1, 1, 1, 1, 1], m: 2, n: 2, flags: 3, curveType: 6, mDensity: 1, nDensity: 2 } },
  { type: 'POLYLINE_MESH', mesh: { vertices: [0, 0, 0, 1, 0, 0, 0, 1, 1, 1, 1, 1], m: 2, n: 3 } },
  { type: 'POLYLINE_MESH', mesh: { vertices: [0, 0, 0, 1, 0, 0, 0, 1, 1, 1, 1], m: 2, n: 2 } },
  { type: 'POLYLINE_MESH', mesh: { vertices: [0, 0, 0, 1, 0, 0, 0, 1, 1, '1', 1, 1], m: 2, n: 2 } },
  { type: 'POLYLINE_MESH', mesh: { vertices: [0, 0, 0, 1, 0, 0, 0, 1, 1, 1, 1, 1], m: 2.9, n: 2.2 } },
  { type: 'POLYLINE_MESH' },
  { type: 'POLYLINE_PFACE', mesh: { vertices: [0, 0, 0, 1, 0, 0, 0, 1, 1], faces: [[0, 1, 2], [0, 1, 2, 3, 4], [1.5, 2], 'x', [0, 1, 2, 3]] } },
  { type: 'POLYLINE_PFACE', mesh: { vertices: [0, 0, 0, 1, 0, 0, 0, 1, 1], faces: [] } },
  { type: 'POLYLINE_PFACE', mesh: { vertices: [0, 0, 0, 1, 0, 0, 0, 1, 1], faces: [[9, 9, 9, 9, 9]] } },
];
out.clean = { in: norm(clean), r: norm(C.cleanSolids(clean)), notList: [C.cleanSolids(null), C.cleanSolids({}), C.cleanSolids('x')] };
// --- placedSolids / solidMeshes
const sol = (layer, color, data = 'd', extra = {}) => ({ type: '3DSOLID', layer, color, acis: { format: 'sat', data }, ...extra });
const blocks = [
  { name: 'A', base: { x: 1, y: 2, z: 3 }, entities: [{ type: 'insert', block: 'B', x: 5, y: 0, rot: Math.PI / 2, sx: 2, sy: 3, layer: '0' }], solids: [sol('0', 0, 'a1'), sol('AL', 5, 'a2'), { type: 'SURFACE', layer: '0', color: 1, planOnly: true, acis: { data: 'ps' } }] },
  { name: 'B', base: { x: 0, y: 0 }, entities: [{ type: 'insert', block: 'A', x: 1, y: 1 }, { type: 'insert', block: 'Q', x: 0, y: 0 }, { type: 'insert', block: 'C', x: 0, y: 0, z: 2, sz: 0.5, color: 3, layer: 'CL' }], solids: [sol('0', null, 'b1'), sol('BL', 0, 'b2')] },
  { name: 'C', base: { x: 0, y: 0, z: 1 }, entities: [], solids: [sol('0', 0, 'c1'), sol('CS', 256, 'c2')] },
  { name: 'D', base: { x: 0, y: 0 }, entities: [{ type: 'insert', block: 'E' }], solids: [] },
  { name: 'E', base: { x: 0, y: 0 }, entities: [{ type: 'insert', block: 'D' }], solids: [] },
  { name: 'N', base: { x: 0, y: 0 }, entities: [], solids: [] },
];
const model = [
  sol('MS', 7, 'm1'), { type: 'surface-no' },
];
const ents = [
  { id: 1, type: 'insert', block: 'A', x: 10, y: 20, layer: 'R1', color: 9, rot: 0.3, sx: 1.5 },
  { id: 2, type: 'insert', block: 'A', x: 0, y: 0, layer: '0', sx: -1 },
  { id: 3, type: 'insert', block: 'B', x: 3, y: 3, layer: 'R3', color: 0, z: 4, sz: -2 },
  { id: 4, type: 'insert', block: 'D', x: 3, y: 3 }, { id: 5, type: 'insert', block: 'N', x: 3, y: 3 }, { id: 6, type: 'insert', block: 'Nope' }, { id: 7, type: 'line' }, null,
  { id: 8, type: 'insert', block: 'C', x: 1, y: 1, layer: 'R8', color: 256 },
];
const solids = [sol('MS', 7, 'm1'), sol('MS2', 0, 'm2'), { type: 'REGION', layer: 'X', acis: { data: 'r' }, planOnly: true }, { type: 'BODY', layer: 'Y' }, null];
const doc1 = { solids, blocks, entities: ents, model: new Map(ents.filter(Boolean).map((e) => [e.id, e])), layers: new Map(), version: 1 };
const placed = C.placedSolids(doc1);
const fixP = (p) => ({ ...p, s: p.s.acis?.data });
out.placed = { solids: norm(solids), blocks: norm(blocks), ents: norm(ents), r: norm(placed.map(fixP)) };
doc1.orsHidden = new Set([1, 3]);
out.placedHidden = norm(C.placedSolids(doc1).map(fixP));
out.placedNone = [C.placedSolids({ solids: [], blocks: [{ name: 'Z', entities: [], solids: [] }], entities: ents }).length, C.placedSolids(null).length, C.placedSolids({}).length];
// reader stand-in: data string decides the result
const reading = (data) => {
  const n = data.length > 1 ? Number(data.slice(1)) || 0 : 0;
  const positions = new Float64Array([0, 0, 0, 1, 0, 0, 1, 1, 0.5, 0, 1, 1]);
  const body = { positions, triangles: new Uint32Array([0, 1, 2, 0, 2, 3]), faces: [{ loops: [[[0, 0, 0], [1, 0, 0], [1, 1, 0.5]]], id: 1 }, { notLoops: 1 }], volume: data === 'm2' ? NaN : 0.5, area: 1, box: [0, 0, 0, 1, 1, 1] };
  return { faces: data === 'c1' ? 150000 : 2, triangles: data === 'c2' ? 4000000 : 2, drawn: 1, bodies: data === 'b1' ? [] : [body, ...(data === 'a1' ? [body] : [])], limited: data === 'a2', asked: 9, used: 4, notDrawn: data === 'a1' || data === 'b2' ? { 'SPLINE': 2, 'X': 1 } : {} };
};
const cc = { readAcis: (acis) => reading(acis.data), addNotDrawn: (map, nd) => { for (const [k, v] of Object.entries(nd || {})) map.set(k, (map.get(k) || 0) + v); } };
const sm = C.solidMeshes(doc1, cc);
out.meshes = norm({ solids: sm.solids, faces: sm.faces, drawn: sm.drawn, triangles: sm.triangles, left: sm.left, limited: sm.limited, notDrawn: [...sm.notDrawn], list: sm.list.map((x) => ({ ...x, body: { ...x.body, faces: x.body.faces } })) });
// solidShown
const layers = new Map([['on', { on: true, frozen: false }], ['off', { on: false, frozen: false }], ['fz', { on: true, frozen: true }]]);
out.shown = [{ layer: 'on' }, { layer: 'off' }, { layer: 'fz' }, { layer: 'none' }, { layer: 'on', layers: ['on', 'off'] }, { layer: 'on', layers: ['on', 'none', 'on'] }, { layer: 'on', layers: [] }].map((x) => ({ x, r: C.solidShown({ layers }, x) }));
// itemsForDwg
const col = (c) => (c === null || c === undefined ? 'none' : 'c' + c);
const items = [
  { type: '3DSOLID', layer: 'A', color: 5, acis: { format: 'sat', version: 2, data: 'd' } }, { type: 'BODY', layer: '', color: null, acis: { format: 'sab', data: 'e' } },
  { type: 'SURFACE', planOnly: true, acis: { data: 's' } }, { type: 'POLYLINE_PFACE', layer: 'P', color: 1, mesh: { vertices: [0, 0, 0, 1, 0, 0, 0, 1, 1, 1, 1, 1, 9], faces: [[1, 2, 3], [4, 3, 2, 1]] } },
  { type: 'POLYLINE_MESH', color: 2, mesh: { vertices: [0, 0, 0, 1, 0, 0, 0, 1, 1, 1, 1, 1], m: 2, n: 2, flags: 1, curveType: 6, mDensity: 3, nDensity: 4 } }, { type: 'X' }, { type: 'Y', mesh: { vertices: [], faces: [] } },
];
out.dwgItems = { in: norm(items), r: norm(C.itemsForDwg(items, col)), saved: C.solidsSaved({ solids: items }), none: [C.solidsSaved({}), C.itemsForDwg(null, col), C.solidsForDwg({ solids: items }, col).length] };
process.stdout.write(JSON.stringify(out));
