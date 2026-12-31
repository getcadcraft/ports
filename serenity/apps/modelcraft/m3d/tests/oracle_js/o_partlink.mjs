// node o_partlink.mjs > ../data/partlink_oracle.json   (MC_APP = the ModelCraft 0.17.0 app folder; default ./app)
// partlink/index.js: matrices, meshes (weld, stats, hash, compare), base64 meshes, context meshes, prisms and solids, packages,
// updates, refs, the link book, the pset rows, takeUpdates over memoryStore; with hostile inputs (bad base64, wrong lengths, NaN).
import path from 'node:path';
const A = (process.env.MC_APP || './app').replace(/\/?$/, '/');
const P = await import(path.resolve(A + 'partlink/index.js'));
const plain = (v) => JSON.parse(JSON.stringify(v, (k, x) => (ArrayBuffer.isView(x) ? Array.from(x) : x === undefined ? null : x)));
const run = (f) => { try { return { r: plain(f()) }; } catch (e) { if (e instanceof P.PartLinkError) return { err: e.code, vars: plain(e.vars) }; return { thrown: String(e && e.name) }; } };
const out = {};
const NOW = '2026-12-30T10:00:00.000Z';
const m = (p, i) => ({ positions: Float64Array.from(p), indices: Uint32Array.from(i) });
const cube = (s = 1, o = [0, 0, 0]) => {
  const p = []; for (const z of [0, 1]) for (const y of [0, 1]) for (const x of [0, 1]) p.push(o[0] + x * s, o[1] + y * s, o[2] + z * s);
  return m(p, [0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 5, 0, 5, 4, 2, 6, 7, 2, 7, 3, 0, 4, 6, 0, 6, 2, 1, 3, 7, 1, 7, 5]);
};
const tet = m([0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 4], [0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3]);
const shuffled = (mesh) => { const I = Array.from(mesh.indices), T = []; for (let i = 0; i < I.length; i += 3) T.push([I[i + 1], I[i + 2], I[i]]); T.reverse(); return m(Array.from(mesh.positions), T.flat()); };
const open = m([0, 0, 0, 1, 0, 0, 0, 1, 0], [0, 1, 2]);
const empty = m([], []);
const mj = (x) => ({ p: Array.from(x.positions), i: Array.from(x.indices) });
const place = [0, 1, 0, 0, -1, 0, 0, 0, 0, 0, 1, 0, 1000, 2000, 300, 1];
const scale = [2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 2, 0, 5, 6, 7, 1];
// matrices
out.matrices = {
  toLocal: run(() => P.toLocalMatrix(place)), toLocalPre: run(() => P.toLocalMatrix(place, scale)),
  fromLocal: run(() => P.fromLocalMatrix(place)), fromLocalPre: run(() => P.fromLocalMatrix(place, scale)),
  singular: run(() => P.toLocalMatrix(new Array(16).fill(0))), short: run(() => P.toLocalMatrix([1, 2, 3])), nan: run(() => P.toLocalMatrix([...place.slice(0, 15), NaN])), notArray: run(() => P.toLocalMatrix(null)),
  mmul: P.mmul(place, scale), minv: P.minv(scale), place, scale,
};
// meshes
const cubeTris = []; { const c = cube(3), I = c.indices, Pp = c.positions; for (const i of I) cubeTris.push(Pp[i * 3], Pp[i * 3 + 1], Pp[i * 3 + 2]); }
const dup = [...cubeTris, 0, 0, 0, 0, 0, 0, 1, 1, 1, 0, 0, 0, 0.0004, 0, 0, 1, 1, 1];
out.localMesh = {
  plain: { tris: cubeTris, r: run(() => mj(P.localMesh(cubeTris))) },
  mapped: { tris: cubeTris, r: run(() => mj(P.localMesh(cubeTris, P.toLocalMatrix(place)))) },
  collapsed: { tris: dup, r: run(() => mj(P.localMesh(dup))) },
  tol: { tris: dup, tol: 0.5, r: run(() => mj(P.localMesh(dup, null, { tol: 0.5 }))) },
  ragged: { tris: [1, 2, 3, 4], r: run(() => P.localMesh([1, 2, 3, 4])) },
  nan: { tris: [0, 0, 0, 1, 0, 0, NaN, 1, 0], r: run(() => P.localMesh([0, 0, 0, 1, 0, 0, NaN, 1, 0])) },
  empty: { tris: [], r: run(() => mj(P.localMesh([]))) },
};
const meshes = { cube: cube(), cubeBig: cube(1000, [5, 5, 5]), tet, open, empty, shuffledCube: shuffled(cube()), cubeMoved: cube(1, [0.004, 0, 0]), cubeFar: cube(1, [10, 0, 0]) };
out.meshes = {};
for (const [k, v] of Object.entries(meshes)) out.meshes[k] = { m: mj(v), stats: plain(P.meshStats(v)), hash: P.meshHash(v), hash1: P.meshHash(v, { q: 1 }), mapped: mj(P.mapMesh(v, scale)) };
out.compare = {};
for (const [a, b] of [['cube', 'shuffledCube'], ['cube', 'cubeMoved'], ['cube', 'cubeFar'], ['cube', 'tet'], ['empty', 'cube'], ['cube', 'empty'], ['open', 'open']]) out.compare[a + '|' + b] = plain(P.compareMeshes(meshes[a], meshes[b]));
out.compare.tolBig = plain(P.compareMeshes(meshes.cube, meshes.cubeMoved, { tol: 0.1 }));
// base64 meshes
const enc = (x, o) => P.encodeMesh(x, o);
out.codec = { enc64: plain(enc(meshes.tet)), enc32: plain(enc(meshes.cubeBig, { f32: true })), enc32frac: plain(enc(m([0.1, 0.2, 0.3, 1.1, 2.2, 3.3, -0.7, 8.8, 9.9], [0, 1, 2]), { f32: true })) };
const dec = (x, o) => run(() => mj(P.decodeMesh(x, o)));
const e64 = plain(enc(meshes.tet)), e32 = out.codec.enc32;
out.decode = {
  ok64: { m: e64, r: dec(e64) }, ok32: { m: e32, r: dec(e32) }, null: { m: null, r: dec(null) }, notObject: { m: 5, r: dec(5) },
  badNv: { m: { ...e64, nv: 1.5 }, r: dec({ ...e64, nv: 1.5 }) }, negNt: { m: { ...e64, nt: -1 }, r: dec({ ...e64, nt: -1 }) }, badF: { m: { ...e64, f: 16 }, r: dec({ ...e64, f: 16 }) },
  tooBig: { m: e64, max: 2, r: dec(e64, { maxTriangles: 2 }) }, badChars: { m: { ...e64, v: '!!!!' }, r: dec({ ...e64, v: '!!!!' }) }, badLen: { m: { ...e64, v: 'AAA' }, r: dec({ ...e64, v: 'AAA' }) },
  notString: { m: { ...e64, v: 5 }, r: dec({ ...e64, v: 5 }) }, wrongBytes: { m: { ...e64, nv: 5 }, r: dec({ ...e64, nv: 5 }) },
  badIndex: { m: { ...e64, nv: 3, v: P.encodeMesh(m([0, 0, 0, 1, 0, 0, 0, 1, 0], [0])).v, i: P.encodeMesh(m([0, 0, 0], [0, 1, 7])).i, nt: 1 }, r: dec({ nv: 3, nt: 1, f: 64, v: P.encodeMesh(m([0, 0, 0, 1, 0, 0, 0, 1, 0], [0])).v, i: P.encodeMesh(m([0, 0, 0], [0, 1, 7])).i }) },
  nanFloat: { m: null, r: dec({ nv: 1, nt: 0, f: 64, v: P.encodeMesh(m([NaN, 0, 0], [])).v, i: '' }), mm: { nv: 1, nt: 0, f: 64, v: P.encodeMesh(m([NaN, 0, 0], [])).v, i: '' } },
  empty: { m: { nv: 0, nt: 0, f: 64, v: '', i: '' }, r: dec({ nv: 0, nt: 0, f: 64, v: '', i: '' }) },
  padEq: { m: { nv: 0, nt: 0, f: 64, v: '====', i: '' }, r: dec({ nv: 0, nt: 0, f: 64, v: '====', i: '' }) },
};
// context meshes
const box = (mesh) => P.meshStats(mesh).box;
const cubeW = Array.from(cubeTris);
const els = [
  { id: 'wall-1', name: 'Wall', cls: 'IfcWall', box: box(cube(1, [2, 0, 0])), mesh: cube(1, [2, 0, 0]) },
  { id: 'slab', name: 'Slab', cls: 'IfcSlab', box: [0, 0, -1, 3, 3, 0], tris: cubeW },
  { id: 9, name: 'x'.repeat(300), cls: 'C'.repeat(100), box: [5, 0, 0, 6, 1, 1], mesh: cube(1, [5, 0, 0]) },
  { id: 'far', name: 'Far', cls: 'IfcBeam', box: [9000, 0, 0, 9001, 1, 1], mesh: cube(1, [9000, 0, 0]) },
  { id: 'empty', name: 'E', cls: 'X', box: [2, 2, 2, 3, 3, 3], tris: [] },
];
const ctxJ = (r) => ({ meshes: r.meshes.map((c) => ({ id: c.id, name: c.name, cls: c.cls, mesh: mj(c.mesh) })), omitted: r.omitted, outside: r.outside, triangles: r.triangles });
const cj = (o) => run(() => ctxJ(P.contextMeshes(els, [0, 0, 0, 1, 1, 1], o)));
out.context = { elements: els.map((e) => ({ id: String(e.id), name: e.name, cls: e.cls, box: e.box, tris: e.tris ?? null, mesh: e.mesh ? mj(e.mesh) : null })),
  cases: { default: { o: {}, r: cj({}) }, radius: { o: { radius: 6 }, r: cj({ radius: 6 }) }, budget: { o: { radius: 6, budget: 14 }, r: cj({ radius: 6, budget: 14 }) }, max: { o: { radius: 6, max: 1 }, r: cj({ radius: 6, max: 1 }) },
    toLocal: { o: { radius: 6, toLocal: scale }, r: cj({ radius: 6, toLocal: scale }) }, skip: { o: { radius: 6, skipId: 'wall-1' }, r: cj({ radius: 6, skip: (e) => e.id === 'wall-1' }) } } };
// prisms and solids
const sq = [[0, 0], [10, 0], [10, 10], [0, 10]], sqCw = [...sq].reverse(), hole = [[2, 2], [2, 4], [4, 4], [4, 2]], holeCcw = [...hole].reverse();
const pr = (o = {}) => ({ origin: [1, 2, 3], x: [1, 0, 0], n: [0, 0, 1], depth: 5, outer: sq, holes: [], ...o });
const prismCases = {
  ok: pr(), cwOuter: pr({ outer: sqCw }), holes: pr({ holes: [hole, holeCcw] }), noHoles: (() => { const p = pr(); delete p.holes; return p; })(),
  circle: pr({ circle: { c: [1, 2], r: 3 }, outer: undefined }), circleBad: pr({ circle: { c: [1], r: 3 } }), circleR0: pr({ circle: { c: [1, 2], r: 0 } }), circleStr: pr({ circle: 'yes' }),
  zeroArea: pr({ outer: [[0, 0], [1, 1], [2, 2]] }), twoPts: pr({ outer: [[0, 0], [1, 1]] }), badPt: pr({ outer: [[0, 0], [1, 'a'], [2, 2]] }), huge: pr({ outer: [[0, 0], [1e8, 0], [0, 1]] }),
  notUnitX: pr({ x: [2, 0, 0] }), notPerp: pr({ x: [Math.SQRT1_2, 0, Math.SQRT1_2] }), depth0: pr({ depth: 0 }), depthStr: pr({ depth: '5' }), depthBig: pr({ depth: 1e8 }), originBig: pr({ origin: [1e8, 0, 0] }),
  originStr: pr({ origin: [1, '2', 3] }), nul: null, num: 7, tilted: pr({ x: [Math.SQRT1_2, Math.SQRT1_2, 0], n: [0, 0, 1] }), nearUnit: pr({ x: [1 + 1e-7, 0, 0] }),
  manyHoles: pr({ holes: Array.from({ length: 65 }, () => hole) }), holeBad: pr({ holes: [hole, [[0, 0]]] }),
};
out.prism = {};
const yup = (v) => [v[0], v[2], -v[1]];
for (const [k, v] of Object.entries(prismCases)) { const c = P.cleanPrism(v); out.prism[k] = { in: plain(v), clean: plain(c), mapped: c ? plain(P.mapPrism(c, yup)) : null }; }
const stepOf = (op, o = {}) => ({ op, ...pr(o) });
const solidCases = {
  ok: { kind: 'csg', steps: [stepOf('base'), stepOf('add', { origin: [0, 0, 5] }), stepOf('cut', { circle: { c: [5, 5], r: 1 }, outer: undefined })] },
  noBase: { kind: 'csg', steps: [stepOf('add')] }, twoBase: { kind: 'csg', steps: [stepOf('base'), stepOf('base')] }, badOp: { kind: 'csg', steps: [stepOf('base'), stepOf('xor')] },
  empty: { kind: 'csg', steps: [] }, kind: { kind: 'mesh', steps: [stepOf('base')] }, badStep: { kind: 'csg', steps: [stepOf('base'), { op: 'cut' }] }, nul: null,
  tooMany: { kind: 'csg', steps: Array.from({ length: 65 }, (_, i) => stepOf(i ? 'add' : 'base')) },
};
out.solid = {}; for (const [k, v] of Object.entries(solidCases)) out.solid[k] = { in: plain(v), clean: plain(P.cleanSolid(v)) };
// packages
const link = 'AbCdEfGh12-_';
const source = { app: 'BimCraft', file: 'House.ifc', globalId: '2O2Fr$t4X7Zf8NOew3FNr2', ifcClass: 'IfcWall', name: 'Wall\u0001 A', typeName: 'T', storey: 'L1', placement: place };
const ctxM = [{ id: 'n1', name: 'Neighbour', cls: 'IfcSlab', mesh: meshes.tet }, { id: 'n2', name: 'Other\n', cls: 'IfcBeam', mesh: meshes.cube }];
const mkp = (o = {}) => P.makePackage({ link, source, mesh: meshes.cube, context: ctxM, omitted: 3, now: NOW, ...o });
const ctxIn = ctxM.map((c) => ({ id: c.id, name: c.name, cls: c.cls, mesh: mj(c.mesh) }));
const pkgJ = (r) => ({ ...r, mesh: mj(r.mesh), context: r.context.map((c) => ({ ...c, mesh: mj(c.mesh) })) });
const base = plain(mkp()), withPrism = plain(mkp({ prism: pr(), rev: 4 }));
out.package = {
  make: { link, source, ctx: ctxIn, omitted: 3, now: NOW, r: run(() => mkp()) },
  makePrism: { prism: pr(), rev: 4, r: run(() => mkp({ prism: pr(), rev: 4 })) },
  makeBadLink: { r: run(() => mkp({ link: 'short' })) }, makeNoSource: { r: run(() => mkp({ source: null })) }, makeNoGlobal: { r: run(() => mkp({ source: { ...source, globalId: '' } })) },
  makeBadPlace: { r: run(() => mkp({ source: { ...source, placement: [1] } })) }, makeEmpty: { r: run(() => mkp({ mesh: meshes.empty })) },
  makeNoApp: { src: { ...source, app: '' }, r: run(() => mkp({ source: { ...source, app: '' } })) },
  makeOmitted: { omitted: -4.6, r: run(() => mkp({ omitted: -4.6 })) },
  readOk: { raw: base, r: run(() => pkgJ(P.readPackage(base))) },
  readPrism: { raw: withPrism, r: run(() => pkgJ(P.readPackage(withPrism))) },
  readString: { raw: JSON.stringify(base), r: run(() => pkgJ(P.readPackage(JSON.stringify(base)))) },
  readBadJson: { raw: '{nope', r: run(() => P.readPackage('{nope')) }, readNull: { raw: null, r: run(() => P.readPackage(null)) },
  readFormat: { raw: { ...base, format: 'x' }, r: run(() => P.readPackage({ ...base, format: 'x' })) },
  readVersion: { raw: { ...base, version: 2 }, r: run(() => P.readPackage({ ...base, version: 2 })) }, readVersionStr: { raw: { ...base, version: '1' }, r: run(() => P.readPackage({ ...base, version: '1' })) },
  readLink: { raw: { ...base, link: 'a b' }, r: run(() => P.readPackage({ ...base, link: 'a b' })) },
  readSource: { raw: { ...base, source: null }, r: run(() => P.readPackage({ ...base, source: null })) },
  readPlace: { raw: { ...base, source: { ...base.source, placement: [1, 2] } }, r: run(() => P.readPackage({ ...base, source: { ...base.source, placement: [1, 2] } })) },
  readNoMesh: { raw: { ...base, geometry: {} }, r: run(() => P.readPackage({ ...base, geometry: {} })) },
  readNoGeometry: { raw: { ...base, geometry: undefined }, r: run(() => P.readPackage({ ...base, geometry: undefined })) },
  readEmptyMesh: { raw: { ...base, geometry: { ...base.geometry, mesh: plain(enc(meshes.empty)) } }, r: run(() => P.readPackage({ ...base, geometry: { ...base.geometry, mesh: plain(enc(meshes.empty)) } })) },
  readOdd: { raw: { ...base, rev: 2.5, geometry: { ...base.geometry, volume: '12', closed: 1, box: ['1', null, 3], hash: 123 }, context: { omitted: '4', meshes: 'x' }, sentAt: 7 },
    r: run(() => pkgJ(P.readPackage({ ...base, rev: 2.5, geometry: { ...base.geometry, volume: '12', closed: 1, box: ['1', null, 3], hash: 123 }, context: { omitted: '4', meshes: 'x' }, sentAt: 7 }))) },
  readNoBox: { raw: { ...base, geometry: { ...base.geometry, box: 'x' } }, r: run(() => pkgJ(P.readPackage({ ...base, geometry: { ...base.geometry, box: 'x' } }))) },
  readBadContext: { raw: { ...base, context: { meshes: [{ mesh: null }] } }, r: run(() => P.readPackage({ ...base, context: { meshes: [{ mesh: null }] } })) },
  readCtxText: { raw: { ...base, context: { omitted: 1, meshes: [{ id: ['a', null, 5], name: { x: 1 }, cls: true, mesh: plain(enc(meshes.tet, { f32: true })) }] } },
    r: run(() => pkgJ(P.readPackage({ ...base, context: { omitted: 1, meshes: [{ id: ['a', null, 5], name: { x: 1 }, cls: true, mesh: plain(enc(meshes.tet, { f32: true })) }] } }))) },
};
out.package.refFromPackage = run(() => P.refFromPackage(P.readPackage(withPrism)));
out.package.refFromPackagePlain = run(() => P.refFromPackage(P.readPackage(base)));
// updates
const solidOk = solidCases.ok;
const upd = plain(P.makeUpdate({ link, rev: 2, mesh: meshes.cubeBig, from: { app: '', part: 'Bracket', file: 'b.part' }, baseHash: P.meshHash(meshes.cube), note: 'moved\u0007', solid: solidOk, now: NOW }));
const updJ = (r) => ({ ...r, mesh: mj(r.mesh) });
out.update = {
  make: { r: upd, solid: plain(solidOk), mesh: mj(meshes.cubeBig), baseHash: P.meshHash(meshes.cube), now: NOW },
  makeBadRev: run(() => P.makeUpdate({ link, rev: 0, mesh: meshes.cube })), makeRevFrac: run(() => P.makeUpdate({ link, rev: 1.5, mesh: meshes.cube })), makeBadLink: run(() => P.makeUpdate({ link: 'x', rev: 1, mesh: meshes.cube })),
  makeEmpty: run(() => P.makeUpdate({ link, rev: 1, mesh: meshes.empty })), makeBadSolid: plain(P.makeUpdate({ link, rev: 1, mesh: meshes.cube, solid: solidCases.noBase, now: NOW })),
  read: { raw: upd, r: run(() => updJ(P.readUpdate(upd))) }, readStr: { raw: JSON.stringify(upd), r: run(() => updJ(P.readUpdate(JSON.stringify(upd)))) },
  readFormat: { raw: base, r: run(() => P.readUpdate(base)) }, readRev: { raw: { ...upd, rev: 0 }, r: run(() => P.readUpdate({ ...upd, rev: 0 })) }, readRevFrac: { raw: { ...upd, rev: 1.5 }, r: run(() => P.readUpdate({ ...upd, rev: 1.5 })) },
  readVersion: { raw: { ...upd, version: 0 }, r: run(() => P.readUpdate({ ...upd, version: 0 })) }, readLink: { raw: { ...upd, link: 'bad link!' }, r: run(() => P.readUpdate({ ...upd, link: 'bad link!' })) },
  readBadSolid: { raw: { ...upd, solid: { kind: 'csg', steps: [] } }, r: run(() => updJ(P.readUpdate({ ...upd, solid: { kind: 'csg', steps: [] } }))) },
  readNoFrom: { raw: { ...upd, from: undefined, note: 5 }, r: run(() => updJ(P.readUpdate({ ...upd, from: undefined, note: 5 }))) },
  readNoMesh: { raw: { ...upd, geometry: null }, r: run(() => P.readUpdate({ ...upd, geometry: null })) },
};
// refs, axes, ids
const refRaw = { link, globalId: 'GID', name: 'n', ifcClass: 'IfcWall', file: 'f', hash: 'h', rev: 3, prism: pr() };
out.ref = { ok: { raw: refRaw, r: plain(P.readRef(refRaw)) }, noPrism: { raw: { ...refRaw, prism: null, rev: -1 }, r: plain(P.readRef({ ...refRaw, prism: null, rev: -1 })) }, badLink: { raw: { ...refRaw, link: 'x' }, r: plain(P.readRef({ ...refRaw, link: 'x' })) },
  noGid: { raw: { ...refRaw, globalId: '' }, r: plain(P.readRef({ ...refRaw, globalId: '' })) }, nul: { raw: null, r: plain(P.readRef(null)) }, longGid: { raw: { ...refRaw, globalId: 'g'.repeat(100) }, r: plain(P.readRef({ ...refRaw, globalId: 'g'.repeat(100) })) } };
const pts = [1, 2, 3, -4, 5, 6.5, 0, 0, 0];
out.axes = { in: pts, z2y: Array.from(P.zUpToYUp(pts)), y2z: Array.from(P.yUpToZUp(pts)) };
out.ids = { cases: ['AbCdEfGh', 'short', 'a'.repeat(64), 'a'.repeat(65), 'has space1', 'ok_-ok_-', 'ünicode12', ''].map((s) => [s, P.isLinkId(s)]), bytes: [[250, 251, 252, 253, 254, 255, 0, 1, 2, 3, 4, 5], [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], [62, 63, 64, 190, 191, 192, 248, 249, 250, 1, 2, 3]].map((b) => [b, P.newLinkId(() => Uint8Array.from(b))]) };
// the link book
const book = new P.LinkBook();
const log = [];
const step = (name, f) => log.push({ name, r: plain(f()), book: plain(book.toJSON()) });
step('sent1', () => book.sent({ link: 'link-aaaa1', globalId: 'G1', name: 'Wall', ifcClass: 'IfcWall', model: 'M', hash: 'h1', now: '2026-01-01T00:00:01Z' }));
step('sent2', () => book.sent({ link: 'link-bbbb2', globalId: 'G2', name: 'Door', ifcClass: 'IfcDoor', hash: 'h2', now: '2026-01-01T00:00:02Z' }));
step('resendG1', () => book.sent({ link: 'link-cccc3', globalId: 'G1', name: 'Wall\t2', ifcClass: 'IfcWall', hash: 'h1b', rev: 9, now: '2026-01-01T00:00:03Z' }));
const U = (o) => ({ link: 'link-aaaa1', rev: 1, hash: 'u1', volume: 5, savedAt: 's', note: 'n', baseHash: 'h1b', from: { app: 'PartCraft', part: 'p', file: 'f' }, ...o });
step('recvUnknown', () => book.receive(U({ link: 'nope-nope' })));
step('recv1', () => book.receive(U({}), { currentHash: 'h1b', now: '2026-01-01T00:00:04Z' }));
step('recvOlder', () => book.receive(U({ rev: 1 }), { now: '2026-01-01T00:00:05Z' }));
step('recv2stale', () => book.receive(U({ rev: 2, hash: 'u2', baseHash: 'old' }), { currentHash: 'h1b', now: '2026-01-01T00:00:06Z' }));
step('recv3nobase', () => book.receive(U({ rev: 3, hash: 'u3', baseHash: '' }), { currentHash: 'zzz', now: '2026-01-01T00:00:07Z' }));
step('changed', () => book.changed().map((r) => r.link));
step('acceptWrong', () => book.accept('link-bbbb2'));
step('accept', () => book.accept('link-aaaa1', { hash: '', now: '2026-01-01T00:00:08Z' }));
step('acceptAgain', () => book.accept('link-aaaa1'));
step('recvAfter', () => book.receive(U({ rev: 4, hash: 'u4' }), { currentHash: null, now: '2026-01-01T00:00:09Z' }));
step('reject', () => book.reject('link-aaaa1', { now: '2026-01-01T00:00:10Z' }));
step('rejectAgain', () => book.reject('link-aaaa1'));
step('recv5', () => book.receive(U({ rev: 5, hash: 'u5' }), { now: '2026-01-01T00:00:11Z' }));
step('acceptHash', () => book.accept('link-aaaa1', { hash: 'given', now: '2026-01-01T00:00:12Z' }));
step('byElement', () => book.byElement('G1').map((r) => r.link));
step('pset', () => P.psetRows(book.get('link-aaaa1')));
step('psetNew', () => P.psetRows(book.get('link-bbbb2')));
out.book = log;
// takeUpdates
const store = P.memoryStore();
const bk = new P.LinkBook();
bk.sent({ link: 'link-aaaa1', globalId: 'G1', name: 'W', ifcClass: 'IfcWall', hash: 'h1', now: '2026-01-01T00:00:01Z' });
bk.sent({ link: 'link-bbbb2', globalId: 'G2', name: 'D', ifcClass: 'IfcDoor', hash: 'h2', now: '2026-01-01T00:00:02Z' });
await store.put('update', 'link-aaaa1', P.makeUpdate({ link: 'link-aaaa1', rev: 1, mesh: meshes.cube, baseHash: 'x', now: NOW }));
await store.put('update', 'link-bbbb2', { format: 'junk' });
await store.put('update', 'link-zzzz9', P.makeUpdate({ link: 'link-zzzz9', rev: 1, mesh: meshes.cube, now: NOW }));
const taken = await P.takeUpdates(store, bk, { currentHash: (r) => 'cur-' + r.link });
out.take = { taken: plain(taken).map((r) => ({ ...r, updatedAt: '@now' })), keysUpdate: plain(await store.keys('update')), keysPending: plain(await store.keys('pending')), book: plain(bk.toJSON()).map((r) => ({ ...r, updatedAt: '@now' })),
  updates: { a: await store.get('pending', 'link-aaaa1') } };
console.log(JSON.stringify(out));
