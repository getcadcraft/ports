// node section_layers_oracle.mjs > section_layers_oracle.json   (run from the CadCraft 0.17.0 `app/` folder's parent)
// Runs app/m3d/section-layers.js (with view-cut.js, earcut.js, section-styles.js) over solids and hostile inputs.
const APP = process.env.CC_APP || 'cadcraft-0.17.0/app';
const L = await import(APP + '/m3d/section-layers.js');

function mkdef(verts, faces, soft = []) {
  const d = { verts: new Map(), faces: new Map(), edges: new Map(), insts: new Map() };
  verts.forEach((v, i) => d.verts.set(i + 1, v));
  faces.forEach((l, i) => d.faces.set(i + 1, { loops: Array.isArray(l[0]) ? l : [l] }));
  soft.forEach((s, i) => d.edges.set(i + 1, { a: s[0], b: s[1], soft: true }));
  return d;
}
function box(x, y, z) {
  const v = [[0,0,0],[x,0,0],[x,y,0],[0,y,0],[0,0,z],[x,0,z],[x,y,z],[0,y,z]];
  const f = [[1,4,3,2],[5,6,7,8],[1,2,6,5],[2,3,7,6],[3,4,8,7],[4,1,5,8]];
  return [v, f, []];
}
function wall(n, r0, r1, h) {
  const v = [], f = [], soft = [];
  for (let i = 0; i <= n; i++) { const a = (Math.PI / 2) * i / n; v.push([r0 * Math.cos(a), r0 * Math.sin(a), 0]); }
  for (let i = 0; i <= n; i++) { const a = (Math.PI / 2) * i / n; v.push([r1 * Math.cos(a), r1 * Math.sin(a), 0]); }
  for (let i = 0; i <= n; i++) v.push([v[i][0], v[i][1], h]);
  for (let i = 0; i <= n; i++) v.push([v[n + 1 + i][0], v[n + 1 + i][1], h]);
  const A = (i) => i + 1, B = (i) => n + 1 + i + 1, C = (i) => 2 * (n + 1) + i + 1, D = (i) => 3 * (n + 1) + i + 1;
  for (let i = 0; i < n; i++) f.push([A(i), A(i + 1), C(i + 1), C(i)]);       // inner skin
  for (let i = 0; i < n; i++) f.push([B(i), D(i), D(i + 1), B(i + 1)]);       // outer skin
  for (let i = 0; i < n; i++) f.push([C(i), C(i + 1), D(i + 1), D(i)]);       // top
  for (let i = 0; i < n; i++) f.push([A(i), B(i), B(i + 1), A(i + 1)]);       // bottom
  f.push([A(0), C(0), D(0), B(0)]);                                           // end 1
  f.push([A(n), B(n), D(n), C(n)]);                                           // end 2
  for (let i = 1; i < n; i++) { soft.push([A(i), C(i)]); soft.push([B(i), D(i)]); }
  return [v, f, soft];
}
const ser = (d) => ({ verts: [...d.verts.values()], faces: [...d.faces.values()].map((f) => f.loops), soft: [...d.edges.values()].map((e) => [e.a, e.b]) });
const R = (x) => (typeof x === 'number' ? (Number.isFinite(x) ? x : String(x)) : x);
const fl = (a) => a.map(R);
const ident = [1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,0,1];
const rotz = (a, tx = 0, ty = 0, tz = 0) => [Math.cos(a), Math.sin(a), 0, 0, -Math.sin(a), Math.cos(a), 0, 0, 0, 0, 1, 0, tx, ty, tz, 1];
const mirror = [-1,0,0,0, 0,1,0,0, 0,0,1,0, 0.5,0,0,1];

const solids = {
  box: mkdef(...box(2, 1, 0.5)),
  slab: mkdef(...box(4, 3, 0.3)),
  wall: mkdef(...wall(8, 2, 2.3, 1)),
  open: mkdef(...(() => { const [v, f] = box(1, 1, 1); return [v, f.slice(0, 5), []]; })()),
  empty: mkdef([], [], []),
};
const out = { solids: {}, clean: {}, layers: {}, cases: [] };
for (const [k, d] of Object.entries(solids)) out.solids[k] = ser(d);

// cleaning (untrusted input)
const hostile = [
  null, 5, 'x', [], {}, [{ thickness: 0.1 }], [{ thickness: 0.1 }, { thickness: 0.2 }],
  [{ thickness: 'rest' }, { thickness: 'rest' }, { thickness: 1 }],
  [{ thickness: 0 }, { thickness: 2000 }, { thickness: 1e-5 }, { thickness: 1000 }, { thickness: NaN }],
  [{ thickness: 0.1, material: 'mat:a-b1' }, { thickness: 0.2, material: 'mat:-bad' }, { thickness: 0.3, material: 'mat:' + 'a'.repeat(40) }, { thickness: 0.3, material: 'mat:' + 'a'.repeat(41) }, { thickness: 0.4, material: 'mat:A' }],
  [{ thickness: 0.1, name: '  a\u0001b\u007f c  ' }, { thickness: 0.2, name: 'x'.repeat(90) }, { thickness: 0.2, name: 7 }, null, 3, [1]],
  Array.from({ length: 20 }, (_, i) => ({ thickness: 0.01 * (i + 1) })),
  [{ thickness: '1' }, { thickness: 0.5 }, { thickness: 0.5 }],
];
out.clean.layers = hostile.map((h) => L.cleanLayers(h));
out.clean.layers_in = hostile.map((h) => (h === undefined ? null : h)).map((h) => (typeof h === 'number' && !Number.isFinite(h) ? null : h));
const bus = [
  [{ name: 'A', layers: hostile[6] }, { name: 'A', layers: hostile[6] }, { name: ' B ', layers: hostile[9] }, { name: '', layers: hostile[6] }, { layers: hostile[6] }, null, { name: 'C', layers: [] }],
  'nope', null,
];
out.clean.bu_in = bus;
out.clean.bu = bus.map((b) => L.cleanBuildUps(b));
const assigns = [
  null, 5, {}, { name: '' }, { name: 'A' }, { name: 'A', from: { p: [0, 0, 0], n: [0, 0, 0] } }, { name: 'A', from: { p: [0, 0, 0], n: [0, 0, 2] }, flip: true },
  { name: 'A', from: { p: [0, 0, 1e9], n: [0, 0, 1] } }, { name: 'A', from: { p: [1, 2], n: [0, 0, 1] }, flip: 1 }, { name: ' Q\u0002 ', from: { p: [1, 2, 3], n: [3, 0, 4] }, flip: true },
];
out.clean.as_in = assigns;
out.clean.as = assigns.map((a) => L.cleanAssign(a));
out.clean.written = assigns.map((a) => { const c = L.cleanAssign(a); return c ? L.writeAssign(c) : null; });
out.clean.bu_written = L.writeBuildUps(out.clean.bu[0]);

// model-level helpers
{
  const model = { buildUps: [], defs: new Map(), root: null };
  const dA = { insts: new Map([[1, { buildUp: { name: 'W' } }], [2, {}]]), buildUp: { name: 'W' } };
  model.defs.set('d', dA); model.root = dA;
  const lay = [{ thickness: 0.1 }, { thickness: 0.2, material: 'mat:x' }];
  const res = [];
  res.push(L.addBuildUp(model, 'W', lay));
  res.push(L.addBuildUp(model, 'W', lay));
  res.push(L.addBuildUp(model, '  ', lay));
  res.push(L.addBuildUp(model, 'W', [{ thickness: 1 }]));
  res.push(L.addBuildUp(model, 'x'.repeat(70), lay));
  res.push(L.addBuildUp(model, 'x'.repeat(70), lay));
  res.push(L.setLayers(model, 'W', [{ thickness: 3 }, { thickness: 'rest' }]));
  res.push(L.setLayers(model, 'nope', lay));
  res.push(L.setLayers(model, 'W', []));
  res.push(L.renameBuildUp(model, 'W', 'W 2'));
  res.push(L.renameBuildUp(model, 'W', 'Z'));
  res.push(L.renameBuildUp(model, 'W 2', 'W 2'));
  res.push(L.renameBuildUp(model, 'W 2', '  '));
  res.push(L.renameBuildUp(model, 'W 2', 'Build-up'));
  res.push(L.renameBuildUp(model, 'W 2', ' Roof '));
  out.model = { results: res, buildUps: model.buildUps, defAssign: dA.buildUp, instAssign: dA.insts.get(1).buildUp, byName: [L.buildUpByName(model, 'Roof'), L.buildUpByName(model, 'zz')],
    assignOf: [L.assignOf({ buildUp: { name: 'a' } }, { buildUp: { name: 'b' } }), L.assignOf({ buildUp: { name: 'a' } }, {}), L.assignOf({}, null), L.assignOf(null, null)],
    names: ['', '  ', 'W', 'Roof', 'x'.repeat(80)].map((n) => L.freeName(model, n)) };
  const full = { buildUps: [] };
  let made = 0; for (let i = 0; i < 205; i++) if (L.addBuildUp(full, 'n' + i, lay)) made++;
  out.model.full = { made, len: full.buildUps.length, last: full.buildUps[full.buildUps.length - 1].name };
}

// intervals
const bus1 = [
  { layers: [{ thickness: 0.1, material: 'mat:a', name: 'one' }, { thickness: 0.2 }] },
  { layers: [{ thickness: 0.1, material: 'mat:a' }, { thickness: 'rest', material: 'mat:b' }, { thickness: 0.05 }] },
  { layers: [{ thickness: 'rest' }, { thickness: 0.3 }] },
  { layers: [{ thickness: 5 }, { thickness: 6 }] },
  { layers: [{ thickness: 0.1 }, { thickness: 0.1 }, { thickness: 'rest' }] },
];
out.intervals = [];
for (const b of bus1) for (const total of [0.5, 0.25, 0.3, 0.05, 0, 10, NaN]) for (const flip of [false, true]) {
  const iv = L.intervals(b, total, flip);
  out.intervals.push({ b, total: R(total), flip, iv: iv.map((i) => ({ d0: R(i.d0), d1: R(i.d1), material: i.material, name: i.name, layer: i.layer, thickness: R(i.thickness) })) });
}

// small helpers
out.small = {
  area: L.polysArea([[[0,0,0],[1,0,0],[1,1,0],[0,1,0]], [[0,0,1],[2,0,1],[2,2,1]]], [0, 0, 1]),
};

// reference surface, bands, volumes
const cases = [
  ['box', 'box', ident, null, 1], ['box', 'box', rotz(0.7, 3, 2, 1), null, 2], ['box', 'box', mirror, null, 3], ['slab', 'slab', ident, null, 0],
  ['wall', 'wall', ident, null, 1], ['wall', 'wall', rotz(1.1, 1, 1, 0), null, 2], ['wall', 'wall', mirror, null, 3],
  ['open', 'open', ident, null, 0], ['empty', 'empty', ident, null, 0],
];
const sumTris = (tris) => { let s = 0, w = 0; tris.forEach((t, i) => t.forEach((p) => p.forEach((x, k) => { s += x; w += x * ((i % 7) + 1) * (k + 1); }))); return { len: tris.length, sum: s, wsum: w }; };
for (const [key, name, wm, _x, bi] of cases) {
  const def = solids[name];
  const entry = { key, wm, isSolid: L.isSolid(def) };
  const wt = L.worldTris(def, wm);
  entry.world = def.faces.size ? { ...sumTris(wt.tris), sign: wt.sign } : null;
  entry.sf = [...def.faces.keys()].map((id) => L.surfaceFaces(def, id));
  const df = L.defaultFrom(def);
  entry.defaultFrom = df;
  entry.findDefault = df ? L.findFace(def, df) : null;
  entry.findNone = L.findFace(def, { p: [100, 100, 100], n: [0, 0, 1] });
  entry.findNull = L.findFace(def, null);
  entry.pointOn = def.faces.size ? [...def.faces.values()].map((f) => L.pointOn(def, f)) : [];
  entry.refs = [];
  const froms = [df, null].filter((x) => x);
  if (key === 'box') froms.push({ p: [1, 0.5, 0.5], n: [0, 0, 1] }, { p: [0, 0.5, 0.25], n: [-1, 0, 0] });
  if (key === 'wall') froms.push({ p: [2.3 * Math.cos(0.3), 2.3 * Math.sin(0.3), 0.5], n: [Math.cos(0.3), Math.sin(0.3), 0] }, { p: [0, 0, 1], n: [0, 0, 1] });
  for (const from of froms) {
    const rf = L.refSurface(def, wm, from);
    const e = { from, found: rf !== null };
    if (rf) {
      e.flat = rf.flat; e.total = rf.total; e.ntris = rf.tris.length;
      e.tris = sumTris(rf.tris.map((t) => t.v)); e.nsum = sumTris(rf.tris.map((t) => t.n));
      const probes = [[0, 0, 0], [0.5, 0.5, 0.2], [1, 1, 1], [2.1, 0.4, 0.5], [-1, 2, 3], [3, 3, 0.1]];
      e.depths = probes.map((p) => L.depthAt(rf, p));
      const bu = { name: 'B', layers: bus1[bi % bus1.length].layers };
      const ivs = L.intervals(bu, rf.total, false);
      e.ivs = ivs.map((i) => ({ d0: R(i.d0), d1: R(i.d1), layer: i.layer }));
      const info = { buildUp: bu, ref: rf, ivs, tris: wt.tris };
      const planes = [[{ n: [0, 0, 1], d: 0.2 }], [{ n: [0, 0, 1], d: 0.37 }, { n: [1, 0, 0], d: 5 }], [{ n: [1, 0, 0], d: 0.8 }], [{ n: [0.6, 0.8, 0], d: 1.5 }]];
      e.caps = planes.map((pl) => L.capBands(info, pl).map((c) => ({ plane: c.plane, n: c.n, nbands: c.bands.length, bands: c.bands.map((b) => ({ iv: ivs.indexOf(b.iv), np: b.polys.length, area: L.polysArea(b.polys, c.n), pts: b.polys.reduce((a, p) => a + p.length, 0) })), nlines: c.lines.length, lsum: c.lines.reduce((a, b) => a + b, 0) })));
      const v = L.volumes(info);
      e.vols = { vols: v.vols, total: v.total, about: v.about };
      const lay = L.layered({ buildUps: [bu], root: null }, def, wm, { name: 'B', from, flip: false });
      e.layered = lay ? (lay.lost ? 'lost' : { ivs: lay.ivs.length, total: lay.ref.total }) : null;
    }
    entry.refs.push(e);
  }
  const lost = L.layered({ buildUps: [{ name: 'B', layers: bus1[0].layers }] }, def, wm, { name: 'B', from: { p: [50, 50, 50], n: [0, 0, 1] } });
  entry.lost = lost ? (lost.lost ? 'lost' : 'info') : null;
  entry.unknown = L.layered({ buildUps: [] }, def, wm, { name: 'B' });
  entry.none = L.layered({ buildUps: [] }, def, wm, null);
  out.cases.push(entry);
}
// hitFace
out.hit = [];
for (const name of ['box', 'wall']) {
  const def = solids[name];
  for (const ray of [{ o: [1, 0.5, 5], d: [0, 0, -1] }, { o: [-3, 0.5, 0.25], d: [1, 0, 0] }, { o: [5, 5, 5], d: [-1, -1, -1] }, { o: [9, 9, 9], d: [1, 0, 0] }, { o: [2.2 * Math.cos(0.5), 2.2 * Math.sin(0.5), 3], d: [0, 0, -1] }]) {
    const h = L.hitFace(def, ident, ray);
    const hk = L.hitFace(def, ident, ray, (p) => p[2] < 0.6);
    out.hit.push({ name, ray, hit: h, keep: hk });
  }
}
// outline of polygons
{
  const sq = (x, y, s) => [[x, y, 0], [x + s, y, 0], [x + s, y + s, 0], [x, y + s, 0]];
  const polys = [sq(0, 0, 1), sq(1, 0, 1), sq(1, 1, 1), sq(0, 1, 1)];
  out.outline = [L.outline(polys), L.outline([sq(0, 0, 3), [[1,1,0],[1,2,0],[2,2,0],[2,1,0]]]), L.outline([sq(0, 0, 1), sq(0, 0, 1)]), L.outline([])];
}
// splitCap with explicit data
{
  const rf = { flat: { p: [0, 0, 0], n: [0, 0, 1] }, tris: [], total: 1 };
  const t = [[[0,0,-0.5],[2,0,-0.5],[0,2,-0.5]], [[2,0,-0.5],[2,2,-0.5],[0,2,-0.5]]];
  const ivs = L.intervals({ layers: [{ thickness: 0.2 }, { thickness: 0.2 }, { thickness: 0.2 }] }, 1, false);
  const rr = { flat: { p: [0, 0, 0], n: [1, 0, 0] }, tris: [], total: 1 };
  const s = L.splitCap([[[0,0,0],[2,0,0],[0,0,2]], [[2,0,0],[2,0,2],[0,0,2]]], rr, ivs, [0, 1, 0]);
  out.split = { bands: s.bands.map((b) => ({ iv: ivs.indexOf(b.iv), polys: b.polys })), lines: s.lines };
  void rf; void t;
}
process.stdout.write(JSON.stringify(out, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? String(v) : v)));
