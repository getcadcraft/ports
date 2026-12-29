// node resize_oracle.mjs > resize_oracle.json   (env JSAPP = the ModelCraft 0.17.0 app folder; default ./app)
// The module does not export linearSame, unscaled, workedOut, boxThrough, sideKey, carryPaint, samePaint: a copy of it with one
// added export line is made in a temporary folder whose other entries are symlinks to the app's files.
import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import { pathToFileURL } from 'node:url';
const app = path.resolve(process.env.JSAPP || './app');
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'resize-'));
for (const e of fs.readdirSync(app)) if (e !== 'shapes-shelf-resize.js') fs.symlinkSync(path.join(app, e), path.join(tmp, e));
fs.writeFileSync(path.join(tmp, 'shapes-shelf-resize.js'), fs.readFileSync(path.join(app, 'shapes-shelf-resize.js'), 'utf8') + '\nexport { linearSame, unscaled, workedOut, boxThrough, sideKey, carryPaint, samePaint };\n');
const R = await import(pathToFileURL(path.join(tmp, 'shapes-shelf-resize.js')).href);
const { Mesh } = await import(pathToFileURL(path.join(app, 'mesh.js')).href);
const W = await import(pathToFileURL(path.join(app, 'shapes-shelf-words.js')).href);
const out = {};
const num = (x) => (Number.isFinite(x) ? x : String(x));
const deepNum = (v) => (typeof v === 'number' ? num(v) : Array.isArray(v) ? v.map(deepNum) : v && typeof v === 'object' ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, deepNum(x)])) : v);
// linearSame
const I = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
const rot = [0, 1, 0, 0, -1, 0, 0, 0, 0, 0, 1, 0, 5, 6, 7, 1];
const near = I.map((v, i) => (i === 5 ? v + 5e-10 : v)), far = I.map((v, i) => (i === 5 ? v + 2e-9 : v)), big = I.map((v, i) => (i === 0 ? 1000 : v));
const big2 = big.map((v, i) => (i === 0 ? 1000 + 5e-7 : v)), big3 = big.map((v, i) => (i === 0 ? 1000 + 5e-5 : v)), trans = I.map((v, i) => (i === 12 ? 99 : v)), nanm = I.map((v, i) => (i === 1 ? NaN : v));
const pairs = { id_id: [I, I], id_rot: [I, rot], near: [I, near], far: [I, far], big: [big, big2], big3: [big, big3], trans: [I, trans], nan: [I, nanm], nan2: [nanm, nanm] };
out.linearSame = Object.fromEntries(Object.entries(pairs).map(([k, [a, b]]) => [k, R.linearSame(a, b)]));
// unscaled
const ms = { id: I, scaled: [2, 0, 0, 0, 0, 3, 0, 0, 0, 0, 0.5, 0, 1, 2, 3, 1], zero: [0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1], rot: [0, 2, 0, 0, -2, 0, 0, 0, 0, 0, 1, 0, 5, 6, 7, 1], skew: [1, 1, 0, 0, 3, 4, 0, 0, 0, 0, 1e-3, 0, 0, 0, 0, 1], nan: nanm };
out.unscaled = Object.fromEntries(Object.entries(ms).map(([k, m]) => { const r = R.unscaled(m); return [k, deepNum({ m: r.m, len: r.len })]; }));
// boxThrough
const box = { min: [-1, -2, 0], max: [3, 2, 5] };
const mats = { id: I, rot, scaled: ms.scaled, neg: [-1, 0, 0, 0, 0, -2, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1], persp: [1, 0, 0, 0.1, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1] };
out.boxThrough = Object.fromEntries(Object.entries(mats).map(([k, m]) => [k, deepNum(R.boxThrough(m, box))]));
// workedOut
const defs = { plain: {}, dyn: { dyn: { src: 'x' } }, mods: { mods: { src: 'd1', ops: [] } }, cuts: { cuts: [{}] }, nocuts: { cuts: [] }, drawing: { drawing: {} }, made: { made: { a: 1 } }, stands: { stands: {} }, meshmods: { mods: [] }, meshmods2: { mods: [1] } };
out.workedOut = Object.fromEntries(Object.entries(defs).map(([k, d]) => [k, R.workedOut(d)]));
// words
const t = (k, o) => k + (o ? JSON.stringify(o) : '');
out.line = [R.wholeLine({ nx: 2, ny: 4, plates: 3 }, t), R.wholeLine({ nx: 1, ny: 16 }, t), R.wholeLine({ nx: 2.5, ny: 4, plates: 0 }, t)];
const made = { made: { nx: 2, ny: 4, plates: 3 } }, pieces = { made: { nx: 3, ny: 5 } };
const sayCases = { single_made: [made], single_plain: [{ plain: true }], two: [made, pieces], pieces_last: [made, pieces], group: [{ ...made, group: true }, { ...made, group: true }, { plain: true }], mixed: [{ ...made, group: true }, { left: 3, why: 'copies' }, { left: 2, why: 'worked' }, { plain: true }], leftonly: [{ left: 4, why: 'worked' }], left0: [{ left: 0, why: 'copies' }, made], groupplain: [{ plain: true, group: true }] };
out.say = {};
for (const [k, r] of Object.entries(sayCases)) { try { out.say[k] = R.wholeSay(r, t); } catch (e) { out.say[k] = { threw: 1 }; } }
try { R.wholeSay([], t); out.say.empty = 'no throw'; } catch (e) { out.say.empty = { threw: 1 }; }
out.shword = W.shWord('sh.stud.made-pieces', { across: 2, along: 4 });
// paint: a box mesh with painted sides, carried to a box of other counts
const box3 = (m, x0, y0, z0, x1, y1, z1, mats) => {
  const v = [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]].map((p) => m.addVertex(...p));
  const fs_ = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]];
  return fs_.map((f, i) => m.addFace(f.map((j) => v[j]), mats[i]));
};
const mk = (spec, paints) => { const m = new Mesh(); for (const p of paints) m.paintIndex(p); box3(m, ...spec.box, spec.mats); return m; };
const describe = (m) => { const o = []; for (let f = 0; f < m.nf; f++) o.push(m.faceDead(f) ? 'dead' : m.facePaint(f)); return o; };
const paintsA = ['#ff0000', '#00ff00', '#0000ff'];
const cases = {
  carry_all: { from: { box: [0, 0, 0, 1, 2, 3], mats: [0, 1, 2, 0, 1, 2] }, to: { box: [0, 0, 0, 2, 4, 6], mats: [-1, -1, -1, -1, -1, -1] } },
  carry_none: { from: { box: [0, 0, 0, 1, 2, 3], mats: [-1, -1, -1, -1, -1, -1] }, to: { box: [0, 0, 0, 2, 4, 6], mats: [-1, -1, -1, -1, -1, -1] } },
  carry_some: { from: { box: [0, 0, 0, 1, 2, 3], mats: [0, -1, -1, 1, -1, 2] }, to: { box: [-1, -1, 0, 3, 3, 1], mats: [-1, -1, -1, -1, -1, -1] } },
};
out.paint = {};
for (const [k, c] of Object.entries(cases)) {
  const from = mk(c.from, paintsA), to = mk(c.to, []);
  R.carryPaint(from, to);
  const to2 = mk(c.to, []); R.samePaint(from, to2);
  out.paint[k] = { carry: describe(to), same: describe(to2), paints: to.paints.slice(), key: [0, 1, 2, 3, 4, 5].map((f) => { const s = R.sideKey(from, f, from.bounds(), [0, 0, 0]); return [s.key, num(s.area)]; }) };
}
// a different face count: samePaint falls back to carryPaint
{ const from = mk(cases.carry_all.from, paintsA), to = new Mesh(); box3(to, 0, 0, 0, 2, 4, 6, [-1, -1, -1, -1, -1, -1]); to.addVertex(9, 9, 9); const v = [0, 1, 2].map((i) => to.addVertex(i * 10, 0, 50)); to.addFace(v, -1); R.samePaint(from, to); out.paint.same_fallback = describe(to); }
// a round (non axis) face
{ const m = new Mesh(); const a = m.addVertex(0, 0, 0), b = m.addVertex(1, 1, 0), c = m.addVertex(0, 1, 1); m.paintIndex('#123456'); m.addFace([a, b, c], 0); const s = R.sideKey(m, 0, m.bounds(), [0, 0, 0]); out.paint.round = [s.key, num(s.area)]; }
fs.rmSync(tmp, { recursive: true, force: true });
console.log(JSON.stringify(out));
