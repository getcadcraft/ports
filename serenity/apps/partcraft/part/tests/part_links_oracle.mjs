// Node oracle for part-free.js, part-links-read.js, part-refs-read.js and part-place.js (0.17.0).
//   node tests/part_links_oracle.mjs <partcraft-0.17.0>/app > tests/data/part_links_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const PF = await import(url('part-free.js')), PR = await import(url('part-links-read.js')), PRR = await import(url('part-refs-read.js')), PP = await import(url('part-place.js')), IP = await import(url('import-place.js')), MI = await import(url('meshimport.js'));
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const run = (fn) => { try { const v = fn(); return { ok: J(v === undefined ? null : v) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [];
const K = (op, args, fn, name) => cases.push({ op, name, args: J(args), out: run(() => fn(J(args))) });
// ---------------------------------------------------------------- part-free.js
K('curve', [[0, 0, 0], [1, 2, 3]], (p) => PF.curveThrough(p), 'two points');
K('curve', [[0, 0, 0], [1, 2, 3], [4, 0, 1], [5, 5, 5]], (p) => PF.curveThrough(p), 'four points');
K('curve', [[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 0, 0]], (p) => PF.curveThrough(p), 'closed');
K('curve', [[0, 0, 0], [1, 0, 0], [2, 1, 0]], (p) => PF.curveThrough(p), 'three points');
K('curve', [[0, 0, 0]], (p) => PF.curveThrough(p), 'one point');
K('curve', [], (p) => PF.curveThrough(p), 'none');
const bsp = { type: 'bspline', ud: 1, vd: 1, nu: 2, nv: 2, uk: [0, 0, 1, 1], vk: [0, 0, 1, 1], P: [0, 0, 0, 10, 0, 0, 0, 10, 0, 10, 10, 1], W: null, range: [0, 1, 0, 1] };
const nurbs = PF.curveThrough([[0, 0, 0], [1, 0, 0], [2, 1, 0], [3, 1, 0]]);
const recs = [
  bsp, { ...bsp, W: [1, 1, 1, 1] }, { ...bsp, extra: 1 }, { ...bsp, P: [...bsp.P.slice(0, 11), 1e13] }, { ...bsp, nu: 1 }, { type: 'plane', n: [0, 0, 1], o: [0, 0, 0] }, null, 'x', {},
  { type: 'revolution', o: [0, 0, 0], d: [0, 0, 1], curve: nurbs, range: [0, 6.283185307179586, 0, 3] }, { type: 'revolution', o: [0, 0, 0], d: [0, 0, 1], curve: { kind: 'line', o: [1, 0, 0], d: [0, 0, 1] }, range: [0, 6.283185307179586, 0, 3] },
  { type: 'revolution', o: [0, 0, 0], d: [0, 0, 1], curve: { kind: 'circle', c: [2, 0, 0], x: [1, 0, 0], y: [0, 0, 1], r: 0.5 }, range: [0, 6.283185307179586, 0, 6.283185307179586] },
  { type: 'extrusion', d: [0, 0, 1], curve: nurbs, range: [0, 3, -1, 4] }, { type: 'extrusion', d: [0, 0, 1], curve: { kind: 'ellipse', c: [0, 0, 0], x: [1, 0, 0], y: [0, 1, 0], a: 3, b: 2 }, range: [0, 6.283185307179586, 0, 2] },
  { type: 'extrusion', d: [0, 0, 1], curve: nurbs, range: [0, 3, -1, 1e13] }, { type: 'extrusion', d: [0, 0, 1], range: [0, 3, -1, 4] },
];
recs.forEach((r, i) => K('rec', r, (x) => [PF.readRecord(x), x && x.type && PF.FREE_TYPES.includes(x.type) ? PF.middle(PF.readRecord(x) || x) : null], 'readRecord/middle ' + i));
K('const', {}, () => PF.FREE_TYPES, 'FREE_TYPES');
const corners = [[0, 0, 0], [10, 0, 0], [0, 10, 0], [10, 10, 1], [5, 5, 0.5], [2, 3, 0.2]];
K('face', { face: { surf: bsp }, corners }, (x) => PF.recordOfFace(x.face, x.corners), 'surf bspline');
K('face', { face: { surf: { type: 'plane' } }, corners }, (x) => PF.recordOfFace(x.face, x.corners), 'surf plane no free');
K('face', { face: {}, corners }, (x) => PF.recordOfFace(x.face, x.corners), 'nothing');
K('face', { face: { free: { kind: 'swept', o: [0, 0, 0], x: [1, 0, 0], y: [0, 1, 0], pts: [[0, 0], [1, 0], [2, 1], [3, 1]] } }, corners }, (x) => PF.recordOfFace(x.face, x.corners), 'extruded');
K('face', { face: { free: { kind: 'revolved', axis: { o: [0, 0, 0], d: [0, 0, 1] }, pts: [[1, 0], [2, 1], [2, 2], [1, 3]] } }, corners }, (x) => PF.recordOfFace(x.face, x.corners), 'revolved');
K('face', { face: { free: { kind: 'revolved', axis: { o: [1, 1, 0], d: [1, 0, 0] }, pts: [[1, 0], [2, 1]] } }, corners }, (x) => PF.recordOfFace(x.face, x.corners), 'revolved x axis');
K('face', { face: { free: { kind: 'swept', o: [0, 0, 0], x: [1, 0, 0], y: [0, 1, 0], pts: Array.from({ length: 900 }, (_, i) => [i / 100, Math.sin(i / 50)]) } }, corners }, (x) => PF.recordOfFace(x.face, x.corners), 'extruded thinned');
K('face', { face: { free: { kind: 'swept', o: [0, 0, 0], x: [1, 0, 0], y: [0, 1, 0], pts: [[0, 0]] } }, corners }, (x) => PF.recordOfFace(x.face, x.corners), 'one point');
K('face', { face: { free: { kind: 'swept', o: [0, 0, 0], x: [1, 0, 0], y: [0, 1, 0], pts: [[0, 0], [1, 1]] } }, corners: [] }, (x) => PF.recordOfFace(x.face, x.corners), 'no corners');
// fits: points on and off a plane-like bspline
const flat = [[0, 0, 0], [5, 5, 0], [10, 10, 0], [3, 7, 0]];
K('fits', { rec: bsp, corners: flat, size: 15, res: 64 }, (x) => [PF.fits(x.rec, x.corners, x.size, x.res), PF.fits(x.rec, x.corners, x.size), PF.fits(x.rec, [[0, 0, 5]], x.size, 64), PF.fits(x.rec, [[0, 0, 0.005]], 0.001, 64)], 'fits');
K('fits', { rec: PF.recordOfFace({ free: { kind: 'swept', o: [0, 0, 0], x: [1, 0, 0], y: [0, 1, 0], pts: [[0, 0], [1, 0], [2, 1], [3, 1]] } }, corners), corners: [[1, 0, 2], [2, 1, -1], [0.5, 0, 0], [3, 1, 3]] }, (x) => [PF.fits(x.rec, x.corners, 5, 64), PF.fits(x.rec, [[1, 1, 1]], 5, 64)], 'fits extrusion');
// ---------------------------------------------------------------- part-links-read.js
const H = '0123456789abcdef';
const links = [
  { file: ' a.json ', hash: H, at: 'x'.repeat(50), size: 12.7, picks: ['a', 5, 'b'.repeat(2000)], skip: [], place: { move: [1, 2, 3], turn: [0, 90, 0] }, set: 'f12' },
  { file: 'a.json', hash: H }, { file: 'a.json', hash: 'XYZ' }, { file: '  ', hash: H }, { file: 5, hash: H }, null, 'x', { file: 'a', hash: H, size: -1 }, { file: 'a', hash: H, size: 'x', set: 'k1234567890123456' }, { file: 'a', hash: H, set: 'k12345678901234567' },
  { file: 'a', hash: H, set: 'g1' }, { file: 'a', hash: H, picks: Array.from({ length: 600 }, (_, i) => 'p' + i) }, { file: 'x'.repeat(400), hash: H, at: 5 },
];
links.forEach((l, i) => K('link', l, (x) => PR.readPartLink(x), 'readPartLink ' + i));
K('const', {}, () => PR.srcOf({ file: 'f', hash: H, at: 'z', size: 3.9, place: { r: 1 }, set: 'f1' }, ['a'], ['b']), 'srcOf');
K('const', {}, () => PR.srcOf({ file: 'f', hash: H }, [], []), 'srcOf minimal');
const places = [
  { move: [1, 2, 3], turn: [0, 0, 0] }, { move: [1e8, 0, 0], turn: [0, 0, 40000] }, { move: [0, 0, 0], turn: [0, 0, 0] }, { move: 'x', turn: [1, 2] }, { turn: [0, 0, 1] }, null, [], 5, {},
  { onto: { point: { kind: 'fixed', p: [1, 2, 3] }, plane: { kind: 'base', name: 'top' }, flip: true } }, { onto: { point: { kind: 'bogus' } } }, { onto: { plane: { kind: 'face', feature: 'f1', face: 'top', pad: 'x'.repeat(3100) } } },
  { onto: { point: { kind: 'sketch', sketch: 'f2', entity: 'p1' }, flip: 'yes' } }, { last: { r: [1, 0, 0, 0, 1, 0, 0, 0, 1], t: [1, 2, 3] } }, { last: { r: [1, 0, 0, 0, 1, 0, 0, 0, 2], t: [1, 2, 3] } }, { last: { r: [1, 0, 0, 0, 1, 0, 0, 0, 1], t: [1, 2, 1e9] } },
  { move: [0, 0, 1e7], turn: [36000, 0, 0], last: { r: [1, 0, 0, 0, 1, 0, 0, 0, 1], t: [0, 0, 0] } },
];
places.forEach((p, i) => K('place', p, (x) => PR.readPlace(x), 'readPlace ' + i));
const feats = [{ id: 'f1' }, { id: 'f2' }, { id: 'f3' }];
const ll = [
  { id: 'k1', name: 'Layout', partLink: { file: 'a', hash: H }, map: { s: { f1: 'f1', f9: 'f2', x: 'f1', f2: 'zz' }, p: { f3: 'f3' }, a: { f1: 'f2' }, t: {}, b: { B1: 'B2', 'bad id': 'B1' }, on: { f1: 'f2', f9: 'f1' } } },
  { id: 'k2', partLink: { file: 'b', hash: H } }, { id: 'k1', partLink: { file: 'c', hash: H } }, { id: 'x1', partLink: { file: 'c', hash: H } }, { id: 'k3', partLink: { file: 'c', hash: 'no' } }, { id: 'k4', name: 5, partLink: { file: 'd', hash: H }, map: [] }, null, 7,
];
K('layout', ll, (x) => PR.readLayoutLinks(x, feats), 'readLayoutLinks');
K('layout', null, (x) => [PR.readLayoutLinks(x, feats), PR.readLayoutLinks('x', feats), PR.readLayoutLinks(Array.from({ length: 60 }, (_, i) => ({ id: 'k' + i, partLink: { file: 'f', hash: H } })), feats).length], 'readLayoutLinks not a list');
for (const [raw, b, s] of [[{ ids: [0, 3], keys: [1, 2, 7] }, 2, 3], [{ ids: [0, 3], keys: [1, 2, 7], nb: 10, nf: 2 }, 2, 3], [{ ids: [0, 0], keys: [1, 2, 7] }, 2, 3], [{ ids: [0, 3], keys: [1, 2] }, 2, 3], [{ ids: [0, -1], keys: [1, 2, 3] }, 2, 3], [null, 1, 1], [{ ids: [0], keys: [1e9] }, 1, 1], [{ ids: [0], keys: [1.5] }, 1, 1], [{ ids: [], keys: [] }, 0, 0], [{ ids: [2], keys: [4], nb: 1e9, nf: 'x' }, 1, 1]]) K('keys', { raw, b, s }, (x) => PR.readLinkKeys(x.raw, x.b, x.s), 'readLinkKeys');
// ---------------------------------------------------------------- part-refs-read.js
const mesh = MI.encodeMesh({ positions: [0, 0, 0, 10, 0, 0, 0, 10, 0, 0, 0, 10], indices: [0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3] });
const meshR = MI.encodeMesh({ positions: [0, 0, 0, 10, 0, 0, 0, 10, 0, 0, 0, 10], indices: [0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3], round: { surfs: [{ type: 'plane', n: [0, 0, -1], o: [0, 0, 0] }], triSurf: [0, -1, -1, -1] } });
const face = (n, s, m = mesh) => ({ n, label: 'F' + n, s, mesh: m });
const curve = (n, extra = {}) => ({ n, type: 'line', a: [0, 0, 0], b: [1, 0, 0], at: [0.5, 0, 0], pts: [[0, 0, 0], [1, 0, 0]], label: 'C', ...extra });
const refs = [
  { faces: [face(0, { type: 'plane', n: [0, 0, 1], o: [0, 0, 0] })], curves: [curve(0)], nn: 2 },
  { faces: [face(0, { type: 'cylinder', o: [0, 0, 0], d: [0, 0, 1], r: 3 }), face(1, { type: 'cone', o: [0, 0, 0], d: [0, 0, 1], k: 0.5 }), face(2, { type: 'sphere', c: [0, 0, 0], r: 2 }), face(3, { type: 'torus', c: [0, 0, 0], d: [0, 0, 1], R: 5, r: 1 }), face(4, { type: 'torus', c: [0, 0, 0], d: [0, 0, 1], R: 1, r: 5 }), face(5, bsp), face(6, null), face(7, { type: 'plane' }), face(8, { type: 'sphere', c: [0, 0, 0], r: -1 })], curves: [], lost: ['a', 5, '', 'b'.repeat(400)] },
  { faces: [face(0, null, meshR)], curves: [curve(1, { of: 0, tag: 'ok_1' }), curve(2, { of: 0, tag: 'bad tag!' }), curve(3, { type: 'circle', circ: { c: [0, 0, 0], n: [0, 0, 1], r: 2 } }), curve(4, { type: 'curve' })] },
  { faces: [], curves: [curve(0, { type: 'circle' })] }, { faces: [], curves: [curve(0, { pts: [[0, 0, 0]] })] }, { faces: [], curves: [curve(0, { type: 'weird' })] }, { faces: [], curves: [curve(0, { a: [0, 0] })] }, { faces: [], curves: [curve(-1)] },
  { faces: [face(0, null, { nv: 1 })], curves: [] }, { faces: [{ n: 1.5, mesh }], curves: [] }, { faces: [], curves: [] }, { faces: 'x', curves: [] }, null, 'x', { faces: Array.from({ length: 501 }, (_, i) => face(i, null)), curves: [] }, { faces: [face(0, null)], curves: [], nn: 99 }, { faces: [face(0, null)], curves: [], nn: -1 },
  { faces: [face(0, { type: 'cylinder', o: [0, 0, 0], d: [0, 0, 1], r: 0 })], curves: [] },
];
refs.forEach((r, i) => K('refs', r, (x) => PRR.readRefs(x), 'readRefs ' + i));
const picks = [
  [{ k: 'face', n: 1, body: 'b'.repeat(2000), name: 'f1.top', at: [1, 2, 3], line: ['a'], label: 'L' }, { k: 'face', n: 2, body: 'B', name: 5, at: [1, 2, 3] }, { k: 'edge', n: 3, faces: ['a', 'b'], at: [1, 2, 3], lines: ['x', null] }, { k: 'edge', n: 4, faces: ['a'], at: [1, 2, 3] }, { k: 'sketch', n: 5, sketch: 'f2', ent: 'l1' }, { k: 'curve', n: 6, item: 'c7' }, { k: 'curve', n: -6, item: 'c7' }, { k: 'blob', n: 7 }, null, 4],
  [{ k: 'face', n: 1, name: 'x', at: [1, 2, 3], line: Array.from({ length: 21 }, (_, i) => i) }, { k: 'face', n: 1, name: 'x', at: [1, 2, 3], line: ['y'.repeat(700)] }, { k: 'edge', n: 1, faces: ['a', 'b'], at: [1, 2, 3], lines: ['y'.repeat(700)] }, { k: 'face', n: 1, name: 'x', at: [1, 2] }],
  'x', null, Array.from({ length: 4000 }, (_, i) => ({ k: 'curve', n: i, item: 'c' + i })),
];
picks.forEach((p, i) => K('picks', p, (x) => (i === 4 ? PRR.readPicks(x).length : PRR.readPicks(x)), 'readPicks ' + i));
K('const', {}, () => [PRR.MAX_FACES, PRR.MAX_CURVES, PRR.MAX_PTS], 'limits');
// ---------------------------------------------------------------- part-place.js
const placeCases = [null, {}, { move: [1, 2, 3], turn: [0, 0, 90] }, { move: [1, 2, 3], turn: [30, 40, 50] }, { move: [0, 0, 0], turn: [0, 0, 0], last: { r: IP.fromAngles([0, 90, 0]), t: [4, 5, 6] } }, { onto: { point: { kind: 'fixed', p: [1, 2, 3] } }, move: [1, 0, 0], turn: [0, 0, 0] }, { onto: { plane: { kind: 'base' } } }];
placeCases.forEach((pc, i) => K('basic', pc, (x) => [PP.basicPlace(x), PP.lastOf(x)], 'basicPlace/lastOf ' + i));
const builts = [{}, { point: [1, 2, 3] }, { plane: { o: [0, 0, 5], n: [0, 0, 1] } }, { plane: { o: [0, 2, 0], n: [0, 2, 0] }, point: [4, 9, 4] }, { plane: { o: [1, 1, 1], n: [1, 1, 1] }, point: [7, 0, 0] }, { plane: { o: [0, 0, 0], n: [1, 0, 0] } }];
for (const flip of [false, true]) for (const pc of [{ onto: { point: {} }, move: [1, 0, 0], turn: [0, 0, 30], flip }, { onto: { plane: {}, flip }, move: [0, 2, 0], turn: [90, 0, 0] }, { move: [1, 2, 3], turn: [0, 0, 0] }]) {
  const place = pc.onto ? { ...pc, onto: { ...pc.onto, flip } } : pc;
  builts.forEach((b, i) => K('from', { place, built: b }, (x) => ({ p: PP.placeFrom(x.place, x.built), m: PP.placeMatrix(x.place, x.built) }), 'placeFrom flip ' + flip + ' built ' + i));
}
K('from', { place: undefined, built: {} }, (x) => PP.placeFrom(x.place, x.built), 'placeFrom none');
const A = IP.cleanPlace({ r: IP.fromAngles([0, 0, 90]), t: [1, 2, 3] }), B = IP.cleanPlace({ r: IP.fromAngles([30, 0, 0]), t: [0, 5, 0] });
K('between', { a: A, b: B }, (x) => ({ ab: PP.between(x.a, x.b), none: PP.between(null, x.b), same: [PP.samePlace(x.a, x.a), PP.samePlace(x.a, x.b), PP.samePlace(null, x.a), PP.samePlace(x.a, { r: x.a.r, t: [1, 2, 3.0000001] }), PP.samePlace(x.a, { r: x.a.r, t: [1, 2, 3.000000001] })] }), 'between samePlace');
const surfs = [
  { type: 'plane', n: [0, 0, 1], o: [1, 2, 3] }, { type: 'cylinder', o: [1, 0, 0], d: [0, 1, 0], r: 3 }, { type: 'sphere', c: [1, 2, 3], r: 2 }, { type: 'torus', c: [1, 2, 3], d: [0, 0, 1], R: 5, r: 1 }, bsp,
  { type: 'revolution', o: [0, 0, 0], d: [0, 0, 1], curve: nurbs, range: [0, 6, 0, 3] }, { type: 'extrusion', d: [0, 0, 1], curve: { kind: 'circle', c: [1, 1, 1], x: [1, 0, 0], y: [0, 1, 0], r: 1 }, range: [0, 6, 0, 3] }, { type: 'cone', o: [0, 0, 0], d: [1, 0, 0], k: 0.5 }, null, { curve: { P: [1, 2] } }, { P: [1, 2, 3, 4, 5] }, {},
];
surfs.forEach((s, i) => K('surf', { s, a: [A, B, IP.noPlace(), null][i % 4] }, (x) => PP.moveSurface(x.s, x.a), 'moveSurface ' + i));
const gm = MI.encodeMesh({ positions: [0, 0, 0, 10, 0, 0, 0, 10, 0, 0, 0, 10], indices: [0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3], round: { surfs: [{ type: 'plane', n: [0, 0, -1], o: [0, 0, 0] }, { type: 'sphere', c: [3, 3, 3], r: 4 }], triSurf: [0, 1, 1, 1] }, tol: 0.25 });
K('mesh', { m: gm, p: A }, (x) => [PP.moveMeshData(x.m, x.p), PP.moveMeshData(x.m, IP.noPlace()) === x.m, MI.decodeMesh(PP.moveMeshData(x.m, x.p)).tol], 'moveMeshData round');
K('mesh', { m: mesh, p: B }, (x) => PP.moveMeshData(x.m, x.p), 'moveMeshData plain');
K('mesh', { m: { nv: 1 }, p: B }, (x) => PP.moveMeshData(x.m, x.p), 'moveMeshData bad');
const lref = { faces: [{ n: 0, label: 'a', s: { type: 'plane', n: [0, 0, 1], o: [0, 0, 0] }, mesh: gm }, { n: 1, label: 'b', s: null, mesh }], curves: [{ n: 0, type: 'circle', a: [1, 0, 0], b: [1, 0, 0], at: [-1, 0, 0], circ: { c: [0, 0, 0], n: [0, 0, 1], r: 1 }, pts: [[1, 0, 0], [0, 1, 0], [-1, 0, 0]], label: 'c' }, { n: 1, of: 0, tag: 't', type: 'line', a: [0, 0, 0], b: [1, 1, 1], at: [0.5, 0.5, 0.5], pts: [[0, 0, 0], [1, 1, 1]], label: 'd' }], nn: 4 };
K('lref', { l: lref, p: A }, (x) => [PP.moveLref(x.l, x.p), PP.moveLref(x.l, IP.noPlace()) === x.l], 'moveLref');
const items = [['p', { id: 'f1', o: [1, 2, 3], n: [0, 0, 1] }], ['a', { o: [1, 2, 3], d: [1, 0, 0] }], ['t', { at: [1, 2, 3] }], ['s', { frame: { o: [1, 2, 3], x: [1, 0, 0], y: [0, 1, 0], n: [0, 0, 1] } }], ['p', { why: 'gone', o: [1, 2, 3], n: [0, 0, 1] }]];
items.forEach(([k, it], i) => K('item', { k, it, p: A }, (x) => [PP.moveItem(x.k, x.it, x.p), PP.moveItem(x.k, x.it, IP.noPlace())], 'moveItem ' + i));
const planeStep = { id: 'f2', planes: [{ o: [0, 0, 5], n: [0, 0, 1] }] };
K('sketchPlane', {}, () => {
  const V = null;
  const f = (n, o, x) => ({ o, x, y: [0, 0, 0], n });
  return [PP.sketchPlane({ o: [0, 0, 5], x: [1, 0, 0], n: [0, 0, 1] }, 'f2', planeStep), PP.sketchPlane({ o: [0, 0, 6], x: [1, 0, 0], n: [0, 0, 1] }, 'f2', planeStep), PP.sketchPlane({ o: [0, 0, 6], x: [0, 1, 0], n: [0, 0, 1] }, null, null), PP.sketchPlane({ o: [1, 2, 3], x: [0.6, 0.8, 0], n: [0, 0, 1] }, undefined, { planes: [] }), PP.sketchPlane({ o: [0, 0, 0], x: [1, 0, 0], n: [0, 1, 0] }, 'f9', { planes: [{ o: [0, 0, 0], n: [0, 1, 0] }] })];
}, 'sketchPlane');
const layoutPart = () => ({
  features: [
    { id: 'f1', type: 'plane', linked: 'k1', planes: [{ o: [0, 0, 5], n: [0, 0, 1] }] },
    { id: 'f2', type: 'sketch', linked: 'k1', plane: { kind: 'ref', feature: 'f1' }, sketch: { entities: [], constraints: [] } },
    { id: 'f3', type: 'sketch', linked: 'k1', plane: { kind: 'fixed', o: [1, 2, 3], n: [0, 1, 0] }, sketch: {} },
    { id: 'f4', type: 'sketch', linked: 'k1', plane: { kind: 'fixed', o: [1, 2, 3], n: [0, 1, 0], x: [0.6, 0, 0.8] } },
    { id: 'f5', type: 'sketch', linked: 'k1', plane: { kind: 'base', name: 'top' } },
    { id: 'f6', type: 'axis', linked: 'k1', o: [1, 1, 1], d: [1, 0, 0] },
    { id: 'f7', type: 'point', linked: 'k1', p: [1, 2, 3] },
    { id: 'f8', type: 'point', linked: 'k2', p: [1, 2, 3] },
    { id: 'f9', type: 'sketch', linked: 'k1', plane: { kind: 'base', name: 'front' } },
  ],
  layoutLinks: [{ id: 'k1', name: 'L', partLink: { file: 'a', hash: H, place: { move: [0, 0, 0], turn: [0, 0, 0] } }, map: { s: {}, p: {}, on: { f3: 'f1' } } }, { id: 'k2', partLink: { file: 'b', hash: H }, map: { s: {}, p: {} } }],
});
for (const [nm, mv] of [['turn', A], ['shift', IP.cleanPlace({ r: IP.IDENTITY, t: [0, 0, 5] })], ['none', IP.noPlace()], ['both', B]]) {
  K('layout', { mv, part: layoutPart() }, (x) => { const part = x.part; PP.moveLayout(part, part.layoutLinks[0], x.mv); return part; }, 'moveLayout ' + nm);
}
const placedPart = () => { const part = layoutPart(); part.features.push({ id: 'f20', type: 'import', partLink: { file: 'c', hash: H, place: { move: [0, 0, 0], turn: [0, 0, 0], built: { r: IP.IDENTITY, t: [1, 1, 1] }, builtLost: false } } }); return part; };
K('placed', { part: placedPart(), part2: placedPart(), a: A, b: B }, (x) => {
  const part = x.part;
  const placed = new Map([['f20', { last: x.b, lost: false }], ['k1', { last: x.a, lost: false }], ['k2', { last: x.a, lost: true }], ['zz', { last: x.a, lost: false }]]);
  PP.takePlaced(part, placed);
  const lostOne = x.part2;
  PP.takePlaced(lostOne, new Map([['f20', { last: x.b, lost: true }]]));
  PP.takePlaced(lostOne, null);
  return [part, lostOne];
}, 'takePlaced');
const setPart = () => { const p = layoutPart(); p.features[0].partLink = { file: 'a', hash: H, set: 's1' }; p.features[1].partLink = { file: 'a', hash: H, set: 's1' }; p.features[2].partLink = { file: 'a', hash: H }; p.layoutLinks[0].partLink.set = 's1'; return p; };
K('items', { part: setPart() }, (x) => {
  const p = x.part;
  return [PP.itemOf(p, 'f1') === p.features[0], PP.itemOf(p, 'k1') === p.layoutLinks[0], PP.itemOf(p, 'f4'), PP.itemOf(p, 'zz'), PP.setOf(p, 'f1'), PP.setOf(p, 'f3'), PP.setOf(p, 'k1'), PP.setOf(p, 'nothing'), PP.startOf(p, ['f2']), PP.startOf(p, ['k1']), PP.startOf(p, ['zz']), PP.startOf(p, []), PP.usesLinkPlace(p), PP.usesLinkPlace({ features: [{ partLink: { place: { move: [1, 0, 0] } } }] }), PP.usesLinkPlace({ features: [] }), PP.usesLinkPlace({ features: [], layoutLinks: [{ partLink: {} }] })];
}, 'itemOf setOf startOf usesLinkPlace');
K('later', { part: layoutPart() }, (x) => {
  const p = x.part;
  const pl = (o) => ({ onto: o });
  return [PP.laterStep(p, pl({ point: { kind: 'ref', feature: 'f3' } }), 0)?.id, PP.laterStep(p, pl({ point: { kind: 'ref', feature: 'f3' } }), 3)?.id ?? null, PP.laterStep(p, pl({ plane: { kind: 'face', feature: 'f1', face: 'top' } }), 1)?.id ?? null,
    PP.laterStep(p, pl({ plane: { kind: 'face', name: 'f2.top', faces: ['f5.a', 'zz'], edge: { feature: 'f7' }, face: { name: 'f8.x' } } }), 0)?.id, PP.laterStep(p, pl({ point: { kind: 'sketch', sketch: 'f9', entity: 'p' } }), 2)?.id ?? null, PP.laterStep(p, {}, 0)?.id ?? null, PP.laterStep(p, null, 0)?.id ?? null];
}, 'laterStep');
for (const [nm, raw, ids] of [['move', { move: [1, 2, 3], turn: [0, 0, 90] }, ['f1', 'k1']], ['onto', { move: [0, 0, 0], turn: [0, 0, 0], onto: { point: { kind: 'fixed', p: [1, 2, 3] } } }, ['f1', 'k1']], ['clear', null, ['f1', 'k1', 'zz']], ['zero', { move: [0, 0, 0], turn: [0, 0, 0] }, ['f1', 'k1']], ['garbage', 'x', ['k1']]]) {
  const ap = setPart(); ap.layoutLinks[0].partLink.place = { move: [1, 0, 0], turn: [0, 0, 0], last: A };
  K('apply', { raw, ids, part: ap }, (x) => { const p = x.part; PP.applyPlace(p, x.ids, x.raw); return p; }, 'applyPlace ' + nm);
}
console.log(JSON.stringify({ cases }));
