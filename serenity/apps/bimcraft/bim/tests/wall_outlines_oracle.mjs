// The Node oracle for the 0.17 wall outlines: model-walls.js wallOutlines / wallNodes / enclosingWalls / stackTwins, model-arcs.js,
// wall-taper.js, walls/joinstyle.js and wall-stack.js stepGroups, BimCraft 0.17.0. Writes tests/data/wall_outlines_oracle.json.
//   node tests/wall_outlines_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const REL = path.resolve(process.argv[3]), APP = path.join(REL, 'app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
(await imp('i18n.js')).init({ strings: JSON.parse(fs.readFileSync(path.join(APP, 'lang/en.json'), 'utf8')) });
const MW = await imp('model-walls.js'), AR = await imp('model-arcs.js'), TP = await imp('wall-taper.js'), JS = await imp('walls/joinstyle.js'), WS = await imp('wall-stack.js'), WJ = await imp('walls/joins.js');
const j = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v === undefined ? null : v)));
const tryit = (fn) => { try { return { ok: j(fn()) }; } catch (e) { return { threw: String(e.message) }; } };
// a seeded generator, so the cases are the same on every run
let seed = 20240917; const rnd = () => { seed = (seed * 1664525 + 1013904223) >>> 0; return seed / 4294967296; };
const pick = (xs) => xs[Math.floor(rnd() * xs.length)];
const P = (x, y) => [x, y];
const polar = (p, deg, len) => [p[0] + len * Math.cos(deg * Math.PI / 180), p[1] + len * Math.sin(deg * Math.PI / 180)];
const W = (key, a, b, t = 200, more = {}) => ({ key, a, b, t, ...more });
const outl = (m) => [...m.entries()].map(([k, v]) => [k, v ? { poly: j([...v]), bulged: v.bulged ? j(v.bulged.map((q) => [q[0], q[1], q[2] || 0])) : null, ends: v.ends ? j(v.ends) : null } : null]);

const cases = [];
const add = (name, walls, opts = {}) => {
  const styles = opts.styles ? new Map(opts.styles.map(([k, v]) => [k, v])) : null;
  const o = { name, walls: j(walls), styles: opts.styles ?? null, tol: opts.tol ?? 1 };
  Object.assign(o, tryit(() => outl(MW.wallOutlines(walls, { tol: o.tol, styles }))));
  cases.push(o);
};
const rect = (x0, y0, x1, y1, t = 200, extra = {}) => [W('s', P(x0, y0), P(x1, y0), t, extra), W('e', P(x1, y0), P(x1, y1), t, extra), W('n', P(x1, y1), P(x0, y1), t, extra), W('w', P(x0, y1), P(x0, y0), t, extra)];
add('rect', rect(0, 0, 4000, 3000));
add('rect-thin', rect(0, 0, 4000, 3000, 50));
add('rect-ts', rect(0, 0, 4000, 3000).map((w, i) => ({ ...w, t: [100, 200, 300, 400][i] })));
for (const deg of [20, 30, 60, 90, 120, 150, 179]) {
  for (const [la, lb] of [[3000, 3000], [3000, 400]]) {
    const c = P(1000, 1000);
    add(`L-${deg}-${la}-${lb}`, [W('a', c, polar(c, 0, la)), W('b', c, polar(c, deg, lb), 300)]);
    add(`L-end-${deg}-${la}-${lb}`, [W('a', polar(c, 0, la), c), W('b', c, polar(c, deg, lb), 300)]);
  }
}
for (const style of ['butt', 'square']) for (const deg of [90, 60, 120, 30, 150]) for (const th of [true, false]) {
  const c = P(0, 0), a = W('a', c, polar(c, 0, 3000)), b = W('b', c, polar(c, deg, 3000), 300);
  const o = (w, other) => ({ ...w, off: { st: { a: { style, through: th, other } } } });
  add(`style-${style}-${deg}-${th}`, [o(a, 'b'), { ...b }]);
  add(`style-${style}-${deg}-${th}-b`, [a, { ...b, off: { st: { a: { style, through: !th, other: 'a' } } } }]);
  add(`style-${style}-${deg}-${th}-map`, [a, b], { styles: [[WJ.joinKey({ guid: 'a', pos: 'start' }, { guid: 'b', pos: 'start' }), { style, through: th ? 'a' : 'b' }]] });
}
add('style-other-mismatch', [W('a', P(0, 0), P(3000, 0), 200, { off: { st: { a: { style: 'butt', through: true, other: 'zz' } } } }), W('b', P(0, 0), P(0, 3000), 200)]);
add('style-mitre-name', [W('a', P(0, 0), P(3000, 0), 200, { off: { st: { a: { style: 'mitre', through: true, other: 'b' } } } }), W('b', P(0, 0), P(0, 3000), 200)]);
add('style-rect', rect(0, 0, 4000, 3000).map((w, i) => (i === 0 ? { ...w, off: { st: { b: { style: 'butt', through: true, other: 'e' } } } } : w)));
add('T', [W('a', P(0, 0), P(4000, 0)), W('b', P(2000, 0), P(2000, 3000), 150)]);
add('T-ends', [W('a', P(0, 0), P(2000, 0)), W('c', P(2000, 0), P(4000, 0)), W('b', P(2000, 0), P(2000, 3000), 150)]);
add('T-inside', [W('a', P(0, 0), P(4000, 0)), W('b', P(2000, 80), P(2000, 3000), 150)]);
add('T-offset', [W('a', P(0, 0), P(4000, 0)), W('b', P(2000, 120), P(2000, 3000), 150)]);
add('X', [W('a', P(-2000, 0), P(2000, 0)), W('b', P(0, -2000), P(0, 2000), 150)]);
add('X-ends', [W('a', P(0, 0), P(2000, 0)), W('b', P(0, 0), P(0, 2000)), W('c', P(0, 0), P(-2000, 0)), W('d', P(0, 0), P(0, -2000))]);
add('Y3', [W('a', P(0, 0), P(2000, 0)), W('b', P(0, 0), polar(P(0, 0), 120, 2000)), W('c', P(0, 0), polar(P(0, 0), 240, 2000))]);
add('star5', [0, 1, 2, 3, 4].map((i) => W('w' + i, P(0, 0), polar(P(0, 0), i * 72, 2000), 100 + i * 50)));
add('inline', [W('a', P(0, 0), P(2000, 0)), W('b', P(2000, 0), P(4000, 0), 300)]);
add('inline-fold', [W('a', P(0, 0), P(2000, 0)), W('b', P(2000, 0), P(0, 0), 200)]);
add('zero', [W('a', P(0, 0), P(0, 0)), W('b', P(0, 0), P(0, 1000))]);
add('zero-t', [W('a', P(0, 0), P(1000, 0), 0), W('b', P(0, 0), P(0, 1000))]);
add('free-ends', [W('a', P(0, 0), P(2000, 0)), W('b', P(5000, 0), P(7000, 0))]);
add('off-a', [W('a', P(0, 0), P(2000, 0), 200, { off: { a: true } }), W('b', P(0, 0), P(0, 2000))]);
add('off-b', [W('a', P(0, 0), P(2000, 0), 200, { off: { b: true } }), W('b', P(2000, 0), P(2000, 2000))]);
add('off-tee', [W('a', P(0, 0), P(4000, 0)), W('b', P(2000, 0), P(2000, 3000), 150, { off: { a: true } })]);
add('off-rect', rect(0, 0, 4000, 3000).map((w, i) => (i === 1 ? { ...w, off: { a: true, b: true } } : w)));
add('short-return', [W('a', P(0, 0), P(4000, 0)), W('b', P(0, 0), P(0, 150)), W('c', P(0, 150), P(2000, 150))]);
// curved
for (const bg of [0.2, -0.5, 1, -1, 2.4]) {
  add(`arc-${bg}`, [W('a', P(0, 0), P(4000, 0), 200, { bulge: bg })]);
  add(`arc-L-${bg}`, [W('a', P(0, 0), P(4000, 0), 200, { bulge: bg }), W('b', P(4000, 0), P(4000, 3000))]);
  add(`arc-S-${bg}`, [W('a', P(0, 0), P(4000, 0), 200, { bulge: bg }), W('b', P(0, 0), P(0, 3000), 300)]);
  add(`arc-arc-${bg}`, [W('a', P(0, 0), P(4000, 0), 200, { bulge: bg }), W('b', P(4000, 0), P(8000, 500), 200, { bulge: -bg })]);
  add(`arc-T-${bg}`, [W('a', P(0, 0), P(4000, 0), 200, { bulge: bg }), W('b', polar(...(() => { const k = AR.arcOf(P(0, 0), P(4000, 0), bg); return [k.C, k.a0 * 180 / Math.PI + k.sg * 25, k.R]; })()), P(2000, 5000), 150)]);
}
add('arc-ring', [W('a', P(-2000, 0), P(2000, 0), 200, { bulge: 1 }), W('b', P(2000, 0), P(-2000, 0), 200, { bulge: 1 })]);
add('arc-tiny', [W('a', P(0, 0), P(300, 0), 400, { bulge: 1 })]);
add('arc-tiny-bulge', [W('a', P(0, 0), P(3000, 0), 200, { bulge: 1e-12 })]);
// tapered
add('taper', [W('a', P(0, 0), P(4000, 0), 250, { ts: 200, te: 300, fix: 'left' })]);
add('taper-right', [W('a', P(0, 0), P(4000, 0), 250, { ts: 200, te: 300, fix: 'right' })]);
add('taper-same', [W('a', P(0, 0), P(4000, 0), 250, { ts: 200, te: 200, fix: 'right' })]);
add('taper-L', [W('a', P(0, 0), P(4000, 0), 250, { ts: 200, te: 300, fix: 'left' }), W('b', P(4000, 0), P(4000, 3000), 300)]);
add('taper-L2', [W('a', P(0, 0), P(4000, 0), 250, { ts: 200, te: 300, fix: 'right' }), W('b', P(0, 0), P(0, 3000), 200, { ts: 300, te: 100, fix: 'left' })]);
add('taper-T', [W('a', P(0, 0), P(4000, 0), 250, { ts: 200, te: 300, fix: 'left' }), W('b', P(2000, 0), P(2000, 3000), 150)]);
add('taper-T2', [W('a', P(0, 0), P(4000, 0), 150), W('b', P(2000, 50), P(2000, 3000), 250, { ts: 200, te: 300, fix: 'left' })]);
add('taper-rect', rect(0, 0, 4000, 3000).map((w, i) => (i === 0 ? { ...w, t: 300, ts: 200, te: 400, fix: 'left' } : w)));
add('taper-rect2', rect(0, 0, 4000, 3000).map((w, i) => ({ ...w, t: 300, ts: [200, 250, 300, 350][i], te: [400, 350, 200, 450][i], fix: i % 2 ? 'right' : 'left' })));
add('taper-sharp', [W('a', P(0, 0), P(3000, 0), 250, { ts: 200, te: 300 }), W('b', P(0, 0), polar(P(0, 0), 30, 3000), 200)]);
// stacks and twins
add('twins', [W('a', P(0, 0), P(4000, 0)), W('b', P(0, 0), P(4000, 0)), W('c', P(4000, 0), P(4000, 3000))]);
add('twins-three', [W('a', P(0, 0), P(4000, 0)), W('b', P(0, 0), P(4000, 0)), W('c', P(0, 0), P(4000, 0)), W('d', P(0, 0), P(0, 3000))]);
add('twins-tol', [W('a', P(0, 0), P(4000, 0)), W('b', P(0.2, 0), P(4000, 0.2)), W('d', P(0, 0), P(0, 3000))], { tol: 1 });
add('twins-arc', [W('a', P(0, 0), P(4000, 0), 200, { bulge: 0.5 }), W('b', P(0, 0), P(4000, 0), 200, { bulge: 0.5 })]);
const step = (w, k) => ({ ...w, off: { ...(w.off || {}), step: k } });
add('steps', [step(W('a', P(0, 0), P(4000, 0)), 0), step(W('b', P(0, 0), P(4000, 0), 250), 1), step(W('c', P(0, 0), P(4000, 0), 300), 2), W('d', P(4000, 0), P(4000, 3000))]);
add('steps-plain', [step(W('a', P(0, 0), P(4000, 0)), 1), W('d', P(4000, 0), P(4000, 3000)), W('e', P(4000, 0), P(8000, 0))]);
add('steps-rect', rect(0, 0, 4000, 3000).flatMap((w, i) => [step({ ...w, key: w.key + 0 }, 0), step({ ...w, key: w.key + 1, t: 250 }, 1)]));
add('steps-two-corner', [step(W('a', P(0, 0), P(4000, 0)), 0), step(W('a1', P(0, 0), P(4000, 0), 300), 1), step(W('b', P(0, 0), P(0, 3000)), 0), step(W('b1', P(0, 0), P(0, 3000), 300), 1)]);
// random scenes on a small grid, so walls meet at ends and sides
const grid = [0, 1000, 2000, 3000, 4000];
for (let n = 0; n < 30; n++) {
  const count = 2 + Math.floor(rnd() * 5), walls = [];
  for (let i = 0; i < count; i++) {
    const a = P(pick(grid), pick(grid));
    let b = P(pick(grid), pick(grid));
    if (rnd() < 0.15) b = polar(a, pick([30, 45, 60, 135]), 1000 * (1 + Math.floor(rnd() * 3)));
    const w = W('r' + i, a, b, pick([50, 100, 200, 300, 450]));
    if (rnd() < 0.2) w.bulge = pick([0.3, -0.3, 0.8, -0.8]);
    else if (rnd() < 0.2) { w.ts = pick([100, 200]); w.te = pick([200, 350]); w.fix = pick(['left', 'right']); w.t = (w.ts + w.te) / 2; }
    if (rnd() < 0.1) w.off = { a: rnd() < 0.5, b: rnd() < 0.5 };
    if (rnd() < 0.15) w.off = { ...(w.off || {}), st: { [pick(['a', 'b'])]: { style: pick(['butt', 'square']), through: rnd() < 0.5, other: 'r' + Math.floor(rnd() * count) } } };
    if (rnd() < 0.08) w.off = { ...(w.off || {}), step: pick([0, 1, 2]) };
    walls.push(w);
  }
  add('rand-' + n, walls);
}

// enclosing walls (which work out the nodes) on the same scenes
const nodes = [];
for (const c of cases.filter((x) => x.ok && !x.styles).slice(0, 150)) {
  const prepared = c.walls;
  const enc = tryit(() => MW.enclosingWalls(prepared, { tol: 1 }).map((w) => w.key));
  nodes.push({ name: c.name, enclosing: enc });
}
const twins = cases.filter((c) => c.name.startsWith('twins') || c.name.startsWith('rand-')).map((c) => ({ name: c.name, twins: [...MW.stackTwins(c.walls, 1).entries()] }));
const groups = cases.filter((c) => c.name.startsWith('steps') || c.name.startsWith('rand-')).map((c) => { const g = WS.stepGroups(c.walls, (x) => x.off?.step); return { name: c.name, groups: g ? g.map((x) => ({ members: x.members.map((w) => w.key), around: x.around.map((w) => w.key) })) : null }; });

// arcs
const arcs = [];
for (const bg of [0, 1e-12, 0.1, -0.1, 0.5, -0.5, 1, -1, 2.4, -2.4, NaN, null, undefined, '0.4']) for (const [a, b] of [[P(0, 0), P(4000, 0)], [P(100, 200), P(-3000, 900)], [P(5, 5), P(5, 5)]]) {
  const k = AR.arcOf(a, b, bg), g = AR.wallGeom({ a, b, bulge: bg });
  const s = [0, 100, 1500, 3999];
  arcs.push({ a, b, bulge: bg === undefined ? null : Number.isNaN(bg) ? 'nan' : bg, k: j(k), len: AR.arcLength(a, b, bg), chordFor: AR.chordFor(1234, bg), mid: AR.arcMid(a, b, bg), height: AR.arcHeight(a, b, bg), fromHeight: AR.bulgeFromHeight(a, b, 300),
    pts: j(AR.arcPoints(a, b, bg)),
    geom: { L: g.L, chord: g.chord, arc: !!g.arc, at: s.map((x) => [g.at(x, 0), g.at(x, 100), g.at(x, -150)]), tan: s.map((x) => g.tan(x)), normal: s.map((x) => g.normal(x)),
      param: [[0, 0], [2000, 500], [2000, -500], [100, 100], [-1000, 800], [6000, 0], [2000, 2000]].map((p) => g.param(p)) } });
}
const through = [[P(0, 0), P(1000, 500), P(2000, 0)], [P(0, 0), P(1000, -500), P(2000, 0)], [P(0, 0), P(1000, 0), P(2000, 0)], [P(0, 0), P(300, 800), P(100, 1000)], [P(0, 0), P(-300, 800), P(100, 1000)]].map(([a, p, b]) => ({ a, p, b, bulge: AR.bulgeThrough(a, p, b) }));
const flat = [[[0, 0, 0.5], [1000, 0, 0], [1000, 1000, -0.4], [0, 1000]], [[0, 0], [1, 0], [1, 1]], [[0, 0, 1], [10, 0, 1]]].map((poly) => ({ poly, flat: j(AR.flatPoly(poly)) }));
const keypts = flat.flatMap(({ poly }) => [true, false].map((v4) => ({ poly, v4, out: j(AR.profileKeyPoints(poly, v4)) })));
const frames = [];
for (const wall of [{ a: P(0, 0), b: P(4000, 0), t: 200 }, { a: P(0, 0), b: P(4000, 0), t: 200, bulge: 0.5 }, { a: P(100, 100), b: P(-3000, 900), t: 300, bulge: -0.8 }, { a: P(0, 0), b: P(4000, 0), t: 250, ts: 200, te: 300, fix: 'left' }]) for (const [off, width] of [[500, 900], [0, 1200], [1500, 800]]) {
  const f = AR.hostFrame(wall, off, width);
  const M = [Math.cos(f.ang * Math.PI / 180), Math.sin(f.ang * Math.PI / 180), 0, 0, -Math.sin(f.ang * Math.PI / 180), Math.cos(f.ang * Math.PI / 180), 0, 0, 0, 0, 1, 0, f.x, f.y, 0, 1];
  frames.push({ wall, off, width, frame: f, cut: AR.openingCut(wall, { offset: off, width }, 10), cut2: AR.openingCut(wall, { offset: off, width }, 0), back: AR.hostOffset(wall, M, width), M });
}

// wall-taper.js
const taper = [];
const rows = [{ a: P(0, 0), b: P(4000, 0), t: 250, ts: 200, te: 300, fix: 'left' }, { a: P(0, 0), b: P(4000, 0), t: 250, ts: 200, te: 300, fix: 'right' }, { a: P(0, 0), b: P(3000, 4000), t: 250, ts: 300, te: 100 }, { a: P(0, 0), b: P(4000, 0), t: 200 }, { a: P(0, 0), b: P(4000, 0), t: 200, ts: 200, te: 200 },
  { a: P(0, 0), b: P(4000, 0), t: 0 }, { a: P(0, 0), b: P(4000, 0), t: 200, ts: -5, te: 100 }, { a: P(0, 0), b: P(4000, 0), t: 200, ts: 'x', te: 100 }, { a: P(0, 0), b: P(4000, 0), t: 200, ts: 150, te: 100, len: 5000, justification: 'left', extSide: 'right' },
  { a: P(0, 0), b: P(0, 0), t: 200, ts: 150, te: 100 }, { a: P(0, 0), b: P(4000, 0), t: 200, justification: 'interior', extSide: 'left' }, { a: P(0, 0), b: P(4000, 0), t: 200, justification: 'right' }, { a: P(0, 0), b: P(4000, 0), t: 200, justification: 'centre', extSide: 'right' }];
for (const x of rows) {
  const o = { x, taperOf: TP.taperOf(x), faces: TP.taperFaces(x), at: [-100, 0, 1000, 2000, 4000, 9000].map((s) => [TP.facesAt(x, s), TP.thicknessAt(x, s), TP.facesAt(x, s, 2500), TP.thicknessAt(x, s, 2500)]), text: TP.thicknessText(x), key: TP.thicknessKey(x), fixedFace: TP.fixedFaceOf(x) };
  o.free = tryit(() => TP.freeFacePoints(x)); o.normA = tryit(() => TP.normalAtEnd(x, 'a')); o.normB = tryit(() => TP.normalAtEnd(x, 'b'));
  o.thickFor = tryit(() => [TP.thicknessFor(x, 'a', P(10, 120)), TP.thicknessFor(x, 'b', P(3990, -80))]);
  o.row = tryit(() => TP.taperedRow(x, 180, 320));
  taper.push(o);
}
const lay = [[{ t: 12, core: false }, { t: 140, core: true }, { t: 12 }], [{ t: 12 }, { t: 90 }, { t: 30 }], [], null, [{ t: 100, core: true }, { t: 200, core: true }], [{ t: 100 }, { t: 100 }], [{ t: 20 }]];
const taperLayers = lay.map((l) => ({ layers: l, variable: TP.variableLayer(l), fixed: tryit(() => TP.fixedLayersThickness(l)), min: TP.minThickness(l),
  ends: [[200, 300], [100, 100], [20, 300], [null, 200], [0, 0]].map(([a, b]) => tryit(() => TP.layersAtEnds(l, a, b))) }));
const clean = [undefined, null, {}, { ts: 200 }, { te: 200 }, { ts: 'a', te: 100 }, { ts: 200, te: 300 }, { ts: 200.04, te: 200 }, { ts: 200, te: 300, fix: 'right' }, { ts: 2500, te: 100 }, { ts: 10, te: 100 }, { ts: 60, te: 100 }, { ts: 199.96, te: 200.04 }, { ts: 3, te: null }]
  .flatMap((raw) => [null, [{ t: 10, core: true }, { t: 100 }]].map((layers) => ({ raw: raw ?? null, layers, out: tryit(() => TP.cleanTaper(raw, layers)) })));
const sides = ['left', 'right', 'interior', 'exterior', undefined, 'centre'].flatMap((a) => ['left', 'right', undefined, 'x'].map((b) => ({ just: a ?? null, ext: b ?? null, out: TP.fixedSideFor(a, b) })));
const shifts = [['left', 200, 250], ['right', 200, 250], ['x', 300, 100]].map(([f, a, b]) => ({ f, a, b, out: TP.centreShift(f, a, b) }));

// joinstyle.js
const ends = [];
for (const deg of [20, 30, 60, 90, 120, 150, 180, 0, 270]) for (const [ha, hb] of [[100, 100], [200, 50]]) for (const style of ['mitre', 'butt', 'square', 'x']) for (const through of ["a", "b"]) {
  const A = { p: P(0, 0), d: P(1, 0), h: ha }, B = { p: P(0, 0), d: P(Math.cos(deg * Math.PI / 180), Math.sin(deg * Math.PI / 180)), h: hb };
  ends.push({ A, B, style, through: through ?? null, out: j(JS.cornerEnds(A, B, { style, through })) });
}
const tokens = ['', 'butt 1', 'butt 2', 'square 1', 'square 2', 'CadCraft join L butt 1', 'CadCraft join L square', 'butt 3', 'xbutt 1', 'join butt  2', 'mitre', 'CadCraft join T', 'square2', 'butt\t2'].map((t) => ({ t, out: j(JS.parseStyleToken(t)) }));
const stoks = [['mitre', 1], ['butt', 1], ['butt', 2], ['square', 1], ['square', 2], ['x', 1], ['butt', 3]].map(([style, through]) => ({ style, through, out: JS.styleToken({ style, through }) }));
const nexts = ['mitre', 'butt', 'square', 'x'].map((s) => ({ s, out: JS.nextStyle(s) }));
const keys = [['a', 'start', 'b', 'start'], ['b', 'end', 'a', 'start'], ['a', 'end', 'a', 'start'], ['Z', 'start', 'a', 'end'], ['\u00e9', 'start', 'z', 'end'], ['\ud83d\ude00', 'start', '\uffff', 'end']].map(([g1, p1, g2, p2]) => ({ g1, p1, g2, p2, out: WJ.joinKey({ guid: g1, pos: p1 }, { guid: g2, pos: p2 }) }));

const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const data = { cases, nodes, twins, groups, arcs, through, flat, keypts, frames, taper, taperLayers, clean, sides, shifts, ends, tokens, stoks, nexts, keys };
fs.writeFileSync(path.join(out, 'wall_outlines_oracle.json'), JSON.stringify(data));
console.log('cases', cases.length, 'ok', cases.filter((c) => c.ok).length, 'threw', cases.filter((c) => c.threw).length, 'bytes', fs.statSync(path.join(out, 'wall_outlines_oracle.json')).size);
