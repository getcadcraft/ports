// Oracle for illustrate/manual.js (0.17.0): the base64 meshes, building / writing / reading a manual file (every refusal), the scene of a
// view, the view edits, the undo document and the mesh statistics.
//   node tests/illustrate_manual_oracle.mjs <app dir> tests/data/illustrate_manual_oracle.json
import { setup } from './fp19b/common.mjs';
const S0 = await setup(process.argv);
const { run, imp } = S0;
const M = await imp('illustrate/manual.js');
const arr = (x) => (x === null || x === undefined ? null : Array.from(x));
const clone = (x) => JSON.parse(JSON.stringify(x));
const catching = (f) => { try { return { ok: f() }; } catch (e) { return { err: String(e.message), code: e.code ?? null, name: e.name }; } };
const meshesOut = (meshes) => { const o = {}; for (const [k, v] of meshes) o[k] = { np: v.positions.length, ni: v.indices.length, ps: Array.from(v.positions).reduce((a, b, i) => a + b * (1 + (i % 7)), 0), is: Array.from(v.indices).reduce((a, b, i) => a + b * (1 + (i % 5)), 0) }; return o; };
// FNV-1a over the UTF-16 units of the manual's JSON text: a digest of a result that is not given in full
const fnv = (s) => { let h = 0x811c9dc5; for (let i = 0; i < s.length; i++) { h ^= s.charCodeAt(i); h = Math.imul(h, 0x01000193) >>> 0; } return h; };
const manualOut = (r, full = false) => (full ? { m: r.m, meshes: meshesOut(r.meshes) } : { hash: fnv(JSON.stringify(r.m)), keys: Object.keys(r.m).length, meshes: meshesOut(r.meshes) });
const FULL = new Set(['none', 'view order', 'camera fov ok', 'explodes dup insts', 'scene ok', 'balloons ok', 'created offset', 'view insts ghost', 'camera up', 'all optional gone', 'annotations used', 'everything', 'look ok', 'ok with readers', 'thumb pad', 'groups chain 32', 'source asm obj', 'instance name blank', 'name ctrl']);

// ---- the base manual
const cube = (s, o = [0, 0, 0]) => {
  const p = [];
  for (const z of [0, 1]) for (const y of [0, 1]) for (const x of [0, 1]) p.push(o[0] + x * s, o[1] + y * s, o[2] + z * s);
  return { positions: p, indices: [0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 4, 1, 5, 4, 2, 6, 3, 3, 6, 7, 0, 4, 2, 2, 4, 6, 1, 3, 5, 3, 7, 5] };
};
const T = (x, y, z) => [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, x, y, z, 1];
const CREATED = Date.UTC(2025, 0, 2, 3, 4, 5, 678);
const baseOpts = () => ({
  name: '  Wheel   assembly  ', created: CREATED,
  source: { kind: 'step', name: 'wheel.step', sha256: 'a'.repeat(64) },
  parts: {
    p1: { name: 'Bracket', number: 'P-1', description: 'A bracket', material: 'Steel', density: 7.85, props: { Finish: 'Zinc', Qty: 2 }, mesh: cube(10) },
    p2: { name: 'Plate', mesh: cube(20.1, [1, 1, 1]), density: -1 },
    p3: { name: '', mesh: cube(5) },
  },
  groups: [{ id: 'g1', name: 'Frame', parent: null }, { id: 'g2', name: 'Sub', parent: 'g1' }],
  instances: [
    { id: 'i1', part: 'p1', name: 'Bracket L', group: 'g2', matrix: T(0, 0, 0) },
    { id: 'i2', part: 'p2', name: '', group: 'g1', matrix: T(30, 0, 0) },
    { id: 'i3', part: 'p1', name: 'Bracket R', matrix: [0, 1, 0, 0, -1, 0, 0, 0, 0, 0, 1, 0, 0, 40, 0, 1] },
    { id: 'i4', part: 'p3', name: 'Pin', group: 'g2', matrix: T(-20, 0, 5) },
  ],
  explodes: [{ id: 'e1', name: 'Out', steps: [{ insts: ['i1', 'i4'], dir: [0, 0, 2], dist: 30 }, { insts: ['i2'], dir: [1, 0, 0], dist: 50 }] }],
});
const mkBase = () => {
  const r = M.newManual(baseOpts());
  const box = M.sceneBox(r.m, r.meshes, null);
  M.addView(r.m, { name: 'Front', camera: M.defaultCamera(box, [0, 0, 1]) });
  const v2 = M.addView(r.m, { name: 'Exploded', camera: M.defaultCamera(box, [1, 0.8, 1], 'persp') });
  v2.explode = { ref: 'e1', t: 0.5 }; v2.moves = { i3: [0, 0, 10] }; v2.insts = { i2: { hide: true }, i4: { opacity: 0.5, color: '#ff0000' } };
  r.m.balloons = { next: 3, items: { p1: 1, p2: 2 } };
  return r;
};
const base = mkBase();
const BASE_TEXT = M.toJSON(base.m, base.meshes);
run('base', { opts: baseOpts() }, () => manualOut(base, true));
const getBase = () => mkBase();

// ---- base64
const byteSets = [[], [0], [255], [1, 2], [1, 2, 3], [1, 2, 3, 4], [250, 251, 252, 253, 254], [0, 0, 0, 0, 0, 0], Array.from({ length: 40 }, (_, i) => (i * 37 + 11) & 255)];
for (const b of byteSets) run('b64encode', { bytes: b }, () => M.b64encode(Uint8Array.from(b)));
const b64s = ['', 'AA==', 'AAA=', 'AAAA', 'AQID', 'AQIDBA==', 'A', 'AB', 'ABC', 'AB=D', 'A===', '====', 'AA=A', 'AAAA====', 'A$AA', 'AA\u00e9A', 'AA\u0100A', 'AAA\u4e2d', '/+/+', '-_-_', 'AA==AA==', 'AAAAAA==', 'AAAAAAA=', 'QUJD', 'QUJDRA==', '  AA', 'AA ='];
for (const s of b64s) run('b64decode', { s }, () => { const r = M.b64decode(s); return r === null ? null : Array.from(r); });
run('b64decode', { s: 5 }, () => { const r = M.b64decode(5); return r === null ? null : Array.from(r); });
// typed bytes of meshes
run('encodeMesh', { positions: [0, 1.5, -2.25, 0.1, 1e7, -3e-5], indices: [0, 1, 2, 4294967295] }, () => M.encodeMesh({ positions: [0, 1.5, -2.25, 0.1, 1e7, -3e-5], indices: [0, 1, 2, 4294967295] }));
run('encodeMesh', { positions: [], indices: [] }, () => M.encodeMesh({ positions: [], indices: [] }));

// ---- decodeMesh
const enc = (pos, idx) => M.encodeMesh({ positions: pos, indices: idx });
const goodMesh = enc(cube(1).positions, cube(1).indices);
const meshCases = [
  ['good', goodMesh, 0], ['not object', 5, 0], ['null', null, 0], ['v number', { v: 1, t: goodMesh.t }, 0], ['t missing', { v: goodMesh.v }, 0], ['bad b64 v', { v: '@@@@', t: goodMesh.t }, 0], ['odd length v', { v: 'AAAA', t: goodMesh.t }, 0],
  ['odd length t', { v: goodMesh.v, t: 'AAAA' }, 0], ['index out', enc(cube(1).positions, [0, 1, 99]), 0], ['position huge', enc([0, 0, 0, 1e8, 0, 0, 0, 1, 0], [0, 1, 2]), 0], ['position inf', enc([0, 0, 0, Infinity, 0, 0, 0, 1, 0], [0, 1, 2]), 0],
  ['position nan', enc([0, 0, 0, NaN, 0, 0, 0, 1, 0], [0, 1, 2]), 0], ['budget', goodMesh, 29999995], ['budget exact', goodMesh, 29999992], ['empty', enc([], []), 0], ['position edge', enc([1e7, -1e7, 0, 0, 0, 0, 0, 1, 0], [0, 1, 2]), 0], ['arrays', { v: [], t: [] }, 0],
];
for (const [name, raw, verts] of meshCases) run('decodeMesh', { name, raw, verts }, () => catching(() => { const b = { verts }; const r = M.decodeMesh(raw, b); return { positions: arr(r.positions), indices: arr(r.indices), verts: b.verts }; }));

// ---- newManual
{
  const o = baseOpts();
  const variants = [
    ['base', o], ['defaults', { created: CREATED }], ['string date', { created: '2020-02-29T12:00:00Z', name: 'x'.repeat(200) }], ['bad source', { created: CREATED, source: { kind: 'nope', name: 'a\nb\tc', sha256: 'XYZ' } }],
    ['source assembly', { created: CREATED, source: { kind: 'partcraft-part', name: 'n', sha256: 'f'.repeat(64), assembly: { a: 1 } } }], ['source assembly array', { created: CREATED, source: { kind: 'obj', assembly: [1] } }],
    ['props', { created: CREATED, parts: { q: { name: 'Q', props: { ' a  b ': ' v\u0001  w ', '': 'x', k2: 3, ...Object.fromEntries(Array.from({ length: 50 }, (_, i) => ['key' + i, 'v' + i])) }, density: 30, mesh: cube(1) } } }],
    ['density', { created: CREATED, parts: { a: { name: 'A', density: 0, mesh: cube(1) }, b: { name: 'B', density: 25, mesh: cube(1) }, c: { name: 'C', density: 25.5, mesh: cube(1) }, d: { name: 'D', density: '7', mesh: cube(1) } } }],
    ['bad date', { created: 'not a date' }], ['no mesh', { created: CREATED, parts: { z: { name: 'Z' } } }], ['inst names', { created: CREATED, parts: { a: { name: 'Aa', mesh: cube(1) } }, instances: [{ id: 'x1', part: 'a' }, { id: 'x2', part: 'zz' }, { id: 'x3', part: 'a', name: ' \t' }], groups: [{ id: 'g', name: '  G ', parent: undefined }] }],
    ['explode', { created: CREATED, explodes: [{ id: 'e', name: ' E ', steps: [{ insts: ['a'], dir: [3, 4, 0], dist: 7 }, { insts: [], dir: [0, 0, 0], dist: 1 }] }] }],
  ];
  for (const [name, v] of variants) run('newManual', { name, opts: v }, () => catching(() => manualOut(M.newManual(v), true)));
}
run('toJSON', {}, () => BASE_TEXT);
run('baseText', { text: BASE_TEXT }, () => null);
run('toJSON', { missing: true }, () => catching(() => { const b = getBase(); b.meshes.delete('p2'); return M.toJSON(b.m, b.meshes); }));

// ---- reading: mutations of the base file
const ops = (...o) => o;
const rawBase = JSON.parse(BASE_TEXT);
const chain = (n) => Array.from({ length: n }, (_, i) => ({ id: 'c' + i, name: 'C' + i, parent: i ? 'c' + (i - 1) : null }));
const cam = { type: 'ortho', pos: [10, 20, 30], target: [0, 0, 0], up: [0, 2, 0], height: 40, fov: 50 };
const view = (id, extra = {}) => ({ id, name: 'V ' + id, camera: cam, ...extra });
const mutations = [
  ['none', []], ['format', [['format', 'x']]], ['no format', [['format', '$delete']]], ['version 0', [['version', 0]]], ['version 2', [['version', 2]]], ['version 1.5', [['version', 1.5]]], ['version str', [['version', '1']]], ['version 1.0', [['version', 1.0]]],
  ['name long', [['name', 'n'.repeat(300)]]], ['name blank', [['name', ' \t ']]], ['name number', [['name', 42]]], ['name ctrl', [['name', 'a\u0000b\nc\u007fd  e']]], ['name missing', [['name', '$delete']]],
  ['created bad', [['created', 'soon']]], ['created ok', [['created', '2021-03-04']]], ['created offset', [['created', '2021-03-04T05:06:07+02:00']]], ['created number', [['created', 5]]], ['created ms', [['created', '2021-03-04T05:06:07.5Z']]], ['created nodate', [['created', '$delete']]],
  ['seq 0', [['seq', 0]]], ['seq 500', [['seq', 500]]], ['seq 1e9', [['seq', 1e9]]], ['seq 2.5', [['seq', 2.5]]], ['seq big view', [['views', 0, 'id', 'v900']]],
  ['source kind', [['source', 'kind', 'zip']]], ['source asm obj', [['source', 'assembly', { a: [1, 2] }]]], ['source asm bad', [['source', 'assembly', 5]]], ['source sha bad', [['source', 'sha256', 'zz']]], ['source sha ok', [['source', 'sha256', 'b'.repeat(64)]]], ['source none', [['source', '$delete']]], ['source string', [['source', 'x']]], ['source name', [['source', 'name', ' a\tb ']]],
  ['parts missing', [['parts', '$delete']]], ['parts array', [['parts', []]]], ['parts empty', [['parts', {}]]], ['pid bad', [['parts', 'p 1', rawBase.parts.p1]]], ['pid long', [['parts', 'p'.repeat(65), rawBase.parts.p1]]], ['part not obj', [['parts', 'p2', 5]]],
  ['density neg', [['parts', 'p1', 'density', -2]]], ['density str', [['parts', 'p1', 'density', '7']]], ['density null', [['parts', 'p1', 'density', null]]], ['density big', [['parts', 'p1', 'density', 26]]], ['props bad', [['parts', 'p1', 'props', 5]]], ['props arr', [['parts', 'p1', 'props', [1]]]],
  ['props many', [['parts', 'p1', 'props', Object.fromEntries(Array.from({ length: 45 }, (_, i) => ['k' + i, 'v' + i]))]]], ['mesh missing', [['parts', 'p1', 'mesh', '$delete']]], ['mesh v', [['parts', 'p1', 'mesh', 'v', 5]]], ['mesh bad b64', [['parts', 'p1', 'mesh', 'v', '!!!!']]], ['mesh index', [['parts', 'p1', 'mesh', enc(cube(1).positions, [0, 1, 50])]]],
  ['groups str', [['groups', 'x']]], ['groups null', [['groups', null]]], ['groups id dup', [['groups', 1, 'id', 'g1']]], ['groups id bad', [['groups', 0, 'id', 'g 1']]], ['groups no id', [['groups', 0, 'id', '$delete']]], ['groups parent missing', [['groups', 1, 'parent', 'zz']]], ['groups parent num', [['groups', 1, 'parent', 7]]],
  ['groups loop', [['groups', 0, 'parent', 'g2']]], ['groups self', [['groups', 0, 'parent', 'g1']]], ['groups chain 32', [['groups', { $gen: 'chain33' }]]], ['groups chain 33', [['groups', { $gen: 'chain34' }]]], ['groups not obj', [['groups', 0, 5]]], ['groups name', [['groups', 0, 'name', '']]], ['groups parent tail bad', [['groups', [{ id: 'a', parent: 'b' }, { id: 'b', parent: 'zz' }]]]], ['groups parent tail num', [['groups', [{ id: 'a', parent: 'b' }, { id: 'b', parent: 9 }]]]],
  ['groups none', [['groups', '$delete'], ['instances', 0, 'group', '$delete'], ['instances', 1, 'group', '$delete'], ['instances', 3, 'group', '$delete']]],
  ['instances missing', [['instances', '$delete']]], ['instances empty', [['instances', []]]], ['instance id bad', [['instances', 0, 'id', 'a b']]], ['instance id dup', [['instances', 1, 'id', 'i1']]], ['instance part', [['instances', 0, 'part', 'zz']]], ['instance part num', [['instances', 0, 'part', 5]]],
  ['instance matrix', [['instances', 0, 'matrix', [1, 2]]]], ['instance matrix big', [['instances', 0, 'matrix', 5, 1e10]]], ['instance group', [['instances', 0, 'group', 'zz']]], ['instance name blank', [['instances', 0, 'name', ' ']]], ['instance not obj', [['instances', 0, 'x']]], ['instance group num', [['instances', 0, 'group', 4]]],
  ['explodes str', [['explodes', 'x']]], ['explodes dup', [['explodes', [rawBase.explodes[0], rawBase.explodes[0]]]]], ['explodes id', [['explodes', 0, 'id', '!']]], ['explodes steps', [['explodes', 0, 'steps', 5]]], ['explodes dir zero', [['explodes', 0, 'steps', 0, 'dir', [0, 0, 0]]]], ['explodes dir bad', [['explodes', 0, 'steps', 0, 'dir', [1, 0]]]],
  ['explodes dist big', [['explodes', 0, 'steps', 0, 'dist', 1e8]]], ['explodes inst', [['explodes', 0, 'steps', 0, 'insts', ['i1', 'zz']]]], ['explodes dup insts', [['explodes', 0, 'steps', 0, 'insts', ['i1', 'i1', 'i4']]]], ['explodes name', [['explodes', 0, 'name', '']]], ['explodes step not obj', [['explodes', 0, 'steps', 0, 3]]], ['explodes none', [['explodes', '$delete'], ['views', 1, 'explode', '$delete']]],
  ['balloons ok', [['balloons', { next: 5, items: { p1: 4, p3: 2 } }]]], ['balloons next', [['balloons', 'next', 0]]], ['balloons dup', [['balloons', 'items', 'p2', 1]]], ['balloons high', [['balloons', 'items', 'p2', 3]]], ['balloons pid', [['balloons', 'items', 'zz', 1]]], ['balloons str', [['balloons', 'x']]], ['balloons items', [['balloons', 'items', 5]]], ['balloons frac', [['balloons', 'items', 'p1', 1.5]]], ['balloons huge', [['balloons', 'next', 1e7]]],
  ['views str', [['views', 'x']]], ['views many', [['views', { $gen: 'views201' }]]], ['view id bad', [['views', 0, 'id', 'V1']]], ['view id dup', [['views', 1, 'id', 'v1']]], ['view id long', [['views', 0, 'id', 'v1234567890']]], ['view not obj', [['views', 0, 3]]], ['view name', [['views', 0, 'name', ' ']]],
  ['camera type', [['views', 0, 'camera', 'type', 'fish']]], ['camera pos', [['views', 0, 'camera', 'pos', [1, 2]]]], ['camera pos big', [['views', 0, 'camera', 'pos', [1e9, 0, 0]]]], ['camera up zero', [['views', 0, 'camera', 'up', [0, 0, 0]]]], ['camera same', [['views', 0, 'camera', 'pos', [0, 0, 0]], ['views', 0, 'camera', 'target', [0, 0, 0]]]], ['camera height', [['views', 0, 'camera', 'height', -3]]], ['camera fov', [['views', 0, 'camera', 'fov', 171]]], ['camera fov ok', [['views', 0, 'camera', 'fov', 170]]], ['camera missing', [['views', 0, 'camera', '$delete']]],
  ['view explode ref', [['views', 1, 'explode', 'ref', 'zz']]], ['view explode t', [['views', 1, 'explode', 't', -0.1]]], ['view explode t2', [['views', 1, 'explode', 't', 1.5]]], ['view explode null', [['views', 1, 'explode', null]]], ['view explode str', [['views', 1, 'explode', 'x']]], ['view moves', [['views', 1, 'moves', 'zz', [1, 2, 3]]]], ['view moves vec', [['views', 1, 'moves', 'i3', [1, 2]]]], ['view moves big', [['views', 1, 'moves', 'i3', [1e8, 0, 0]]]], ['view moves str', [['views', 1, 'moves', 'x']]],
  ['view insts bad id', [['views', 1, 'insts', 'zz', { hide: true }]]], ['view insts opacity', [['views', 1, 'insts', 'i4', 'opacity', -1]]], ['view insts opacity 1', [['views', 1, 'insts', 'i4', 'opacity', 1]]], ['view insts opacity big', [['views', 1, 'insts', 'i4', 'opacity', 2]]], ['view insts color', [['views', 1, 'insts', 'i4', 'color', 'red']]], ['view insts color caps', [['views', 1, 'insts', 'i4', 'color', '#FF0000']]], ['view insts color null', [['views', 1, 'insts', 'i4', 'color', null]]],
  ['view insts ghost', [['views', 1, 'insts', 'i1', { ghost: true, hide: 'yes', extra: 1 }]]], ['view insts empty', [['views', 1, 'insts', 'i1', { hide: false }]]], ['view insts not obj', [['views', 1, 'insts', 'i1', 5]]], ['view insts str', [['views', 1, 'insts', 'x']]],
  ['view annots', [['views', 0, 'annots', ['a1']]]], ['view annots bad', [['views', 0, 'annots', ['A1']]]], ['view annots str', [['views', 0, 'annots', 'x']]], ['view look', [['views', 0, 'look', { a: 1 }]]], ['view look null', [['views', 0, 'look', null]]], ['view table', [['views', 0, 'table', { rows: 2 }]]],
  ['thumb ok', [['views', 0, 'thumb', 'data:image/png;base64,AAAA']]], ['thumb pad', [['views', 0, 'thumb', 'data:image/jpeg;base64,AA==']]], ['thumb pad3', [['views', 0, 'thumb', 'data:image/webp;base64,A===']]], ['thumb gif', [['views', 0, 'thumb', 'data:image/gif;base64,AAAA']]], ['thumb empty body', [['views', 0, 'thumb', 'data:image/png;base64,']]], ['thumb big', [['views', 0, 'thumb', { $repeat: ['A', 98400], prefix: 'data:image/png;base64,' }]]], ['thumb num', [['views', 0, 'thumb', 5]]], ['thumb empty', [['views', 0, 'thumb', '']]],
  ['scene ok', [['scene', { camera: cam, explode: { ref: 'e1', t: 1 }, moves: { i1: [1, 2, 3] }, insts: { i2: { hide: true } } }]]], ['scene bad', [['scene', 5]]], ['scene null', [['scene', null]]], ['scene camera', [['scene', { camera: 5 }]]], ['scene annots', [['scene', { camera: cam, annots: ['a9'] }]]], ['scene with id', [['scene', { id: 'zz', name: 'n', thumb: 'data:image/png;base64,AAAA', camera: cam }]]],
  ['annotations', [['annotations', [{ id: 'a1' }]]]], ['annotations empty', [['annotations', []]]], ['annotations str', [['annotations', 'x']]], ['annotations many', [['annotations', { $gen: 'ann5001' }]]],
  ['annotations used', [['annotations', [{ id: 'a1', text: 'hi', inst: 'i1' }, { id: 'a2' }]], ['views', 0, 'annots', ['a2', 'a1', 'a2']]]], ['annotations dup', [['annotations', [{ id: 'a1' }, { id: 'a1' }]]]], ['annotations badid', [['annotations', [{ id: 'z' }]]]], ['annotations throw', [['annotations', [{ id: 'a1', bad: true }]]]], ['annotations view ref missing', [['annotations', [{ id: 'a1' }]], ['views', 0, 'annots', ['a2']]]],
  ['instructions', [['instructions', { steps: [1] }]]], ['instructions null', [['instructions', null]]], ['instructions bad', [['instructions', { bad: true }]]], ['instructions manual', [['instructions', { manual: true }]]],
  ['anim', [['anim', { tracks: [] }]]], ['animIds', [['animIds', ['i1']]]], ['anim null', [['anim', null]]], ['anim bad', [['anim', { bad: true }]]],
  ['view order', [['views', [view('v7'), view('v3', { name: '' })]]]], ['views none', [['views', '$delete'], ['scene', '$delete']]], ['all optional gone', [['groups', '$delete'], ['explodes', '$delete'], ['balloons', '$delete'], ['views', '$delete'], ['source', '$delete'], ['instances', 0, 'group', '$delete'], ['instances', 1, 'group', '$delete'], ['instances', 3, 'group', '$delete']]],
];
// a value in an op may be a marker for something large: { $repeat: [char, n] } a string, { $gen: name } a generated array
const expand = (v) => {
  if (v && typeof v === 'object' && !Array.isArray(v) && v.$repeat) return (v.prefix ?? '') + v.$repeat[0].repeat(v.$repeat[1]);
  if (v && typeof v === 'object' && !Array.isArray(v) && v.$gen) {
    if (v.$gen === 'views201') return Array.from({ length: 201 }, (_, i) => view('v' + i));
    if (v.$gen === 'ann5001') return Array.from({ length: 5001 }, () => ({}));
    if (v.$gen === 'chain33') return chain(33);
    if (v.$gen === 'chain34') return chain(34);
  }
  return v;
};
const applyOps = (raw, o) => {
  for (const op of o) {
    const path = op.slice(0, -1), val = expand(op[op.length - 1]);
    let parent = raw;
    for (const k of path.slice(0, -1)) parent = parent[k];
    const last = path[path.length - 1];
    if (path.length === 0) continue;
    if (val === '$delete') { if (Array.isArray(parent)) parent.splice(last, 1); else delete parent[last]; } else parent[last] = val;
  }
  return raw;
};
// the ops: [..path, value]; a path of length 1 sets a top key
const withBase = (o) => applyOps(JSON.parse(BASE_TEXT), o);
const fullOf = (name) => FULL.has(name);
const STUB = process.env.STUB_READERS === '1';
void STUB;
for (const [name, o] of mutations) {
  const raw = withBase(o);
  run('readManualObject', { name, ops: o, full: fullOf(name) }, () => catching(() => manualOut(M.readManualObject(raw), fullOf(name))));
}
for (const [name, o] of mutations.filter((x, i) => i % 3 === 0)) {
  const text = JSON.stringify(withBase(o));
  run('readManual', { name, ops: o, as: 'text', full: fullOf(name) }, () => catching(() => manualOut(M.readManual(text), fullOf(name))));
}
const enc8 = (s) => Array.from(new TextEncoder().encode(s));
const texts = [['empty', ''], ['brace', '{'], ['null', 'null'], ['array', '[1]'], ['string', '"x"'], ['number', '5'], ['bom', '\ufeff' + BASE_TEXT], ['spaces', '  ' + BASE_TEXT + '\n'], ['not manual', '{"format":"x"}'], ['base', BASE_TEXT]];
for (const [name, text] of texts) run('readManual', { name, text, as: 'text' }, () => catching(() => manualOut(M.readManual(text))));
for (const [name, bytes] of [['bytes base', enc8(BASE_TEXT)], ['bytes bom', [0xef, 0xbb, 0xbf, ...enc8(BASE_TEXT)]], ['bytes bad utf8', [0xff, 0xfe, 0x41]], ['bytes empty', []], ['bytes brace', enc8('{')], ['bytes truncated utf8', [0x7b, 0xe2, 0x82]]]) {
  run('readManual', { name, b64: Buffer.from(bytes).toString('base64'), as: 'bytes' }, () => catching(() => manualOut(M.readManual(Uint8Array.from(bytes)))));
  run('readManual', { name, b64: Buffer.from(bytes).toString('base64'), as: 'buffer' }, () => catching(() => manualOut(M.readManual(Uint8Array.from(bytes).buffer))));
}
run('readManual', { name: 'number input', as: 'number' }, () => catching(() => manualOut(M.readManual(5))));

// ---- with the other modules' readers registered (stand-ins)
M.registerReaders({
  annotation: (a, ctx) => { if (a.bad) throw new Error('annotation said no'); if (a.inst !== undefined && !ctx.instIds.has(a.inst)) throw new M.ManualError('bad_annotation', 'no such part'); return { id: ctx.takeId(a.id), text: String(a.text ?? ''), inst: a.inst ?? null, views: ctx.viewIds.size, parts: Object.keys(ctx.parts).length }; },
  look: (l, ctx) => { if (l.bad) throw new Error('bad look'); return { ...l, n: ctx.instIds.size }; },
  table: (tb) => { if (tb.bad) throw new Error('bad table'); return { rows: tb.rows ?? 0 }; },
  instructions: (i, ctx) => { if (i.manual) throw new M.ManualError('zz', 'manual error'); if (i.bad) throw new Error('x'); return { steps: i.steps ?? [], views: [...ctx.viewIds].sort() }; },
  anim: (raw, ctx) => { if (raw.anim?.bad) throw new Error('bad'); if (raw.anim?.manual) throw new M.ManualError('qq', 'anim manual'); return { anim: raw.anim ?? null, animIds: raw.animIds ?? null, animN: ctx.instIds.size }; },
});
const stubMut = mutations.filter(([n]) => /annot|instructions|anim|look|table|thumb ok|scene ok|view order/.test(n));
for (const [name, o] of stubMut) { const raw = withBase(o); run('readManualObject', { name, ops: o, readers: true, full: fullOf(name) }, () => catching(() => manualOut(M.readManualObject(raw), fullOf(name)))); }
for (const [name, o] of [['look ok', [['views', 0, 'look', { a: 1 }], ['views', 1, 'table', { rows: 3 }]]], ['look bad', [['views', 0, 'look', { bad: true }]]], ['table bad', [['views', 0, 'table', { bad: true }]]], ['table null', [['views', 0, 'table', null]]], ['anim manual', [['anim', { manual: true }]]],
  ['everything', [['annotations', [{ id: 'a1', text: 'hi', inst: 'i1' }]], ['views', 0, 'annots', ['a1']], ['views', 1, 'look', { l: 1 }], ['instructions', { steps: [2] }], ['anim', { tracks: [1] }], ['scene', { camera: cam, look: { s: 1 }, annots: ['a1'] }]]],
  ['annotation inst bad', [['annotations', [{ id: 'a1', inst: 'zz' }]]]]]) { const raw = withBase(o); run('readManualObject', { name, ops: o, readers: true, full: fullOf(name) }, () => catching(() => manualOut(M.readManualObject(raw), fullOf(name)))); }
run('readManual', { name: 'reader throw wraps', ops: [['annotations', [{ id: 'a1', bad: true }]]], as: 'text', readers: true }, () => catching(() => manualOut(M.readManual(JSON.stringify(withBase([['annotations', [{ id: 'a1', bad: true }]]]))))));
run('readManual', { name: 'ok with readers', ops: [['annotations', [{ id: 'a1' }]], ['views', 0, 'annots', ['a1']]], as: 'text', readers: true }, () => catching(() => manualOut(M.readManual(JSON.stringify(withBase([['annotations', [{ id: 'a1' }]], ['views', 0, 'annots', ['a1']]]))))));

// ---- the scene of a view
const ex = base.m.explodes[0];
for (const tt of [0, 0.1, 0.25, 0.5, 0.75, 1, 2, -1, NaN, 0.999]) run('explodeOffsets', { t: tt }, () => Object.fromEntries(M.explodeOffsets(ex, tt)));
run('explodeOffsets', { ex: null }, () => Object.fromEntries(M.explodeOffsets(null)));
run('explodeOffsets', { default: true }, () => Object.fromEntries(M.explodeOffsets(ex)));
const wo = (m, v) => Object.fromEntries(M.worldOf(m, v));
for (const v of [null, ...base.m.views, { explode: { ref: 'e1', t: 1 } }, { explode: { ref: 'zz', t: 1 } }, { moves: { i1: [1, 2, 3], i2: [0, 0, 0] } }, { explode: { ref: 'e1', t: 0.3 }, moves: { i1: [1, 2, 3] } }, { explode: { ref: 'e1' } }])
  run('worldOf', { view: v }, () => wo(base.m, v));
run('worldOf', { undef: true }, () => wo(base.m, undefined));
for (const [v, id] of [[null, 'i1'], [base.m.views[1], 'i4'], [base.m.views[1], 'i2'], [base.m.views[1], 'i1'], [undefined, 'i1'], [{ insts: { i1: { opacity: 0.2, extra: 5 } } }, 'i1']]) run('instState', { view: v ?? null, id }, () => M.instState(v, id));
for (const v of [null, base.m.views[0], base.m.views[1], { insts: { i1: { hide: true }, i2: { hide: false }, i3: { hide: 1 } } }]) run('shownInstances', { view: v }, () => M.shownInstances(base.m, v).map((i) => i.id));
const boxOut = (b) => (b ? { min: b.min, max: b.max } : null);
for (const [v, ids] of [[null, null], [base.m.views[1], null], [base.m.views[0], ['i1']], [base.m.views[0], ['i1', 'i3']], [base.m.views[0], ['zz']], [base.m.views[0], []], [base.m.views[1], ['i2']], [{ insts: { i1: { hide: true } } }, null]]) run('sceneBox', { view: v, ids }, () => boxOut(M.sceneBox(base.m, base.meshes, v, ids)));
run('sceneBox', { nomesh: true }, () => boxOut(M.sceneBox(base.m, new Map(), null)));
for (const ids of [[], ['i1'], ['i2'], ['i1', 'i2'], ['i4', 'zz'], ['i3']]) run('sameParts', { ids }, () => M.sameParts(base.m, ids));
for (const g of ['g1', 'g2', 'zz', '']) run('instancesIn', { g }, () => M.instancesIn(base.m, g));
run('treeRows', {}, () => M.treeRows(base.m));
run('treeRows', { deep: true }, () => { const m = clone(base.m); m.groups.push({ id: 'g3', name: 'Deep', parent: 'g2' }); m.instances[2].group = 'g3'; return M.treeRows(m); });
// cameras
for (const [bx, dir, type] of [[null, undefined, undefined], [{ min: [0, 0, 0], max: [10, 20, 30] }, [0, 0, 1], 'persp'], [{ min: [-5, -5, -5], max: [5, 5, 5] }, [1, 1, 1], undefined], [{ min: [0, 0, 0], max: [0.1, 0.1, 0.1] }, [0, 0, 0], 'ortho'], [{ min: [1, 2, 3], max: [1, 2, 3] }, [3, 4, 0], undefined]]) run('defaultCamera', { box: bx, dir: dir ?? null, type: type ?? null }, () => M.defaultCamera(bx, dir ?? undefined, type ?? undefined));
const camCases = [cam, { ...cam, type: 'persp' }, { ...cam, up: [0, 0, 0] }, { ...cam, height: 0 }, { ...cam, height: 2e8 }, { ...cam, fov: 0.5 }, { ...cam, fov: 170 }, { ...cam, pos: [0, 0, 0], target: [0, 0, 1e-10] }, null, 5, [], { ...cam, type: 'x' }, { ...cam, pos: 'x' }, { ...cam, up: [0, 0, 1e10] }, { ...cam, fov: '35' }, { ...cam, pos: [1e8, 0, 0] }, { ...cam, pos: [1e8 + 1, 0, 0] }];
for (const c of camCases) run('readCamera', { c }, () => catching(() => M.readCamera(c)));

// ---- view edits (each on a fresh copy of the base)
const edit = (name, input, f) => run('edit', { name, ...input }, () => catching(() => { const b = getBase(); const ret = f(b.m, b); return { ret: ret === undefined ? null : ret, views: b.m.views, seq: b.m.seq, instructions: b.m.instructions }; }));
edit('addView default', {}, (m) => M.addView(m, {}));
edit('addView named', {}, (m) => M.addView(m, { name: '  My   view ', camera: cam }));
edit('addView bad camera', {}, (m) => M.addView(m, { name: 'x', camera: { ...cam, type: 'x' } }));
edit('addView blank name', {}, (m) => M.addView(m, { name: '   ' }));
edit('addView from first', {}, (m) => M.addView(m, { name: 'copy', from: m.views[0] }));
edit('addView from second', {}, (m) => M.addView(m, { from: m.views[1] }));
edit('addView from missing', {}, (m) => M.addView(m, { from: { id: 'zz', camera: cam } }));
edit('addView full', {}, (m) => { for (let i = 0; i < 198; i++) M.addView(m, {}); return M.addView(m, {}); });
edit('addView full 200', {}, (m) => { for (let i = 0; i < 198; i++) M.addView(m, {}); M.addView(m, {}); return M.addView(m, {}).id; });
edit('duplicate', {}, (m) => M.duplicateView(m, 'v1'));
edit('duplicate 2', {}, (m) => M.duplicateView(m, 'v2'));
edit('duplicate missing', {}, (m) => M.duplicateView(m, 'zz'));
edit('duplicate longname', {}, (m) => { m.views[0].name = 'n'.repeat(120); return M.duplicateView(m, 'v1'); });
edit('remove', {}, (m) => M.removeView(m, 'v1'));
edit('remove missing', {}, (m) => M.removeView(m, 'zz'));
edit('remove with instructions', {}, (m) => { m.instructions = { steps: [{ view: 'v1' }, { view: 'v2' }, { view: 'v1' }] }; return M.removeView(m, 'v1'); });
for (const to of [0, 1, 5, -3, 1.5, 0.4]) edit('move ' + to, { to }, (m) => { M.addView(m, {}); return M.moveView(m, 'v1', to); });
edit('move missing', {}, (m) => M.moveView(m, 'zz', 0));
edit('rename', {}, (m) => M.renameView(m, 'v1', '  New   name '));
edit('rename blank', {}, (m) => M.renameView(m, 'v1', '  '));
edit('rename missing', {}, (m) => M.renameView(m, 'zz', 'x'));
edit('rename long', {}, (m) => M.renameView(m, 'v1', 'z'.repeat(150)));
const scene1 = { camera: { ...cam, up: [0, 0, 5] }, explode: { ref: 'e1', t: 0.2 }, moves: { i1: [1, 0, 0] }, insts: { i2: { hide: true } }, look: { s: 1 }, table: { rows: 1 }, annots: ['a1'], thumb: 'data:image/png;base64,AAAA' };
edit('update', {}, (m) => M.updateView(m, 'v2', scene1));
edit('update minimal', {}, (m) => M.updateView(m, 'v2', { camera: cam }));
edit('update bad camera', {}, (m) => M.updateView(m, 'v2', { camera: null }));
edit('update missing', {}, (m) => M.updateView(m, 'zz', scene1));
edit('update no thumb', {}, (m) => M.updateView(m, 'v1', { ...scene1, thumb: undefined, explode: null }));
for (const i of [0, 1]) run('sceneOf', { i }, () => M.sceneOf(base.m.views[i]));
run('blankScene', {}, () => M.blankScene(cam));
run('blankScene', { bad: true }, () => catching(() => M.blankScene({})));
const setState = (patch, ids = ['i1', 'i4', 'i2']) => run('setInstState', { patch, ids }, () => { const v = clone(base.m.views[1]); M.setInstState(v, ids, patch); return v.insts; });
setState({ hide: true }); setState({ hide: false }); setState({ ghost: true }); setState({ opacity: 0.3 }); setState({ opacity: 1 }); setState({ opacity: null }); setState({ opacity: 5 }); setState({ opacity: -2 }); setState({ color: '#00ff00' }); setState({ color: 'blue' }); setState({ color: null }); setState({ hide: true, ghost: true, opacity: 0.5, color: '#123456' }); setState({ x: 1 }); setState({}); setState({ opacity: 0 }); setState({ opacity: '0.5' }, ['i1']); setState({ hide: 1 }, ['i9']);
run('isolate', { ids: ['i1', 'i3'] }, () => { const v = clone(base.m.views[1]); M.isolate(base.m, v, ['i1', 'i3']); return v.insts; });
run('isolate', { ids: [] }, () => { const v = clone(base.m.views[0]); M.isolate(base.m, v, []); return v.insts; });
run('showAll', {}, () => { const v = clone(base.m.views[1]); M.showAll(base.m, v); return v.insts; });
for (const [ids, d] of [[['i1'], [1, 2, 3]], [['i3'], [0, 0, -10]], [['i3'], [0, 0, 0]], [['i3', 'i9'], [1e-10, 0, 0]], [['i1', 'i3'], [-1, -2, -3]]]) run('moveInstances', { ids, d }, () => { const v = clone(base.m.views[1]); M.moveInstances(v, ids, d); return v.moves; });
// meshStats
for (const mesh of [cube(10), cube(1.5, [3, 3, 3]), { positions: [0, 0, 0, 1, 0, 0, 0, 1, 0], indices: [0, 1, 2] }, { positions: [], indices: [] }, { positions: cube(2).positions, indices: [...cube(2).indices].reverse() }, { positions: [0, 0, 0, 3, 0, 0, 0, 4, 0, 0, 0, 5], indices: [0, 1, 2, 0, 2, 3, 0, 3, 1, 1, 3, 2] }]) run('meshStats', { positions: mesh.positions, indices: mesh.indices }, () => M.meshStats({ positions: Float32Array.from(mesh.positions), indices: Uint32Array.from(mesh.indices) }));
// the document
run('Doc', { script: 1 }, () => {
  const b = getBase(); const d = new M.Doc(b, { limit: 3 }); const log = [];
  const st = () => ({ canUndo: d.canUndo, canRedo: d.canRedo, undo: d.undoLabel, redo: d.redoLabel, dirty: d.dirty, views: d.m.views.map((v) => v.id), seq: d.m.seq });
  log.push(st());
  d.edit('add one', (m) => M.addView(m, { name: 'one' })); log.push(st());
  d.edit('add two', (m) => M.addView(m, { name: 'two' })); log.push(st());
  try { d.edit('boom', (m) => { M.addView(m, { name: 'three' }); throw new Error('nope'); }); } catch (e) { log.push({ threw: e.message }); } log.push(st());
  d.edit('rename', (m) => M.renameView(m, 'v1', 'First')); log.push(st());
  d.edit('remove', (m) => M.removeView(m, 'v2')); log.push(st());
  log.push({ undone: d.undo() }); log.push(st());
  log.push({ undone: d.undo() }); log.push(st());
  log.push({ redone: d.redo() }); log.push(st());
  d.edit('after redo', (m) => M.addView(m, { name: 'x' })); log.push(st());
  log.push({ redone: d.redo() });
  log.push({ u1: d.undo(), u2: d.undo(), u3: d.undo(), u4: d.undo() }); log.push(st());
  log.push({ view: d.view('v1')?.name ?? null, none: d.view('zz') });
  log.push({ json: d.toJSON().length });
  return log;
});
S0.save();
