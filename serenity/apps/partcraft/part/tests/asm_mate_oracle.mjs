// Node oracle for connectors.js, asm-connectors.js, asm-origin.js, asm-face-middle.js, topo-refs.js and the mate frame of assembly.js (0.17.0)
// on chosen builds and joint ends (good and hostile). The non-exported mateFrame is reached through the exported API of assembly.js.
//   node tests/asm_mate_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/asm_mate_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const C = await import(url('connectors.js'));
const AC = await import(url('asm-connectors.js'));
const AO = await import(url('asm-origin.js'));
const FM = await import(url('asm-face-middle.js'));
const TR = await import(url('topo-refs.js'));
const A = await import(url('assembly.js'));
const BR = await import(url('brep.js'));
const V = await import(url('vec.js'));

const cases = [];
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : v }; } catch (e) { return { err: String(e && e.message) }; } };
const K = (op, args, fn) => cases.push({ op, args, out: run(fn) });
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));

// ---------------------------------------------------------------- a part and its builds
const part = { name: 'Block', features: [{ id: 'f1', name: 'Base' }, { id: 'f2', name: 'Pocket' }], connectors: [] };
const faces = [
  { name: 'f1.start', at: [5, 5, 0], type: 'plane', area: 100, n: [0, 0, -1] },
  { name: 'f1.end', at: [5, 5, 10], type: 'plane', area: 90, n: [0, 0, 1], line: 'a>b' },
  { name: 'f1.side:e1', at: [0, 5, 5], type: 'plane', area: 50, n: [-1, 0, 0] },
  { name: 'f2.hole', at: [5, 2, 5], type: 'cylinder', area: 20, axis: { o: [5, 2, 0], d: [0, 0, 1] }, r: 1.5 },
  { name: 'f2.fillet', at: [9, 9, 5], type: 'torus', area: 12, surf: { c: [9, 9, 8], d: [0, 0, -3], R: 4, range: [0, 4] } },
  { name: 'f2.ring', at: [1, 1, 5], type: 'torus', area: 12, axis: { o: [1, 1, 2], d: [0, 0, 2] }, R: 3 },
  { name: 'f2.arc', at: [1, 9, 5], type: 'torus', area: 12, surf: { c: [1, 9, 2], d: [1, 0, 0], R: 2 } },
  { name: '?', at: [0, 0, 0], type: 'plane' }, { type: 'plane' },
];
const edges = [
  { faces: ['f1.end', 'f1.side:e1'], at: [0, 5, 10], a: [0, 0, 10], b: [0, 10, 10], len: 10, type: 'line', lines: ['q', null] },
  { faces: ['f1.start', 'f1.side:e1'], at: [0, 5, 0], a: [0, 0, 0], b: [0, 10, 0], len: 10, type: 'line' },
  { faces: ['f1.end', 'f2.hole'], at: [5, 3.5, 10], a: [6.5, 2, 10], b: [6.5, 2, 10], len: 9.42, type: 'circle', circ: { c: [5, 2, 10], n: [0, 0, 1], r: 1.5 } },
  { faces: ['f2.hole', 'f1.start'], at: [5, 3.5, 0], a: [6.5, 2, 0], b: [3.5, 2, 0], len: 4.7, type: 'arc', circ: { c: [5, 2, 0], n: [0, 0, -1], r: 1.5 } },
  { faces: ['f1.end', 'f1.side:e1'], at: [0, 0, 5], a: [0, 0, 0], b: [0, 0, 10], len: 10, type: 'line' },
  { faces: ['f1.end'], at: [1, 1, 1], a: [0, 0, 0], b: [1, 1, 1] }, null,
];
const mesh = {
  positions: [0, 0, 10, 4, 0, 10, 4, 4, 10, 0, 4, 10, 6, 6, 10, 10, 6, 10, 10, 10, 10, 6, 10, 10, 0, 0, 5, 1, 0, 5, 0, 1, 5, 20, 20, 10, 21, 20, 10, 20, 21, 10],
  indices: [0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7, 8, 9, 10, 11, 12, 13],
  triFace: [1, 1, 1, 1, 0, 3],
};
const ringMesh = { positions: [], indices: [], triFace: [] };
{ // face 5 (f2.ring): three quarters of a ring about its axis (z) at (1, 1): points on a circle radius 3 from angle 0 to 270 deg
  const c = [1, 1, 2], R = 3;
  for (let k = 0; k <= 6; k++) { const a = (k / 6) * 1.5 * Math.PI; ringMesh.positions.push(c[0] + R * Math.cos(a), c[1] + R * Math.sin(a), c[2]); }
  for (let k = 0; k < 5; k++) { ringMesh.indices.push(k, k + 1, k + 2); ringMesh.triFace.push(5); }
}
const refGeom = new Map([['f3', { kind: 'plane', frame: { o: [0, 0, 2], x: [1, 0, 0], y: [0, 1, 0], n: [0, 0, 1] } }], ['f4', { kind: 'axis' }]]);
const results = new Map([['f1', { status: 'ok' }], ['f2', { status: 'ok' }]]);
const axes = new Map([['f2', { o: [5, 2, 0], d: [0, 0, 1] }]]);
const holeAxes = new Map([['f2', [{ o: [5, 2, 0], d: [0, 0, 1] }, { o: [8, 2, 0], d: [0, 0, 1] }]]]);
const planes = { 'f1.start': { n: [0, 0, -1], o: [0, 0, 0] }, 'f1.end': { n: [0, 0, 1], o: [0, 0, 10] }, 'f1.side:e1': { n: [-1, 0, 0], o: [0, 0, 0] }, 'f9.end': { n: [0, 0, 1], o: [0, 0, 12] }, 'f1.end2': { n: [0.02, 0, 1], o: [0, 0, 12] }, 'f1.far': { n: [0, 0, 1], o: [0, 0, 30] } };
const builds = {
  exact: { exact: true, faces, edges, mesh, planes, refGeom, results, candidates: new Map(), axes, holeAxes },
  exactRing: { exact: true, faces, edges, mesh: ringMesh, planes, refGeom, axes, holeAxes },
  exactNoMesh: { exact: true, faces, edges, planes, refGeom },
  meshy: { exact: false, faces, edges, mesh, refGeom, results, candidates: new Map(), axes, holeAxes },
  bare: {},
};
// JSON copies (Maps as objects) for the Rust side
const toJ = (b) => J(Object.fromEntries(Object.entries(b).map(([k, v]) => [k, v instanceof Map ? Object.fromEntries(v) : v])));
const BJ = Object.fromEntries(Object.entries(builds).map(([k, b]) => [k, toJ(b)]));
const bn = (k) => (k === 'none' ? undefined : builds[k]);

// ---------------------------------------------------------------- topo-refs
for (const k of ['exact', 'bare', 'exactNoMesh']) {
  K('tables', { build: k }, () => { const b = builds[k]; return J(TR.tables(b.faces ? b : undefined)); });
}
const tbl = TR.tables(builds.exact);
const refsF = [{ name: 'f1.end', at: [5, 5, 10] }, { name: 'f1.end', at: [5, 5, 10], line: 'a>b' }, { name: 'f1.end', at: [5, 5, 10], line: 'zz' }, { name: 'f1.start', at: [0, 0, 0] }, { name: 'nope', at: [0, 0, 0] }, { name: 'f1.side:e1', at: [1, 2, 3], line: 'x' }];
for (const r of refsF) { K('find.face', { ref: r }, () => J(TR.find('face', tbl, r))); K('cleanRef.face', { raw: r }, () => J(TR.cleanRef('face', r))); }
const refsE = [{ kind: 'edge', name: 'f1.end|f1.side:e1', faces: ['f1.end', 'f1.side:e1'], at: [0, 5, 10] }, { kind: 'edge', name: 'f1.end|f1.side:e1', faces: ['f1.end', 'f1.side:e1'], at: [0, 0, 5], lines: ['q', null] }, { kind: 'edge', name: 'f1.end|f1.side:e1', faces: ['f1.end', 'f1.side:e1'], at: [0, 0, 5], lines: [null, 'q'] }, { kind: 'edge', name: 'f1.end|f1.side:e1', faces: ['f1.end', 'f1.side:e1'], at: [0, 0, 5], lines: [null, null] }, { kind: 'edge', name: 'f1.end|f1.side:e1', faces: ['f1.side:e1', 'f1.end'], at: [0, 0, 5], lines: ['zzz', 'yyy'] }, { kind: 'edge', name: 'bad', faces: ['a', 'b'], at: [0, 0, 0] }, { kind: 'edge', name: 'f1.end|f2.hole', faces: ['f2.hole', 'f1.end'], at: [5, 3, 10], lines: ['a', 5] }];
for (const r of refsE) { K('find.edge', { ref: r }, () => J(TR.find('edge', tbl, r))); K('cleanRef.edge', { raw: r }, () => J(TR.cleanRef('edge', r))); }
for (const r of [{ kind: 'vertex', name: 'f1.end|f1.side:e1', at: [0, 0, 10] }, { kind: 'vertex', name: 'zz', at: [0, 0, 0] }]) { K('find.vertex', { ref: r }, () => J(TR.find('vertex', tbl, r))); K('cleanRef.vertex', { raw: r }, () => J(TR.cleanRef('vertex', r))); }
for (const f of tbl.faces) K('refOf.face', { rec: f }, () => J(TR.refOf('face', f)));
for (const e of tbl.edges) K('refOf.edge', { rec: e }, () => J(TR.refOf('edge', e)));
K('refOf.vertex', { rec: tbl.vertices[0] }, () => J(TR.refOf('vertex', tbl.vertices[0])));
K('refOf.bad', { rec: {} }, () => J(TR.refOf('torus', {})));

// ---------------------------------------------------------------- connectors.js
const places = [
  { kind: 'face', o: [1, 2, 3], n: [0, 0, 2] }, { kind: 'face', o: [1, 2, 3], n: [0, 0, 0] }, { kind: 'axis', o: [0, 0, 0], d: [1, 1, 0] }, { kind: 'vertex', p: [4, 5, 6] }, { kind: 'vertex', p: [4, 5, 6], z: [0, 3, 0] }, { kind: 'vertex', p: [4, 5, 6], z: [0, 0, 0] },
  { kind: 'edge', a: [0, 0, 0], b: [2, 0, 0] }, { kind: 'edge', a: [0, 0, 0], b: [2, 0, 0], n: [0, 1, 0] }, { kind: 'edge', a: [1, 1, 1], b: [1, 1, 1] }, { kind: 'typed', origin: [1, 1, 1], z: [1, 0, 0] }, { kind: 'typed', origin: [1, 2, 3], angles: [30, 45] }, { kind: 'typed', origin: [0, 0, 0] },
  { kind: 'typed', origin: [0, 0, 0], angles: [90] }, { kind: 'typed', origin: [0, 0, 0], angles: [90, 90] }, { kind: 'cube' }, {}, { kind: 'face', o: [0, 0, 0], n: [1, 0, 0] }, { kind: 'face', o: [0, 0, 0], n: [1e-13, 0, 0] },
];
for (const p of places) { K('placement', { p }, () => J(C.placement(p))); for (const x of [{}, { flip: true }, { turn: 90 }, { flip: true, turn: 33.3, offset: 2.5 }, { offset: -4, turn: -270 }]) K('frame', { c: { place: p, ...x } }, () => J(C.frame({ place: p, ...x }))); }
K('snapKindFirst', { a: { kind: 'ball' } }, () => C.snapKindFirst({ kind: 'ball' })); K('snapKindFirst', { a: { kind: 'x' } }, () => C.snapKindFirst({ kind: 'x' })); K('snapKindFirst', { a: null }, () => C.snapKindFirst(null));
K('resolve', { c: { id: 'c1', place: places[0] }, live: places[3] }, () => J(C.resolve({ id: 'c1', place: places[0] }, places[3])));
K('resolve', { c: { id: 'c1', place: places[0] }, live: null }, () => J(C.resolve({ id: 'c1', place: places[0] }, null)));
for (const c of [{ place: places[0], lost: true, last: { o: [1, 1, 1], x: [1, 0, 0], y: [0, 1, 0], z: [0, 0, 1] } }, { place: places[0], lost: true }, { place: places[0], lost: false, last: { o: [9, 9, 9], x: [1, 0, 0], y: [0, 1, 0], z: [0, 0, 1] } }]) K('frameOf', { c }, () => J(C.frameOf(c)));
for (const p of [{ connectors: [{ id: 'c1' }, { id: 'c12' }, { id: 'c3' }] }, { connectors: [] }, {}, { connectors: [{ id: 'cx' }, { id: 'c0' }] }]) K('nextId', { part: p }, () => C.nextId(p));
// placeFromRef
const placeRefs = [
  { at: 'face', on: { name: 'f1.end', at: [5, 5, 10] } }, { at: 'face', on: { name: 'f2.hole', at: [5, 2, 5] } }, { at: 'face', on: { name: 'gone', at: [0, 0, 0] } },
  { at: 'round', on: { name: 'f2.hole', at: [5, 2, 7] } }, { at: 'round', on: { name: 'f1.end', at: [5, 5, 10] } },
  { at: 'vertex', on: { kind: 'vertex', name: 'f1.end|f1.side:e1', at: [0, 0, 10] } }, { at: 'vertex', on: { kind: 'vertex', name: 'nope', at: [0, 0, 0] } },
  { at: 'edge', on: { kind: 'edge', name: 'f1.end|f1.side:e1', faces: ['f1.end', 'f1.side:e1'], at: [0, 5, 10] } }, { at: 'edge', on: { kind: 'edge', name: 'f1.end|f1.side:e1', faces: ['f1.end', 'f1.side:e1'], at: [0, 5, 10] }, face: 'f1.end' },
  { at: 'edge', on: { kind: 'edge', name: 'f1.end|f1.side:e1', faces: ['f1.end', 'f1.side:e1'], at: [0, 5, 10] }, face: 'f2.hole' }, { at: 'edge', on: { kind: 'edge', name: 'f1.end|f1.side:e1', faces: ['f1.end', 'f1.side:e1'], at: [0, 5, 10] }, face: 'nope' },
  { at: 'edge', on: { kind: 'edge', name: 'f1.end|f2.hole', faces: ['f1.end', 'f2.hole'], at: [5, 3.5, 10] } }, { at: 'edge', on: { kind: 'edge', name: 'f1.start|f2.hole', faces: ['f1.start', 'f2.hole'], at: [5, 3.5, 0] } },
  { at: 'bogus', on: { name: 'f1.end', at: [5, 5, 10] } }, { at: 'torus', on: {} },
];
for (const r of placeRefs) K('placeFromRef', { ref: r }, () => J(C.placeFromRef(tbl, r)));
K('placeFromRef', { ref: placeRefs[0], empty: true }, () => J(C.placeFromRef(TR.tables(undefined), placeRefs[0])));

// ---------------------------------------------------------------- asm-connectors
const cons = [
  { id: 'c1', name: 'Pin', place: places[0], kind: 'revolute' },
  { id: 'c2', name: 'On face', place: places[3], ref: { at: 'face', on: { name: 'f1.end', at: [5, 5, 10] } }, turn: 20, offset: 1 },
  { id: 'c3', name: 'Lost', place: places[3], ref: { at: 'face', on: { name: 'gone', at: [0, 0, 0] } } },
  { id: 'c4', name: 'Bad', place: { kind: 'face', o: [0, 0, 0], n: [0, 0, 0] } },
  { id: 'c5', name: 'Hole', place: places[2], ref: { at: 'round', on: { name: 'f2.hole', at: [5, 2, 7] } }, flip: true, kind: 'weird' },
  { id: 'c6', name: 'Pin', place: places[0], kind: 'ball' },
];
const cpart = { ...part, connectors: cons };
for (const b of ['exact', 'bare', 'none']) {
  for (const c of cons) { K('liveConnector', { c, build: b }, () => J(AC.liveConnector(c, bn(b)))); K('connectorFrame', { c, build: b }, () => J(AC.connectorFrame(c, bn(b)))); }
  for (const e of [{ con: 'c1', conName: 'Pin' }, { con: 'c2' }, { con: 'c3' }, { con: 'c9', conName: 'Gone one' }, { con: 'c9' }, { con: 'c4' }, { con: 'c5' }]) K('connectorMate', { end: e, build: b }, () => J(AC.connectorMate(e, bn(b), cpart)));
}
const asmC = { instances: [{ id: 'i1', part: 'p1' }, { id: 'i2', part: 'p9' }], parts: { p1: { part: cpart } }, joints: [{ a: { inst: 'i1', con: 'c1' }, b: { inst: 'i2' } }] };
for (const [i, id] of [['i1', 'c1'], ['i1', 'c2'], ['i1', 'c9'], ['i2', 'c1'], ['i7', 'c1']]) K('connectorEnd', { asm: asmC, inst: i, id, build: 'exact' }, () => J(AC.connectorEnd(asmC, i, id, builds.exact)));
for (const ends of [[{ inst: 'i1', con: 'c1' }], [{ inst: 'i1' }, { inst: 'i1', con: 'c5' }], [{ inst: 'i1', con: 'c5' }], [{ inst: 'i1', con: 'c9' }, { inst: 'i1', con: 'c1' }], []]) K('suggestedKind', { asm: asmC, ends }, () => AC.suggestedKind(asmC, ...ends));
K('usesConnectorJoints', { asm: asmC }, () => AC.usesConnectorJoints(asmC)); K('usesConnectorJoints', { asm: { joints: [] } }, () => AC.usesConnectorJoints({ joints: [] }));
const newPart = { connectors: [{ id: 'c1', name: 'Pin' }, { id: 'c7', name: 'Pin' }, { id: 'c8', name: 'Other' }, { id: 'c9', name: 'Solo' }] };
for (const e of [{ con: 'c1' }, { con: 'c6' }, { con: 'c8' }, { con: 'c9', conName: 'Solo' }, { con: 'c9', conName: 'Pin' }, { con: 'zz', conName: 'Other' }, { con: 'zz' }, { con: 'c2' }]) K('matchConnector', { old: 'cpart', end: e }, () => J(AC.matchConnector(cpart, newPart, e)));

// ---------------------------------------------------------------- asm-origin
for (const k of ['exact', 'exactRing', 'bare', 'none']) {
  for (const o of [{ at: 'torus', on: { name: 'f2.fillet', at: [9, 9, 5] } }, { at: 'torus', on: { name: 'f2.ring', at: [1, 1, 5] } }, { at: 'torus', on: { name: 'f2.arc', at: [1, 9, 5] } }, { at: 'torus', on: { name: 'f2.hole', at: [5, 2, 5] } }, { at: 'torus', on: { name: 'gone', at: [0, 0, 0] } }, { at: 'vertex', on: { kind: 'vertex', name: 'f1.end|f1.side:e1', at: [0, 0, 10] } }, { at: 'edge', on: { kind: 'edge', name: 'f1.end|f1.side:e1', faces: ['f1.end', 'f1.side:e1'], at: [0, 5, 10] } }, { at: 'edge', on: { kind: 'edge', name: 'f1.end|f2.hole', faces: ['f1.end', 'f2.hole'], at: [5, 3.5, 10] } }, { at: 'vertex', on: { kind: 'vertex', name: 'zz', at: [0, 0, 0] } }, null]) {
    K('ringAt', { build: k, origin: o }, () => J(AO.ringAt(bn(k), o)));
    K('originPoint', { build: k, origin: o }, () => J(AO.originPoint(bn(k), o)));
    K('originRecord', { build: k, origin: o }, () => J(AO.originRecord(bn(k), o)));
  }
}
for (const k of ['exact', 'exactRing', 'bare', 'none']) for (let fi = -1; fi < 9; fi++) { K('ringTurn', { build: k, face: fi }, () => AO.ringTurn(bn(k), fi)); K('ringCandidate', { build: k, face: fi }, () => J(AO.ringCandidate(bn(k), fi))); K('originCandidates', { build: k, face: fi }, () => J(AO.originCandidates(bn(k), fi))); }
for (const rec of [null, undefined, {}, { type: 'torus' }, { type: 'torus', surf: { c: [0, 0, 0], d: [0, 0, -2], R: 3 } }, { type: 'torus', axis: { o: [1, 2, 3], d: [0, 4, 0] }, R: 2 }, { type: 'torus', surf: { c: [0, 0, 0], d: [0, 0, 1], R: 0 } }, { type: 'torus', surf: { c: [0, 0, 0], d: [0, 0, 1] }, R: 5 }, { type: 'torus', surf: { c: [0, 0, 0], d: [-1, 0, 0], R: 5 } }, { type: 'torus', surf: { c: [0, 0, 0], d: [0, 0, 0], R: 5 } }, { type: 'plane' }]) K('ringOfFace', { rec }, () => J(AO.ringOfFace(rec)));
const edgeRec = tbl.edges.find((e) => e.circ);
for (const e of [edgeRec, tbl.edges[3], { circ: { c: [0, 0, 0], n: [1, 0, 0], r: 2 }, a: [0, 2, 0], b: [0, 0, 2], at: [0, Math.SQRT2, Math.SQRT2] }, { circ: { c: [0, 0, 0], n: [1, 0, 0], r: 2 }, a: [0, 2, 0], b: [0, 0, 2], at: [0, -Math.SQRT2, -Math.SQRT2] }]) for (const n of [8, 64]) K('rimPoints', { edge: e, n }, () => J(AO.rimPoints(e, n)));
const cands = AO.originCandidates(builds.exact, 1);
const scr = (p) => (p[2] > 100 ? null : [p[0] * 10, p[1] * 10]);
K('snapOrigin.cands', { n: cands.length }, () => cands.length);
for (const [x, y] of [[0, 0], [5, 5], [100, 100], [50, 25], [40, 5], [3, 3], [1000, 1000]]) for (const reach of [10, 3, 100]) K('snapOrigin', { cands, x, y, reach, screen: 'xy10' }, () => { const c = AO.snapOrigin(cands, scr, x, y, reach); return c ? cands.indexOf(c) : null; });
const cands2 = AO.originCandidates(builds.exact, 3);
for (const [x, y] of [[50, 20], [65, 20], [50, 35], [200, 200]]) K('snapOrigin', { cands: cands2, x, y, reach: 10, screen: 'xy10' }, () => { const c = AO.snapOrigin(cands2, scr, x, y, 10); return c ? cands2.indexOf(c) : null; });
for (const c of [...cands.slice(0, 3), ...cands2, { kind: 'ring', p: [1, 1, 2], d: [0, 0, 1], origin: { at: 'torus', on: { name: 'f2.ring', at: [1, 1, 5] } } }, { kind: 'corner', p: [1, 2, 3], face: { n: [0, 0, 1] }, origin: { at: 'vertex', on: {} } }, { kind: 'corner', p: [1, 2, 3], face: { name: 'f1.end' }, origin: {} }, { kind: 'corner', p: [1, 2, 3], face: { name: 'f1.side' }, origin: {} }, { kind: 'corner', p: [1, 2, 3], face: { name: 'f7.start' }, origin: {} }, { kind: 'corner', p: [1, 2, 3], face: { name: 'f1.side:a-b' }, origin: {} }, { kind: 'corner', p: [1, 2, 3], face: { name: 'f1.start:' }, origin: {} }, { kind: 'corner', p: [1, 2, 3], face: { name: 'f12.end@f3' }, origin: {} }]) K('originEnd', { inst: 'i4', c }, () => J(AO.originEnd('i4', c)));
for (const n of ['f1.start', 'f1.end', 'f1.side', 'f1.side:x', 'f1.side:a:b-c_d', 'f1.end:', 'f.end', 'f12.start@f3', 'fa.end', 'f1.top', 'f1.end:?', 'g1.end', '']) { K('refForName', { n }, () => J(BR.refForName(n))); }
for (const r of [null, { kind: 'face', name: 'f1.end' }, { kind: 'face', feature: 'f1', face: 'start' }, { kind: 'face', feature: 'f1', face: 'side', entity: 'e1' }, { kind: 'base', name: 'front' }, { kind: 'face', feature: 'f1', face: 'start', entity: '' }]) K('refName', { r }, () => J(BR.refName(r)));
for (const raw of [null, undefined, {}, { at: 'vertex' }, { at: 'vertex', on: { kind: 'vertex', name: 'f1.end|f2.hole', at: [1.23456789, 2, 3] } }, { at: 'edge', on: { kind: 'edge', name: 'a|b', faces: ['a', 'b'], at: [1, 2, 3] } }, { at: 'edge', on: { kind: 'edge', name: 'a|c', faces: ['a', 'b'], at: [1, 2, 3] } }, { at: 'torus', on: { name: 'f2.ring', at: [1, 1, 5], line: 'a>b' } }, { at: 'torus', on: { kind: 'edge', name: 'f2.ring', at: [1, 1, 5] } }, { at: 'face', on: { name: 'f1.end', at: [0, 0, 0] } }, { at: 'torus' }, 5, 'x']) K('readOrigin', { raw }, () => J(AO.readOrigin(raw)));
for (const asm of [{ joints: [] }, { joints: [{ a: { origin: { at: 'vertex' } }, b: {} }] }, { joints: [{ a: {}, b: { origin: { at: 'torus' } } }] }, { joints: [{ a: { origin: null }, b: {} }] }]) { K('usesOrigins', { asm }, () => AO.usesOrigins(asm)); K('usesRingOrigins', { asm }, () => AO.usesRingOrigins(asm)); }

// ---------------------------------------------------------------- asm-face-middle
const frTop = { o: [0, 0, 10], x: [1, 0, 0], y: [0, 1, 0], n: [0, 0, 1] };
for (const k of ['exact', 'meshy', 'exactNoMesh', 'bare', 'exactRing']) for (const end of [{ plane: { kind: 'face', name: 'f1.end' } }, { plane: { kind: 'face', name: 'f1.end' }, at: [8, 8, 10] }, { plane: { kind: 'face', name: 'f1.end' }, at: [0, 0, 10] }, { plane: { kind: 'face', feature: 'f1', face: 'end' } }, { plane: { kind: 'base', name: 'front' } }, { plane: { kind: 'face', name: 'f1.start' } }]) for (const frame of [frTop, { o: [0, 0, 5], x: [1, 0, 0], y: [0, 1, 0], n: [0, 0, 1] }, { o: [0, 0, 10], x: [1, 0, 0], y: [0, 0, 1], n: [0, -1, 0] }]) {
  K('faceIslands', { build: k, end, frame }, () => J(FM.faceIslands(builds[k], end, frame)));
  K('faceMiddle', { build: k, end, frame }, () => J(FM.faceMiddle(builds[k], end, frame)));
}
K('faceIslands', { build: 'none', end: { plane: {} }, frame: frTop }, () => J(FM.faceIslands(undefined, { plane: {} }, frTop)));

// ---------------------------------------------------------------- mateFrame
const insts = (b) => ({ instances: [{ id: 'i1', part: 'p1', name: 'A', place: V.rotationAbout([0, 0, 0], [0, 0, 1], 0) }], parts: { p1: { name: 'Block', part: cpart } }, joints: [] });
const ends = [
  { plane: { kind: 'face', name: 'f1.end' } }, { plane: { kind: 'face', name: 'f1.start' } }, { plane: { kind: 'face', name: 'f1.side:e1' } }, { plane: { kind: 'face', feature: 'f1', face: 'end' } }, { plane: { kind: 'face', name: 'nope' } },
  { plane: { kind: 'base', name: 'front' } }, { plane: { kind: 'base', name: 'nope' } }, { plane: { kind: 'fixed', o: [1, 2, 3], n: [0, 1, 0] } }, { plane: { kind: 'fixed', o: [1, 2, 3], n: [0, 1, 0], x: [1, 1, 0] } }, { plane: { kind: 'ref', feature: 'f3' } }, { plane: { kind: 'ref', feature: 'f4' } }, { plane: { kind: 'ref', feature: 'f8' } }, { plane: { kind: 'round', face: { name: 'f2.hole' } } },
  { plane: { kind: 'face', name: 'f1.end' }, center: true }, { plane: { kind: 'face', name: 'f1.end' }, center: true, at: [8, 8, 10] }, { plane: { kind: 'face', name: 'f1.start' }, center: true },
  { plane: { kind: 'face', name: 'f1.end' }, at: [3, 4, 99] }, { plane: { kind: 'face', name: 'f1.end' }, at: [3, 4, 99], axis: { feature: 'f2', index: 1 } },
  { plane: { kind: 'face', name: 'f1.end' }, axis: { feature: 'f2' } }, { plane: { kind: 'face', name: 'f1.end' }, axis: { feature: 'f2', index: 0 } }, { plane: { kind: 'face', name: 'f1.end' }, axis: { feature: 'f2', index: 1 } }, { plane: { kind: 'face', name: 'f1.end' }, axis: { feature: 'f2', index: 5 } }, { plane: { kind: 'face', name: 'f1.side:e1' }, axis: { feature: 'f2' } }, { plane: { kind: 'face', name: 'f1.end' }, axis: { feature: 'f7' } },
  { plane: { kind: 'face', name: 'f1.end' }, plane2: { kind: 'face', name: 'f9.end' } }, { plane: { kind: 'face', name: 'f1.end' }, plane2: { kind: 'face', name: 'f1.start' } }, { plane: { kind: 'face', name: 'f1.end' }, plane2: { kind: 'face', name: 'f1.end2' } }, { plane: { kind: 'face', name: 'f1.end' }, plane2: { kind: 'face', name: 'nope' } }, { plane: { kind: 'face', name: 'f1.end' }, plane2: { kind: 'face', name: 'f1.far' } }, { plane: { kind: 'face', name: 'f1.end' }, plane2: { kind: 'face', name: 'f1.side:e1' } },
  { plane: { kind: 'face', name: 'f1.end' }, origin: { at: 'vertex', on: { kind: 'vertex', name: 'f1.end|f1.side:e1', at: [0, 0, 10] } } }, { plane: { kind: 'face', name: 'f1.end' }, origin: { at: 'edge', on: { kind: 'edge', name: 'f1.end|f1.side:e1', faces: ['f1.end', 'f1.side:e1'], at: [0, 5, 10] } } }, { plane: { kind: 'face', name: 'f1.end' }, origin: { at: 'edge', on: { kind: 'edge', name: 'f1.end|f2.hole', faces: ['f1.end', 'f2.hole'], at: [5, 3.5, 10] } } }, { plane: { kind: 'face', name: 'f1.end' }, origin: { at: 'vertex', on: { kind: 'vertex', name: 'zz', at: [0, 0, 0] } } },
  { plane: { kind: 'face', name: 'f1.end' }, origin: { at: 'torus', on: { name: 'f2.ring', at: [1, 1, 5] } } }, { plane: { kind: 'face', name: 'f1.end' }, origin: { at: 'torus', on: { name: 'f2.fillet', at: [9, 9, 5] } } }, { plane: { kind: 'face', name: 'f1.end' }, origin: { at: 'torus', on: { name: 'nope', at: [0, 0, 0] } } },
  { plane: { kind: 'face', name: 'f1.end' }, con: 'c1', conName: 'Pin' }, { plane: { kind: 'face', name: 'f1.end' }, con: 'c2' }, { plane: { kind: 'face', name: 'f1.end' }, con: 'c9', conName: 'Gone' }, { plane: { kind: 'face', name: 'f1.end' }, con: 'c4' },
  { plane: { kind: 'face', name: 'f1.end' }, center: true, axis: { feature: 'f2' }, plane2: { kind: 'face', name: 'f9.end' } }, { plane: { kind: 'face', name: 'f1.end' }, origin: { at: 'vertex', on: { kind: 'vertex', name: 'f1.end|f1.side:e1', at: [0, 0, 10] } }, at: [1, 1, 1], plane2: { kind: 'face', name: 'f9.end' } },
];
for (const k of ['exact', 'exactRing', 'meshy', 'exactNoMesh', 'bare', 'none']) for (const end of ends) K('mateFrame', { build: k, end }, () => J(A.mateFrame(end, bn(k), cpart)));
process.stdout.write(JSON.stringify({ builds: BJ, part: cpart, cases }));
