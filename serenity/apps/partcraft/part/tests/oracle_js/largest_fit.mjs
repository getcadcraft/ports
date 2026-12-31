// Node oracle for largest-fit.js (0.17.0): chamferSizes, oldChamfer, chamferRoom, sizeKeys, sizeStep, sizesAt, closedMesh, builtTrue
// (fillet, chamfer, shell, offset face, move face) and largestThatFits with a stand-in engine whose answer is set by a limit.
//   node tests/oracle_js/largest_fit.mjs <partcraft-0.17.0>/app > tests/data/largest_fit_oracle.json
import { pathToFileURL, fileURLToPath } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const here = path.dirname(fileURLToPath(import.meta.url));
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const strings = { ...JSON.parse(readFileSync(path.join(here, '../../lang/en.json'), 'utf8')), ...JSON.parse(readFileSync(path.join(here, '../../lang/0.14.0/en.json'), 'utf8')) };
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings });
const L = await import(url('largest-fit.js'));

const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? (Number.isNaN(v) ? 'NaN' : v > 0 ? 'Inf' : '-Inf') : v))));
const cases = [];
const K = (op, input, fn) => { let out; try { out = { ok: J(fn()) }; } catch (e) { out = { err: String(e && e.message) }; } cases.push({ op, input: J(input), out }); };
const KA = async (op, input, fn) => { let out; try { out = { ok: J(await fn()) }; } catch (e) { out = { err: String(e && e.message) }; } cases.push({ op, input: J(input), out }); };

// ---- chamferSizes / oldChamfer
const chams = [
  { d: 2 }, { mode: 'two', d: 2, d2: 3 }, { mode: 'corner', d: 1, d2: 2, d3: 3 }, { d: 1, angle: 30, flip: true }, { r: 2, r2: 3, swap: 1 }, {}, { d: 1, mode: '' },
];
for (const f of chams) {
  K('chamferSizes', { f }, () => L.chamferSizes(f));
  const g = { ...f, asSaved: L.chamferSizes(f) };
  K('oldChamfer', { f: g }, () => L.oldChamfer(g));
  const h = { ...g, d: (g.d || 0) + 1 };
  K('oldChamfer', { f: h }, () => L.oldChamfer(h));
  K('oldChamfer', { f }, () => L.oldChamfer(f));
}
// ---- chamferRoom
const row = (s, reach, face, u, a, of) => ({ s, reach, face, u, a, of });
const rowSets = [
  [],
  [row(2, 5, 'f1', [1, 0, 0], [0, 0, 0])],
  [row(2, 1, 'f1', [1, 0, 0], [0, 0, 0])],
  [row(2, 1, 'f1', [1, 0, 0], [0, 0, 0], 3), row(4, 0.5, 'f2', [0, 1, 0], [0, 0, 0])],
  [row(3, 9, 'f1', [1, 0, 0], [0, 0, 0]), row(3, 9, 'f1', [-1, 0, 0], [5, 0, 0])],
  [row(3, 9, 'f1', [1, 0, 0], [0, 0, 0], 4), row(3, 9, 'f1', [-1, 0, 0], [5.5, 0, 0], 6)],
  [row(3, 9, 'f1', [1, 0, 0], [0, 0, 0]), row(3, 9, 'f2', [-1, 0, 0], [5, 0, 0])],
  [row(3, 9, 'f1', [1, 0, 0], [0, 0, 0]), row(3, 9, 'f1', [-1, 0, 0], [-5, 0, 0])],
  [row(2.000000000001, 2, 'f1', [1, 0, 0], [0, 0, 0])],
  [row(7, 3.3333, 'f1', [0, 1, 0], [1, 1, 1]), row(2, 5, 'f1', [0, -1, 0], [1, 4, 1])],
];
for (const rows of rowSets) for (const d of [1, 2.5, 7]) for (const round of [false, true]) K('chamferRoom', { rows, d, round }, () => L.chamferRoom(rows, d, round));
// ---- sizeKeys / sizesAt / sizeStep
const feats = [
  { type: 'chamfer', mode: 'corner', three: true, d: 1, d2: 2, d3: 3 }, { type: 'chamfer', mode: 'corner', d: 1 }, { type: 'chamfer', mode: 'two', d: 2, d2: 4 }, { type: 'chamfer', d: 2 },
  { type: 'shell', t: 2 }, { type: 'offsetface', distance: 3 }, { type: 'offsetface', to: 'x', distance: 3 },
  { type: 'moveface', distance: -4 }, { type: 'moveface', turn: true, distance: 4 }, { type: 'moveface', copy: 1, distance: 4 }, { type: 'moveface', dir: { v: [1, 0, 0] }, distance: 4 }, { type: 'moveface', dir: null, distance: 4 }, { type: 'moveface', dir: 'x', distance: 4 }, { type: 'moveface', dir: {}, distance: 4 },
  { type: 'fillet', by: 'width', w: 5 }, { type: 'fillet', r: 2, r2: 3 }, { type: 'fillet', r: 2, d2: 1 }, { type: 'fillet', r: 2 }, { type: 'fillet', r: -2 }, { type: 'hole' },
];
for (const f of feats) {
  K('sizeKeys', { f }, () => L.sizeKeys(f));
  if (L.sizeKeys(f).length) for (const [n, q] of [[1, 0.01], [37, 0.01], [250, 0.01], [7, 0.001], [3, 0.0003]]) K('sizesAt', { f, n, q }, () => L.sizesAt(f, n, q));
}
for (const v of [100, 1.5, 1, 0.999, 0.5, 0.123, 0.01, 0.0009]) K('sizeStep', { v }, () => L.sizeStep(v));
// ---- closedMesh
const f32 = (a) => Array.from(Float32Array.from(a));
const boxV = [0, 0, 0, 1, 0, 0, 1, 1, 0, 0, 1, 0, 0, 0, 1, 1, 0, 1, 1, 1, 1, 0, 1, 1];
const boxI = [0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 1, 2, 6, 1, 6, 5, 2, 3, 7, 2, 7, 6, 3, 0, 4, 3, 4, 7];
const unweld = (P, I) => ({ positions: I.flatMap((i) => P.slice(i * 3, i * 3 + 3)), indices: I.map((_, k) => k) });
const meshes = [
  { positions: f32(boxV), indices: boxI }, { positions: f32(boxV), indices: boxI.slice(3) }, unweld(boxV, boxI),
  { positions: f32(boxV), indices: [...boxI.slice(0, 33), 3, 4, 7].map((x, k) => (k === 33 ? 3 : x)) },
  { positions: f32(boxV), indices: boxI.map((x, k) => (k < 3 ? [0, 1, 2][k] : x)) },
  { positions: f32([...boxV.slice(0, 3), ...boxV.slice(0, 3), ...boxV.slice(6)]), indices: [0, 1, 2] },
  { positions: [], indices: [] }, { positions: f32(boxV), indices: [] }, null,
  { positions: [0, 0, 0, -0, 0, 0, 1, 0, 0, 0.1, 0.1, 0.1], indices: [0, 2, 3, 1, 3, 2, 0, 3, 1, 1, 2, 0] },
  { positions: [0.1, 0, 0, 0.10000000001, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1], indices: [0, 2, 3, 1, 3, 2, 0, 4, 2, 1, 2, 4, 0, 3, 4, 1, 4, 3] },
];
for (const mesh of meshes) K('closedMesh', { mesh }, () => L.closedMesh(mesh));
// ---- builtTrue
const res = (id, status = 'ok') => new Map([[id, { status }]]);
const showRes = (r) => ({ ...r, results: r.results ? Object.fromEntries(r.results) : r.results });
const bt = (f, r) => K('builtTrue', { f, r: r && showRes(r) }, () => L.builtTrue({}, f, r));
const fa = (...names) => names.map((name) => ({ name }));
bt({ id: 'f5', type: 'fillet', edges: [{ a: 1 }, { a: 2 }] }, { results: res('f5'), faces: fa('f5.blend:0', 'f5.blend:1') });
bt({ id: 'f5', type: 'fillet', edges: [{ a: 1 }, { a: 2 }] }, { results: res('f5'), faces: fa('f5.blend:0') });
bt({ id: 'f5', type: 'fillet', edges: [{ a: 1 }, { a: 1 }, { a: 2 }] }, { results: res('f5'), faces: fa('f5.blend:0', 'f5.blend:1') });
bt({ id: 'f5', type: 'fillet', edges: [{ a: 1 }] }, { results: res('f5'), faces: fa('f5.blend:10') });
bt({ id: 'f5', type: 'fillet', edges: [{ a: 1 }] }, { results: res('f5'), faces: fa('f5.blend:1x') });
bt({ id: 'f5', type: 'fillet', edges: [{ a: 1 }] }, { results: res('f5'), faces: [{ name: 'x', aka: ['f5.bevel2:0'] }] });
bt({ id: 'f5', type: 'fillet', edges: [{ a: 1 }] }, { results: res('f5'), faces: fa('g5.blend:0') });
bt({ id: 'f5', type: 'fillet', edges: [{ a: 1 }] }, { results: res('f5', 'error'), faces: fa('f5.blend:0') });
bt({ id: 'f5', type: 'fillet', edges: [{ a: 1 }] }, { results: res('g'), faces: fa('f5.blend:0') });
bt({ id: 'f5', type: 'fillet', edges: [{ a: 1 }] }, null);
bt({ id: 'f5', type: 'fillet', edges: [] }, { results: res('f5'), faces: fa('f5.blend:0') });
bt({ id: 'f5', type: 'fillet' }, { results: res('f5'), faces: fa('f5.cap') });
bt({ id: 'f5', type: 'fillet' }, { results: res('f5'), faces: fa('f5.x.bevel') });
bt({ id: 'f6', type: 'chamfer', mode: 'corner', corners: [{ p: 1 }], edges: [] }, { results: res('f6'), faces: fa('f6.bevel:0') });
bt({ id: 'f6', type: 'chamfer', mode: 'corner', corners: [{ p: 1 }, { p: 2 }] }, { results: res('f6'), faces: fa('f6.bevel:0') });
bt({ id: 'f6', type: 'chamfer', edges: [{ p: 1 }] }, { results: res('f6'), faces: fa('f6.bevel:0') });
const closed = { positions: f32(boxV), indices: boxI }, open = { positions: f32(boxV), indices: boxI.slice(3) };
bt({ id: 'o1', type: 'offsetface' }, { results: res('o1'), mesh: closed });
bt({ id: 'o1', type: 'moveface' }, { results: res('o1'), mesh: open });
const shellFaces = (n, o) => [{ name: 'f1', type: 'plane', n, o }, { name: 'f1~s1', type: 'plane', n: n.map((x) => -x), o: o.map((x, k) => x + n[k] * -2) }];
bt({ id: 's1', type: 'shell', t: 2, walls: [{ name: 'f1', t: 2 }] }, { results: res('s1'), mesh: closed, faces: shellFaces([0, 0, 1], [0, 0, 1]) });
bt({ id: 's1', type: 'shell', t: 1, walls: [{ name: 'f1', t: 2 }] }, { results: res('s1'), mesh: closed, faces: shellFaces([0, 0, 1], [0, 0, 1]) });
bt({ id: 's1', type: 'shell', t: 2, walls: [{ name: 'f1', t: 2 }] }, { results: res('s1'), mesh: open, faces: shellFaces([0, 0, 1], [0, 0, 1]) });
bt({ id: 's1', type: 'shell', t: 2, walls: [{ name: 'f1', t: 2 }, { name: 'f2', t: 1 }] }, { results: res('s1'), mesh: closed, faces: shellFaces([0, 0, 1], [0, 0, 1]) });
bt({ id: 's1', type: 'shell', t: 2, walls: [] }, { results: res('s1'), mesh: closed, faces: fa('f1') });
bt({ id: 's1', type: 'shell', t: 2, walls: [] }, { results: res('s1'), mesh: closed, faces: fa('f1', 'f1~s1') });
bt({ id: 's1', type: 'shell', t: 2, walls: [{ name: 'f1' }] }, { results: res('s1'), mesh: closed, faces: fa('f1', 'f1~s1') });
bt({ id: 's1', type: 'shell', t: 2, walls: [{ name: 'f1' }] }, { results: res('s1'), mesh: closed, faces: [{ name: 'f1', type: 'plane', n: [0, 0, 1], at: [0, 0, 1] }, { name: 'a', aka: ['f1~s1'], at: [0, 0, -1] }] });
bt({ id: 's1', type: 'shell', t: 2, walls: [{ name: 'f1', t: 2 }] }, { results: res('s1'), mesh: closed, faces: [{ name: 'f1', type: 'plane', n: [0, 0, 1], at: [0, 0, 1] }, { name: 'a', aka: ['f1~s1'], at: [0, 0, -1] }] });
// two shell walls facing away from each other, one behind the other, thicker together than the gap: "crossed"
{
  const sq = (z) => [0, 0, z, 1, 0, z, 1, 1, z, 0, 1, z];
  const mesh = { positions: f32([...sq(0), ...sq(1)]), indices: [0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7], triFace: [0, 0, 1, 1] };
  const faces = [{ name: 'a', type: 'plane', n: [0, 0, 1], o: [0, 0, 0] }, { name: 'b', type: 'plane', n: [0, 0, -1], o: [0, 0, 1] }, { name: 'a~s1', type: 'plane', n: [0, 0, -1], o: [0, 0, 0] }, { name: 'b~s1', type: 'plane', n: [0, 0, 1], o: [0, 0, 1] }];
  const tris = { ...mesh, indices: [...mesh.indices] };
  for (const [t, outward] of [[0.6, false], [0.4, false], [0.6, true]]) {
    bt({ id: 's1', type: 'shell', t, outward, walls: [] }, { results: res('s1'), mesh: { ...closed, triFace: new Array(12).fill(0).map((_, k) => (k < 6 ? 0 : 1)) }, faces });
  }
  bt({ id: 's1', type: 'shell', t: 0.6, walls: [] }, { results: res('s1'), mesh: { positions: closed.positions, indices: closed.indices, triFace: [0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0] }, faces });
  void tris;
}
// ---- largestThatFits with a stand-in engine
const drive = (f) => L.sizeKeys(f)[0];
async function fit(name, part, id, T, opts = {}) {
  const tried = [];
  const build = async (copy, upTo) => {
    const f = copy.features[upTo - 1], v = Math.abs(f[drive(f)]);
    tried.push(f[drive(f)]);
    const ok = v <= T && !(opts.hole && v >= opts.hole[0] && v <= opts.hole[1]);
    return { results: res(f.id, ok ? 'ok' : 'error'), faces: ok ? (f.edges || []).map((_, k) => ({ name: f.id + '.blend:' + k })) : [], krn: { fallback: !!opts.fb } };
  };
  let calls = 0;
  const stopped = () => opts.stopAfter !== undefined && calls++ >= opts.stopAfter;
  const current = opts.curFb === undefined ? null : { krn: { fallback: !!opts.curFb } };
  await KA('largestThatFits', { part, id, T, opts, info: opts.info ?? null, limit: opts.limit }, async () => {
    const r = await L.largestThatFits({ part, featureId: id, build, current, info: opts.info ?? null, stopped, limit: opts.limit ?? 14 });
    const { ms, ...rest } = r;
    return { ...rest, tried };
  });
}
const edges = [{ a: 1 }, { a: 2 }];
const P = (f, ...more) => ({ features: [{ id: 'b0', type: 'box' }, f, ...more] });
for (const T of [0.004, 0.03, 0.5, 3.07, 7.5, 12.34, 99, 100, 1000]) await fit('fillet', P({ id: 'f1', type: 'fillet', r: 10, edges, asSaved: 'x' }), 'f1', T);
for (const T of [0.3, 6.3, 25, 49.99]) await fit('fillet', P({ id: 'f1', type: 'fillet', r: 50, edges }), 'f1', T);
for (const T of [1.2, 5.55, 9.99]) await fit('chamfer2', P({ id: 'c1', type: 'chamfer', mode: 'two', d: 10, d2: 20, edges }), 'c1', T);
for (const T of [0.07, 0.0013]) await fit('small', P({ id: 'f1', type: 'fillet', r: 0.4, edges }), 'f1', T);
for (const ratio of [0.5, 0.63, 0.999, 0.0001, 1, 2]) for (const T of [6.3, 6.29, 6.28, 2]) await fit('ratio', P({ id: 'f1', type: 'fillet', r: 10, edges }), 'f1', T, { info: { ratio } });
await fit('hole', P({ id: 'f1', type: 'fillet', r: 10, edges }), 'f1', 8, { hole: [5.9, 6.1] });
await fit('hole', P({ id: 'f1', type: 'fillet', r: 10, edges }), 'f1', 8, { hole: [3, 8] });
await fit('fb', P({ id: 'f1', type: 'fillet', r: 10, edges }), 'f1', 4, { fb: true });
await fit('fb', P({ id: 'f1', type: 'fillet', r: 10, edges }), 'f1', 4, { fb: true, curFb: true });
await fit('fb', P({ id: 'f1', type: 'fillet', r: 10, edges }), 'f1', 4, { curFb: true });
await fit('none', P({ id: 'f1', type: 'fillet', r: 10, edges }), 'f1', 0.001);
await fit('gone', P({ id: 'f1', type: 'fillet', r: 0, edges }), 'f1', 4);
await fit('gone', P({ id: 'f1', type: 'fillet', r: 10, edges }), 'zz', 4);
await fit('gone', P({ id: 'h1', type: 'hole', r: 10 }), 'h1', 4);
await fit('neg', P({ id: 'm1', type: 'moveface', distance: -20 }), 'm1', 7.7);
await fit('stop', P({ id: 'f1', type: 'fillet', r: 10, edges }), 'f1', 4, { stopAfter: 2 });
await fit('stop', P({ id: 'f1', type: 'fillet', r: 10, edges }), 'f1', 4, { stopAfter: 0 });
await fit('stop', P({ id: 'f1', type: 'fillet', r: 10, edges }), 'f1', 4, { stopAfter: 8, limit: 30 });
await fit('limit', P({ id: 'f1', type: 'fillet', r: 100, edges }), 'f1', 33.3, { limit: 4 });
await fit('limit', P({ id: 'f1', type: 'fillet', r: 100, edges }), 'f1', 33.3, { limit: 30 });
await fit('two', P({ id: 'f1', type: 'fillet', r: 10, d2: 4, edges }), 'f1', 4.5);
await fit('two', P({ id: 'f1', type: 'fillet', r: 10, r2: 5, edges }), 'f1', 4.5);
process.stdout.write(JSON.stringify({ cases }));
