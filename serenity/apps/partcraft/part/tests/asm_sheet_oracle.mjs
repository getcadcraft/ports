// Oracle for asm-sheet.js (0.17.0): the scene (parts as one mesh and as pieces), which part is seen where (hitInstance), a view point
// as a point of its part, the automatic balloons, the exploded chain lines and the fastener parts.
//   node tests/asm_sheet_oracle.mjs <app dir> tests/data/asm_sheet_oracle.json
import { setup } from './fp19b/common.mjs';
const S0 = await setup(process.argv);
const { run, imp } = S0;
const AS = await imp('asm-sheet.js');

// a part's mesh from a definition: { box: [x0,y0,z0,x1,y1,z1] } or { tris: [[a,b,c]…] }
const boxMesh = ([x0, y0, z0, x1, y1, z1]) => ({
  positions: [x0, y0, z0, x1, y0, z0, x1, y1, z0, x0, y1, z0, x0, y0, z1, x1, y0, z1, x1, y1, z1, x0, y1, z1],
  indices: [0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7, 3, 1, 2, 6, 1, 6, 5],
});
const meshOfDef = (d) => (d.box ? boxMesh(d.box) : { positions: d.tris.flat(2), indices: d.tris.map((_, i) => [i * 3, i * 3 + 1, i * 3 + 2]).flat() });
const trans = (x, y, z) => [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, x, y, z, 1];
const rotZ = (a, x, y, z) => [Math.cos(a), Math.sin(a), 0, 0, -Math.sin(a), Math.cos(a), 0, 0, 0, 0, 1, 0, x, y, z, 1];
const arr = (x) => Array.from(x);
const digest = (a) => { const x = arr(a); let s = 0, w = 0; for (let i = 0; i < x.length; i++) { s += x[i]; w += x[i] * (1 + (i % 7)); } return { n: x.length, sum: s, wsum: w }; };

// the scenes: parts, instances (id, part), worlds, and the exploded places
const SCENES = {
  stack: {
    parts: { a: { box: [0, 0, 0, 10, 10, 10] }, b: { box: [0, 0, 0, 6, 6, 6] }, c: { box: [0, 0, 0, 4, 4, 20] }, e: { tris: [[[0, 0, 0], [5, 0, 0], [5, 0, 5]]] }, z: {} },
    instances: [['i1', 'a'], ['i2', 'b'], ['i3', 'c'], ['i4', 'b'], ['i5', 'e'], ['i6', 'z'], ['i7', 'a']],
    world: { i1: trans(0, 0, 0), i2: trans(2, 2, 10), i3: trans(20, 0, 0), i4: trans(2, 2, 10.5), i5: trans(40, 0, 0), i6: trans(0, 0, 0) },
    shown: null,
  },
  exploded: {
    parts: { a: { box: [0, 0, 0, 10, 10, 10] }, b: { box: [0, 0, 0, 6, 6, 6] }, c: { box: [0, 0, 0, 4, 4, 20] } },
    instances: [['i1', 'a'], ['i2', 'b'], ['i3', 'c']],
    world: { i1: trans(0, 0, 0), i2: trans(2, 2, 10), i3: trans(11, 0, 0) },
    shown: { i1: trans(0, 0, 0), i2: trans(2, 2, 30), i3: trans(40, 0, 0) },
  },
  same: {
    parts: { a: { box: [0, 0, 0, 10, 10, 10] } },
    instances: [['i1', 'a'], ['i2', 'a']],
    world: { i1: trans(0, 0, 0), i2: trans(30, 0, 0) },
    shown: { i1: trans(0, 0, 0), i2: trans(30, 0, 0) },
  },
  tilted: {
    parts: { a: { box: [-5, -3, -2, 5, 3, 2] }, b: { box: [0, 0, 0, 3, 3, 3] } },
    instances: [['i1', 'a'], ['i2', 'b']],
    world: { i1: rotZ(0.6, 5, 5, 0), i2: rotZ(-0.3, 8, 4, 2) },
    shown: { i1: rotZ(0.6, 5, 5, 0), i2: rotZ(-0.3, 8, 4, 12) },
  },
  empty: { parts: {}, instances: [], world: {}, shown: null },
  nomesh: { parts: { a: { box: [0, 0, 0, 1, 1, 1] } }, instances: [['i1', 'a'], ['i2', 'q']], world: { i1: trans(0, 0, 0), i2: trans(1, 1, 1) }, shown: null },
};
const toMap = (o) => new Map(Object.entries(o).map(([k, v]) => [k, v]));
const build = (name) => {
  const d = SCENES[name];
  const builds = new Map(Object.entries(d.parts).map(([pid, def]) => [pid, { mesh: Object.keys(def).length ? meshOfDef(def) : { positions: [], indices: [] } }]));
  // a part with an empty mesh object still has a (truthy) mesh: the scene keeps it as an empty piece
  const asm = { name: 'T', parts: Object.fromEntries(Object.keys(d.parts).map((p) => [p, {}])), instances: d.instances.map(([id, part]) => ({ id, part })) };
  const world = toMap(d.world);
  // a place that is the same as the part's own is the same array (the JS compares identity; the Rust port compares values)
  const shown = d.shown ? new Map(Object.entries(d.shown).map(([k, v]) => [k, JSON.stringify(v) === JSON.stringify(d.world[k]) ? world.get(k) : v])) : null;
  return { asm, builds, world, shown };
};
const sceneOf = (name) => { const b = build(name); return AS.asmScene(b.asm, b.builds, b.world, b.shown); };
const sceneFor = {};
for (const name of Object.keys(SCENES)) {
  run('scene', { name, def: SCENES[name] }, () => {
    const s = sceneOf(name); sceneFor[name] = s;
    return {
      instances: s.instances.map((i) => i.id), moved: s.shown !== s.world, bbox: s.bbox, mesh: { pos: digest(s.mesh.positions), idx: digest(s.mesh.indices) },
      shownMesh: s.shownMesh === s.mesh ? null : { pos: digest(s.shownMesh.positions), idx: digest(s.shownMesh.indices) },
      pieces: s.mesh.pieces.map((p) => ({ part: p.part, inst: p.inst, pos: digest(p.positions), idx: digest(p.indices) })),
      fasteners: s.fasteners,
    };
  });
}

// the views
const VIEW = {
  front: { id: 'front', basis: { right: [1, 0, 0], up: [0, 1, 0], dir: [0, 0, 1] } },
  top: { id: 'top', basis: { right: [1, 0, 0], up: [0, 0, -1], dir: [0, 1, 0] } },
  right: { id: 'right', basis: { right: [0, 0, -1], up: [0, 1, 0], dir: [1, 0, 0] } },
  iso: { id: 'iso', basis: { right: [0.7071067811865476, 0, -0.7071067811865476], up: [-0.40824829046386296, 0.8164965809277261, -0.40824829046386296], dir: [0.5773502691896258, 0.5773502691896258, 0.5773502691896258] } },
};
const mkMap = (v) => {
  const m = { id: v.id, basis: v.basis ?? undefined, kind: v.kind, unfold: v.unfold, x: v.x ?? 20, y: v.y ?? 20, w: v.w ?? 100, h: v.h ?? 80 };
  const s = v.s ?? 1, ox = v.ox ?? 30, oy = v.oy ?? 90;
  m.toSheet = (u, w) => [ox + u * s, oy - w * s];
  m.modelToSheet = (p) => { const b = v.basis; return m.toSheet(p[0] * b.right[0] + p[1] * b.right[1] + p[2] * b.right[2], p[0] * b.up[0] + p[1] * b.up[1] + p[2] * b.up[2]); };
  if (v.hiddenRect) m.hidden = (u, w) => u >= v.hiddenRect[0] && w >= v.hiddenRect[1] && u <= v.hiddenRect[2] && w <= v.hiddenRect[3];
  if (v.bodyHide) m.bodyHide = new Set(v.bodyHide);
  return m;
};
const V = (name, extra = {}) => ({ ...VIEW[name], ...extra });

// canBalloon
for (const v of [V('front'), V('front', { kind: 'section' }), V('front', { kind: 'flat' }), V('front', { unfold: true }), { id: 'x' }, V('front', { kind: 'view' })]) run('canBalloon', { view: v }, () => AS.canBalloon(mkMap(v)));

// hitInstance: grids of points on every scene and view
const grid = (x0, y0, x1, y1, n) => { const o = []; for (let i = 0; i <= n; i++) for (let j = 0; j <= n; j++) o.push([x0 + (x1 - x0) * i / n, y0 + (y1 - y0) * j / n]); return o; };
const hitOut = (h) => (h ? { inst: h.inst, point: h.point, uv: h.uv } : null);
for (const [scene, view, box, n] of [['stack', 'front', [-3, -3, 52, 25], 12], ['stack', 'top', [-3, -23, 52, 3], 10], ['stack', 'right', [-23, -3, 3, 25], 8], ['stack', 'iso', [-12, -10, 36, 22], 10], ['exploded', 'iso', [-12, -10, 36, 36], 10], ['exploded', 'front', [-3, -3, 45, 35], 10], ['same', 'front', [-3, -3, 45, 12], 9], ['tilted', 'top', [-5, -15, 20, 5], 10], ['tilted', 'iso', [-6, -6, 14, 14], 8], ['empty', 'front', [0, 0, 1, 1], 2], ['nomesh', 'front', [-1, -1, 3, 3], 3]]) {
  const s = sceneOf(scene);
  for (const [u, v] of grid(...box, n)) run('hitInstance', { scene, view, uv: [u, v] }, () => hitOut(AS.hitInstance(s, mkMap(V(view)), [u, v])));
}
{
  const s = sceneOf('stack');
  for (const [uv, reach] of [[[11, 5], 3], [[11, 5], 0], [[11.5, 5], 2], [[16, 5], 4], [[16, 5], 8], [[25, 12], 5], [[-4, -4], 10], [[100, 100], 3], [[19, 2], 1.2]]) run('hitInstance', { scene: 'stack', view: 'front', uv, reach }, () => hitOut(AS.hitInstance(s, mkMap(V('front')), uv, reach)));
  for (const v of [V('front', { kind: 'section' }), V('front', { unfold: true }), { id: 'front' }, V('front', { bodyHide: ['i1'] }), V('front', { bodyHide: ['i2', 'i4'] }), V('front', { bodyHide: ['i1', 'i2', 'i3', 'i4', 'i5', 'i7'] })]) for (const uv of [[5, 5], [4, 12], [22, 10]]) run('hitInstance', { scene: 'stack', view: v, uv }, () => hitOut(AS.hitInstance(s, mkMap(v), uv)));
}
// localPoint
for (const [scene, viewId, inst, point] of [['stack', 'front', 'i2', [3, 3, 16]], ['stack', 'iso', 'i2', [3, 3, 16]], ['exploded', 'iso', 'i2', [3, 3, 36]], ['exploded', 'front', 'i2', [3, 3, 36]], ['tilted', 'top', 'i1', [7, 6, 2]], ['tilted', 'iso', 'i2', [8.123456789, 4.987654321, 12.3333333]], ['same', 'right', 'i2', [1, 2, 3]], ['stack', 'front', 'i3', [0.000004, 1e-6, -0.000006]]]) {
  const s = sceneOf(scene);
  run('localPoint', { scene, viewId, inst, point }, () => AS.localPoint(s, viewId, inst, point));
}
// trailSegs
for (const [view, trails] of [['iso', [[[0, 0, 0], [0, 0, 20], [10, 0, 20]], [[1, 1, 1], [2, 2, 2]]]], ['front', [[[0, 0, 0]]]], ['front', []], ['iso', [[[5, 5, 5], [6, 6, 6], [7, 7, 7], [8, 8, 8]]]]]) run('trailSegs', { view, trails }, () => AS.trailSegs(mkMap(V(view)), trails));
run('trailSegs', { view: 'front', trails: null }, () => AS.trailSegs(mkMap(V('front')), null));
// fastenerParts
for (const parts of [{}, { a: { fastener: { kind: 'screw' } }, b: {}, c: { part: { stdPart: { family: 'iso4017' } } }, d: { part: { stdPart: { family: 'iso4032' } } }, e: { part: { stdPart: { family: 'iso7089' } } }, f: { part: { stdPart: { family: 'din912' } } }, g: { part: {} }, h: { fastener: {}, part: { stdPart: { family: 'asme-hex-nut' } } }, i: { part: { stdPart: { family: 'iso4014' } } }, j: { part: { stdPart: { family: 'asme-hex-bolt' } } }, k: { part: { stdPart: {} } }, l: { fastener: { kind: '' } }, m: { part: { stdPart: { family: 'constructor' } } }}]) run('fastenerParts', { parts }, () => AS.fastenerParts({ parts }));
run('fastenerParts', { parts: null }, () => AS.fastenerParts({}));

// autoBalloons
const sheetOf = (maps, items = [], w = 420, h = 297) => ({ maps, items, w, h });
const infoOf = (bom, o = {}, scene) => {
  const info = { bom: bom.map(([pid, name]) => ({ pid, name })) };
  if (o.listed) info.listed = new Set(o.listed);
  if (o.keyBy) { const s = sceneOf(scene); const m = new Map(o.keyBy); info.keyOf = (id) => m.get(id) ?? null; }
  return info;
};
const AB = [
  { scene: 'stack', view: 'front', bom: [['a', 'Plate'], ['b', 'Block'], ['c', 'Post'], ['e', 'Tri']], items: [] },
  { scene: 'stack', view: 'front', bom: [['a', 'Plate'], ['b', 'Block'], ['c', 'Post'], ['e', 'Tri']], items: [{ kind: 'balloon', inst: 'i1' }] },
  { scene: 'stack', view: 'front', bom: [['a', 'Plate'], ['b', 'Block'], ['c', 'Post']], items: [{ kind: 'balloon', inst: 'i1' }, { kind: 'balloon', inst: 'i3' }, { kind: 'balloon', inst: 'nobody' }], sheetItems: [{ kind: 'balloon', box: [30, 60, 38, 68] }, { kind: 'partslist', box: [200, 100, 300, 200] }, { kind: 'note', box: [0, 0, 20, 20] }, { kind: 'table', box: [50, 200, 100, 250] }, { kind: 'balloon' }] },
  { scene: 'stack', view: 'top', bom: [['a', 'Plate'], ['b', 'Block'], ['c', 'Post']], items: [] },
  { scene: 'stack', view: 'right', bom: [['a', 'Plate'], ['b', 'Block'], ['c', 'Post']], items: [] },
  { scene: 'stack', view: 'iso', bom: [['a', 'Plate'], ['b', 'Block'], ['c', 'Post']], items: [] },
  { scene: 'exploded', view: 'iso', bom: [['a', 'A'], ['b', 'B'], ['c', 'C']], items: [] },
  { scene: 'exploded', view: 'front', bom: [['a', 'A'], ['b', 'B'], ['c', 'C']], items: [] },
  { scene: 'same', view: 'front', bom: [['a', 'Plate']], items: [] },
  { scene: 'same', view: 'front', bom: [['a', 'Plate']], items: [{ kind: 'balloon', inst: 'i2' }] },
  { scene: 'tilted', view: 'top', bom: [['a', 'Big'], ['b', 'Small']], items: [] },
  { scene: 'tilted', view: 'iso', bom: [['a', 'Big'], ['b', 'Small']], items: [] },
  { scene: 'stack', view: 'front', bom: [['a', 'Plate'], ['b', 'Block'], ['c', 'Post']], items: [], listed: ['a', 'c'] },
  { scene: 'stack', view: 'front', bom: [['a', 'Plate'], ['b', 'Block'], ['c', 'Post']], items: [{ kind: 'balloon', inst: 'i1' }], keyBy: [['i1', 'k1'], ['i2', 'b'], ['i3', 'c'], ['i4', 'b']], listed: ['a', 'b', 'c'], note: 'keyOf maps i1 to a key no row has' },
  { scene: 'stack', view: 'front', bom: [['k1', 'Plate'], ['b', 'Block'], ['c', 'Post']], items: [{ kind: 'balloon', inst: 'i1' }], keyBy: [['i1', 'k1'], ['i7', 'k1'], ['i2', 'b'], ['i3', 'c']] },
  { scene: 'stack', view: 'front', bom: [['a', 'Plate'], ['b', 'Block'], ['c', 'Post']], items: [], view2: { hiddenRect: [-1, -1, 12, 12] } },
  { scene: 'stack', view: 'front', bom: [['a', 'Plate'], ['b', 'Block'], ['c', 'Post']], items: [], view2: { bodyHide: ['i1', 'i7'] } },
  { scene: 'stack', view: 'front', bom: [['a', 'Plate']], items: [], view2: { kind: 'section' } },
  { scene: 'stack', view: 'front', bom: [['a', 'Plate']], items: [], missingMap: true },
  { scene: 'stack', view: 'front', bom: [['a', 'Plate'], ['b', 'Block'], ['c', 'Post']], items: [], view2: { x: 0, y: 0, w: 60, h: 40, s: 2, ox: 10, oy: 40 }, sheet: [60, 60] },
  { scene: 'stack', view: 'front', bom: [['a', 'Plate'], ['b', 'Block'], ['c', 'Post']], items: [], view2: { x: 100, y: 100, w: 50, h: 50, s: 8, ox: 110, oy: 140 } },
  { scene: 'empty', view: 'front', bom: [['a', 'Plate']], items: [] },
  { scene: 'nomesh', view: 'front', bom: [['a', 'Plate'], ['q', 'Ghost']], items: [] },
];
for (const c of AB) {
  const s = sceneOf(c.scene);
  const v = V(c.view, c.view2 ?? {});
  const sheetBase = c.sheet ? sheetOf({}, c.sheetItems ?? [], c.sheet[0], c.sheet[1]) : sheetOf({}, c.sheetItems ?? []);
  const sheet = { ...sheetBase, maps: c.missingMap ? {} : { [c.view]: mkMap(v) } };
  run('autoBalloons', { ...c, viewDef: v, sheetW: sheet.w, sheetH: sheet.h }, () => {
    const info = infoOf(c.bom, c, c.scene);
    const r = AS.autoBalloons(s, info, { items: c.items }, sheet, c.view);
    return { made: r.made, hidden: r.hidden, already: r.already, wrongView: r.wrongView ?? false, keys: Object.keys(r) };
  });
}
run('autoBalloons', { note: 'drawing has no items', scene: 'stack', view: 'front', bom: [['a', 'Plate']], viewDef: V('front'), sheetW: 420, sheetH: 297 }, () => { const s = sceneOf('stack'); const r = AS.autoBalloons(s, { bom: [{ pid: 'a', name: 'Plate' }] }, {}, sheetOf({ front: mkMap(V('front')) }), 'front'); return { made: r.made, hidden: r.hidden, already: r.already, wrongView: r.wrongView ?? false, keys: Object.keys(r) }; });
S0.save();
