// Oracle for raster/image.js (0.17.0): runs the JS as released on synthetic pictures and writes a line-based text file.
// usage: JSAPP=<folder holding the 0.17.0 app/> node image_oracle.mjs > image_oracle.txt   (default folder: modelcraft-0.17.0)
// each case: `case <name> <fn>`, `p <params>`, `i <w> <h> <channels> <data...>`, `o <numbers>` or `o err <key>`.
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const app = process.env.JSAPP || 'modelcraft-0.17.0';
const I = await import(pathToFileURL(path.resolve(app, 'app/raster/image.js')).href);

let seed = 777;
const rnd = () => { seed = (Math.imul(seed, 1103515245) + 12345) & 0x7fffffff; return seed / 0x7fffffff; };
const mk = (w, h, ch = 1) => ({ w, h, channels: ch, data: new Uint8Array(w * h * ch) });
const out = [];
const nums = (a) => Array.from(a).map((v) => (Number.isFinite(v) ? String(v) : 'NaN')).join(' ');
const add = (name, fn, p, img, run) => {
  let o;
  const inp = `i ${img.w} ${img.h} ${img.channels ?? 1} ${nums(img.data)}`;   // before the run: some functions work in place
  try { o = nums(run(img)); } catch (e) { o = 'err ' + e.key; }
  out.push(`case ${name} ${fn}\np ${p.join(' ')}\n${inp}\no ${o}`);
};
const Z = (a) => Array.from(a.data);
const line = (b, x0, y0, x1, y1, t = 1) => { const n = Math.ceil(Math.hypot(x1 - x0, y1 - y0) * 2) + 1; for (let i = 0; i <= n; i++) { const cx = x0 + (x1 - x0) * i / n, cy = y0 + (y1 - y0) * i / n; for (let y = Math.floor(cy - t); y <= Math.ceil(cy + t); y++) for (let x = Math.floor(cx - t); x <= Math.ceil(cx + t); x++) if ((x - cx) ** 2 + (y - cy) ** 2 <= t * t / 4 && x >= 0 && y >= 0 && x < b.w && y < b.h) b.data[y * b.w + x] = 1; } };
const noiseGrey = (w, h, ch = 1) => { const g = mk(w, h, ch); for (let i = 0; i < g.data.length; i++) g.data[i] = Math.floor(rnd() * 256); return g; };
// a paper with a shadow gradient and dark strokes
const scanGrey = (w, h) => { const g = mk(w, h); for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) g.data[y * w + x] = Math.round(250 - 90 * x / w - 30 * y / h + rnd() * 6); for (let k = 0; k < 6; k++) { const y0 = 8 + k * 11; for (let x = 6; x < w - 6; x++) for (let t = 0; t < 2; t++) g.data[(y0 + t) * w + x] = 30 + Math.floor(rnd() * 20); } return g; };
const bits = (g) => ({ w: g.w, h: g.h, channels: 1, data: Uint8Array.from(g.data, (v) => (v < 128 ? 1 : 0)) });

add('rgb', 'toGrey', [], noiseGrey(13, 9, 3), (g) => I.toGrey(g).data);
add('grey1', 'toGrey', [], noiseGrey(7, 5, 1), (g) => I.toGrey(g).data);
add('rgba', 'toGrey', [], noiseGrey(6, 4, 4), (g) => { const r = I.toGrey(g); return [r.w, r.h, ...r.data]; });
for (const [n, g] of [['noise', noiseGrey(40, 30)], ['scan', scanGrey(48, 40)], ['flat', (() => { const f = mk(10, 10); f.data.fill(200); return f; })()], ['black', mk(5, 5)], ['one', (() => { const f = mk(1, 1); f.data[0] = 9; return f; })()]])
  add(n, 'otsu', [], g, (x) => [I.otsu(x)]);
{ const g = scanGrey(64, 48); add('scan', 'flatten', [0], g, (x) => I.flatten(x, {}).data); add('scan-w21', 'flatten', [21], g, (x) => I.flatten(x, { window: 21 }).data); add('scan-w50', 'flatten', [50], g, (x) => I.flatten(x, { window: 50 }).data); }
{ const g = scanGrey(64, 48);
  add('auto', 'threshold', ['auto', 128, 0, 0.2], g, (x) => I.threshold(x, {}).data);
  add('auto-w40', 'threshold', ['auto', 128, 40, 0.2], g, (x) => I.threshold(x, { mode: 'auto', window: 40 }).data);
  add('otsu', 'threshold', ['otsu', 128, 0, 0.2], g, (x) => I.threshold(x, { mode: 'otsu' }).data);
  add('level', 'threshold', ['level', 100, 0, 0.2], g, (x) => I.threshold(x, { mode: 'level', level: 100 }).data);
  add('level-default', 'threshold', ['level', 128, 0, 0.2], g, (x) => I.threshold(x, { mode: 'level' }).data);
  add('adaptive', 'threshold', ['adaptive', 128, 0, 0.2], g, (x) => I.threshold(x, { mode: 'adaptive' }).data);
  add('adaptive-k5', 'threshold', ['adaptive', 128, 15, 0.5], g, (x) => I.threshold(x, { mode: 'adaptive', window: 15, k: 0.5 }).data);
  add('noise-adaptive', 'threshold', ['adaptive', 128, 0, 0.2], noiseGrey(33, 17), (x) => I.threshold(x, { mode: 'adaptive' }).data); }
{ const b = bits(scanGrey(50, 40)); add('b', 'bitmapToGrey', [], b, (x) => I.bitmapToGrey(x).data); const g = noiseGrey(20, 10); add('g', 'greyToBitmap', [100], g, (x) => I.greyToBitmap(x, 100).data); add('g-default', 'greyToBitmap', [128], g, (x) => I.greyToBitmap(x).data); }
{ const b = mk(60, 40); line(b, 3, 3, 55, 30, 2); for (let i = 0; i < 90; i++) b.data[Math.floor(rnd() * 60 * 40)] = 1; add('dots', 'despeckle', [6], b, (x) => { const r = I.despeckle(x, {}); return [r.removed, r.kept, ...x.data]; }); add('dots-0', 'despeckle', [0], b, (x) => { const r = I.despeckle(x, { maxArea: 0 }); return [r.removed, r.kept, ...x.data]; }); add('dots-20', 'despeckle', [20], b, (x) => { const r = I.despeckle(x, { maxArea: 20 }); return [r.removed, r.kept, ...x.data]; }); }
{ for (const deg of [0, 2.5, -4.37, 9.9]) { const b = mk(110, 80); for (let k = 0; k < 6; k++) { const y = 10 + k * 12; const a = deg * Math.PI / 180; line(b, 8, y, 102, y, 1); } const r = I.rotateBitmap(b, deg); add('lines' + deg, 'findSkew', [10], r, (x) => { const s = I.findSkew(x, {}); return [s.deg, s.confidence, s.points]; }); if (deg === 2.5) add('lines-max2', 'findSkew', [2], r, (x) => { const s = I.findSkew(x, { maxDeg: 2 }); return [s.deg, s.confidence, s.points]; }); }
  add('empty', 'findSkew', [10], mk(30, 30), (x) => { const s = I.findSkew(x, {}); return [s.deg, s.confidence, s.points]; });
  const f = mk(30, 30); f.data.fill(1); add('full', 'findSkew', [10], f, (x) => { const s = I.findSkew(x, {}); return [s.deg, s.confidence, s.points]; }); }
{ const g = scanGrey(37, 29); for (const [d, fl] of [[0, 255], [7.3, 200], [-33, 255], [90, 0], [180, 255], [45, 128], [-90, 255]]) add('d' + d, 'rotateGrey', [d, fl], g, (x) => I.rotateGrey(x, d, { fill: fl }).data); add('default', 'rotateGrey', [12, 255], g, (x) => I.rotateGrey(x, 12).data); }
{ const b = bits(scanGrey(41, 33)); for (const d of [0, 3, -17.5, 90]) add('b' + d, 'rotateBitmap', [d], b, (x) => I.rotateBitmap(x, d).data); }
{ const g = noiseGrey(10, 8, 3); const cr = (a, b, c, d) => (im) => { const r = I.crop(im, a, b, c, d); return [r.w, r.h, r.x0, r.y0, ...r.data]; };
  add('in', 'crop', [2, 1, 7, 6], g, cr(2, 1, 7, 6)); add('frac', 'crop', [1.5, 0.2, 6.1, 5.9], g, cr(1.5, 0.2, 6.1, 5.9)); add('out', 'crop', [-5, -5, 100, 100], g, cr(-5, -5, 100, 100)); add('empty', 'crop', [4, 4, 4, 9], g, cr(4, 4, 4, 9)); add('reversed', 'crop', [7, 1, 2, 6], g, cr(7, 1, 2, 6)); add('outside', 'crop', [20, 20, 30, 30], g, cr(20, 20, 30, 30));
  add('grey', 'crop', [0, 0, 3, 3], noiseGrey(5, 5), cr(0, 0, 3, 3)); }
const polys = { tri: [[2, 2], [18, 5], [8, 16]], star: [[10, 1], [14, 18], [1, 7], [19, 7], [6, 18]], concave: [[1, 1], [18, 1], [18, 18], [10, 6], [1, 18]], frac: [[2.3, 2.7], [15.6, 3.1], [14.9, 14.2], [3.5, 12.5]], off: [[-5, -5], [10, -3], [25, 12], [4, 30]], two: [[1, 1], [9, 9]], flat: [[1, 5], [9, 5], [15, 5]] };
for (const [n, P] of Object.entries(polys)) {
  const flat = P.flat();
  add(n + '-3ch', 'paintPolygon', [0, ...flat], noiseGrey(20, 20, 3), (im) => { const c = I.paintPolygon(im, P, 0); return [c, ...im.data]; });
  add(n + '-1ch', 'paintPolygon', [255, ...flat], noiseGrey(20, 20, 1), (im) => { const c = I.paintPolygon(im, P); return [c, ...im.data]; });
  const bm = bits(noiseGrey(20, 20)); add(n, 'erasePolygon', [0, ...flat], bm, (b) => { const c = I.erasePolygon(b, P); return [c, ...b.data]; });
  add(n + '-paper1', 'erasePolygon', [1, ...flat], bm, (b) => { const c = I.erasePolygon(b, P, { paper: 1 }); return [c, ...b.data]; });
}
{ const g = noiseGrey(16, 12, 3); add('rect', 'paintRect', [3, 2, 11, 9, 255], g, (im) => [I.paintRect(im, 3, 2, 11, 9), ...im.data]); add('rect-rev', 'paintRect', [11, 9, 3, 2, 17], g, (im) => [I.paintRect(im, 11, 9, 3, 2, 17), ...im.data]); add('rect-frac', 'paintRect', [2.4, 1.6, 9.5, 7.5, 0], g, (im) => [I.paintRect(im, 2.4, 1.6, 9.5, 7.5, 0), ...im.data]);
  add('rect-wrap', 'paintRect', [0, 0, 5, 5, 300], g, (im) => [I.paintRect(im, 0, 0, 5, 5, 300), ...im.data]); add('rect-zero', 'paintRect', [4, 4, 4, 9, 0], g, (im) => [I.paintRect(im, 4, 4, 4, 9, 0), ...im.data]);
  const b = bits(noiseGrey(16, 12)); add('rect', 'eraseRect', [3, 2, 11, 9, 0], b, (x) => [I.eraseRect(x, 3, 2, 11, 9), ...x.data]); add('rect-rev1', 'eraseRect', [11, 9, 3, 2, 1], b, (x) => [I.eraseRect(x, 11, 9, 3, 2, { paper: 1 }), ...x.data]); add('rect-out', 'eraseRect', [-4, -4, 99, 99, 0], b, (x) => [I.eraseRect(x, -4, -4, 99, 99), ...x.data]); add('rect-frac', 'eraseRect', [1.2, 1.2, 4.1, 4.1, 0], b, (x) => [I.eraseRect(x, 1.2, 1.2, 4.1, 4.1), ...x.data]); }
{ for (const [ch, d, f] of [[3, 20, 255], [1, -11, 90], [4, 33, 0], [3, 90, 255]]) add(`c${ch}-${d}`, 'rotateImage', [d, f], noiseGrey(17, 13, ch), (im) => I.rotateImage(im, d, { fill: f }).data); add('default', 'rotateImage', [15, 255], noiseGrey(9, 9, 3), (im) => I.rotateImage(im, 15).data); }
console.log(out.join('\n'));
