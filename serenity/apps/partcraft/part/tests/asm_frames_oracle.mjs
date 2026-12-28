// Node oracle for asm-frames.js and asm-from.js (0.17.0) on chosen builds, assemblies and files (good and hostile).
//   node tests/asm_frames_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/asm_frames_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const F = await import(url('asm-frames.js'));
const FR = await import(url('asm-from.js'));
const BO = await import(url('bodies.js'));
const A = await import(url('assembly.js'));
const V = await import(url('vec.js'));

const cases = [];
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : v }; } catch (e) { return { err: String(e && e.message) }; } };
const K = (op, args, fn) => cases.push({ op, args, out: run(fn) });
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const clone = (x) => JSON.parse(JSON.stringify(x));

// ---------------------------------------------------------------- builds: a 10 x 10 x 10 block, and a plate
const sq = (z, name, sides) => sides.map(([a, b, s]) => ({ faces: [name, 'f1.side:' + s], at: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2, z], a: [a[0], a[1], z], b: [b[0], b[1], z], len: 10, type: 'line' }));
const faces = [
  { name: 'f1.end', at: [5, 5, 10], o: [0, 0, 10], type: 'plane', area: 100, n: [0, 0, 1] }, { name: 'f1.start', at: [5, 5, 0], type: 'plane', area: 100, n: [0, 0, -1] },
  { name: 'f1.side:s', at: [5, 0, 5], type: 'plane', area: 100, n: [0, -1, 0] }, { name: 'f1.side:e', at: [10, 5, 5], type: 'plane', area: 100, n: [1, 0, 0] }, { name: 'f1.side:n', at: [5, 10, 5], type: 'plane', area: 100, n: [0, 1, 0] }, { name: 'f1.side:w', at: [0, 5, 5], type: 'plane', area: 100, n: [-1, 0, 0] },
  { name: 'f2.hole', at: [5, 5, 5], type: 'cylinder', axis: { o: [5, 5, 0], d: [0, 0, 1] }, r: 2, area: 12 }, { name: 'f1.end', at: [50, 50, 10], type: 'plane', area: 5, n: [0, 0, 1] },
];
const top = sq(10, 'f1.end', [[[0, 0], [10, 0], 's'], [[10, 0], [10, 10], 'e'], [[10, 10], [0, 10], 'n'], [[0, 10], [0, 0], 'w']]);
const bottom = sq(0, 'f1.start', [[[0, 0], [10, 0], 's'], [[10, 0], [10, 10], 'e'], [[10, 10], [0, 10], 'n'], [[0, 10], [0, 0], 'w']]);
const vert = [[0, 0, 's', 'w'], [10, 0, 's', 'e'], [10, 10, 'e', 'n'], [0, 10, 'n', 'w']].map(([x, y, p, q]) => ({ faces: ['f1.side:' + p, 'f1.side:' + q], at: [x, y, 5], a: [x, y, 0], b: [x, y, 10], len: 10, type: 'line' }));
const circle = { faces: ['f1.end', 'f2.hole'], at: [7, 5, 10], a: [7, 5, 10], b: [7, 5, 10], len: 12, type: 'circle', circ: { c: [5, 5, 10], n: [0, 0, 1], r: 2 } };
const planes = { 'f1.end': { n: [0, 0, 1], o: [0, 0, 10] }, 'f1.start': { n: [0, 0, -1], o: [0, 0, 0] }, 'f1.side:s': { n: [0, -1, 0], o: [0, 0, 0] }, 'f1.side:e': { n: [1, 0, 0], o: [10, 0, 0] }, 'f1.side:n': { n: [0, 1, 0], o: [0, 10, 0] }, 'f1.side:w': { n: [-1, 0, 0], o: [0, 0, 0] } };
const block = { exact: true, faces, edges: [...top, ...bottom, ...vert, circle], planes, stats: { bbox: { min: [0, 0, 0], max: [10, 10, 10] } } };
const plate = { exact: true, faces: [{ name: 'g1.end', at: [2, 2, 3], type: 'plane', area: 16, n: [0, 0, 1] }, { name: 'g1.side:a', at: [2, 0, 1.5], type: 'plane', area: 6, n: [0, -1, 0] }, { name: 'g1.side:b', at: [0, 2, 1.5], type: 'plane', area: 6, n: [-1, 0, 0] }],
  edges: [{ faces: ['g1.end', 'g1.side:a'], at: [2, 0, 3], a: [0, 0, 3], b: [4, 0, 3], len: 4, type: 'line' }, { faces: ['g1.end', 'g1.side:b'], at: [0, 2, 3], a: [0, 0, 3], b: [0, 4, 3], len: 4, type: 'line' }, { faces: ['g1.side:a', 'g1.side:b'], at: [0, 0, 1.5], a: [0, 0, 0], b: [0, 0, 3], len: 3, type: 'line' }],
  planes: { 'g1.end': { n: [0, 0, 1], o: [0, 0, 3] } }, stats: { bbox: { min: [0, 0, 0], max: [4, 4, 3] } } };
const builds = { block, plate };
const toMap = (o) => new Map(Object.entries(o));
const edgeRec = (e) => ({ faces: e.faces, at: e.at });
const eref = (e) => ({ faces: [...e.faces], at: e.at });

// ---------------------------------------------------------------- frameReaders / frameOf
const cornerRefs = [
  { kind: 'corner', x: eref(top[0]), y: eref(top[1]) }, { kind: 'corner', x: eref(top[1]), y: eref(top[0]) }, { kind: 'corner', x: eref(top[0]), y: eref(top[2]) }, { kind: 'corner', x: { faces: ['nope', 'f1.end'], at: [0, 0, 0] }, y: eref(top[1]) },
  { kind: 'corner', x: eref(vert[0]), y: eref(top[0]) },
];
const faceRefs = [
  { kind: 'face', face: { name: 'f1.end', at: [5, 5, 10] }, edge: eref(top[0]), end: 0 }, { kind: 'face', face: { name: 'f1.end', at: [5, 5, 10] }, edge: eref(top[0]), end: 1 }, { kind: 'face', face: { name: 'f1.end', at: [50, 50, 10] }, edge: eref(top[2]), end: 0 }, { kind: 'face', face: { name: 'f1.start', at: [5, 5, 0] }, edge: eref(bottom[3]), end: 0 }, { kind: 'face', face: { name: 'zzz', at: [0, 0, 0] }, edge: eref(top[0]), end: 0 }, { kind: 'face', face: { name: 'f2.hole', at: [5, 5, 5] }, edge: eref(top[0]), end: 0 },
  { kind: 'face', face: { name: 'f1.end', at: [5, 5, 10] }, edge: eref(circle), end: 0 },
];
const vtx = (e, p) => ({ kind: 'vertex', edge: eref(e), p });
const pointRefs = [{ kind: 'points', origin: vtx(top[0], [0, 0, 10]), x: vtx(top[0], [10, 0, 10]), xy: vtx(top[1], [10, 10, 10]) }, { kind: 'points', origin: vtx(top[0], [0.1, 0, 10]), x: vtx(top[0], [10, 0, 10]), xy: vtx(top[2], [0, 10, 10]) }, { kind: 'points', origin: vtx(top[0], [0, 0, 10]), x: vtx(top[0], [1, 0, 10]), xy: vtx(top[0], [2, 0, 10]) }, { kind: 'points', origin: { kind: 'nope' }, x: vtx(top[0], [10, 0, 10]), xy: vtx(top[1], [10, 10, 10]) }];
for (const bk of ['block', 'plate', 'none']) for (const r of [...cornerRefs, ...faceRefs, ...pointRefs]) K('frameOf', { build: bk, ref: r }, () => J(BO.frameOf(r, F.frameReaders(builds[bk]))));
for (const bk of ['block', 'plate', 'none']) for (const e of [eref(top[0]), eref(top[1]), { faces: ['f1.end', 'f1.side:s'], at: [100, 0, 0] }, { faces: ['f1.side:s', 'f1.end'], at: [5, 0, 10] }, { faces: ['zz'], at: [0, 0, 0] }, { faces: ['f1.end', 'f2.hole'], at: [7, 5, 10] }, { faces: ['f1.end', 'f1.side:s'] }]) {
  K('R.edge', { build: bk, ref: e }, () => { const r = F.frameReaders(builds[bk]).edge(e); return J({ type: r.type, a: r.a, b: r.b }); });
}
for (const bk of ['block', 'plate']) for (const f of [{ name: 'f1.end', at: [5, 5, 10] }, { name: 'f1.end', at: [50, 49, 10] }, { name: 'f1.end' }, { name: 'zz', at: [0, 0, 0] }, { name: 'f2.hole', at: [5, 5, 5] }]) K('R.face', { build: bk, ref: f }, () => { const r = F.frameReaders(builds[bk]).face(f); return J({ type: r.type, at: r.at, n: r.n, r: r.r }); });
for (const bk of ['block']) for (const p of [vtx(top[0], [0.2, 0, 10]), vtx(top[0], [9.9, 0, 10]), { kind: 'edge' }, vtx({ faces: ['x', 'y'], at: [0, 0, 0] }, [0, 0, 0])]) K('R.point', { build: bk, ref: p }, () => J(F.frameReaders(builds[bk]).point(p)));

// ---------------------------------------------------------------- picking
const faceEnd = faces[0], faceStart = faces[1], faceSide = faces[2], faceHole = faces[6];
for (const bk of ['block', 'plate', 'none']) for (const [fc, nm] of [[faceEnd, 'end'], [faceStart, 'start'], [faceSide, 'side'], [faceHole, 'hole'], [{ name: 'g1.end', n: [0, 0, 1], at: [2, 2, 3] }, 'g1.end'], [{ name: 'zz', n: [0, 0, 1] }, 'zz']]) for (const pt of [[0.5, 0.5, 10], [9, 1, 10], [5, 9.9, 10], [10, 10, 10], [4, 4, 0], [20, 20, 10]]) {
  K('cornerRef', { build: bk, face: fc, point: pt }, () => J(F.cornerRef(builds[bk], fc, pt)));
  K('faceEdgeRef', { build: bk, face: fc, point: pt }, () => J(F.faceEdgeRef(builds[bk], fc, pt)));
  K('vertexRef', { build: bk, face: fc, point: pt }, () => J(F.vertexRef(builds[bk], fc, pt)));
}

// ---------------------------------------------------------------- an assembly
const mk = () => ({
  seq: 20, parts: { p1: { name: 'Block', part: { name: 'Block', features: [{ id: 'f1', name: 'Base' }] } }, p2: { name: 'Plate', part: { name: 'Plate', features: [{ id: 'g1', name: 'Plate' }] } } },
  instances: [{ id: 'i1', part: 'p1', name: 'Block', place: V.translation([0, 0, 0]) }, { id: 'i2', part: 'p2', name: 'Plate', place: V.translation([5, 5, 5]) }, { id: 'i3', part: 'p2', name: 'Plate 2', place: V.translation([9, 9, 9]) }, { id: 'i4', part: 'p2', name: 'Copy', place: V.translation([1, 2, 3]), pat: 'x' }, { id: 'i5', part: 'p1', name: 'Subbed', place: V.translation([0, 0, 0]), sub: 's1' }, { id: 'i6', part: 'p1', name: 'Grouped', place: V.translation([0, 0, 0]) }, { id: 'i7', part: 'p2', name: 'Jointed', place: V.translation([0, 0, 0]) }],
  joints: [{ id: 'j1', a: { inst: 'i1' }, b: { inst: 'i7' } }], groups: [{ id: 'g1', parts: ['i6'] }], framePlaces: [],
});
for (const [inst, to] of [['i2', 'i1'], ['i1', 'i2'], ['i2', 'i2'], ['i2', 'zz'], ['zz', 'i1'], ['i4', 'i1'], ['i5', 'i1'], ['i6', 'i1'], ['i7', 'i1'], ['i3', 'i2']]) K('refusal', { inst, to }, () => F.refusal(mk(), inst, to));
{
  const a = mk();
  K('refusal.chain', {}, () => { const x = mk(); x.framePlaces.push({ id: 'q1', inst: 'i2', to: 'i3' }); return [F.refusal(x, 'i3', 'i2'), F.refusal(x, 'i2', 'i1'), F.refusal(x, 'i3', 'i1')]; });
  K('addPlacement', { seq: 20 }, () => { const x = mk(); const p = F.addPlacement(x, { inst: 'i2', to: 'i1', from: cornerRefs[0], onto: faceRefs[0] }); const p2 = F.addPlacement(x, { inst: 'i3', to: 'i2', from: faceRefs[1], onto: cornerRefs[1] }); return J({ p, p2, asm: x }); });
  K('addPlacement.refused', {}, () => { const x = mk(); return J(F.addPlacement(x, { inst: 'i1', to: 'i2', from: {}, onto: {} })); });
  K('addPlacement.max', {}, () => { const x = mk(); x.framePlaces = Array.from({ length: 5000 }, (_, k) => ({ id: 'q' + k, inst: 'z' + k, to: 'i1' })); return J(F.addPlacement(x, { inst: 'i2', to: 'i1', from: {}, onto: {} })); });
  K('removePlacement', {}, () => { const x = mk(); F.addPlacement(x, { inst: 'i2', to: 'i1', from: {}, onto: {} }); F.addPlacement(x, { inst: 'i3', to: 'i1', from: {}, onto: {} }); F.removePlacement(x, 'q20'); const a1 = J(x.framePlaces); F.removePlacement(x, 'q21'); return J({ a1, a2: x.framePlaces, has: 'framePlaces' in x }); });
  K('removePlacement.none', {}, () => { const x = mk(); delete x.framePlaces; F.removePlacement(x, 'q1'); return J(x.framePlaces ?? null); });
  K('dropFromPlacements', {}, () => { const x = mk(); x.framePlaces = [{ id: 'q1', inst: 'i2', to: 'i1' }, { id: 'q2', inst: 'i3', to: 'i2' }, { id: 'q3', inst: 'i4', to: 'i1' }]; F.dropFromPlacements(x, 'i2'); return J(x.framePlaces ?? null); });
  K('usesFramePlaces', {}, () => [F.usesFramePlaces({}), F.usesFramePlaces({ framePlaces: [] }), F.usesFramePlaces({ framePlaces: [{}] })]);
  K('placementOf', {}, () => J([F.placementOf({ framePlaces: [{ id: 'q1', inst: 'i2' }] }, 'i2'), F.placementOf({ framePlaces: [{ id: 'q1', inst: 'i2' }] }, 'i3'), F.placementOf({}, 'i3')]));
  K('placedIds', {}, () => [...F.placedIds({ framePlaces: [{ inst: 'i2' }, { inst: 'i3' }, { inst: 'i2' }] })].concat([...F.placedIds({})]));
}
const lists = [
  [], [{ id: 'q1', inst: 'a', to: 'b' }, { id: 'q2', inst: 'b', to: 'c' }], [{ id: 'q1', inst: 'b', to: 'c' }, { id: 'q2', inst: 'a', to: 'b' }], [{ id: 'q1', inst: 'a', to: 'b' }, { id: 'q2', inst: 'b', to: 'a' }], [{ id: 'q1', inst: 'a', to: 'b' }, { id: 'q2', inst: 'b', to: 'c' }, { id: 'q3', inst: 'c', to: 'a' }, { id: 'q4', inst: 'd', to: 'a' }],
  [{ id: 'q1', inst: 'a', to: 'z' }, { id: 'q2', inst: 'b', to: 'a' }, { id: 'q3', inst: 'c', to: 'a' }, { id: 'q4', inst: 'd', to: 'c' }], [{ id: 'q1', inst: 'a', to: 'a' }], [{ id: 'q1', inst: 'a', to: 'b' }, { id: 'q2', inst: 'a', to: 'c' }, { id: 'q3', inst: 'b', to: 'c' }],
];
for (const l of lists) K('ordered', { list: l }, () => J(F.ordered(l)));

// ---------------------------------------------------------------- placeFrames
const scen = [
  { name: 'ok', fp: [{ id: 'q1', inst: 'i2', to: 'i1', from: { kind: 'face', face: { name: 'g1.end', at: [2, 2, 3] }, edge: eref(plate.edges[0]), end: 0 }, onto: { kind: 'face', face: { name: 'f1.end', at: [5, 5, 10] }, edge: eref(top[0]), end: 0 }, ox: 1, oy: 2, oz: 3, rx: 0, ry: 0, rz: 90 }] },
  { name: 'chain', fp: [{ id: 'q1', inst: 'i3', to: 'i2', from: cornerRefs[0], onto: cornerRefs[0] }, { id: 'q2', inst: 'i2', to: 'i1', from: { kind: 'corner', x: eref(plate.edges[0]), y: eref(plate.edges[1]) }, onto: cornerRefs[0], ox: 5 }] },
  { name: 'lost', fp: [{ id: 'q1', inst: 'i2', to: 'i1', from: { kind: 'face', face: { name: 'gone', at: [0, 0, 0] }, edge: eref(plate.edges[0]), end: 0 }, onto: cornerRefs[0] }, { id: 'q2', inst: 'i3', to: 'i1', from: { kind: 'corner', x: eref(plate.edges[0]), y: eref(plate.edges[1]) }, onto: { kind: 'corner', x: { faces: ['nope', 'x'], at: [0, 0, 0] }, y: eref(top[1]) } }] },
  { name: 'held', fp: [{ id: 'q1', inst: 'i1', to: 'i2', from: cornerRefs[0], onto: cornerRefs[0] }, { id: 'q2', inst: 'i5', to: 'i1', from: cornerRefs[0], onto: cornerRefs[0] }, { id: 'q3', inst: 'i6', to: 'i1', from: cornerRefs[0], onto: cornerRefs[0] }, { id: 'q4', inst: 'i7', to: 'i1', from: cornerRefs[0], onto: cornerRefs[0] }] },
  { name: 'waits', fp: [{ id: 'q1', inst: 'i2', to: 'i1', from: cornerRefs[0], onto: cornerRefs[0] }, { id: 'q2', inst: 'i3', to: 'i1', from: cornerRefs[0], onto: cornerRefs[0] }], waits: ['i3'] },
  { name: 'circle', fp: [{ id: 'q1', inst: 'i2', to: 'i3', from: cornerRefs[0], onto: cornerRefs[0] }, { id: 'q2', inst: 'i3', to: 'i2', from: cornerRefs[0], onto: cornerRefs[0] }] },
  { name: 'nan', fp: [{ id: 'q1', inst: 'i2', to: 'i1', from: { kind: 'face', face: { name: 'g1.end', at: [2, 2, 3] }, edge: eref(plate.edges[0]), end: 0 }, onto: { kind: 'face', face: { name: 'f1.end', at: [5, 5, 10] }, edge: eref(top[0]), end: 0 }, ox: 1e308, oy: 1e308, oz: 1e308 }] },
];
for (const s of scen) for (const bsel of ['both', 'noplate', 'noblock']) for (const grounded of [false, true]) {
  K('placeFrames', { scen: s.name, builds: bsel, ground: grounded, fp: s.fp, waits: s.waits || [] }, () => {
    const x = mk(); x.framePlaces = clone(s.fp);
    const bl = new Map(); if (bsel !== 'noblock') bl.set('p1', block); if (bsel !== 'noplate') bl.set('p2', plate);
    const world = new Map([['i1', x.instances[0].place]]); if (grounded) world.set('i2', x.instances[1].place);
    const problems = [];
    F.placeFrames(x, world, bl, problems, { byJoint: new Set(grounded ? ['i2'] : []), waits: new Set(s.waits || []) });
    return J({ world: [...world], problems, places: x.instances.map((i) => i.place) });
  });
}
K('worldFrames', {}, () => { const x = mk(); const p = { id: 'q1', inst: 'i2', to: 'i1', from: cornerRefs[0], onto: cornerRefs[0] }; const p2 = { id: 'q1', inst: 'i2', to: 'i1', from: { kind: 'corner', x: eref(plate.edges[0]), y: eref(plate.edges[1]) }, onto: cornerRefs[0] }; const bl = new Map([['p1', block], ['p2', plate]]); const world = new Map([['i1', V.translation([1, 1, 1])], ['i2', V.rotationAbout([0, 0, 0], [0, 0, 1], 90)]]); return J([F.worldFrames(x, p, bl, world), F.worldFrames(x, p2, bl, world), F.worldFrames(x, p2, new Map([['p1', block]]), world), F.worldFrames(x, p2, bl, new Map())]); });
K('inWorld', {}, () => J(F.inWorld({ o: [1, 2, 3], x: [1, 0, 0], y: [0, 1, 0], z: [0, 0, 1] }, V.matMul(V.translation([5, 6, 7]), V.rotationAbout([0, 0, 0], [0, 0, 1], 30)))));

// ---------------------------------------------------------------- readFramePlaces
const ids = new Set(['i1', 'i2', 'i3']);
const goodFrame = { kind: 'corner', x: { faces: ['a', 'b'], at: [0, 0, 0] }, y: { faces: ['a'], at: [1, 0, 0] } };
const fpRaw = (o) => ({ id: 'q1', inst: 'i2', to: 'i1', from: goodFrame, onto: goodFrame, ...o });
const raws = [undefined, null, [], 'x', {}, [fpRaw({})], [fpRaw({ ox: 1, oy: -2.5, oz: 0, rx: 10, ry: 20, rz: 30 })], [fpRaw({ ox: 'a' })], [fpRaw({ ox: 1e10 })], [fpRaw({ ox: null })], [fpRaw({ inst: 'i9' })], [fpRaw({ to: 'i9' })], [fpRaw({ to: 'i2' })], [fpRaw({ id: 'bad' })], [fpRaw({ id: 'q1234567890' })],
  [fpRaw({}), fpRaw({ id: 'q2', to: 'i3' })], [fpRaw({}), fpRaw({ id: 'q2', inst: 'i3', to: 'i2' })], [fpRaw({ id: 'q1' }), fpRaw({ id: 'q1', inst: 'i3' })], [fpRaw({ id: 'q1', inst: 'i2', to: 'i3' }), fpRaw({ id: 'q2', inst: 'i3', to: 'i2' })],
  [fpRaw({ from: null })], [fpRaw({ from: { kind: 'x' } })], [fpRaw({ onto: { kind: 'face', face: { name: 'f1.end', at: [1, 2, 3] }, edge: { faces: ['a', 'b'], at: [0, 0, 0] }, end: 1 } })], [fpRaw({ onto: { kind: 'face', face: { name: 'f1.end', at: [1, 2, 3] }, edge: { faces: ['a', 'b'], at: [0, 0, 0] }, end: 7 } })], [fpRaw({ onto: { kind: 'face', face: null, edge: goodFrame.x } })],
  [fpRaw({ onto: { kind: 'points', origin: { kind: 'vertex', edge: goodFrame.x, p: [1, 2, 3] }, x: { kind: 'vertex', edge: goodFrame.x, p: [1, 2, 3] }, xy: { kind: 'vertex', edge: goodFrame.y, p: [1, 2, 3] } } })], [fpRaw({ onto: { kind: 'points', origin: { kind: 'vertex', edge: goodFrame.x, p: [1, 2, 3] }, x: { kind: 'nope' }, xy: {} } })],
  [fpRaw({ from: { kind: 'corner', x: { faces: [], at: [0, 0, 0] }, y: goodFrame.y } })], [fpRaw({ from: { kind: 'corner', x: { faces: ['a', 'b', 'c'], at: [0, 0, 0] }, y: goodFrame.y } })], [fpRaw({ from: { kind: 'corner', x: { faces: ['a', ''], at: [0, 0, 0] }, y: goodFrame.y } })], [fpRaw({ from: { kind: 'corner', x: { faces: ['a'], at: [0, 0] }, y: goodFrame.y } })], [fpRaw({ from: { kind: 'corner', x: { faces: ['a'], at: [0, 0, 1e9] }, y: goodFrame.y } })],
  Array.from({ length: 5001 }, () => ({})), [null], [5], [fpRaw({ id: 5 })],
];
for (const raw of raws) K('readFramePlaces', { raw: raw === undefined ? '@undef' : raw }, () => { const taken = new Set(); const take = (id, re) => { if (typeof id !== 'string' || !re.test(id) || taken.has(id)) throw new Error(I18N.t('model.assembly.file.bad_id')); taken.add(id); return id; }; return J(F.readFramePlaces(raw, ids, take)); });

// ---------------------------------------------------------------- asm-from
const refFace = { at: 'face', on: { name: 'f1.side:e', at: [10, 5, 5] } }, refEdge = { at: 'edge', on: { kind: 'edge', name: 'f1.end|f1.side:e', faces: ['f1.end', 'f1.side:e'], at: [10, 5, 10] } };
const tblIdx = (list) => list.map((_, i) => i);
for (const bk of ['block', 'plate', 'none']) {
  const b = builds[bk];
  for (let i = -1; i < 9; i++) { K('refFromPick.face', { build: bk, face: i }, () => J(FR.refFromPick(b, { face: i }))); K('refFromPick.edge', { build: bk, edge: i }, () => J(FR.refFromPick(b, { edge: i }))); }
  for (const r of [refFace, refEdge, { at: 'face', on: { name: 'f2.hole', at: [5, 5, 5] } }, { at: 'edge', on: { kind: 'edge', name: 'f1.end|f2.hole', faces: ['f1.end', 'f2.hole'], at: [7, 5, 10] } }, { at: 'face', on: { name: 'nope', at: [0, 0, 0] } }, { at: 'face', on: { name: 'g1.end', at: [2, 2, 3] } }]) K('refGeometry', { build: bk, ref: r }, () => J(FR.refGeometry(b, r)));
}
for (const r of [refFace, refEdge, { at: 'face', on: { name: 'g1.end', at: [0, 0, 0] } }, { at: 'face', on: { name: 'zz.end', at: [0, 0, 0] } }]) for (const part of [mk().parts.p1.part, mk().parts.p2.part]) K('refName', { part, ref: r }, () => FR.refName(part, r));
const frame0 = V.basisMatrix([1, 0, 0], [0, 1, 0], [0, 0, 1], [0, 0, 0]);
const frame1 = V.basisMatrix([0, 1, 0], [0, 0, 1], [1, 0, 0], [1, 2, 3]);
const frame2 = V.matMul(V.translation([2, 0, 0]), V.rotationAbout([0, 0, 0], [0, 1, 0], 0.2));
const geos = [{ kind: 'face', n: [1, 0, 0], q: [10, 5, 5] }, { kind: 'face', n: [0, 0, 1], q: [5, 5, 10] }, { kind: 'face', n: [0, -1, 0], q: [5, 0, 5] }, { kind: 'face', n: [0.7071067811865476, 0.7071067811865476, 0], q: [5, 5, 5] }, { kind: 'edge', a: [0, 0, 10], b: [10, 0, 10] }, { kind: 'edge', a: [10, 0, 0], b: [10, 0, 10] }, { kind: 'edge', a: [0, 0, 0], b: [1, 1, 1] }, { kind: 'edge', a: [0, 0, 5], b: [1e-9, 0, 5] }];
for (const fr of [frame0, frame1, frame2]) for (const g of geos) for (const key of ['ox', 'oy', 'offset']) for (const values of [{}, { ox: 2, oy: 3, offset: 4 }, { ox: null, oy: 'x' }]) K('refPosition', { frame: fr, key, values, geo: g }, () => J(FR.refPosition(fr, key, values, g)));
const jointFrom = { id: 'j1', a: { inst: 'i1', plane: { kind: 'face', name: 'f1.end' } }, b: { inst: 'i2', plane: { kind: 'face', name: 'g1.end' } }, name: 'Hinge', type: 'rigid', angle: 0, offset: 0 };
const exactMateBuild = block;
for (const key of ['ox', 'oy', 'offset']) for (const ref of [refFace, refEdge, { at: 'face', on: { name: 'f1.end', at: [5, 5, 10] } }, { at: 'face', on: { name: 'nope', at: [0, 0, 0] } }, { at: 'edge', on: { kind: 'edge', name: 'f1.start|f1.side:s', faces: ['f1.start', 'f1.side:s'], at: [5, 0, 0] } }]) for (const start of [{}, { ox: 3, oy: 4, offset: 5 }, { ox: 10, offset: 10 }, { expr: { ox: 'a', offset: 'b' }, ox: 2 }]) {
  K('setFrom', { key, ref, start }, () => { const j = { ...clone(jointFrom), ...clone(start) }; const fr = A.mateFrame(j.a, exactMateBuild, mk().parts.p1.part); const ok = FR.setFrom(j, fr, exactMateBuild, mk().parts.p1.part, key, ref); return J({ ok, j }); });
}
K('clearFrom', {}, () => { const j = { from: { ox: { d: 1 }, oy: { d: 2 } } }; FR.clearFrom(j, 'ox'); const a = J(j); FR.clearFrom(j, 'oy'); const b = J(j); FR.clearFrom(j, 'oy'); FR.clearFrom({}, 'ox'); return J({ a, b }); });
K('setDistance', {}, () => { const j = { from: { ox: { d: 1, s: 1 } } }; FR.setDistance(j, 'ox', 2.123456789123); FR.setDistance(j, 'oy', 5); FR.setDistance({}, 'ox', 1); return J(j); });
for (const key of ['ox', 'oy', 'offset']) for (const value of [0, 1.5, -3, 10, 7]) for (const bsel of [true, false]) K('setOffsetValue', { key, value, build: bsel }, () => {
  const j = { ...clone(jointFrom), from: { [key]: { from: refFace, d: 2, s: 1, name: 'Slot' } }, ox: 1, oy: 2, offset: 3 }; const fr = A.mateFrame(j.a, block, mk().parts.p1.part);
  FR.setOffsetValue(j, fr, bsel ? block : undefined, key, value); const k2 = { ...clone(jointFrom), ox: 1 }; FR.setOffsetValue(k2, fr, block, key, value); return J({ j, k2 });
});
K('updateFrom', {}, () => {
  const x = mk(); x.joints = [{ ...clone(jointFrom), id: 'j1', from: { offset: { from: refFace, d: 3, s: 1, name: 'Slot' }, ox: { from: refEdge, d: 1, s: -1, name: 'Edge' } } }, { ...clone(jointFrom), id: 'j2', name: 'Gone', from: { oy: { from: { at: 'face', on: { name: 'nope', at: [0, 0, 0] } }, d: 1, s: 1, name: 'X' }, offset: { from: { at: 'face', on: { name: 'f1.end', at: [5, 5, 10] } }, d: 1, s: 1, name: 'Top' } }, ox: 3 },
    { ...clone(jointFrom), id: 'j3', a: { inst: 'i1', plane: { kind: 'face', name: 'zzz' } }, from: { ox: { from: refFace, d: 1, s: 1, name: 'A' } }, ox: 7 }, { ...clone(jointFrom), id: 'j4', a: { inst: 'i2', plane: { kind: 'face', name: 'g1.end' } }, from: { ox: { from: refFace, d: 1, s: 1, name: 'A' } }, ox: 8 }, { ...clone(jointFrom), id: 'j5' }];
  const bl = new Map([['p1', block]]);
  const lost = FR.updateFrom(x, bl, A.mateFrame);
  return J({ lost, joints: x.joints });
});
K('updateFrom.nobuild', {}, () => { const x = mk(); x.joints = [{ ...clone(jointFrom), from: { ox: { from: refFace, d: 1, s: 1, name: 'A' } }, ox: 8 }]; const lost = FR.updateFrom(x, new Map(), A.mateFrame); return J({ lost, joints: x.joints }); });
const rf = (o) => ({ from: { at: 'face', on: { name: 'f1.end', at: [1, 2, 3.1234567] } }, d: 2, s: 1, name: 'N', ...o });
for (const raw of [null, undefined, 5, [], {}, { ox: rf({}) }, { ox: rf({}), oy: rf({ s: -1, d: -3 }), offset: { from: { at: 'edge', on: { kind: 'edge', name: 'a|b', faces: ['a', 'b'], at: [0, 0, 0] } }, d: 0, s: 1 } }, { ox: rf({ s: 0 }) }, { ox: rf({ d: NaN }) }, { ox: rf({ d: 1e8 }) }, { ox: rf({ d: '3' }) }, { ox: null }, { ox: { from: { at: 'vertex', on: {} }, d: 1, s: 1 } }, { ox: { from: { at: 'face', on: { name: 5, at: [0, 0, 0] } }, d: 1, s: 1 } }, { ox: rf({ name: 'x'.repeat(100) }) }, { ox: rf({ name: 5 }) }, { ox: rf({}), zzz: 5 }, { ox: undefined }, { ox: rf({ from: undefined }) }, { ox: rf({ line: 1 }) }]) K('readFrom', { raw: raw === undefined ? '@undef' : raw }, () => J(FR.readFrom(raw)));
// catchList / pickCatch / toStep
for (const bk of ['block', 'plate', 'none']) for (const fr of [V.basisMatrix([1, 0, 0], [0, 1, 0], [0, 0, 1], [0, 0, 10]), V.basisMatrix([1, 0, 0], [0, 1, 0], [0, 0, 1], [1, 1, 10]), V.basisMatrix([1, 0, 0], [0, 0, 1], [0, -1, 0], [0, 0, 0]), V.basisMatrix([1, 0, 0], [0, 1, 0], [0, 0, 1], [0, 0, 3]), V.basisMatrix([1, 0, 0], [0, 1, 0], [0, 0, 1], [0, 0, 0])]) K('catchList', { build: bk, frame: fr }, () => J(FR.catchList(builds[bk], fr)));
const cl = FR.catchList(block, V.basisMatrix([1, 0, 0], [0, 1, 0], [0, 0, 1], [0, 0, 10]));
const scr = (p) => (p[2] > 100 ? null : [p[0] * 10, p[1] * 10]);
for (const [x, y] of [[0, 0], [50, 50], [100, 100], [3, 3], [55, 45], [1000, 1000]]) for (const reach of [10, 3, 100]) K('pickCatch', { list: cl, x, y, reach }, () => { const c = FR.pickCatch(cl, scr, x, y, reach); return c ? cl.indexOf(c) : null; });
for (const [v, step] of [[1.234, 0.5], [1.24, 0.5], [-1.26, 0.5], [3, 0], [3.0000000001, -1], [7.5, 2], [1e-12, 1], [2.5, 1], [-2.5, 1]]) K('toStep', { v, step }, () => FR.toStep(v, step));
K('const', {}, () => J({ FROM_KEYS: FR.FROM_KEYS, PLACE_MAX: F.PLACE_MAX }));
process.stdout.write(JSON.stringify({ fixtures: { block, plate, asm: mk(), jointFrom }, cases }));
