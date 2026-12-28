// The Node oracle for the parts of kernel.js (PartCraft 0.17.0) that stand on plain numbers and lists: isWall, hexPocket,
// checkRoundFits, checkRimFits, tangentChain, faceHintsOf, styleRuns, sideBySide, withRounds (and, under them,
// fillet-second-words.js and rim-corners-words.js). kernel.js keeps them private, so a copy of its source is made under
// the OS temp directory with the imports made absolute and the functions exported; the JS under test is unchanged. The
// page's catalog is the one the Rust has (0.5 en.json, then 0.14's). Writes tests/data/kernel_checks_oracle.json, which
// tests/kernel_checks_oracle.rs reads and compares at 1e-9 (relative).
//   node tests/kernel_checks_oracle.mjs /path/to/partcraft-0.17.0/app tests/data/kernel_checks_oracle.json
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node kernel_checks_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const langDir = new URL('../lang/', import.meta.url);
const I18N = await import(new URL('i18n.js', appDir).href);
const json05 = JSON.parse(readFileSync(new URL('en.json', langDir), 'utf8'));
const json014 = JSON.parse(readFileSync(new URL('0.14.0/en.json', langDir), 'utf8'));
I18N.init({ locale: 'en', strings: { ...json014, ...json05 } });
let src = readFileSync(new URL('kernel.js', appDir), 'utf8');
src = src.replace(/from '\.\/([^']+)'/g, (m, f) => `from '${new URL(f, appDir).href}'`);
src += '\nexport { isWall, hexPocket, checkRoundFits, checkRimFits, tangentChain, faceHintsOf, styleRuns, sideBySide, withRounds };\n';
const dir = mkdtempSync(join(tmpdir(), 'kc-'));
const file = join(dir, 'kernel-copy.mjs');
writeFileSync(file, src);
const K = await import('file://' + file);

const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? null : typeof x === 'number' && !Number.isFinite(x) ? null : ArrayBuffer.isView(x) ? [...x] : x instanceof Map ? [...x] : x)) ?? 'null');
const cases = [];
const run = (fn, input, f) => { let out; try { out = { ok: f() }; } catch (e) { out = { error: String(e.message), info: e.info ?? null }; } cases.push({ fn, input: enc(input), out: enc(out) }); };

// ---- isWall
const pulls = [[0, 0, 1], [0, 0, -1], [1, 0, 0], [0.6, 0, 0.8], [0.7, 0, 0.7141428428542852], [0, 0.0087, 1]];
const faces = [
  { type: 'plane', n: [0, 0, 1] }, { type: 'plane', n: [1, 0, 0] }, { type: 'plane', n: [0.7, 0, 0.7141428428542852] }, { type: 'plane', n: [0.6, 0, 0.8] },
  { type: 'cylinder', axis: { d: [0, 0, 1] } }, { type: 'cylinder', axis: { d: [0, 0, 3] } }, { type: 'cone', axis: { d: [0, 0.01, 1] } }, { type: 'cone', axis: { d: [0, 0.0087, 1] } }, { type: 'cone', axis: { d: [1, 0, 0] } },
  { type: 'sphere', axis: { d: [0, 0, 1] } }, { type: 'cylinder', axis: { d: [0, 0, 0] } },
];
for (const fc of faces) for (const pull of pulls) run('isWall', { fc, pull }, () => K.isWall(fc, pull));

// ---- hexPocket
for (const f of [{ turn: 0, nutAF: 8 }, { turn: 30, nutAF: 5.5 }, { turn: -15, nutAF: 13 }, { turn: 90.5, nutAF: 0 }]) for (const [x, y] of [[0, 0], [3, -4.5]]) run('hexPocket', { f, x, y }, () => K.hexPocket(f, x, y));

// ---- checkRoundFits
const U = [1, 0, 0], Ud = [-1, 0, 0];
const row = (o) => ({ s: 1, reach: 5, size: 1, face: 'F1', u: U, a: [0, 0, 0], ...o });
const roundSets = {
  fits: [row({}), row({ s: 5, reach: 5 }), row({ s: 5 * (1 + 5e-10), reach: 5 })],
  one: [row({ s: 7, reach: 5, size: 3 })],
  oneKeep: [row({ s: 7, reach: 5, size: 3, keepable: true })],
  oneTwo: [row({ s: 7, reach: 5, size: 3, two: true })],
  worst: [row({ s: 7, reach: 5, size: 3 }), row({ s: 9, reach: 4, size: 2, face: 'F2' })],
  pair: [row({ s: 3, size: 3, a: [0, 0, 0] }), row({ s: 3, size: 4, u: Ud, a: [5, 0, 0] })],
  pairFits: [row({ s: 2, size: 2, a: [0, 0, 0] }), row({ s: 2, size: 2, u: Ud, a: [5, 0, 0] })],
  pairTwo: [row({ s: 3, size: 3, a: [0, 0, 0], two: true }), row({ s: 3, size: 4, u: Ud, a: [5, 0, 0] })],
  pairRim: [row({ s: 3, size: 3, a: [0, 0, 0], edge: 'E1' }), row({ s: 3, size: 4, u: Ud, a: [5, 0, 0], edge: 'E7' })],
  pairRimNum: [row({ s: 3, size: 3, a: [0, 0, 0], edge: 2 }), row({ s: 3, size: 4, u: Ud, a: [5, 0, 0], edge: 3 })],
  pairRimZero: [row({ s: 3, size: 3, a: [0, 0, 0], edge: 0 }), row({ s: 3, size: 4, u: Ud, a: [5, 0, 0], edge: 3 })],
  pairOtherFace: [row({ s: 3, a: [0, 0, 0] }), row({ s: 3, u: Ud, a: [5, 0, 0], face: 'F2' })],
  pairSame: [row({ s: 3, a: [0, 0, 0] }), row({ s: 3, u: U, a: [5, 0, 0] })],
  pairNegGap: [row({ s: 3, a: [0, 0, 0] }), row({ s: 3, u: Ud, a: [-5, 0, 0] })],
  empty: [],
  tiny: [row({ s: 0.3, reach: 0.2, size: 0.04 })],
};
for (const [k, rows] of Object.entries(roundSets)) for (const rim of [false, true]) run('checkRoundFits', { name: k, rows, rim }, () => K.checkRoundFits(rows, rim));

// ---- checkRimFits
const sh = (o) => ({ wall: 10, room: 10, ur: 1, R: 5, partial: false, wallFace: 'W1', planeFace: 'P1', c: [0, 0, 0], ...o });
const rim = (o, s2) => ({ sh: sh(s2), dw: 1, ds: 1, two: false, size: 1, face: 'P1', ...o });
const rimSets = {
  fits: [[rim({})], []],
  wall: [[rim({ dw: 12 })], []],
  wallTwo: [[rim({ dw: 12, ds: 2, two: true, size: 2 })], []],
  room: [[rim({ ds: 14 })], []],
  roomTwo: [[rim({ ds: 14, dw: 1, two: true, size: 3 })], []],
  radius: [[rim({ ds: 14 }, { ur: -1, room: 5, R: 5 })], []],
  radiusNot: [[rim({ ds: 14 }, { ur: -1, room: 4, R: 5 })], []],
  sharedWall: [[rim({ dw: 6 }), rim({ dw: 6 })], []],
  sharedWallOther: [[rim({ dw: 6 }), rim({ dw: 6 }, { wallFace: 'W2' })], []],
  sharedPartial: [[rim({ dw: 6 }), rim({ dw: 6 }, { partial: true })], []],
  bothOut: [[rim({ ds: 3 }), rim({ ds: 3 }, { c: [10, 0, 0] })], []],
  bothOutFar: [[rim({ ds: 3 }), rim({ ds: 3 }, { c: [14, 0, 0] })], []],
  innerOuter: [[rim({ ds: 3 }, { ur: -1, R: 8, room: 10 }), rim({ ds: 3 }, { ur: 1, R: 3, c: [1, 0, 0] })], []],
  innerOuterOk: [[rim({ ds: 1 }, { ur: -1, R: 8, room: 10 }), rim({ ds: 1 }, { ur: 1, R: 3, c: [1, 0, 0] })], []],
  otherPlane: [[rim({ ds: 3 }), rim({ ds: 3 }, { planeFace: 'P2' })], []],
  fitShares: [[rim({ ds: 3 })], [{ face: 'P1', a: [4, 0, 0], u: [-1, 0, 0], s: 2 }]],
  fitFits: [[rim({ ds: 1 })], [{ face: 'P1', a: [9, 0, 0], u: [-1, 0, 0], s: 1 }]],
  fitOther: [[rim({ ds: 3 })], [{ face: 'P9', a: [4, 0, 0], u: [-1, 0, 0], s: 2 }]],
  fitInner: [[rim({ ds: 3 }, { ur: -1 })], [{ face: 'P1', a: [4, 0, 0], u: [-1, 0, 0], s: 2 }]],
  two: [[rim({ ds: 1.5, dw: 1, two: true, size: 1.5 }, { room: 1.2 })], []],
};
for (const [k, [rims, fits]] of Object.entries(rimSets)) for (const what of ['Fillet 3', 'Chamfer']) run('checkRimFits', { name: k, rims, fits, what }, () => K.checkRimFits(rims, fits, what));

// ---- tangentChain: an n-gon prism (n side faces, then top and bottom), and one with a cylinder face
function prism(n, extra = false) {
  const pos = [], idx = [], triFace = [], fcs = [];
  for (let i = 0; i < n; i++) { const a = 2 * Math.PI * i / n; pos.push(Math.cos(a) * 5, Math.sin(a) * 5, 0); }
  for (let i = 0; i < n; i++) { const a = 2 * Math.PI * i / n; pos.push(Math.cos(a) * 5, Math.sin(a) * 5, 2); }
  for (let i = 0; i < n; i++) {
    const j = (i + 1) % n;
    idx.push(i, j, n + j, i, n + j, n + i); triFace.push(i, i);
    const am = 2 * Math.PI * (i + 0.5) / n;
    fcs.push(extra && i % 5 === 3 ? { type: 'cylinder', axis: { d: [0, 0, 1] } } : { type: 'plane', n: [Math.cos(am), Math.sin(am), 0] });
  }
  pos.push(0, 0, 2, 0, 0, 0);
  for (let i = 0; i < n; i++) { const j = (i + 1) % n; idx.push(2 * n, n + i, n + j); triFace.push(n); idx.push(2 * n + 1, j, i); triFace.push(n + 1); }
  fcs.push({ type: 'plane', n: [0, 0, 1] }, { type: 'plane', n: [0, 0, -1] });
  return { mesh: { indices: Uint32Array.from(idx), positions: Float32Array.from(pos) }, triFace: Int32Array.from(triFace), faces: fcs };
}
const meshes = {};
for (const n of [12, 48, 90]) for (const extra of [false, true]) {
  const B = prism(n, extra);
  meshes[`${n}-${extra}`] = { indices: [...B.mesh.indices], positions: [...B.mesh.positions], triFace: [...B.triFace], faces: B.faces };
  for (const start of [[0], [1, 2], [n], [0, 0]]) for (const pull of [[0, 0, 1], [0, 0, -1], [1, 0, 0]]) for (const res of [64, 16, 360, 4])
    run('tangentChain', { mesh: `${n}-${extra}`, start, pull, res }, () => K.tangentChain(B, start, pull, res));
}

// ---- faceHintsOf, sideBySide: small mesh bodies
function gm(opts) {
  const { runs, ids, nt, faceID = true } = opts;
  return { numProp: 3, vertProperties: Float32Array.from(Array.from({ length: 3 * (nt + 2) }, (_, i) => Math.fround(i * 0.37 - 1))), triVerts: Uint32Array.from(Array.from({ length: nt * 3 }, (_, i) => i % (nt + 2))), faceID: faceID ? Uint32Array.from(Array.from({ length: nt }, (_, i) => (i * 7) % 11)) : undefined, runIndex: Uint32Array.from(runs), runOriginalID: Uint32Array.from(ids) };
}
const gms = {
  one: gm({ runs: [0, 12, 18], ids: [5, 9], nt: 6 }), two: gm({ runs: [0, 6, 12, 24], ids: [1, 2, 3], nt: 8 }), none: gm({ runs: [0, 9], ids: [4], nt: 3, faceID: false }), empty: gm({ runs: [0], ids: [], nt: 0 }),
};
for (const [name, g] of Object.entries(gms)) for (const hints of [[], [[5, 3]], [[9, 100]], [[1, 4], [3, 0]], [[2, 11], [5, 2], [4, 1]], [[7, 7]]])
  run('faceHintsOf', { name, gm: { runIndex: [...g.runIndex], runOriginalID: [...g.runOriginalID], faceID: g.faceID ? [...g.faceID] : null, triVerts: [...g.triVerts] }, hints }, () => K.faceHintsOf(g, new Map(hints)));
const bodies = ['one', 'two', 'none', 'empty'].map((k) => ({ g: gms[k], box: { min: [-1 + k.length, 0, -2], max: [3, 4 * k.length, 5] } }));
for (const pick of [[0], [0, 1], [1, 2, 0], [2, 3], [3, 2, 0, 1]]) run('sideBySide', { pick, bodies: pick.map((i) => ({ gm: { numProp: 3, vertProperties: [...bodies[i].g.vertProperties], triVerts: [...bodies[i].g.triVerts], faceID: bodies[i].g.faceID ? [...bodies[i].g.faceID] : null, runIndex: [...bodies[i].g.runIndex], runOriginalID: [...bodies[i].g.runOriginalID] }, box: bodies[i].box })) }, () => {
  const list = pick.map((i) => ({ getMesh: () => bodies[i].g, boundingBox: () => bodies[i].box }));
  const s = K.sideBySide(list);
  return { mesh: s.getMesh(), box: s.boundingBox() };
});

// ---- styleRuns
const solid = (tris, colour) => ({ tris, ...(colour ? { colour } : {}) });
const fsets = {
  plain: [{ solids: [solid(3), solid(2)] }, 5], none: [{}, 4], emptySolids: [{ solids: [] }, 0],
  coloured: [{ solids: [solid(3, '#ff0000'), solid(2), solid(4, '#ff0000')] }, 9], sameColour: [{ solids: [solid(2, '#aaa'), solid(2, '#aaa')] }, 4],
  badCount: [{ solids: [solid(3, '#fff')] }, 4], badCountLess: [{ solids: [solid(3, '#fff')] }, 2],
  faceColours: [{ solids: [solid(6), solid(4)], fcol: { p: ['#111', '#222'], r: [3, 0, 2, 1, 5, -1] } }, 10],
  faceColoursOver: [{ solids: [solid(6)], fcol: { p: ['#111'], r: [2, 0, 2, -1] } }, 6],
  faceColoursSolid: [{ solids: [solid(4, '#abc'), solid(2)], fcol: { p: ['#111'], r: [2, -1, 2, 0, 2, -1] } }, 6],
  fcolNoP: [{ solids: [solid(2)], fcol: { p: [], r: [2, 0] } }, 2], fcolOnly: [{ solids: [solid(2), solid(2)], fcol: { p: ['#9'], r: [4, 0] } }, 4],
};
for (const [k, [f, nt]] of Object.entries(fsets)) run('styleRuns', { name: k, f, nt }, () => K.styleRuns(f, nt));

// ---- withRounds
const wr = [[[], []], [[['a', 1], ['b', 2]], []], [[['a', 1], ['b', 2]], [['c', 3]]], [[['a', 1], ['b', 2]], [['a', 9], ['c', 3]]], [[], [['x', 1]]]];
for (const [frames, rounds] of wr) run('withRounds', { frames, rounds }, () => K.withRounds({ frames: new Map(frames), rounds: new Map(rounds) }));

writeFileSync(outArg, JSON.stringify({ app: 'partcraft-0.17.0', meshes, cases }));
console.log('ok', cases.length, 'cases');
