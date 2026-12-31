// Node oracle for pattern-skip.js, pattern-moved.js, pattern-bounds.js and pattern-values.js (0.17.0).
//   node tests/oracle_js/pattern_family.mjs <partcraft-0.17.0>/app > tests/data/pattern_family_oracle.json
// i18n is not started under node, so a message comes back as its catalog key. pattern-bounds keeps `edgeDistance` private: a copy with an
// export line added is written to the temp folder and imported next to the real modules (a symlink to each module it imports).
import { pathToFileURL } from 'node:url';
import path from 'node:path';
import fs from 'node:fs';
import os from 'node:os';
const appDir = path.resolve(process.argv[2] || '.');
const imp = (f) => import(pathToFileURL(path.join(appDir, f)).href);
const SK = await imp('pattern-skip.js'), PV = await imp('pattern-values.js');
// a copy of a module with its private helpers exported, next to a symlink to every other module of the app
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'pf-'));
for (const f of fs.readdirSync(appDir)) { try { fs.symlinkSync(path.join(appDir, f), path.join(tmp, f)); } catch (e) { /* skip */ } }
const withExports = async (file, names) => {
  const t = path.join(tmp, 'x-' + file);
  fs.writeFileSync(t, fs.readFileSync(path.join(appDir, file), 'utf8').replace(/from '\.\/([\w-]+)\.js'/g, (m, n) => `from './${n}.js'`) + `\nexport { ${names.join(', ')} };\n`);
  return import(pathToFileURL(t).href);
};
const MV = await withExports('pattern-moved.js', ['goodOffset', 'goodNumber']);
const PB = await withExports('pattern-bounds.js', ['edgeDistance']);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x instanceof Set ? [...x].sort((a, b) => a - b) : x === undefined ? null : x)));
const tryit = (fn) => { try { return { r: jn(fn()) }; } catch (e) { return { threw: String(e.message) }; } };
const out = { skip: {}, moved: {}, bounds: {}, values: {} };

// ------------------------------------------------------------------ pattern-skip
{
  const fs_ = [
    { type: 'lpattern', count: 5 }, { type: 'lpattern', count: 5, skip: [1, 3] }, { type: 'lpattern', count: 5, skip: [3, 4, 5, 9] }, { type: 'lpattern', count: 4, count2: 3, skip: [2, 11, 12] },
    { type: 'lpattern', count: 4, count2: 3, both: true }, { type: 'lpattern', count: 4, count2: 1, skip: [] }, { type: 'lpattern', count: 4, count2: 2.5 }, { type: 'cpattern', count: 6, skip: [5, 2, 2, '3', 2.5, 0, 1001, 'x', null, true, [4], [[5]], -1] },
    { type: 'cpattern', count: 6, skip: 'abc' }, { type: 'cpattern', count: 1, skip: [1] }, { type: 'pathpattern', count: 8, skip: [2] }, { type: 'pointpattern', count: 'x', skip: [1] }, { type: 'pointpattern', skip: [1, 2] },
    { type: 'lpattern', count: 3, both: true, back: 2, skip: [1, 2, 3, 4] }, { type: 'extrude', count: 4, skip: [2] }, { type: 'lpattern', count: 2000, skip: [1000, 999, 1001] }, { type: 'cpattern', count: 7.5, skip: [2] },
    { type: 'lpattern', count: 5, skip: ['1', '2', ' 3 ', '4e0', '', '0x5'] }];
  out.skip.features = fs_.map((f) => ({ f, second: SK.second(f), total: SK.copyTotal(f), hasSkip: SK.hasSkip(f), clean: jn(SK.cleanSkip(f.skip)),
    active: jn([...SK.activeSkips(f)].sort((a, b) => a - b)), activeOut: jn([...SK.activeSkips({ ...f, outside: new Set([2, 3, 40]) })].sort((a, b) => a - b)), made: SK.copiesMade(f), madeOut: SK.copiesMade({ ...f, outside: new Set([1, 2]) }) }));
  const parts = [{ features: [] }, { features: fs_.slice(0, 1) }, { features: fs_.slice(0, 3) }, { features: fs_.slice(3, 5) }, { features: [fs_[10]] }, { features: [fs_[0], fs_[10]] }, { features: [fs_[11]] }, { features: [{ type: 'pathpattern', count: 3 }] }];
  out.skip.parts = parts.map((part) => ({ part, pattern2: SK.usesPattern2(part), skip: SK.usesPatternSkip(part), path: SK.usesPathSkip(part) }));
  const texts = ['', '2', '2, 4-6, 9', '1-1000', '1-1001', '0', '3-2', 'a', '2-', '-3', '2–5', '2:5', '1 2 3', '1;2,3', '  7  ', '٣', '2-3-4', '1000', '5-5', '07', '1e3', '2 - 4', '99999999999999999999', '1-3,7,5-6', '3,3,3', ',,;;', '4–', '１２', 'x-3', '2:', ':4', '2\u00a03', '2\u30003', '1-2\n5', null, undefined, 42];
  out.skip.parse = texts.map((t) => ({ t: t === undefined ? '__undefined__' : t, ...tryit(() => SK.parseSkip(t)) }));
  const lists = [[], [1], [1, 2], [1, 2, 3], [2, 4, 5, 6, 9], [1, 3, 5, 7], [10, 11, 12, 20, 21, 30], [3, 2, 1], [1, 1, 2], [0, 1001, 5], ['2', '3', 'x'], null, 'abc', [1, 2, 4, 5, 6, 7, 9, 10]];
  out.skip.format = lists.map((l) => ({ l, r: SK.formatSkip(l) }));
  const seq = [[1, true], [3, true], [2, true], [3, false], [1, false], [2, false], [2, false], [7, true], [0, true], [2.5, true], [1001, true], [5, false]];
  const f = { type: 'lpattern', count: 9 }; const steps = [];
  for (const [n, on] of seq) { SK.setSkipped(f, n, on); steps.push({ n, on, f: jn(f) }); }
  const g = { type: 'lpattern', skip: ['4', 'z', 2] }; SK.setSkipped(g, 9, true); steps.push({ g: jn(g) });
  const h = { type: 'cpattern', skip: [1] }; SK.setSkipped(h, 1, false); steps.push({ h: jn(h) });
  const k2 = {}; SK.setSkipped(k2, 2.5, true); steps.push({ k2: jn(k2) });
  out.skip.set = steps;
  const names = [['top@p1#3', 'p1'], ['a@p1#12.b', 'p1'], ['a@p1#12x', 'p1'], ['a@p1#2x@p1#7', 'p1'], ['a@p1#', 'p1'], ['a@p1#0', 'p1'], ['', 'p1'], ['a@p1#4', ''], ['a@p1#4', null], [null, 'p1'], ['x@p.1#8', 'p.1'], ['x@pX1#8', 'p.1'], ['a@p1#5_', 'p1'], ['a@p1#5-', 'p1'], ['a@pp1#5 @p1#6', 'p1'], ['a@p1#99999999999999999999', 'p1'], ['@p1#1', 'p1'], ['a@p1#1#2', 'p1'], ['a@p1#٣', 'p1'], ['a@p$#4', 'p$'], ['a@p+#4', 'p+'], ['a@p1#7é', 'p1'], [12, 'p1'], ['a@12#3', 12]];
  out.skip.names = names.map(([n, id]) => ({ n, id, r: tryit(() => SK.copyOfName(n, id)) }));
}

// ------------------------------------------------------------------ pattern-moved
{
  const feats = [{ type: 'lpattern', moved: { 1: [1, 2, 3] } }, { type: 'cpattern', moved: {} }, { type: 'pointpattern', moved: { 2: [0, 0, 0] } }, { type: 'pathpattern' }, { type: 'extrude', moved: { 1: [1, 1, 1] } }, { type: 'lpattern', moved: [1] }, { type: 'lpattern', moved: [] }, { type: 'lpattern', moved: 'ab' }, { type: 'lpattern', moved: '' }, { type: 'lpattern', moved: 5 }, { type: 'lpattern', moved: null }, { type: 'lpattern', moved: true }];
  out.moved.has = feats.map((f) => ({ f, has: tryit(() => MV.hasMoved(f)), part: tryit(() => MV.usesPatternMoved({ features: [f] })) }));
  const offs = [[1, 2, 3], [1, 2], [1, 2, 3, 4], [0, 0, 0], [1e6, -1e6, 0], [1e6 + 1, 0, 0], ['1', 2, 3], [null, 1, 2], [1, 2, null], 'abc', null, {}, [1.5, -2.5, 3e5]];
  out.moved.goodOffset = offs.map((v) => ({ v, r: MV.goodOffset(v) }));
  out.moved.goodNumber = [1, 100000, 100001, 0, -1, 1.5, 5, 99999, 2e5, '3', null, true].map((n) => ({ n, r: MV.goodNumber(n) }));
  const raws = [null, undefined, [], 'x', 5, {}, { 1: [1, 0, 0] }, { 3: [1, 0, 0], 1: [0, 2, 0], 2: [0, 0, 0] }, { '05': [1, 0, 0], '1e1': [1, 1, 1], 7: [1, 1, 1] }, { 0: [1, 0, 0], 100001: [1, 0, 0], 100000: [0, 0, 1] }, { 1: [1, 2], 2: [1, 2, 3, 4], 3: ['1', 2, 3], 4: [1, 2, 3] }, { 1.5: [1, 0, 0], '-1': [1, 0, 0], x: [1, 0, 0], 2: [1e7, 0, 0] }, { 1: [0, 0, -0.0000001] }, { 12: [1, 0, 0], 2: [1, 0, 0], 100: [0, 1, 0] }];
  out.moved.clean = raws.map((raw) => ({ raw: raw === undefined ? '__undefined__' : raw, r: tryit(() => MV.cleanMoved(raw)) }));
  const reads = [{ type: 'lpattern', moved: { 1: [1, 2, 3], 4: [0, 0, 0] } }, { type: 'lpattern' }, { type: 'lpattern', moved: null }, { type: 'lpattern', moved: [] }, { type: 'lpattern', moved: { 1: [1, 2] } }, { type: 'lpattern', moved: { 0: [1, 2, 3] } }, { type: 'lpattern', moved: { 2: [0, 0, 0] } }, { type: 'lpattern', moved: {} }, { type: 'lpattern', moved: { a: [1, 2, 3] } }, { type: 'lpattern', moved: 'x' }, { type: 'lpattern', moved: 0 }, { type: 'lpattern', moved: { '05': [1, 2, 3] } }];
  out.moved.read = reads.map((f) => { const g = { name: 'Pat 1', type: f.type }; const r = tryit(() => MV.readMoved(f, g)); return { f, ...r, g: jn(g) }; });
  const dirs = [[1, 0, 0], [0, 1, 0], [0, 0, 1], [0, 0, -1], [1, 1, 0], [1, 1, 1], [0, 0, 0], [-1, 0, 0], [0.3, 0.2, 5], [1e-9, 0, 0], [3, 3, 3], [0, -2, 0.0001], [1, 1, 1.0000000001]];
  const dir2s = [null, [0, 1, 0], [1, 0, 0], [0, 0, 1], [1, 1, 0], [0, 0, 0], [2, 0, 0], [-1, -1, -1], [0, -1, 0]];
  out.moved.straight = [];
  for (const d of dirs) for (const d2 of dir2s) out.moved.straight.push({ d, d2, r: tryit(() => MV.straightFrame(d, d2)) });
  out.moved.linear = [];
  for (const [spacing, dir] of [[5, [1, 0, 0]], [-5, [1, 0, 0]], [3, [0, 1, 1]], [-3, [0, 0, 1]], [1, [0.2, 0.9, 0.1]]]) for (const d2 of [null, [0, 1, 0], [0, 0, 1], [1, 1, 0]]) out.moved.linear.push({ spacing, dir, d2, r: tryit(() => MV.linearFrames({ spacing, dir }, d2)(3)) });
  // a circular pattern: copy k turned by 30 degrees * k about the axis (o, d) (column-major, as the kernels build it)
  const rotAbout = (o, d, a) => { const n = Math.hypot(...d), u = d.map((x) => x / n), c = Math.cos(a), s = Math.sin(a), t = 1 - c; const [x, y, z] = u;
    const R = [t * x * x + c, t * x * y + s * z, t * x * z - s * y, 0, t * x * y - s * z, t * y * y + c, t * y * z + s * x, 0, t * x * z + s * y, t * y * z - s * x, t * z * z + c, 0, 0, 0, 0, 1];
    const po = [o[0] - (R[0] * o[0] + R[4] * o[1] + R[8] * o[2]), o[1] - (R[1] * o[0] + R[5] * o[1] + R[9] * o[2]), o[2] - (R[2] * o[0] + R[6] * o[1] + R[10] * o[2])]; R[12] = po[0]; R[13] = po[1]; R[14] = po[2]; return R; };
  out.moved.circle = [];
  for (const [o, d, box, rev] of [[[0, 0, 0], [0, 0, 1], { min: [5, -1, 0], max: [7, 1, 2] }, false], [[0, 0, 0], [0, 0, 1], { min: [5, -1, 0], max: [7, 1, 2] }, true], [[1, 2, 3], [0, 1, 0], { min: [4, 0, 3], max: [6, 2, 5] }, false], [[0, 0, 0], [0, 0, 1], { min: [-1, -1, 0], max: [1, 1, 2] }, false], [[0, 0, 0], [1, 1, 1], { min: [2, 0, 0], max: [3, 1, 1] }, true], [[0, 0, 0], [0, 0, 0.0000001], { min: [2, 0, 0], max: [3, 1, 1] }, false]]) {
    const at = (k) => rotAbout(o, d, k * Math.PI / 6); let calls = 0;
    const fr = MV.circleFrames(o, d, at, () => { calls++; return [box, { min: box.min.map((x) => x + 0.5), max: box.max.map((x) => x + 1) }]; }, rev);
    out.moved.circle.push({ o, d, box, rev, frames: [0, 1, 2, 5, 11].map((k) => tryit(() => fr(k))), calls });
  }
  out.moved.sketch = [{ x: [1, 0, 0], y: [0, 1, 0], n: [0, 0, 1] }, { x: [2, 0, 0], y: [0, 0, 3], n: [0, -5, 0] }].map((frame) => ({ frame, r: tryit(() => MV.sketchFrames(frame)(1)) }));
  const at0 = (k) => [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, k, 2 * k, 3, 1];
  out.moved.at = [];
  for (const f of [{ type: 'lpattern' }, { type: 'lpattern', moved: { 2: [1, 2, 3], 4: [-1, 0, 5] } }, { type: 'lpattern', moved: { 3: [0, 0, 0] } }, { type: 'cpattern', moved: [[1, 1, 1]] }]) {
    const fr = MV.straightFrame([1, 1, 0], [0, 0, 1]);
    const at = MV.movedAt(f, at0, () => fr);
    out.moved.at.push({ f, same: at === at0, rows: [0, 1, 2, 3, 4].map((k) => tryit(() => at(k))) });
  }
}

// ------------------------------------------------------------------ pattern-bounds
{
  const feats = [{ type: 'lpattern' }, { type: 'lpattern', sizeStep: 10 }, { type: 'lpattern', sizeStep: 10, sizeStep2: -20, count2: 3 }, { type: 'lpattern', sizeStep2: -20, count2: 1 }, { type: 'cpattern', sizeStep: 5, sizeStep2: 5 }, { type: 'cpattern', angleStep: 10 }, { type: 'cpattern', bodies: [1], sizeStep: 0 }, { type: 'cpattern', bodies: [], sizeStep: 3 }, { type: 'extrude', sizeStep: 30 }, { type: 'lpattern', bounds: { sketch: 's1' } }, { type: 'lpattern', bounds: null }, { type: 'lpattern', spacingStep: 0 }, { type: 'cpattern', spacingStep2: 5 }, { type: 'lpattern', bounds: 0 }, { type: 'lpattern', count: 4, bounds: {} }];
  out.bounds.feats = feats.map((f) => ({ f, steps: tryit(() => PB.sizeStepsOf(f)), has: PB.hasSizeStep(f), part: PB.usesPatternBounds({ features: [f] }), angle: PB.usesAngleOrBodyStep({ features: [f] }) }));
  const reads = [
    [{ type: 'lpattern', bounds: { sketch: 's1', margin: 2 }, sizeStep: 10, sizeStep2: 5, spacingStep: -5, spacingStep2: 3, count2: 2 }], [{ type: 'lpattern', bounds: { sketch: 's1' }, sizeStep: 0 }], [{ type: 'lpattern', bounds: { sketch: 'zz' } }], [{ type: 'lpattern', bounds: { sketch: 's1', margin: -1 } }],
    [{ type: 'lpattern', bounds: { sketch: 's1', margin: 1001 } }], [{ type: 'lpattern', bounds: 5 }], [{ type: 'lpattern', bounds: { margin: 1 } }], [{ type: 'lpattern', sizeStep: 100.5 }], [{ type: 'lpattern', sizeStep: -50 }], [{ type: 'lpattern', sizeStep: -50.1 }], [{ type: 'lpattern', sizeStep2: 5, count2: 1 }],
    [{ type: 'lpattern', sizeStep2: 5, count2: 3 }], [{ type: 'cpattern', sizeStep: 7, angleStep: 9, sizeStep2: 4, spacingStep: 3 }], [{ type: 'cpattern', angleStep: 'x' }], [{ type: 'cpattern', angleStep: null }], [{ type: 'lpattern', bounds: null, sizeStep: 1 }], [{ type: 'lpattern', bounds: { sketch: 's1', margin: '3' } }],
  ];
  out.bounds.read = reads.map(([f]) => { const g = { name: 'LP', type: f.type, count2: f.count2 }; const r = tryit(() => PB.readPatternBounds(f, g, new Set(['s1', 's2']))); return { f, ...r, g: jn(g) }; });
  const sq = [[0, 0], [10, 0], [10, 10], [0, 10]], hole = [[3, 3], [7, 3], [7, 7], [3, 7]], tri = [[20, 0], [30, 0], [25, 8]];
  out.bounds.dist = [];
  for (const loops of [[sq], [sq, hole], [sq, tri], []]) for (const p of [[5, 5], [0, 0], [10, 5], [11, 5], [-3, -4], [5, 3], [25, 4], [15, 15], [5, 0.0000001]]) out.bounds.dist.push({ loops, p, d: PB.edgeDistance(loops, p) });
  out.bounds.dist.push({ loops: [[[1, 1], [1, 1], [1, 1]]], p: [2, 2], d: PB.edgeDistance([[[1, 1], [1, 1], [1, 1]]], [2, 2]) });
  out.bounds.inside = [];
  const pl = [[5, 5], [1, 1], [0, 5], [5, 0.0000001], [9.5, 9.5], [4, 4], [5, 5], [12, 3], [3, 5], [-1, -1], [20, 20], [25, 4]];
  for (const loops of [[sq], [sq, hole], [sq, tri]]) for (const margin of [0, 0.5, 2, 5, 6]) out.bounds.inside.push({ loops, places: pl, margin, r: PB.insideList(pl, loops, margin) });
  out.bounds.inside.push({ loops: [sq], places: [], margin: 0, r: PB.insideList([], [sq], 0) }, { loops: [sq], places: [[1, 1]], margin: 0, r: PB.insideList([[1, 1]], [sq], 0) });
  out.bounds.mid = [[{ min: [0, 0, 0], max: [2, 4, 6] }], [{ min: [0, 0, 0], max: [2, 4, 6] }, { min: [-4, 1, 1], max: [0, 3, 9] }], [{ min: [-1, -1, -1], max: [1, 1, 1] }]].map((b) => ({ b, r: PB.seedMiddle(b) }));
  out.bounds.plane = [[{ o: [1, 2, 3], x: [1, 0, 0], y: [0, 1, 0] }, [4, 5, 6]], [{ o: [0, 0, 0], x: [0, 0, 1], y: [1, 0, 0] }, [1, 2, 3]], [{ o: [1, 1, 1], x: [0.6, 0.8, 0], y: [-0.8, 0.6, 0] }, [2, 3, 4]]].map(([frame, p]) => ({ frame, p, r: PB.onPlane(frame, p) }));
  out.bounds.scale = [[[1, 2, 3], 2], [[0, 0, 0], 0.5], [[-4, 5, 1], 1], [[1, 1, 1], 0.01]].map(([c, s]) => ({ c, s, r: PB.scaleAbout(c, s) }));
  out.bounds.factor = []; out.bounds.range = [];
  const sf = [{ type: 'lpattern', count: 5, sizeStep: 10 }, { type: 'lpattern', count: 4, count2: 3, sizeStep: 10, sizeStep2: -20 }, { type: 'lpattern', count: 4, count2: 3, sizeStep: 10, sizeStep2: -20, both: true }, { type: 'lpattern', count: 3, count2: 2, sizeStep2: 50, back: 1 }, { type: 'cpattern', count: 6, sizeStep: 15 }, { type: 'cpattern', count: 3, rings: 3, sizeStep: 15 }, { type: 'cpattern', count: 4, rings: 2, ringStep: 2, sizeStep: -10 }, { type: 'lpattern', count: 6 }, { type: 'lpattern', count: 40, sizeStep: 100 }, { type: 'lpattern', count: 40, sizeStep: -50 }, { type: 'lpattern', count: 5, sizeStep: 10, layers: 3 }];
  for (const f of sf) { const places = 12; for (const ring of [null, [3, 6, 9]]) { out.bounds.factor.push({ f, ring, r: [0, 1, 2, 3, 4, 5, 7, 11].map((k) => tryit(() => PB.sizeFactor(f, k, ring))) }); out.bounds.range.push({ f, ring, r: tryit(() => PB.sizeRange(f, places, ring)) }); } }
  // outlineOf: a closed square sketch, an open one, an empty one
  const pt = (id, x, y) => ({ id, type: 'point', x, y }), ln = (id, a, b) => ({ id, type: 'line', p1: a, p2: b });
  const rect = (x0, y0, x1, y1, tag = '') => [pt(tag + 'a', x0, y0), pt(tag + 'b', x1, y0), pt(tag + 'c', x1, y1), pt(tag + 'd', x0, y1), ln(tag + 'l1', tag + 'a', tag + 'b'), ln(tag + 'l2', tag + 'b', tag + 'c'), ln(tag + 'l3', tag + 'c', tag + 'd'), ln(tag + 'l4', tag + 'd', tag + 'a')];
  const sk = (entities) => ({ seq: 100, entities, constraints: [] });
  const sketches = { square: sk(rect(0, 0, 40, 30)), holed: sk([...rect(0, 0, 40, 30), ...rect(15, 10, 25, 20, 'h')]), open: sk([pt('a', 0, 0), pt('b', 10, 0), ln('l1', 'a', 'b')]), empty: sk([]), circle: sk([pt('c', 20, 15), { id: 'k', type: 'circle', c: 'c', r: 12 }]), two: sk([...rect(0, 0, 10, 10), ...rect(20, 0, 30, 10, 'q')]) };
  out.bounds.sketches = sketches;
  out.bounds.outline = Object.entries(sketches).map(([name, s]) => ({ name, r: tryit(() => PB.outlineOf(s)) }));
  // patternPlan on those sketches
  const frame = { o: [0, 0, 0], x: [1, 0, 0], y: [0, 1, 0] }, frame2 = { o: [0, 0, 5], x: [0, 0, 1], y: [1, 0, 0] };
  const mkPart = (which) => ({ features: [{ id: 'sk1', type: 'sketch', name: 'Outline', sketch: sketches[which] }, { id: 'ex1', type: 'extrude', sketch: 'sk1' }, { id: 'lp1', type: 'lpattern' }, { id: 'sk2', type: 'sketch', name: 'Late', sketch: sketches.square }, { id: 'pt1', type: 'point' }] });
  const at = (step, dy = 0) => (k) => [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, k * step, k * dy, 0, 1];
  out.bounds.plan = [];
  const run = (name, part, f, extra = {}) => {
    const h = { part, frames: new Map([['sk1', frame], ['sk2', frame2]]), total: extra.total ?? 6, at: at(extra.step ?? 8, extra.dy ?? 0), boxes: () => [{ min: [1, 1, 0], max: [3, 3, 2] }], ring: extra.ring ?? null };
    const r = tryit(() => { const p = PB.patternPlan(f, h); if (p.error) return { error: p.error }; const n = extra.total ?? 6; return { outside: p.f.outside ? [...p.f.outside].sort((a, b) => a - b) : null, hasOutside: !!p.f.outside, same: p.f === f, atSame: p.at === h.at, info: p.info, warning: p.warning ?? null, mats: [0, 1, 2, n - 1].map((k) => p.at(k)), scales: [0, 1, 2, n - 1].map((k) => p.scaleOf(k)) }; });
    out.bounds.plan.push({ name, f, extra, part: which(part), r });
  };
  const which = (part) => part.features[0].sketch === sketches.square ? 'square' : Object.entries(sketches).find(([, s]) => s === part.features[0].sketch)?.[0];
  run('nothing', mkPart('square'), { id: 'lp1', type: 'lpattern', count: 6 });
  run('bounds square', mkPart('square'), { id: 'lp1', type: 'lpattern', count: 6, bounds: { sketch: 'sk1', margin: 0 } }, { step: 8 });
  run('bounds margin', mkPart('square'), { id: 'lp1', type: 'lpattern', count: 6, bounds: { sketch: 'sk1', margin: 2.5 } }, { step: 8 });
  run('bounds holed', mkPart('holed'), { id: 'lp1', type: 'lpattern', count: 6, bounds: { sketch: 'sk1' } }, { step: 5, dy: 3.5, total: 9 });
  run('bounds none inside', mkPart('square'), { id: 'lp1', type: 'lpattern', count: 4, bounds: { sketch: 'sk1' } }, { step: 100, total: 4 });
  run('bounds one place', mkPart('square'), { id: 'lp1', type: 'lpattern', count: 1, bounds: { sketch: 'sk1' } }, { total: 1 });
  run('bounds circle', mkPart('circle'), { id: 'lp1', type: 'lpattern', count: 6, bounds: { sketch: 'sk1', margin: 1 } }, { step: 6 });
  run('bounds two outlines', mkPart('two'), { id: 'lp1', type: 'lpattern', count: 6, bounds: { sketch: 'sk1' } }, { step: 6 });
  run('bounds open outline', mkPart('open'), { id: 'lp1', type: 'lpattern', count: 6, bounds: { sketch: 'sk1' } });
  run('bounds empty sketch', mkPart('empty'), { id: 'lp1', type: 'lpattern', count: 6, bounds: { sketch: 'sk1' } });
  run('bounds sketch missing', mkPart('square'), { id: 'lp1', type: 'lpattern', count: 6, bounds: { sketch: 'nope' } });
  run('bounds sketch is not a sketch', mkPart('square'), { id: 'lp1', type: 'lpattern', count: 6, bounds: { sketch: 'ex1' } });
  run('bounds sketch later', mkPart('square'), { id: 'lp1', type: 'lpattern', count: 6, bounds: { sketch: 'sk2' } });
  run('bounds without a frame', mkPart('square'), { id: 'lp1', type: 'lpattern', count: 6, bounds: { sketch: 'pt1' } });
  run('bounds pattern not in part', mkPart('square'), { id: 'zz', type: 'lpattern', count: 6, bounds: { sketch: 'sk2' } });
  run('size step', mkPart('square'), { id: 'lp1', type: 'lpattern', count: 6, sizeStep: 10, seeds: ['ex1'] }, { step: 8 });
  run('size step two directions', mkPart('square'), { id: 'lp1', type: 'lpattern', count: 3, count2: 2, sizeStep: 10, sizeStep2: -20, seeds: ['ex1'] }, { step: 8, total: 6 });
  run('size step bodies', mkPart('square'), { id: 'lp1', type: 'lpattern', count: 6, sizeStep: 10, bodies: [1], seeds: ['ex1'] }, { step: 8 });
  run('size step no seeds', mkPart('square'), { id: 'lp1', type: 'lpattern', count: 6, sizeStep: -5 }, { step: 8 });
  run('size step seed without frame', mkPart('square'), { id: 'lp1', type: 'lpattern', count: 6, sizeStep: 5, seeds: ['pt1', 'ex1', 'sk1'] }, { step: 8 });
  run('size step too small', mkPart('square'), { id: 'lp1', type: 'lpattern', count: 40, sizeStep: -50, seeds: ['ex1'] }, { total: 40 });
  run('size step too large', mkPart('square'), { id: 'lp1', type: 'lpattern', count: 40, sizeStep: 100, seeds: ['ex1'] }, { total: 40 });
  run('size step and bounds', mkPart('square'), { id: 'lp1', type: 'lpattern', count: 6, sizeStep: 8, bounds: { sketch: 'sk1', margin: 1 }, seeds: ['ex1'] }, { step: 7 });
  run('circular rings', mkPart('square'), { id: 'lp1', type: 'cpattern', count: 3, rings: 2, sizeStep: 10, seeds: ['ex1'] }, { total: 6, ring: [3, 3] });
}

// ------------------------------------------------------------------ pattern-values
{
  const parts = [{ features: [] }, { features: [{ type: 'pointpattern', values: {} }] }, { features: [{ type: 'pointpattern', values: { 1: { 'a.d': '5' } } }] }, { features: [{ type: 'pointpattern' }, { type: 'lpattern', values: { 1: {} } }] }, { features: [{ type: 'pointpattern', values: null }] }];
  out.values.uses = parts.map((part) => ({ part, r: PV.usesPatternValues(part) }));
  const raws = [null, [], 'x', {}, { 1: { 'h1.d': '5' } }, { 2: { 'h1.d': ' 5 ', 'h1.depth': 12, 'h1.x': 'a b' }, 1: { 'h1.d': '' } }, { 1: { 'h1.d': '1/3' } }, { 1: { 'h1.d': 0.1 + 0.2 } }, { 1: { 'h1.f': true, 'h1.g': null, 'h1.h': 1e21 } }, { 0: { 'h1.d': '5' }, 100001: { 'h1.d': '5' }, 100000: { 'h1.d': '6' } }, { 1: 'x', 2: [], 3: null, 4: { 'h1.d': '1' } }, { 1: { 'bad key': '1', '.d': '1', 'h1.': '1', 'h1.1x': '1', 'a.b.c': '1', ['x'.repeat(40) + '.d']: '1', ['x'.repeat(41) + '.d']: '1', 'h-1_2.dD9': '1' } }, { 1: { 'h1.d': 'x'.repeat(200), 'h1.e': 'x'.repeat(201) } }, { '1.5': { 'h1.d': '1' }, '-1': { 'h1.d': '1' }, 7: { 'h1.d': '7', 'h1.depth': '8', 'a.z': '9' } }, { 1: { 'h1.d': 'é', 'h1.d2': '\u2003 2 \u2003' } }];
  out.values.clean = raws.map((raw) => ({ raw, r: tryit(() => PV.cleanValues(raw)) }));
  const seeds = [{ id: 'h1', type: 'hole', name: 'Hole 1', kind: 'simple', through: false, d: 6, depth: 10 }, { id: 'h2', type: 'hole', name: 'Hole 2', kind: 'cbore', through: true, d: 6, cboreD: 10, cboreDepth: 3 }, { id: 'h3', type: 'hole', name: 'Hole 3', kind: 'csink', through: false, d: 5, depth: 8, csinkD: 10 }, { id: 'h4', type: 'hole', name: 'Hole 4', kind: 'tapped', size: 'M6', through: false, d: 5, depth: 8 }, { id: 'x1', type: 'extrude', name: 'Pad', depth: 4 }, { id: 'x2', type: 'extrude', name: 'Pad 2', end: 'blind', depth: 4 }, { id: 'x3', type: 'extrude', name: 'Pad 3', end: 'mid', depth: 4 }, { id: 'x4', type: 'extrude', name: 'Pad 4', end: 'all', depth: 4 }, { id: 'r1', type: 'revolve', name: 'Rev', angle: 270 }, { id: 'r2', type: 'revolve', name: 'Rev 2', end: 'full', angle: 360 }, { id: 'k1', type: 'sketch', name: 'Sk' }, { id: 'h5', type: 'hole', name: 'Hole 5', kind: 'simple', through: false, d: 'x', depth: 3 }];
  out.values.fields = seeds.map((seed) => ({ seed, r: PV.fieldsOf(seed) })); out.values.fields.push({ seed: null, r: PV.fieldsOf(null) }, { seed: '__undefined__', r: PV.fieldsOf(undefined) });
  const part = { features: [...seeds, { id: 'pp', type: 'pointpattern', seeds: ['h1', 'x1', 'zz', 'h2', 'r1'] }, { id: 'pq', type: 'pointpattern' }, { id: 'pr', type: 'pointpattern', seeds: ['h3', 'h4', 'x4', 'r2', 'x2', 'x3', 'h5', 'k1'] }], params: { vars: [{ name: 'w', expr: '12' }, { name: 'k', expr: 'w/2' }], links: [], precise: false } };
  out.values.part = part;
  out.values.columns = part.features.filter((f) => f.type === 'pointpattern').map((f) => ({ id: f.id, r: PV.valueColumns(part, f).map((c) => ({ key: c.key, field: c.field, label: c.label, kind: c.kind, base: c.base, seed: c.seed.id })) }));
  out.values.vars = [{ features: [] }, part, { features: [], params: { vars: [{ name: 'a', expr: '3' }, { name: 'b', expr: 'a*2' }, { name: 'c', expr: 'zz' }], links: [], precise: false } }].map((p) => ({ part: p, r: jn([...PV.variableValues(p).entries()]) }));
  const withRows = (values, seeds_) => ({ id: 'pp', type: 'pointpattern', seeds: seeds_ ?? ['h1', 'x1', 'zz', 'h2', 'r1'], values });
  out.values.plans = [];
  const cases = [[withRows({ 1: { 'h1.d': '8', 'h1.depth': 'w' }, 2: { 'h1.d': 'k + 1', 'x1.depth': '-1' }, 3: { 'h1.d': 'bad(', 'nope.d': '5' }, 4: { 'h1.depth': 'z*2', 'x1.depth': '2.5', 'r1.angle': '400', 'h2.cboreD': '12' } }), [1, 2, 3, 4, 5]],
    [withRows({ 1: { 'h1.d': '0' } }), [1]], [withRows(null), [1]], [{ id: 'pp', type: 'pointpattern', seeds: ['h1'] }, [1]], [withRows({ 1: { 'h1.d': '7', 'h1.depth': '3' } }, ['h1', 'h1']), [1]]];
  for (const [f, ns] of cases) for (const n of ns) { const vars = PV.variableValues(part); const p = PV.copyPlan(part, f, n, vars); out.values.plans.push({ f, n, clones: jn([...p.clones.entries()]), nerrors: p.errors.length, errorHeads: p.errors.map((e) => e.split(':')[0]), unused: p.unused }); }
  out.values.key = [withRows({ 1: { 'h1.d': '8', 'h1.depth': 'w' }, 2: { 'h1.d': 'k + 1', 'x1.depth': '-1' }, 3: { 'h1.d': 'bad(' } }), withRows(null), withRows({}), withRows({ 10: { 'h1.d': '1' }, 2: { 'h1.d': '2', 'h1.depth': '1/3' } })].map((f) => ({ f, r: tryit(() => PV.valuesKey(part, f)) }));
  out.values.key.push({ f: withRows({ 1: { 'h1.d': 'w' } }), part2: true, r: tryit(() => PV.valuesKey({ features: [] }, withRows({ 1: { 'h1.d': 'w' } }))) });
  const ren = () => [{ id: 'a', type: 'pointpattern', values: { 1: { 'h1.d': 'w + w2', 'h1.depth': 'k*w' }, 2: { 'h1.d': '3' } } }, { id: 'q', type: 'qrcode', text: 'size {w} and {w} {k}' }, { id: 'b', type: 'braille', text: '{w}{w}' }, { id: 'c', type: 'pointpattern' }, { id: 'e', type: 'lpattern', values: { 1: { x: 'w' } } }];
  out.values.rename = [['w', 'width'], ['w', '(12)'], ['w', '(3 + 4)'], ['k', '5'], ['zz', 'y'], ['w', '()']].map(([from, to]) => { const fs2 = ren(); const r = tryit(() => PV.renameInValues(fs2, from, to)); return { from, to, ...r, features: jn(fs2) }; });
  out.values.names = [withRows({ 1: { 'h1.d': 'w + k', 'h1.depth': 'k*2' }, 2: { 'h1.d': '3 + z' } }), withRows({ 1: { 'h1.d': 'bad(' } }), withRows({}), { type: 'pointpattern' }, withRows({ 1: { 'h1.d': 'sin(a) + b' } })].map((f) => ({ f, r: tryit(() => PV.namesInValues(f)) }));
  const blocks = ['1\t2\t3\n4\t5\t6', '1;2;3\r\n4;5;6\r\n', '1,2,3\n4,5,6', 'a,b\n1,2', 'w\tk\n1\t2', '(1,2),3', '', '\n', '1\n2\n3', 'x\ty\n3\t4\n5\t6\n\n', '\ufeff1,2', '1\t"a\tb"\t3', '1;"a;b";"c""d"', 'a\tb', 'w;k\r1;2\r3;4', 'w + 1\n2', '10\n20', 'name,value\nw,5', ',1\n2,3', 'title\n\n1', '1,2\n\n3,4\n', null, undefined, 42, ' 1 \t 2 '];
  out.values.block = []; for (const names of [[], ['w', 'k']]) for (const t of blocks) out.values.block.push({ t: t === undefined ? '__undefined__' : t, names, r: tryit(() => PV.parseBlock(t, names)) });
  out.values.failed = [[[[1, 'too small'], [3, 'bad']]], [[]], [[[12, 'x']]]].map(([bad]) => ({ bad, r: tryit(() => PV.copiesFailed(bad)) }));
  const ctxs = [{ holeAxes: new Map([['f1', 'A']]), threads: new Map(), other: new Map() }, { holeAxes: new Map(), candidates: new Map([['f1', 1]]), axes: new Map(), frames: new Map([['f1', 2], ['f2', 3]]) }, {}];
  out.values.hold = ctxs.map((ctx0) => { const ctx = {}; for (const [k, m] of Object.entries(ctx0)) ctx[k] = new Map(m); const back = PV.holdNotes(ctx, 'f1'); for (const m of Object.values(ctx)) { m.set('f1', 'changed'); m.set('new', 1); } back; const after = {}; for (const [k, m] of Object.entries(ctx)) after[k] = [...m.entries()]; const rest = {}; back(); for (const [k, m] of Object.entries(ctx)) rest[k] = [...m.entries()]; return { ctx: Object.fromEntries(Object.entries(ctx0).map(([k, m]) => [k, [...m.entries()]])), after, rest }; });
}
fs.rmSync(tmp, { recursive: true, force: true });
console.log(JSON.stringify(jn(out)));
