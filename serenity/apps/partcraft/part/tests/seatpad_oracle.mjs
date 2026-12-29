// Node oracle for seatpad.js (0.17.0): a list of { fn, f, arg, out } over many pads, plus ray hits on small meshes.
//   node tests/seatpad_oracle.mjs <partcraft-0.17.0>/app > tests/data/seatpad_oracle.json
const appDir = new URL((process.argv[2] || '.').replace(/\/?$/, '/'), 'file://' + process.cwd() + '/');
const S = await import(new URL('seatpad.js', appDir).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const pos = (v) => Number.isFinite(v) && v > 0, nn = (v) => Number.isFinite(v) && v >= 0;
const calls = [], feats = [], seen = new Map();
const idOf = (f) => { const k = JSON.stringify(f); if (!seen.has(k)) { seen.set(k, feats.length); feats.push(jn(f)); } return seen.get(k); };
const call = (fn, f, arg) => {
  let out;
  try { out = jn({ seatpadProblem: () => S.seatpadProblem(f, pos, nn), seatEffective: () => S.seatEffective(f), bumperFacts: () => S.bumperFacts(f), seatHalf: () => S.seatHalf(f), seatGrown: () => S.seatGrown(f, arg),
    seatpadShows: () => S.seatpadShows(f, arg), seatpadFacts: () => S.seatpadFacts(f), usesBumper: () => S.usesBumper(f) }[fn]()); } catch (e) { out = { threw: String(e.message) }; }
  calls.push({ fn, i: idOf(f), arg: jn(arg), out });
};
const D = { kind: 'seatpad', wallAt: [1, 2, 3], wallDir: [0, 0, 1], shape: 'round', size: 12, length: 20, width: 10, height: 3, draft: 5, fillet: 1, holeMode: 'none', hole: 3, depth: 0, wall: 1.2, sink: 1, op: 'add', angle: 0, facing: 'face', facePlane: 'front', faceAxis: 'z' };
const bases = [D, { ...D, shape: 'rect' }, { ...D, shape: 'rect', fillet: 0 }, { ...D, holeMode: 'typed' }, { ...D, holeMode: 'typed', hole: 12 }, { ...D, op: 'cut' }, { ...D, op: 'cut', shape: 'rect' }, { ...D, facing: 'plane' }, { ...D, facing: 'plane', facePlane: 'x' },
  { ...D, facing: 'axis' }, { ...D, facing: 'axis', faceAxis: 'w' }, { ...D, facing: 'x' }, { ...D, shape: 'oval' }, { ...D, holeMode: 'x' }, { ...D, op: 'x' }, { ...D, wallAt: [1, 2] }, { ...D, wallAt: [1, 2, 'a'] }, { ...D, wallDir: [0, 0, 0] }, { ...D, wallDir: [0, 0, NaN] }, { ...D, wallAt: null }];
for (const k of Object.keys(S.BUMPERS)) { bases.push({ ...D, bumper: k }); bases.push({ ...D, bumper: k, proud: 0.5 }); }
bases.push({ ...D, bumper: 'zz' }, { ...D, bumper: 'r10x3', proud: 0 }, { ...D, bumper: 'r10x3', proud: 3 }, { ...D, bumper: 'r10x3', proud: 5 }, { ...D, bumper: 'r10x3', proud: null }, { ...D, bumper: '' }, { ...D, bumper: 's10x3', holeMode: 'typed' });
const feats2 = [];
for (const f of bases) {
  feats2.push(f);
  if (f === D || f === bases[1] || f === bases[3] || f === bases[5]) for (const k of ['size', 'length', 'width', 'height', 'draft', 'fillet', 'hole', 'depth', 'wall', 'sink']) for (const x of [0, -1, 0.5, 40, NaN]) feats2.push({ ...f, [k]: x });
}
for (const f of feats2) { call('seatpadProblem', f); call('seatEffective', f); call('bumperFacts', f); call('seatHalf', f); call('seatpadFacts', f); for (const d of [0, 5, 12.5]) call('seatGrown', f, d); }
for (const f of bases) for (const k of ['size', 'length', 'width', 'height', 'draft', 'fillet', 'hole', 'depth', 'wall', 'sink', 'angle', 'zzz']) call('seatpadShows', f, k);
for (const part of [{ features: [] }, { features: [D] }, { features: [{ ...D, bumper: 'r10x3' }] }, { features: [{ type: 'hardware', kind: 'seatpad', bumper: 'r10x3' }] }, { features: [{ type: 'hardware', kind: 'seatpad', bumper: '' }, { type: 'box' }] }, { features: [{ type: 'hardware', kind: 'bracket', bumper: 'a' }] }]) calls.push({ fn: 'usesBumper', i: idOf(part), arg: null, out: S.usesBumper(part) });
// rays: a few meshes (a cube, a tilted quad pair, a degenerate triangle, a flat sheet), lines in several directions
const cubeP = [0, 0, 0, 10, 0, 0, 10, 10, 0, 0, 10, 0, 0, 0, 10, 10, 0, 10, 10, 10, 10, 0, 10, 10];
const cubeI = [0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7, 3, 1, 2, 6, 1, 6, 5];
const meshes = [{ P: cubeP, I: cubeI }, { P: [0, 0, 0, 5, 0, 1, 0, 5, 2, 5, 5, 3], I: [0, 1, 2, 1, 3, 2] }, { P: [0, 0, 0, 1, 1, 1, 2, 2, 2], I: [0, 1, 2] }, { P: [-5, -5, 2, 5, -5, 2, 5, 5, 2, -5, 5, 2], I: [0, 1, 2, 0, 2, 3] }, { P: [], I: [] }];
const rays = [];
for (const m of meshes) for (const o of [[5, 5, -5], [5, 5, 20], [0, 0, 0], [1, 1, 1], [-3, 2, 2], [5, 5, 5], [10, 10, 0], [2.5, 2.5, 0.5]]) for (const d of [[0, 0, 1], [0, 0, -1], [1, 0, 0], [0.3, 0.4, 0.5], [0, 1, 0], [0, 0, 0], [-1, -1, 1]]) {
  let out; try { out = jn(S.lineHits(m.P, m.I, o, d)); } catch (e) { out = { threw: String(e.message) }; }
  rays.push({ P: m.P, I: m.I, o, d, out });
}
const samples = [];
for (const shape of ['round', 'rect', 'x']) for (const [rx, ry] of [[5, 5], [10, 4], [0, 0], [1.5, 7]]) samples.push({ shape, rx, ry, out: jn(S.seatSamples(shape, rx, ry)) });
const consts = jn({ SEAT_SHAPES: S.SEAT_SHAPES, SEAT_FACINGS: S.SEAT_FACINGS, SEAT_PLANES: S.SEAT_PLANES, SEAT_AXES: S.SEAT_AXES, SEAT_OVERLAP: S.SEAT_OVERLAP, SEAT_DRAFT_MAX: S.SEAT_DRAFT_MAX, BUMPERS: S.BUMPERS, SEAT_PLAY: S.SEAT_PLAY, SEAT_PROUD: S.SEAT_PROUD, FOOT_GAP: S.FOOT_GAP, SEAT_FLOOR: S.SEAT_FLOOR });
console.log(JSON.stringify({ consts, feats, calls, rays, samples }));
