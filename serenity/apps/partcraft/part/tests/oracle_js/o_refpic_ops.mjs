// node o_refpic_ops.mjs > ../data/refpic_ops_oracle.json   (APP = a 0.17.0 app folder holding refpic.js; default ./app)
// refpic.js: newPic, heightOf, picToWorld, worldToPic, corners, moveBy, turnBy, flip, setOpacity, setWidth, the tone functions,
// adjustPixels, scaleBy2, homography, applyH, rectify (a synthetic photo, several quads, hostile ones) and cleanPics (with tone).
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const A = (process.env.APP || './app').replace(/\/?$/, '/');
const R = await import(pathToFileURL(path.resolve(A + 'refpic.js')).href);
const plain = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? null : typeof x === 'number' && !Number.isFinite(x) ? String(x) : ArrayBuffer.isView(x) ? Array.from(x) : x)));
const run = (f) => { try { return { r: plain(f()) }; } catch (e) { return { err: e.code || String(e && e.name), vars: plain(e.vars || {}) }; } };
const out = {};
const wall = R.planeFrame([1, 2, 3], [0, 1, 0]), floor = R.planeFrame([0, 0, 1], [0, 0, 1]), slant = R.planeFrame([0, 0, 0], [1, 1, 1]);
out.frames = plain([wall, floor, slant]);
const mk = (plane, o = {}) => R.newPic({ id: 'p1', name: 'pic', data: 'data:image/png;base64,AAAA', iw: 400, ih: 300, plane, width: 2, center: [0.5, -0.25], ...o });
const pics = [mk(wall), mk(floor), mk(slant)];
out.newPic = [run(() => mk(wall)), run(() => R.newPic({ id: 'a', data: 'x', iw: 0, ih: 5, plane: wall })), run(() => R.newPic({ id: 'a', data: 'x', iw: 5.5, ih: 5, plane: wall })), run(() => R.newPic({ id: 'a', data: 'x', iw: 9000, ih: 5, plane: wall })), run(() => R.newPic({ id: 'a', data: 'x', iw: 8192, ih: 1, plane: wall })), run(() => R.newPic({ id: 'b', data: 'x', iw: 2, ih: 3, plane: floor }))];
const variants = [{}, { flipH: true }, { flipV: true }, { flipH: true, flipV: true }, { angle: 30 }, { angle: -135, flipH: true }, { angle: 370 }];
const pts = [[0, 0], [400, 0], [400, 300], [0, 300], [200, 150], [-50, 700], [12.5, 99.25]];
out.map = []; out.back = [];
for (const base of pics) for (const v of variants) {
  const p = { ...base, ...v };
  const w = pts.map(([x, y]) => R.picToWorld(p, x, y));
  out.map.push({ v, h: R.heightOf(p), w, c: R.corners(p) });
  out.back.push(w.map((q) => R.worldToPic(p, q)));
}
out.world = pics.map((p) => [[3, 4, 5], [0, 0, 0], [-1, 2, 0.5]].map((q) => R.worldToPic(p, q)));
out.move = pics.map((p) => plain(R.moveBy(p, [0, 0, 0], [1, 2, 3])));
out.turn = [0, 90, 180, 181, -181, 360, 725, -0.5, NaN, Infinity].map((d) => run(() => R.turnBy({ ...pics[0], angle: 10 }, d)));
out.flip = [plain(R.flip(pics[0], 'h')), plain(R.flip(pics[0], 'v')), plain(R.flip(pics[0], 'x')), plain(R.flip(R.flip(pics[0], 'v'), 'v'))];
out.opacity = [0.5, 0, 2, NaN, -1, 1, 0.05].map((x) => R.setOpacity(pics[0], x).opacity);
out.width = [2, 0, -1, NaN, Infinity, 1e-9].map((w) => run(() => R.setWidth(pics[0], w)));
const toneSteps = [['b', 10], ['c', 20], ['b', 0], ['c', 250], ['b', -300], ['b', 12.5], ['c', NaN], ['b', Infinity], ['c', -100], ['b', -0.4], ['r', 0]];
let t = pics[0]; out.tone = [];
for (const [k, x] of toneSteps) { t = k === 'b' ? R.setBrightness(t, x) : k === 'c' ? R.setContrast(t, x) : R.resetTone(t); out.tone.push({ p: plain(t), adjust: plain(R.adjust(t)), key: R.adjustKey(t), keys: Object.keys(t) }); }
out.adjust = [[0, 0], [10, 0], [0, 50], [0, -50], [30, 100], [-100, -100], [100, 100]].map(([b, c]) => { const p = { ...pics[0], brightness: b, contrast: c }; return { a: plain(R.adjust(p)), key: R.adjustKey(p) }; });
out.adjustNull = [plain(R.adjust(null)), plain(R.adjust({})), R.adjustKey({})];
const px = Uint8ClampedArray.from({ length: 64 }, (_, i) => (i * 37 + 11) & 255);
out.pixels = [[0, 0], [10, 0], [0, 50], [0, -50], [30, 100], [-100, -100]].map(([b, c]) => { const d = Uint8ClampedArray.from(px); R.adjustPixels(d, { ...pics[0], brightness: b, contrast: c }); return Array.from(d); });
const odd = Uint8ClampedArray.from({ length: 10 }, (_, i) => i * 25); R.adjustPixels(odd, { ...pics[0], brightness: 40, contrast: 30 }); out.pixelsOdd = Array.from(odd);
out.scale = [[[0, 0, 0], [1, 0, 0], 2], [[0, 0, 0], [3, 4, 0], 10], [[1, 2, 3], [1, 2, 3], 1], [[0, 0, 0], [1, 0, 0], 0], [[0, 0, 0], [1, 0, 0], NaN], [[5, 5, 5], [1, 1, 1], 0.5]].map(([a, b, r]) => pics.map((p) => run(() => R.scaleBy2(p, a, b, r))));
const sq = [[0, 0], [1, 0], [1, 1], [0, 1]];
out.homo = [[sq, [[0, 0], [2, 0], [2, 3], [0, 3]]], [sq, [[10, 10], [90, 20], [80, 70], [15, 60]]], [sq, sq], [sq, [[0, 0], [1, 1], [2, 2], [3, 3]]], [[[0, 0], [0, 0], [1, 1], [2, 2]], sq], [sq, [[5, 5], [5, 5], [5, 5], [5, 5]]]].map(([f, g]) => run(() => R.homography(f, g)));
out.applyH = [[[1, 0, 0, 0, 1, 0, 0, 0, 1], 3, 4], [[2, 0, 1, 0, 3, 2, 0.01, 0.02, 1], 10, 20], [[1, 0, 0, 0, 1, 0, 0, 0, 0], 1, 1]].map(([h, x, y]) => plain(R.applyH(h, x, y)));
const SW = 24, SH = 18, photo = new Uint8ClampedArray(SW * SH * 4);
for (let y = 0; y < SH; y++) for (let x = 0; x < SW; x++) { const o = (y * SW + x) * 4; photo[o] = x * 10; photo[o + 1] = y * 14; photo[o + 2] = (x * y) & 255; photo[o + 3] = x + y > 5 ? 255 : 120; }
const img = { w: SW, h: SH, data: photo };
const sum = (a) => { let s = 0, h = 2166136261; for (const v of a) { s += v; h = Math.imul(h ^ v, 16777619) >>> 0; } return { n: a.length, sum: s, fnv: h, first: Array.from(a.slice(0, 16)), last: Array.from(a.slice(-8)) }; };
const quads = [
  [[0, 0], [24, 0], [24, 18], [0, 18]], [[2, 1], [20, 3], [22, 16], [3, 15]], [[22, 16], [20, 3], [2, 1], [3, 15]], [[-5, -5], [30, -2], [28, 25], [-3, 22]],
  [[5, 5], [5, 5], [20, 5], [20, 15]], [[0, 0], [10, 10], [0, 10], [10, 0]], [[0, 0], [1, 0], [1, 1], [0, 1]], [[3, 3], [4, 3], [4, 4], [3, 4.5]], [[0, 0], [24, 0], [24, 18]], [[0, 0], [24, 0], [24, 18], [NaN, 18]],
  [[0, 0], [24, 0], [48, 0], [24, 18]], [[1, 1], [23, 2], [20, 17], [4, 16]],
];
out.rectify = [];
for (const [i, q] of quads.entries()) for (const [rw, rh, mp] of [[4, 3, 32], [2, 6, 40], [1, 1, 16]]) out.rectify.push(run(() => { const r = R.rectify(img, q, rw, rh, { maxPx: mp }); return { w: r.w, h: r.h, width: r.width, height: r.height, d: sum(r.data) }; }));
out.rectifyBad = [run(() => R.rectify(img, quads[0], 0, 3)), run(() => R.rectify(img, quads[0], 3, -1)), run(() => R.rectify(img, quads[0], NaN, 3)), run(() => R.rectify(img, 'q', 3, 3)), run(() => R.rectify(img, quads[1], 5, 5, {}).w)];
const tiny = { w: 2, h: 2, data: Uint8ClampedArray.from([255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 128]) };
out.rectifyTiny = run(() => { const r = R.rectify(tiny, [[0, 0], [2, 0], [2, 2], [0, 2]], 8, 8, { maxPx: 24 }); return sum(r.data); });
out.rectifyShort = run(() => { const r = R.rectify({ w: 24, h: 18, data: new Uint8ClampedArray(100) }, quads[0], 4, 3, { maxPx: 16 }); return sum(r.data); });
const DURL = 'data:image/png;base64,iVBORw0KGgo=';
const good = { id: 'ok-1', name: 'n', data: DURL, iw: 10, ih: 20, plane: { o: [0, 0, 0], n: [0, 0, 1], x: [1, 0, 0] }, cx: 1, cy: 2, width: 3, angle: 4, flipH: true, opacity: 0.2 };
out.clean = [
  good, { ...good, brightness: 30, contrast: -20 }, { ...good, brightness: 0, contrast: 0 }, { ...good, brightness: 250, contrast: 'x' }, { ...good, brightness: 12.6, contrast: -0.2 }, { ...good, brightness: null, contrast: NaN },
  { ...good, opacity: 5 }, { ...good, opacity: 'a' }, { ...good, id: 'bad id' }, { ...good, data: 'data:text/plain;base64,AA' }, { ...good, iw: 0 }, { ...good, plane: null }, { ...good, width: 0 }, { ...good, width: 2e7 }, null, 5, 'x', { ...good, name: 'N'.repeat(100) },
].map((r) => plain(R.cleanPics([r])));
out.cleanMany = plain(R.cleanPics(Array.from({ length: 30 }, (_, i) => ({ ...good, id: 'p' + i, brightness: i })))); out.cleanMany.pics = out.cleanMany.pics.length;
out.cleanNot = [plain(R.cleanPics(null)), plain(R.cleanPics({}))];
console.log(JSON.stringify(out));
