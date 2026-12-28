// Node oracle for the placing stack of assembly.js (0.17.0): placeAll (the tree walk, the loop solver, the incremental placing, the
// couplings, sub-assembly and group ties, frame placements), jointValue / limitOf / jointMotion, endFrame, jointChain, tangentGeometry,
// tangentStart, applySolved, on chosen assemblies. Maps are saved as arrays of [key, value].
//   node tests/asm_place_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/asm_place_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const A = await import(url('assembly.js'));
const V = await import(url('vec.js'));

const cases = [];
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : v }; } catch (e) { return { err: String(e && e.message) }; } };
const K = (op, args, fn) => cases.push({ op, args, out: run(fn) });
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const clone = (x) => JSON.parse(JSON.stringify(x));

// ------------------------------------------------------------ builds
const planeSet = (names) => Object.fromEntries(names.map(([n, nn, o]) => [n, { n: nn, o }]));
const block = {
  exact: true,
  faces: [{ name: 'f1.end', at: [5, 5, 10], type: 'plane', n: [0, 0, 1] }, { name: 'f1.start', at: [5, 5, 0], type: 'plane', n: [0, 0, -1] }, { name: 'f1.side:s', at: [5, 0, 5], type: 'plane', n: [0, -1, 0] }, { name: 'f1.side:e', at: [10, 5, 5], type: 'plane', n: [1, 0, 0] }, { name: 'f1.side:n', at: [5, 10, 5], type: 'plane', n: [0, 1, 0] }, { name: 'f1.side:w', at: [0, 5, 5], type: 'plane', n: [-1, 0, 0] }, { name: 'f2.hole', at: [7, 5, 5], type: 'cylinder', axis: { o: [5, 5, 0], d: [0, 0, 1] }, r: 2 }],
  edges: [], planes: planeSet([['f1.end', [0, 0, 1], [0, 0, 10]], ['f1.start', [0, 0, -1], [0, 0, 0]], ['f1.side:s', [0, -1, 0], [0, 0, 0]], ['f1.side:e', [1, 0, 0], [10, 0, 0]], ['f1.side:n', [0, 1, 0], [0, 10, 0]], ['f1.side:w', [-1, 0, 0], [0, 0, 0]]]),
  stats: { bbox: { min: [0, 0, 0], max: [10, 10, 10] } },
};
const plate = {
  exact: true, faces: [{ name: 'g1.end', at: [2, 2, 3], type: 'plane', n: [0, 0, 1] }, { name: 'g1.start', at: [2, 2, 0], type: 'plane', n: [0, 0, -1] }, { name: 'g1.side:a', at: [2, 0, 1.5], type: 'plane', n: [0, -1, 0] }, { name: 'g1.side:b', at: [0, 2, 1.5], type: 'plane', n: [-1, 0, 0] }],
  edges: [], planes: planeSet([['g1.end', [0, 0, 1], [0, 0, 3]], ['g1.start', [0, 0, -1], [0, 0, 0]], ['g1.side:a', [0, -1, 0], [0, 0, 0]], ['g1.side:b', [-1, 0, 0], [0, 0, 0]]]), stats: { bbox: { min: [0, 0, 0], max: [4, 4, 3] } },
};
const builds = { p1: block, p2: plate };
const toMap = (o) => new Map(Object.entries(o));
const T = (x, y, z) => V.translation([x, y, z]);
const end = (inst, face, more = {}) => ({ inst, plane: { kind: 'face', name: face }, ...more });
const P1 = { name: 'Block', part: { name: 'Block', features: [] } }, P2 = { name: 'Plate', part: { name: 'Plate', features: [] } };
const inst = (id, part, place, more = {}) => ({ id, part, name: id.toUpperCase(), place, ...more });
const base = (instances, joints, more = {}) => ({ seq: 50, parts: { p1: clone(P1), p2: clone(P2) }, instances, joints, ...more });
const jt = (id, type, a, b, more = {}) => ({ id, name: 'Joint ' + id, type, a, b, angle: 0, offset: 0, ...more });

// ------------------------------------------------------------ assemblies
const asms = {};
asms.chain = base([inst('i1', 'p1', T(0, 0, 0)), inst('i2', 'p2', T(5, 5, 5)), inst('i3', 'p2', T(9, 9, 9)), inst('i4', 'p1', T(1, 2, 3))], [
  jt('j1', 'rigid', end('i1', 'f1.end'), end('i2', 'g1.start'), { offset: 2, ox: 1, oy: -1 }),
  jt('j2', 'revolute', end('i2', 'g1.side:a'), end('i3', 'g1.side:b'), { angle: 30, limits: { min: -20, max: 25 } }),
  jt('j3', 'slider', end('i3', 'g1.end'), end('i4', 'f1.start'), { offset: 4, limits: { min: 0, max: 3 } }),
]);
asms.types = base([inst('i1', 'p1', T(0, 0, 0)), inst('i2', 'p2', T(0, 0, 0)), inst('i3', 'p2', T(0, 0, 0)), inst('i4', 'p2', T(0, 0, 0)), inst('i5', 'p2', T(0, 0, 0)), inst('i6', 'p2', T(0, 0, 0))], [
  jt('j1', 'cylindrical', end('i1', 'f1.end'), end('i2', 'g1.start'), { angle: 33, offset: 1.5, ox: 0.5, limits: { angle: { min: -10, max: 100 }, offset: { min: 0, max: 1 } } }),
  jt('j2', 'planar', end('i1', 'f1.side:e'), end('i3', 'g1.start'), { dx: 2, dy: -3, angle: 45 }),
  jt('j3', 'ball', end('i1', 'f1.side:n'), end('i4', 'g1.start'), { angle: 10, tiltX: 20, tiltY: -30 }),
  jt('j4', 'pinslot', end('i1', 'f1.side:w'), end('i5', 'g1.start'), { slide: 3, angle: 15, slotDir: 40 }),
  jt('j5', 'planar', end('i1', 'f1.start', { center: true }), end('i6', 'g1.start'), { dx: 2, dy: 3, angle: 60 }),
]);
asms.level = base([inst('i1', 'p1', T(0, 0, 0)), inst('i2', 'p2', T(7, 7, 7))], [jt('j1', 'revolute', end('i1', 'f1.end'), end('i2', 'g1.end'), { angle: 20, level: true })]);
asms.tri = base([inst('i1', 'p1', T(0, 0, 0)), inst('i2', 'p1', T(12, 0, 0)), inst('i3', 'p1', T(6, 11, 0))], [
  jt('j1', 'revolute', end('i1', 'f1.side:e'), end('i2', 'f1.side:w'), { angle: 10 }),
  jt('j2', 'revolute', end('i2', 'f1.side:n'), end('i3', 'f1.side:s'), { angle: 20 }),
  jt('j3', 'revolute', end('i3', 'f1.side:w'), end('i1', 'f1.side:n'), { angle: 30 }),
]);
asms.loop4 = base([inst('i1', 'p1', T(0, 0, 0)), inst('i2', 'p2', T(11, 0, 0)), inst('i3', 'p2', T(11, 11, 0)), inst('i4', 'p1', T(0, 11, 0))], [
  jt('j1', 'revolute', end('i1', 'f1.side:e'), end('i2', 'g1.side:b'), { angle: 5 }),
  jt('j2', 'slider', end('i2', 'g1.side:a'), end('i3', 'g1.side:b'), { offset: 1, limits: { min: -5, max: 5 } }),
  jt('j3', 'revolute', end('i3', 'g1.end'), end('i4', 'f1.side:e'), { angle: -5 }),
  jt('j4', 'planar', end('i4', 'f1.side:s'), end('i1', 'f1.side:n'), { dx: 0.5, dy: 0.5, angle: 2 }),
]);
asms.rigidloop = base([inst('i1', 'p1', T(0, 0, 0)), inst('i2', 'p1', T(0, 0, 10)), inst('i3', 'p1', T(0, 0, 20))], [
  jt('j1', 'rigid', end('i1', 'f1.end'), end('i2', 'f1.start'), {}), jt('j2', 'rigid', end('i2', 'f1.end'), end('i3', 'f1.start'), {}), jt('j3', 'rigid', end('i3', 'f1.end'), end('i1', 'f1.start'), { offset: 3 }),
]);
asms.coupled = base([inst('i1', 'p1', T(0, 0, 0)), inst('i2', 'p1', T(0, 0, 0)), inst('i3', 'p1', T(0, 0, 0))], [
  jt('j1', 'revolute', end('i1', 'f1.end'), end('i2', 'f1.start'), { angle: 40 }), jt('j2', 'revolute', end('i2', 'f1.end'), end('i3', 'f1.start'), { angle: 0, limits: { min: -50, max: 50 } }),
], { couplings: [{ id: 'c1', name: 'Gear 1', type: 'gear', driver: { joint: 'j1', key: 'angle' }, driven: { joint: 'j2', key: 'angle' }, za: 20, zb: 10, phase: 0, reverse: false }] });
asms.coupledloop = base([inst('i1', 'p1', T(0, 0, 0)), inst('i2', 'p1', T(12, 0, 0)), inst('i3', 'p1', T(6, 11, 0))], [
  jt('j1', 'revolute', end('i1', 'f1.side:e'), end('i2', 'f1.side:w'), { angle: 10 }), jt('j2', 'revolute', end('i2', 'f1.side:n'), end('i3', 'f1.side:s'), { angle: 20 }), jt('j3', 'revolute', end('i3', 'f1.side:w'), end('i1', 'f1.side:n'), { angle: 30 }),
], { couplings: [{ id: 'c1', name: 'Gear 1', type: 'gear', driver: { joint: 'j1', key: 'angle' }, driven: { joint: 'j2', key: 'angle' }, za: 10, zb: 10, phase: 3, reverse: true }] });
asms.subs = base([inst('i1', 'p1', T(0, 0, 0)), inst('i2', 'p2', T(30, 0, 0), { sub: 's1' }), inst('i3', 'p2', T(33, 0, 0), { sub: 's1' }), inst('i4', 'p1', T(40, 40, 0)), inst('i5', 'p2', T(41, 40, 0))], [
  jt('j1', 'rigid', end('i1', 'f1.end'), end('i4', 'f1.start'), {}),
  { ...jt('j2', 'revolute', end('i2', 'g1.end'), end('i3', 'g1.start'), { angle: 15 }), sub: 's1' },
], { subs: [{ id: 's1', name: 'Sub 1', root: 'i2', ties: { i3: T(0, 0, 3) } }], groups: [{ id: 'g1', name: 'Group', parts: ['i4', 'i5'], rel: { i5: T(1, 0, 0) } }] });
asms.subjoin = base([inst('i1', 'p1', T(0, 0, 0)), inst('i2', 'p2', T(30, 0, 0), { sub: 's1' }), inst('i3', 'p2', T(33, 0, 0), { sub: 's1' })], [
  jt('j1', 'revolute', end('i1', 'f1.end'), end('i2', 'g1.start'), { angle: 22 }),
], { subs: [{ id: 's1', name: 'Sub 1', root: 'i2', ties: { i3: T(0, 0, 3) } }] });
asms.broken = base([inst('i1', 'p1', T(0, 0, 0)), inst('i2', 'p2', T(5, 5, 5)), inst('i3', 'p9', T(1, 1, 1)), inst('i4', 'p2', T(2, 2, 2)), inst('i5', 'p2', T(2, 2, 2), { unloaded: true }), inst('i6', 'p2', T(2, 2, 2), { out: true })], [
  jt('j1', 'rigid', end('i1', 'f1.end'), end('i2', 'nope'), {}), jt('j2', 'rigid', end('i1', 'f1.end'), end('i3', 'g1.start'), {}), jt('j3', 'rigid', end('i1', 'f1.end'), end('i4', 'g1.start'), { offset: 'x' }),
  jt('j4', 'rigid', end('i1', 'f1.end'), end('i5', 'g1.start'), {}), jt('j5', 'rigid', end('i1', 'f1.end'), end('i6', 'g1.start'), {}),
]);
asms.rest = base([inst('i1', 'p1', T(0, 0, 0)), inst('i2', 'p2', T(5, 5, 5))], [jt('j1', 'revolute', end('i1', 'f1.end'), end('i2', 'g1.start'), { angle: 10, limits: { min: 0, max: 30 }, rest: { angle: 99 } })]);
asms.formula = base([inst('i1', 'p1', T(0, 0, 0)), inst('i2', 'p1', T(12, 0, 0)), inst('i3', 'p1', T(6, 11, 0))], [
  jt('j1', 'revolute', end('i1', 'f1.side:e'), end('i2', 'f1.side:w'), { angle: 10, expr: { angle: 'a1' } }), jt('j2', 'revolute', end('i2', 'f1.side:n'), end('i3', 'f1.side:s'), { angle: 20 }), jt('j3', 'revolute', end('i3', 'f1.side:w'), end('i1', 'f1.side:n'), { angle: 30 }),
]);
asms.frame = base([inst('i1', 'p1', T(0, 0, 0)), inst('i2', 'p2', T(5, 5, 5)), inst('i3', 'p2', T(9, 9, 9))], [jt('j1', 'rigid', end('i1', 'f1.end'), end('i3', 'g1.start'), {})], {
  framePlaces: [{ id: 'q1', inst: 'i2', to: 'i1', from: { kind: 'corner', x: { faces: ['g1.end', 'g1.side:a'], at: [2, 0, 3] }, y: { faces: ['g1.end', 'g1.side:b'], at: [0, 2, 3] } }, onto: { kind: 'corner', x: { faces: ['f1.end', 'f1.side:s'], at: [5, 0, 10] }, y: { faces: ['f1.end', 'f1.side:e'], at: [10, 5, 10] } }, ox: 1, oy: 2, oz: 0, rx: 0, ry: 0, rz: 90 }],
});
// a measured offset
asms.from = base([inst('i1', 'p1', T(0, 0, 0)), inst('i2', 'p2', T(5, 5, 5))], [jt('j1', 'rigid', end('i1', 'f1.end'), end('i2', 'g1.start'), { from: { ox: { from: { at: 'face', on: { name: 'f1.side:e', at: [10, 5, 5] } }, d: 2, s: 1, name: 'Edge' } } })]);
asms.tangent = base([inst('i1', 'p1', T(0, 0, 0)), inst('i2', 'p2', T(0, 0, 0))], [{ ...jt('j1', 'tangent', { inst: 'i1', plane: { kind: 'round', name: 'f2.hole', at: [7, 5, 5] } }, end('i2', 'g1.end'), { pair: 'cp' }), roll: 10, swing: 20, dx: 1, dy: 2, flip: false }]);
asms.tanloop = base([inst('i1', 'p1', T(0, 0, 0)), inst('i2', 'p2', T(0, 0, 0))], [{ ...jt('j1', 'tangent', { inst: 'i1', plane: { kind: 'round', name: 'f2.hole', at: [7, 5, 5] } }, end('i2', 'g1.end'), { pair: 'cp' }) }, jt('j2', 'rigid', end('i1', 'f1.end'), end('i2', 'g1.start'), {})]);
asms.dup = base([inst('i1', 'p1', T(0, 0, 0)), inst('i2', 'p1', T(3, 3, 3))], [jt('j1', 'revolute', end('i1', 'f1.end'), end('i2', 'f1.start'), { angle: 10 }), jt('j2', 'revolute', end('i1', 'f1.end'), end('i2', 'f1.start'), { angle: 40 })]);
asms.dups = base([inst('i1', 'p1', T(0, 0, 0)), inst('i2', 'p1', T(3, 3, 3)), inst('i3', 'p2', T(1, 1, 1))], [jt('j1', 'slider', end('i1', 'f1.end'), end('i2', 'f1.start'), { offset: 2, limits: { min: 0, max: 5 } }), jt('j2', 'slider', end('i1', 'f1.end'), end('i2', 'f1.start'), { offset: 9, limits: { min: -1, max: 4 } }), jt('j3', 'revolute', end('i2', 'f1.end'), end('i3', 'g1.start'), { angle: 33 })]);
asms.dupcyl = base([inst('i1', 'p1', T(0, 0, 0)), inst('i2', 'p1', T(3, 3, 3))], [jt('j1', 'cylindrical', end('i1', 'f1.end'), end('i2', 'f1.start'), { angle: 10, offset: 1 }), jt('j2', 'cylindrical', end('i1', 'f1.end'), end('i2', 'f1.start'), { angle: 200, offset: 5 }), jt('j3', 'planar', end('i1', 'f1.end'), end('i2', 'f1.start'), { dx: 1, dy: 2, angle: 5 })]);
asms.empty = base([], []);
asms.nojoints = base([inst('i1', 'p1', T(1, 2, 3)), inst('i2', 'p2', T(4, 5, 6))], []);

// ------------------------------------------------------------ the replayed cases
const norm = (r) => !r ? null : J({
  world: [...r.world].map(([k, m]) => [k, [...m]]), problems: r.problems,
  loops: r.loops && { status: r.loops.status, closed: r.loops.closed, mobility: r.loops.mobility, redundant: r.loops.redundant, conflicts: r.loops.conflicts, joints: [...r.loops.joints], values: [...r.loops.values].sort((p, q) => (p[0] < q[0] ? -1 : 1)), unknowns: r.loops.unknowns, equations: r.loops.equations, iterations: r.loops.iterations },
  coupled: r.coupled ? [...r.coupled].sort((p, q) => (p[0] < q[0] ? -1 : 1)) : null, hasInc: !!r.inc, moved: r.moved ?? null,
});
const optsOf = (o, prev) => ({ ...(o.solve === false ? { solve: false } : {}), ...(o.hold ? { hold: new Set(o.hold) } : {}), ...(o.start ? { start: new Map(Object.entries(o.start)) } : {}), ...(prev ? { prev } : {}) });
const scenarios = [];
const S = (name, steps) => scenarios.push({ name, steps });
for (const n of ['chain', 'types', 'level', 'tri', 'loop4', 'rigidloop', 'coupled', 'coupledloop', 'subs', 'subjoin', 'broken', 'rest', 'dup', 'dups', 'dupcyl', 'formula', 'frame', 'from', 'tangent', 'tanloop', 'empty', 'nojoints']) S(n, [{ opts: {} }, { opts: { solve: false } }]);
S('chain', [{ opts: {} }, { set: { j2: { angle: -10 } }, opts: {} }, { set: { j1: { offset: 7 }, j3: { offset: 2 } }, opts: {} }, { set: { j2: { angle: 15 } }, opts: { solve: false } }]);
S('tri', [{ opts: {} }, { set: { j1: { angle: 40 } }, opts: {} }, { set: { j2: { angle: -30 } }, opts: { hold: ['j2.angle'] } }, { opts: { hold: ['j1.angle', 'j2.angle'] } }, { opts: { start: { j1: { angle: 200 }, j2: { angle: -170 }, j3: { angle: 5 } } } }]);
S('loop4', [{ opts: {} }, { set: { j2: { offset: 9 } }, opts: {} }, { set: { j1: { angle: 100 }, j3: { angle: 100 } }, opts: {} }, { opts: { hold: ['j1.angle', 'j3.angle', 'j2.offset'] } }]);
S('dup', [{ opts: {} }, { set: { j1: { angle: 70 } }, opts: {} }, { opts: { hold: ['j1.angle'] } }, { opts: { start: { j1: { angle: 395 }, j2: { angle: -300 } } } }]);
S('dups', [{ opts: {} }, { set: { j3: { angle: 90 } }, opts: {} }, { opts: { hold: ['j2.offset'] } }]);
S('dupcyl', [{ opts: {} }, { opts: { hold: ['j1.angle', 'j3.dx'] } }]);
S('rigidloop', [{ opts: {} }, { set: { j3: { offset: 0 } }, opts: {} }]);
S('coupled', [{ opts: {} }, { set: { j1: { angle: 120 } }, opts: {} }]);
S('coupledloop', [{ opts: {} }, { set: { j1: { angle: 90 } }, opts: {} }]);
S('subs', [{ opts: {} }, { set: { j2: { angle: 90 } }, opts: {} }]);
S('formula', [{ opts: {} }, { set: { j2: { angle: 25 } }, opts: {} }]);
S('tangent', [{ opts: {} }, { set: { j1: { roll: 40, swing: -10 } }, opts: {} }]);
for (const sc of scenarios) K('placeAll', sc, () => {
  const asm = clone(asms[sc.name]), bm = toMap(builds);
  let prev = null;
  const out = [];
  for (const st of sc.steps) {
    for (const [id, vals] of Object.entries(st.set || {})) Object.assign(asm.joints.find((j) => j.id === id), vals);
    const r = A.placeAll(asm, bm, optsOf(st.opts || {}, prev));
    out.push(norm(r));
    prev = r;
    if (st.apply) A.applySolved(asm, r.loops);
  }
  return { steps: out, instances: asm.instances.map((i) => [...i.place]), joints: J(asm.joints) };
});
for (const name of ['tri', 'loop4', 'coupledloop', 'coupled']) K('applySolved', { name }, () => { const asm = clone(asms[name]); const r = A.placeAll(asm, toMap(builds)); A.applySolved(asm, r.loops); const r2 = A.placeAll(asm, toMap(builds)); return J({ joints: asm.joints, loops: norm(r2).loops }); });
K('applySolved.none', {}, () => { const asm = clone(asms.chain); A.applySolved(asm, null); A.applySolved(asm, {}); return J(asm.joints); });
// a part missing a build: still building
K('placeAll.nobuild', {}, () => { const asm = clone(asms.chain); return norm(A.placeAll(asm, toMap({ p1: block }))); });
K('placeAll.nobuilds', {}, () => { const asm = clone(asms.chain); return norm(A.placeAll(asm, new Map())); });
K('placeAll.tanbuild', {}, () => { const asm = clone(asms.tangent); return norm(A.placeAll(asm, toMap({ p1: block }))); });

// jointValue / limitOf / jointMotion over every type
const vj = [];
const T0 = { id: 'x', a: {}, b: {} };
for (const type of ['rigid', 'revolute', 'slider', 'cylindrical', 'planar', 'ball', 'pinslot']) for (const lim of [undefined, { min: -5, max: 5 }, { angle: { min: -1, max: 1 }, offset: { min: 0, max: 2 }, dx: { min: 1, max: 2 }, slide: { min: 0, max: 1 }, tiltX: { min: -3, max: 3 } }, { min: 'a', max: 1 }, null])
  for (const vals of [{}, { angle: 30, offset: 4, dx: 2, dy: -2, tiltX: 20, tiltY: 5, slide: 3, slotDir: 40, ox: 1, oy: 2 }, { angle: 400, offset: -9, dx: 9, dy: 9, tiltX: -90, slide: 7, ox: null, oy: 'x' }, { angle: null, offset: undefined, ox: 0 }])
    vj.push({ ...T0, type, ...(lim === undefined ? {} : { limits: lim }), ...vals });
vj.push({ ...T0, type: 'planar', a: { center: true }, dx: 3, dy: 4, angle: 20 }, { ...T0, type: 'planar', b: { center: true }, dx: 3, dy: 4, angle: 20 }, { ...T0, type: 'nope', angle: 3, offset: 2 });
for (const pair of ['cp', 'sp', 'cc', 'sc', 'ss', 'zz']) for (const lim of [undefined, { min: -5, max: 5 }, { roll: { min: -2, max: 2 }, swing: { min: 0, max: 5 } }]) vj.push({ ...T0, type: 'tangent', pair, ...(lim ? { limits: lim } : {}), roll: 30, swing: 40, around: 50, along: 3, rise: 9, dx: 5, dy: 6, angle: 7, tiltX: 8, tiltY: 9 });
vj.forEach((j, ji) => {
  K('limitOf', { ji }, () => J(A.limitOf(j) ?? null));
  for (const key of ['angle', 'offset', 'dx', 'roll', 'swing', 'slide', 'zz']) { K('limitOf.key', { ji, key }, () => J(A.limitOf(j, key) ?? null)); K('jointValue.key', { ji, key }, () => A.jointValue(j, key)); }
  K('jointValue', { ji }, () => A.jointValue(j));
  K('jointMotion', { ji }, () => J([...A.jointMotion(j)]));
});
// endFrame / jointChain / tangentGeometry / tangentStart
const bmA = (b) => toMap(b);
for (const [name, jid] of [['chain', 'j1'], ['chain', 'j2'], ['types', 'j1'], ['types', 'j5'], ['level', 'j1'], ['broken', 'j1'], ['broken', 'j2'], ['tangent', 'j1'], ['tanloop', 'j1']]) {
  const asm = asms[name], j = asm.joints.find((x) => x.id === jid);
  for (const which of ['full', 'no2']) {
    const b = bmA(which === 'full' ? builds : { p1: block });
    K('jointChain', { name, jid, builds: which, overs: [null, { angle: 55 }, { offset: 3, angle: -20, roll: 5, swing: 7 }] }, () => { const f = A.jointChain(asm, b, j); return J([f(), f({ angle: 55 }), f({ offset: 3, angle: -20, roll: 5, swing: 7 })].map((m) => [...m])); });
    if (j.type !== 'tangent') K('endFrame.a', { name, jid, builds: which }, () => { const f = A.jointChain(asm, b, { ...j, type: 'rigid' }); return J([...f()]); });
    if (j.type === 'tangent') K('tangentGeometry', { name, jid, builds: which }, () => J(A.tangentGeometry(asm, b, j)));
  }
}
{
  const asm = asms.tangent, b = toMap(builds), world = new Map([['i1', T(0, 0, 0)], ['i2', V.matMul(T(8, 5, 12), V.rotationAbout([0, 0, 0], [1, 0, 0], 5))]]);
  const round = { inst: 'i1', plane: { kind: 'round', name: 'f2.hole', at: [7, 5, 5] } };
  for (const [a, bb, inside, w, bs] of [[round, end('i2', 'g1.end'), false, world, b], [round, end('i2', 'g1.end'), true, world, b], [round, end('i2', 'g1.end'), false, new Map(), b], [end('i1', 'f1.end'), end('i2', 'g1.end'), false, world, b], [round, end('i1', 'g1.end'), false, world, b], [round, end('i2', 'g1.end'), false, world, toMap({ p1: block })], [{ inst: 'i1', plane: { kind: 'round', name: 'zz' } }, end('i2', 'g1.end'), false, world, b]])
    K('tangentStart', { a, b: bb, inside, world: [...w], builds: bs.size }, () => J(A.tangentStart(asm, bs, w, a, bb, { inside })));
}
process.stdout.write(JSON.stringify({ fixtures: { builds, asms, vj }, cases }));
