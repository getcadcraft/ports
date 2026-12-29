// Node oracle for weldment.js (0.17.0) memberTools / cutList / cutListCsv and slot-frame.js, joint-plate.js, on the real manifold-3d wasm.
//   node tests/weld_member_oracle.mjs /path/to/partcraft-0.17.0/app /path/to/manifold-3d/manifold.js > tests/data/weld_member_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const manUrl = pathToFileURL(path.resolve(process.argv[3] || 'manifold.js')).href;
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
const catalog = JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8'));
I18N.init({ locale: 'en', strings: catalog });
const W = await import(url('weldment.js'));
const SF = await import(url('slot-frame.js'));
const JP = await import(url('joint-plate.js'));
const WM = await import(manUrl);
const M = await WM.default(); M.setup();

const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const clone = (x) => JSON.parse(JSON.stringify(x));
const summary = (m) => {
  const g = m.getMesh(), np = g.numProp, P = g.vertProperties, I = g.triVerts;
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity]; let area = 0;
  for (let i = 0; i < P.length; i += np) for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], P[i + k]); hi[k] = Math.max(hi[k], P[i + k]); }
  for (let t = 0; t < I.length; t += 3) { const a = I[t] * np, b = I[t + 1] * np, c = I[t + 2] * np; const u = [P[b] - P[a], P[b + 1] - P[a + 1], P[b + 2] - P[a + 2]], v = [P[c] - P[a], P[c + 1] - P[a + 1], P[c + 2] - P[a + 2]]; area += Math.hypot(u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]) / 2; }
  return { volume: m.volume(), numTri: m.numTri(), lo, hi, area };
};
const FR = { XY: { o: [0, 0, 0], x: [1, 0, 0], y: [0, 1, 0], n: [0, 0, 1] }, XZ: { o: [0, 0, 0], x: [1, 0, 0], y: [0, 0, 1], n: [0, -1, 0] }, YZ: { o: [0, 0, 0], x: [0, 1, 0], y: [0, 0, 1], n: [1, 0, 0] } };
// a scene: sketches { id: { frame: 'XY'|frame, name, lines: { id: [[x1, y1], [x2, y2]] }, other: [ids of non-lines] } }, planes { faceName: { n, o } }
const build = (scene) => {
  const frames = new Map(), feats = new Map();
  for (const [id, s] of Object.entries(scene.sketches)) {
    frames.set(id, typeof s.frame === 'string' ? FR[s.frame] : s.frame);
    const ents = [];
    for (const [lid, [a, b]] of Object.entries(s.lines)) { ents.push({ id: lid + 'a', type: 'point', x: a[0], y: a[1] }, { id: lid + 'b', type: 'point', x: b[0], y: b[1] }, { id: lid, type: 'line', p1: lid + 'a', p2: lid + 'b' }); }
    for (const o of s.other || []) ents.push({ id: o, type: 'circle', c: 'x', r: 1 });
    feats.set(id, { id, type: 'sketch', name: s.name || id, sketch: { entities: ents } });
  }
  const planes = scene.planes || {};
  return { frames, sketchOf: (id) => feats.get(id) || undefined, planeOf: (ref) => planes[ref.face] || null };
};
const run = (scene, f, withKey = true) => {
  const T = (m) => m, candidates = new Map(), ctx = { M, T, candidates };
  const lib = { fail: (m) => { throw new Error(m); }, ...build(scene) };
  const r = W.memberTools(f, ctx, lib);
  return { r, candidates };
};
const cases = [];
const K = (op, args, fn) => {
  let out;
  try { out = { ok: J(fn()) }; } catch (e) { out = { err: String(e && e.message) }; }
  if (out.err !== undefined) { // the key the message was made from: the same run with no catalog
    I18N.init({ locale: 'en', strings: {} });
    try { fn(); } catch (e) { out.key = String(e && e.message); }
    I18N.init({ locale: 'en', strings: catalog });
  }
  cases.push({ op, args: J(args), out });
};
const numSum = (x) => (typeof x === 'number' ? x : Array.isArray(x) ? x.reduce((a, y) => a + numSum(y), 0) : x && typeof x === 'object' ? Object.values(x).reduce((a, y) => a + numSum(y), 0) : 0);
// the first cases keep every surface; the rest keep its digest: the count, the names and the sum of every number in the list
const tools = (res) => res.r.tools.map((x) => ({ op: x.op, ...(cases.length < 16 ? { surfs: x.surfs ?? null } : { surfsDigest: x.surfs ? { count: x.surfs.length, names: x.surfs.map((q) => q.name).join('|'), sum: numSum(x.surfs) } : null }), ...summary(x.m) }));
const shape = (scene, f) => K('memberTools', { scene, f }, () => { const res = run(scene, clone(f)); return { count: res.r.count, info: res.r.info, tools: tools(res), candidates: res.candidates.get(f.id) ?? null }; });

const L = (...pts) => Object.fromEntries(pts.map((p, i) => ['l' + (i + 1), p]));
const base = (o = {}) => ({ id: 'w1', type: 'member', name: 'Member 1', section: 'HSS2X2X1/4', rotate: 0, anchor: 'c', corner: 'miter', caps: null, gussets: null, segs: [], ...o });
const segs = (...ls) => ls.map(([s, l]) => ({ sketch: s, line: l }));
// ---- one member, anchors, rotate, sections
const one = { sketches: { s1: { frame: 'XY', lines: L([[0, 0], [500, 0]]) } } };
shape(one, base({ segs: segs(['s1', 'l1']) }));
for (const section of ['W12x26', 'IPE200', 'L4X4X1/4', 'C8X11.5', 'Pipe4STD', 'UB305x165x40', 'SHS100x5', 'CHS60.3x5']) shape(one, base({ section, segs: segs(['s1', 'l1']) }));
for (const anchor of ['tl', 'br', 'ml', 'tc']) shape(one, base({ section: 'W12x26', anchor, rotate: 30, segs: segs(['s1', 'l1']) }));
shape(one, base({ section: 'L4X4X1/4', rotate: -90, segs: segs(['s1', 'l1']) }));
shape(one, base({ own: { name: 'My tube', loops: [[[-5, -5], [5, -5], [5, 5], [-5, 5]], [[-3, -3], [-3, 3], [3, 3], [3, -3]]] }, section: 'My tube', segs: segs(['s1', 'l1']) }));
shape(one, base({ caps: { t: 3 }, segs: segs(['s1', 'l1']) }));
// vertical and diagonal lines (the frame rule for an upright member)
const dirs = { sketches: { s1: { frame: 'XY', lines: L([[0, 0], [0, 300]], [[0, 0], [200, 200]], [[10, 10], [10, -250]]) } } };
for (const l of ['l1', 'l2', 'l3']) shape(dirs, base({ section: 'W8X18', segs: segs(['s1', l]), caps: { t: 2 } }));
// ---- two members meeting: L, with each corner type; angles
const ell = (ang) => ({ sketches: { s1: { frame: 'XY', lines: L([[0, 0], [400, 0]], [[400, 0], [400 + 300 * Math.cos(ang), 300 * Math.sin(ang)]]) } } });
for (const [nm, ang] of [['90', Math.PI / 2], ['60', Math.PI / 3], ['135', (3 * Math.PI) / 4], ['170', (170 * Math.PI) / 180]]) for (const corner of ['miter', 'butt', 'cope']) { void nm; shape(ell(ang), base({ corner, segs: segs(['s1', 'l1'], ['s1', 'l2']) })); }
shape(ell(Math.PI / 2), base({ section: 'W12x26', corner: 'cope', segs: segs(['s1', 'l1'], ['s1', 'l2']) }));
shape(ell(Math.PI / 2), base({ section: 'C8X11.5', corner: 'butt', segs: segs(['s1', 'l1'], ['s1', 'l2']), gussets: { size: 60, t: 6 } }));
shape(ell(Math.PI / 2), base({ corner: 'miter', gap: 3, gussets: { size: 40, t: 5 }, segs: segs(['s1', 'l1'], ['s1', 'l2']) }));
shape(ell(Math.PI / 2), base({ corner: 'butt', gap: 3, gussets: { size: 6, t: 5 }, segs: segs(['s1', 'l1'], ['s1', 'l2']) }));
shape(ell(Math.PI / 3), base({ corner: 'miter', gap: 6, gussets: { size: 6, t: 5 }, segs: segs(['s1', 'l1'], ['s1', 'l2']) }));
shape(ell(Math.PI / 2), base({ corner: 'cope', gap: 2, clear: 1.5, segs: segs(['s1', 'l1'], ['s1', 'l2']) }));
shape(ell(Math.PI / 2), base({ gap: 500, segs: segs(['s1', 'l1'], ['s1', 'l2']) }));
shape(ell(Math.PI), base({ segs: segs(['s1', 'l1'], ['s1', 'l2']) }));
const ck = 's1:l1|s1:l2';
shape(ell(Math.PI / 2), base({ corner: 'miter', corners: { [ck]: { type: 'butt', through: 's1:l2', gap: 1, clear: 0.5 } }, segs: segs(['s1', 'l1'], ['s1', 'l2']) }));
shape(ell(Math.PI / 2), base({ corner: 'butt', corners: { [ck]: { type: 'cope', through: 's1:l1', gap: 1, clear: 0.5 }, 's1:l8|s1:l9': { type: 'butt' } }, segs: segs(['s1', 'l1'], ['s1', 'l2']) }));
// ---- a T, three at a node, a rectangle with caps and gussets
const tee = { sketches: { s1: { frame: 'XY', lines: L([[0, 0], [600, 0]], [[300, 0], [300, 250]]) } } };
for (const corner of ['miter', 'butt', 'cope']) shape(tee, base({ corner, segs: segs(['s1', 'l1'], ['s1', 'l2']) }));
shape(tee, base({ section: 'W12x26', corner: 'cope', corners: { 's1:l1|s1:l2': { type: 'butt', gap: 2 } }, segs: segs(['s1', 'l1'], ['s1', 'l2']) }));
shape(tee, base({ corners: { 's1:l1|s1:l2': { type: 'miter' } }, segs: segs(['s1', 'l1'], ['s1', 'l2']) }));
shape(tee, base({ corners: { 's1:l1|s1:l2': { type: 'cope', clear: 2, gap: 3 } }, segs: segs(['s1', 'l1'], ['s1', 'l2']) }));
const three = { sketches: { s1: { frame: 'XY', lines: L([[0, 0], [300, 0]], [[300, 0], [300, 300]], [[300, 0], [500, -100]]) } } };
shape(three, base({ segs: segs(['s1', 'l1'], ['s1', 'l2'], ['s1', 'l3']) }));
const rect = { sketches: { s1: { frame: 'XY', lines: L([[0, 0], [600, 0]], [[600, 0], [600, 400]], [[600, 400], [0, 400]], [[0, 400], [0, 0]]) } } };
for (const corner of ['miter', 'butt', 'cope']) shape(rect, base({ corner, caps: { t: 3 }, gussets: { size: 50, t: 5 }, segs: segs(['s1', 'l1'], ['s1', 'l2'], ['s1', 'l3'], ['s1', 'l4']) }));
shape(rect, base({ segs: segs(['s1', 'l1'], ['s1', 'l2'], ['s1', 'l3'], ['s1', 'l4']), corners: { 's1:l1|s1:l4': { type: 'butt', through: 's1:l4' }, 's1:l2|s1:l3': { type: 'cope', gap: 2 } }, gap: 1 }));
// a line a corner names is gone: its member is left out; a line not named is an error
const goneScene = clone(rect); delete goneScene.sketches.s1.lines.l3;
shape(goneScene, base({ segs: segs(['s1', 'l1'], ['s1', 'l2'], ['s1', 'l3'], ['s1', 'l4']), corners: { 's1:l2|s1:l3': { type: 'butt' }, 's1:l3|s1:l4': { type: 'miter' } } }));
shape(goneScene, base({ segs: segs(['s1', 'l1'], ['s1', 'l2'], ['s1', 'l3'], ['s1', 'l4']) }));
// ---- a 3D frame on two sketches
const frame3 = { sketches: { s1: { frame: 'XY', name: 'Front', lines: L([[0, 0], [500, 0]], [[500, 0], [500, 300]]) }, s2: { frame: 'XZ', name: 'Top', lines: L([[500, 0], [500, 400]], [[0, 0], [0, 400]]) } } };
shape(frame3, base({ section: 'HSS3X3X1/4', segs: segs(['s1', 'l1'], ['s1', 'l2'], ['s2', 'l1'], ['s2', 'l2']), rotate: 15, caps: { t: 2 } }));
// ---- face-bound ends
const faces = { sketches: { s1: { frame: 'XY', lines: L([[50, 0], [400, 20]]) } }, planes: { fa: { n: [1, 0, 0], o: [0, 0, 0] }, fb: { n: [0, 1, 0], o: [0, 100, 0] }, fc: { n: [0, 0, 1], o: [0, 0, 0] } } };
const ref = (face) => ({ kind: 'face', feature: 'x', face, entity: 'e' });
shape(faces, base({ segs: [{ sketch: 's1', line: 'l1', f0: ref('fa'), f1: ref('fb') }] }));
shape(faces, base({ segs: [{ sketch: 's1', line: 'l1', f0: ref('fa') }], caps: { t: 2 } }));
shape(faces, base({ segs: [{ sketch: 's1', line: 'l1', f0: ref('fc') }] }));
shape(faces, base({ segs: [{ sketch: 's1', line: 'l1', f0: ref('nope') }] }));
// ---- plates
const pf = { t: 6, over: 10, where: 'free', holes: null };
shape(rect, base({ segs: segs(['s1', 'l1'], ['s1', 'l2']), plates: pf, caps: { t: 2 } }));
shape(tee, base({ segs: segs(['s1', 'l1'], ['s1', 'l2']), plates: { ...pf, where: 'all', holes: { rows: 2, cols: 2, d: 8, edge: 12 } }, caps: { t: 2 } }));
shape(tee, base({ segs: segs(['s1', 'l1'], ['s1', 'l2']), plates: { ...pf, where: 'tees' } }));
shape(tee, base({ segs: segs(['s1', 'l1'], ['s1', 'l2']), plates: { t: 5, over: { w: 80, h: 90 }, where: 'picked', ends: [{ seg: 0, end: 1 }, { seg: 1, end: 1 }, { seg: 1, end: 0 }], holes: { rows: 1, cols: 3, d: 6, edge: 10 } } }));
shape(tee, base({ section: 'W8X18', segs: segs(['s1', 'l1'], ['s1', 'l2']), plates: { ...pf, where: 'all' }, corners: { 's1:l1|s1:l2': { type: 'butt', gap: 2 } } }));
shape(tee, base({ segs: segs(['s1', 'l1'], ['s1', 'l2']), plates: { ...pf, holes: { rows: 5, cols: 5, d: 20, edge: 5 } } }));
shape(ell(Math.PI / 3), base({ segs: segs(['s1', 'l1'], ['s1', 'l2']), plates: { ...pf, where: 'all' } }));
shape(rect, base({ section: 'SL30X30', segs: segs(['s1', 'l1']), plates: pf }));
// ---- slotted profile
const slot = (extra) => base({ section: 'SL30X30', corner: 'butt', segs: segs(['s1', 'l1'], ['s1', 'l2'], ['s1', 'l3'], ['s1', 'l4']), ...extra });
for (const all of ['none', 'bracket', 'endfastener', 'hidden']) shape(rect, slot({ conn: { all, over: {}, show: true } }));
shape(rect, slot({ conn: { all: 'bracket', over: { '0,0,0/1': 'hidden', '600,0,0': 'endfastener' }, show: false } }));
shape(rect, slot({ corner: 'miter', conn: { all: 'bracket', over: {}, show: true } }));
shape(rect, slot({ section: 'SL20X40', conn: { all: 'endfastener', over: {}, show: false }, runs: { '0,0,0': 3 } }));
shape(rect, slot({ section: 'SL45X90', solid: true, conn: { all: 'hidden', over: { 'x': 'none' }, show: false } }));
shape(rect, slot({ conn: { all: 'bracket', over: {}, show: true }, panels: [{ members: [{ sketch: 's1', line: 'l1' }, { sketch: 's1', line: 'l2' }, { sketch: 's1', line: 'l3' }, { sketch: 's1', line: 'l4' }], t: 3, depth: 8, gap: 1 }] }));
shape(rect, slot({ panels: [{ members: [{ sketch: 's1', line: 'l1' }, { sketch: 's1', line: 'l2' }, { sketch: 's1', line: 'l3' }, { sketch: 's1', line: 'l4' }], t: 12, depth: 20, gap: 1 }, { members: [{ sketch: 's1', line: 'l1' }, { sketch: 's1', line: 'l1' }, { sketch: 's1', line: 'l3' }, { sketch: 's1', line: 'l4' }], t: 3 }, { members: [{ sketch: 's1', line: 'zz' }, { sketch: 's1', line: 'l2' }, { sketch: 's1', line: 'l3' }, { sketch: 's1', line: 'l4' }], t: 3 }] }));
shape(tee, slot({ segs: segs(['s1', 'l1'], ['s1', 'l2']), conn: { all: 'endfastener', over: {}, show: false } }));
shape(three, slot({ segs: segs(['s1', 'l1'], ['s1', 'l2'], ['s1', 'l3']), conn: { all: 'bracket', over: {}, show: false } }));
shape(rect, slot({ corner: 'cope', section: 'SL30X60' }));
const bays = { sketches: { s1: { frame: 'XY', lines: L([[0, 0], [300, 0]], [[300, 0], [300, 300]], [[300, 300], [0, 300]], [[0, 300], [0, 0]], [[300, 0], [600, 0]], [[600, 0], [600, 300]], [[600, 300], [300, 300]]) } } };
shape(bays, slot({ segs: segs(['s1', 'l1'], ['s1', 'l2'], ['s1', 'l3'], ['s1', 'l4'], ['s1', 'l5'], ['s1', 'l6'], ['s1', 'l7']), panels: [{ members: [{ sketch: 's1', line: 'l1' }, { sketch: 's1', line: 'l2' }, { sketch: 's1', line: 'l3' }, { sketch: 's1', line: 'l4' }], t: 4 }] }));
// ---- joint plates
const jpAll = (o = {}) => ({ t: 8, reach: 100, margin: 10, radius: 0, side: 'mid', all: true, over: {}, ...o });
shape(three, base({ segs: segs(['s1', 'l1'], ['s1', 'l2'], ['s1', 'l3']), jointPlates: jpAll() }));
for (const side of ['plus', 'minus']) shape(three, base({ segs: segs(['s1', 'l1'], ['s1', 'l2'], ['s1', 'l3']), jointPlates: jpAll({ side, radius: 5 }) }));
shape(three, base({ segs: segs(['s1', 'l1'], ['s1', 'l2'], ['s1', 'l3']), jointPlates: jpAll({ radius: 500 }) }));
shape(tee, base({ segs: segs(['s1', 'l1'], ['s1', 'l2']), jointPlates: jpAll({ radius: 3, t: 5, reach: 80 }) }));
shape(tee, base({ segs: segs(['s1', 'l1'], ['s1', 'l2']), jointPlates: jpAll({ all: false, over: { '300,0,0': { on: true, t: 4, reach: 60, margin: 5 } } }) }));
shape(tee, base({ segs: segs(['s1', 'l1'], ['s1', 'l2']), jointPlates: jpAll({ over: { '300,0,0': { on: false } } }) }));
shape(rect, base({ segs: segs(['s1', 'l1'], ['s1', 'l2'], ['s1', 'l3'], ['s1', 'l4']), jointPlates: jpAll() }));
const star = { sketches: { s1: { frame: 'XY', lines: L([[0, 0], [300, 0]], [[0, 0], [-150, 260]], [[0, 0], [-150, -260]]) }, s2: { frame: 'XZ', lines: L([[0, 0], [0, 300]]) } } };
shape(star, base({ section: 'W8X18', segs: segs(['s1', 'l1'], ['s1', 'l2'], ['s1', 'l3']), jointPlates: jpAll({ radius: 8 }) }));
shape(star, base({ segs: segs(['s1', 'l1'], ['s1', 'l2'], ['s1', 'l3'], ['s2', 'l1']), jointPlates: jpAll() }));
shape(star, base({ segs: segs(['s1', 'l1'], ['s2', 'l1']), jointPlates: jpAll({ reach: 1 }) }));
const near = { sketches: { s1: { frame: 'XY', lines: L([[0, 0], [100, 0]], [[0, 0], [0, 100]], [[0, 0], [-100, 0]], [[60, 0], [60, 120]], [[60, 0], [100, -90]], [[60, 0], [130, 20]]) } } };
shape(near, base({ segs: segs(['s1', 'l1'], ['s1', 'l2'], ['s1', 'l3'], ['s1', 'l4'], ['s1', 'l5'], ['s1', 'l6']), jointPlates: jpAll({ reach: 90, margin: 30, radius: 2 }) }));
// ---- errors
shape(one, base({ segs: [] }));
shape(one, base({ section: 'NOPE', segs: segs(['s1', 'l1']) }));
shape(one, base({ segs: segs(['s9', 'l1']) }));
shape(one, base({ segs: segs(['s1', 'l9']) }));
shape({ sketches: { s1: { frame: 'XY', lines: L([[5, 5], [5, 5]]) } } }, base({ segs: segs(['s1', 'l1']) }));
shape({ sketches: { s1: { frame: 'XY', lines: {}, other: ['c1'] } } }, base({ segs: segs(['s1', 'c1']) }));
// ---- cut lists
const cutOf = (scene, f) => { const res = run(scene, clone(f)); return res.r.info; };
const infos = [];
for (const [nm, scene, f] of [
  ['rect', rect, base({ corner: 'butt', caps: { t: 3 }, gussets: { size: 50, t: 5 }, segs: segs(['s1', 'l1'], ['s1', 'l2'], ['s1', 'l3'], ['s1', 'l4']) })],
  ['rectMiter', rect, base({ segs: segs(['s1', 'l1'], ['s1', 'l2'], ['s1', 'l3'], ['s1', 'l4']), caps: { t: 3 } })],
  ['tee', tee, base({ segs: segs(['s1', 'l1'], ['s1', 'l2']), plates: { t: 5, over: 8, where: 'all', holes: { rows: 2, cols: 2, d: 9, edge: 10 } }, caps: { t: 2 } })],
  ['slot', rect, slot({ conn: { all: 'endfastener', over: {}, show: false }, panels: [{ members: [{ sketch: 's1', line: 'l1' }, { sketch: 's1', line: 'l2' }, { sketch: 's1', line: 'l3' }, { sketch: 's1', line: 'l4' }], t: 3 }] })],
  ['slotBracket', rect, slot({ conn: { all: 'bracket', over: {}, show: false } })],
  ['joint', three, base({ segs: segs(['s1', 'l1'], ['s1', 'l2'], ['s1', 'l3']), jointPlates: jpAll({ radius: 3 }) })],
  ['jointRect', rect, base({ segs: segs(['s1', 'l1'], ['s1', 'l2'], ['s1', 'l3'], ['s1', 'l4']), jointPlates: jpAll(), caps: { t: 1 } })],
]) infos.push([nm, J(cutOf(scene, f))]);
const drives = [
  { kind: 'drive', what: 'pulley', size: { od: 40, bore: 8 }, qty: 2, items: ['P1', 'P2'] },
  { kind: 'drive', what: 'belt', size: { teeth: 90, pitch: 2, length: 180, width: 6 }, qty: 1, items: ['P1'] },
  { kind: 'drive', what: 'gear', size: { module: 1, teeth: 20, width: 5 }, qty: 1, items: ['G1'] },
];
const labels = { head: ['No.', 'Qty', 'Item', 'Section', 'Size', 'Ends', 'Members'], member: 'Member', cap: 'Cap', gusset: 'Gusset', joint: 'Joint plate', plate: 'End plate', area: 'area', square: 'square', angle: 'angle', fit: 'fit', tapped1: 'tapped 1', tapped2: 'tapped 2', cross: 'cross holes', panel: 'Panel', hardware: 'Hardware', drive_pulley: 'Pulley', drive_belt: 'Belt', drive_gear: 'Gear', hw_bracket: 'Bracket', hw_screw: 'Screw', hw_slotnut: 'Slot nut', hw_tap: 'Tap', hw_hidden: 'Hidden connector', hw_setscrew: 'Set screw', driveSize: (r) => `${JSON.stringify(r.size)}` };
for (const [nm, info] of infos) K('cutList', { nm, info, drives: nm === 'slot' ? drives : [] }, () => { const rows = W.cutList(clone(info), nm === 'slot' ? clone(drives) : []); return { rows, csv: W.cutListCsv(rows, labels), slotRows: SF.slotRows(clone(info)) }; });
K('cutListNull', {}, () => [W.cutList(null), W.cutList(undefined), SF.slotRows(null), SF.slotRows(undefined)]);
// hostile cut lists: odd angles, NaN, tapped work, formula cells
const odd = { section: 'HSS2x2x1/4', display: '=SUM(A1)', members: [{ i: 0, length: 100, angles: [45, 0], ends: ['angle', 'square'], work: { tapped: [true, true], cross: [10, 20.5] } }, { i: 1, length: 100, angles: [0, 45], ends: ['square', 'angle'], work: { tapped: [true, true], cross: [10, 20.5] } }, { i: 2, length: 100, angles: [0, 0], ends: ['fit', 'fit'] }, { i: 3, length: 0.05, angles: [22.5, 22.5], ends: ['angle', 'fit'], work: { tapped: [false, true], cross: [] } }], caps: [{ member: 0, end: 0, t: 2, w: 50.55, h: 50.45 }], gussets: [{ size: 40, t: 5, angle: 90 }, { size: 40, t: 5, angle: 90.04 }], plates: { items: [{ member: 2, end: 1, kind: 'free', w: 60, h: 60, t: 6, holes: null }, { member: 3, end: 0, kind: 'tee', w: 60, h: 60, t: 6, holes: { rows: 2, cols: 2, d: 9 } }] }, jointPlates: { items: [{ key: 'a', members: [0, 1, 2], t: 8, radius: 0, w: 120.123, h: 90, area: 9999.5, shape: { area: 9999.5, corners: [10, 20, 30] } }, { key: 'b', members: [1, 2, 3], t: 8, radius: 0, w: 120.123, h: 90, area: 9999.5, shape: { area: 9999.5, corners: [10, 20, 30.04] } }, { key: 'c', members: [3], t: 7, radius: 0, w: 1, h: 1, area: 1, shape: { area: 1, corners: [1] } }] }, panels: [{ w: 100, h: 50, t: 3, n: 1 }, { w: 100, h: 50, t: 3, n: 2 }], hardware: [{ kind: 'screw', size: 'M6', qty: 4 }, { kind: 'bracket', size: '30', qty: 1 }] };
K('cutListOdd', { info: odd }, () => { const rows = W.cutList(clone(odd), []); return { rows, csv: W.cutListCsv(rows, labels), slotRows: SF.slotRows(clone(odd)) }; });
K('cutListOddNoLabels', { info: odd }, () => { const rows = W.cutList(clone(odd), clone(drives)); return W.cutListCsv(rows, { head: ['a', 'b,c', 'd"e', '=x', '@y', '+z', '-w'], driveSize: () => 'x' }); });
// ---- find bays, drive rows
const mems = (arr) => arr.map(([i, a, b]) => ({ i, a, b }));
const sq = mems([[0, [0, 0, 0], [300, 0, 0]], [1, [300, 0, 0], [300, 300, 0]], [2, [300, 300, 0], [0, 300, 0]], [3, [0, 300, 0], [0, 0, 0]], [4, [300, 0, 0], [600, 0, 0]], [5, [600, 0, 0], [600, 300, 0]], [6, [600, 300, 0], [300, 300, 0]]]);
const segsB = sq.map((m) => ({ sketch: 's1', line: 'l' + (m.i + 1) }));
K('findBays', {}, () => [SF.findBays(sq, segsB), SF.findBays(sq.slice(0, 3), segsB), SF.findBays(sq, segsB, 5), SF.findBays(sq.map((m, k) => (k === 2 ? { ...m, b: [0, 300, 5], a: [300, 300, 5] } : m)), segsB), SF.findBays(null, segsB)]);
K('nodeKey', {}, () => [[0, 0, 0], [1.00049, -0.0004, 12.3456], [NaN, 1e21, -1e-7], [123456.7891, 0.5, -0], [1 / 3, 2 / 3, 1e-4]].map((p) => SF.nodeKey(p)));
const part = { features: [
  { id: 'p1', name: 'Pulley A', type: 'hardware', kind: 'pulley', plane: { kind: 'face', feature: 'w1', entity: 'a:b:+u' }, groove: 'teeth', beltTeeth: 20, beltPitch: 2, centre: 'bore', bore: 8, od: 40, width: 10, toothFit: 0.1, drive: true, mateTeeth: 30, centreDist: 60, beltForm: 'teeth', driveFit: 'typed' },
  { id: 'p2', name: 'Pulley B', type: 'hardware', kind: 'pulley', plane: { kind: 'face', feature: 'w1', entity: 'x:y:-v' }, groove: 'v', od: 40, centre: 'bearing', seatD: 22, width: 10 },
  { id: 'p3', name: 'Pulley A', type: 'hardware', kind: 'pulley', plane: { kind: 'face', feature: 'w1', entity: 'a:b:+u' }, groove: 'teeth', beltTeeth: 20, beltPitch: 2, centre: 'bore', bore: 8, width: 10, toothFit: 0.1, drive: false, mateTeeth: 0 },
  { id: 'g1', name: 'Gear', type: 'gear', kind: 'spur', module: 1, teeth: 20, width: 5, pair: true, mate: 30, plane: { kind: 'face', feature: 'w1', entity: 'a:b:+u' } },
  { id: 'g2', name: 'Worm', type: 'gear', kind: 'worm', module: 1.5, starts: 2, width: 8, plane: { kind: 'face', feature: 'w1', entity: 'q:r:+u' } },
  { id: 'g3', name: 'Face', type: 'gear', kind: 'face', module: 1, teeth: 12, width: 8, pair: true, mate: 5, plane: { kind: 'face', feature: 'w1', entity: 'q:r:+u' } },
  { id: 'g4', name: 'Sup', type: 'gear', kind: 'spur', module: 1, teeth: 12, width: 8, suppressed: true, plane: { kind: 'face', feature: 'w1', entity: 'q:r:+u' } },
  { id: 'g5', name: 'Other', type: 'gear', kind: 'spur', module: 1, teeth: 12, width: 8, plane: { kind: 'face', feature: 'zz', entity: 'q:r:+u' } },
  { id: 'e1', name: 'Ext', type: 'extrude' },
] };
const PL = await import(url('pulley.js'));
const factsOf = {}, mateOf = {};
for (const f of part.features) if (f.type === 'hardware') { const d = PL.driveFacts(f); factsOf[f.id] = d; mateOf[f.id] = PL.matePulley(f); }
for (const [nm, faceNames, builtNot] of [['all', null, []], ['faces', ['a:b:+u'], []], ['faces2', ['q:r:+u', 'x:y:-v'], []], ['notBuilt', null, ['g1', 'p3']]]) K('driveRows', { nm, faceNames, builtNot, part, facts: factsOf, mates: mateOf }, () => SF.driveRows(part, 'w1', (f) => !builtNot.includes(f.id), faceNames));
K('driveStep', {}, () => part.features.map((f) => SF.driveStep(f, 'w1')));
// ---- joint-plate pure pieces
K('samePlate', {}, () => { const a = { t: 8, radius: 0, shape: { area: 1000, corners: [1, 2, 3] } }; const b = (o) => ({ ...a, ...o, shape: { ...a.shape, ...(o.shape || {}) } }); return [JP.samePlate(a, a), JP.samePlate(a, b({ t: 8.01 })), JP.samePlate(a, b({ radius: 1 })), JP.samePlate(a, b({ shape: { area: 1000.9 } })), JP.samePlate(a, b({ shape: { area: 1002 } })), JP.samePlate(a, b({ shape: { corners: [1, 2, 3.04] } })), JP.samePlate(a, b({ shape: { corners: [1, 2, 3.06] } })), JP.samePlate(a, b({ shape: { corners: [1, 2] } }))]; });
K('jointSettings', {}, () => { const jp = { t: 8, reach: 100, margin: 10, all: false, over: { k1: { on: true, t: 4 }, k2: { on: false }, k3: { reach: 5, margin: 0 }, k4: null } }; return ['k1', 'k2', 'k3', 'k4', 'zz'].map((k) => JP.jointSettings(jp, k)).concat([JP.jointSettings({ ...jp, all: true }, 'zz'), JP.jointSettings({ t: 1, reach: 2, margin: 3 }, 'q')]); });
K('armPlane', {}, () => { const A = (...d) => d.map((dir) => ({ dir, length: 10 })); const ur = (v) => { const l = Math.hypot(...v); return v.map((x) => x / l); }; return [JP.armPlane(A([1, 0, 0], [0, 1, 0], [-1, 0, 0])), JP.armPlane(A([1, 0, 0], [-1, 0, 0])), JP.armPlane(A([1, 0, 0], [0, 1, 0], [0, 0, 1])), JP.armPlane(A([1, 0, 0], [0, -1, 0])), JP.armPlane(A([0, 0, 1], [0, 1, 0])), JP.armPlane(A([1, 0, 0], ur([0, 1, 0.00005]))), JP.armPlane(A([1, 0, 0], ur([0, 1, 0.0005]))), JP.armPlane(A([1, 1, 0], [1, 0, 0].map((x) => x)))]; });
K('outlinePolygons', {}, () => { const at = (deg, lo, hi, r) => ({ d: [Math.cos((deg * Math.PI) / 180), Math.sin((deg * Math.PI) / 180)], lo, hi, r }); return [[at(0, -10, 10, 50), at(90, -10, 10, 50), at(180, -10, 10, 50)], [at(0, -10, 10, 50), at(120, -10, 10, 50), at(240, -10, 10, 50)], [at(0, -5, 15, 80), at(30, -5, 15, 80)], [at(0, -10, 10, 50), at(170, -10, 10, 50)], [at(10, -10, 10, 5), at(200, -3, 3, 90)]].map((arms) => JP.outlinePolygons(arms)); });
K('smallestRect', {}, () => [[[0, 0], [10, 0], [10, 5], [0, 5]], [[0, 0], [10, 0], [5, 8]], [[0, 0], [4, 0]], [[0, 0]], [], [[0, 0], [10, 10], [20, 0], [10, -10]], [[0, 0], [3, 1], [6, 4], [2, 6]]].map((l) => JP.smallestRect(l)));
process.stdout.write(JSON.stringify({ cases }));
