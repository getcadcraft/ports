// Oracle for gif-write.js (0.17.0): gifDelays, gifPalette (exact colours, median cut, transparent), gifEncoder (own delays, no loop block,
// transparent, errors) and gifBytes on frames made by a fixed generator (the Rust test makes the same frames from the recipe).
// A file is kept as its length, an FNV-1a (32 bit) of the bytes and its first and last 24 bytes.
// usage: JSAPP=<folder holding the 0.17.0 app/> node gif_write_oracle.mjs > gif_write_oracle.json   (default folder: modelcraft-0.17.0)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const app = process.env.JSAPP || process.argv[2] || 'modelcraft-0.17.0';
const G = await import(pathToFileURL(path.resolve(app, 'app/gif-write.js')).href);
const lcg = (s) => () => (s = (Math.imul(s, 1664525) + 1013904223) >>> 0);
// recipe { kind, w, h, n, seed, k } -> n frames of w*h*4 bytes
function frames(r) {
  const out = [];
  const next = lcg(r.seed || 1);
  const tab = Array.from({ length: r.k || 3 }, () => { const a = next(); return [a >>> 24, (a >>> 16) & 255, (a >>> 8) & 255]; });
  for (let f = 0; f < r.n; f++) {
    const b = new Uint8Array(r.w * r.h * 4);
    for (let y = 0; y < r.h; y++) for (let x = 0; x < r.w; x++) {
      const i = (y * r.w + x) * 4;
      let px;
      switch (r.kind) {
        case 'flat': px = tab[f % tab.length].concat(255); break;
        case 'gradient': px = [Math.floor(255 * x / Math.max(1, r.w - 1)), Math.floor(255 * y / Math.max(1, r.h - 1)), (f * 40) & 255, 255]; break;
        case 'noise': { const a = next(); px = [a >>> 24, (a >>> 16) & 255, (a >>> 8) & 255, 255]; break; }
        case 'noisea': { const a = next(), c = next(); px = [a >>> 24, (a >>> 16) & 255, (a >>> 8) & 255, c >>> 24]; break; }
        case 'few': { const t = tab[(next() >>> 16) % tab.length]; px = [t[0], t[1], t[2], 255]; break; }
        case 'fewa': { const t = tab[(next() >>> 16) % tab.length], q = (next() >>> 16) % 4; px = [t[0], t[1], t[2], q === 0 ? 0 : q === 1 ? 127 : q === 2 ? 128 : 255]; break; }
        case 'blocks': px = [((x >> 3) * 37 + f * 11) & 255, ((y >> 3) * 53) & 255, ((x >> 3) * 17 + (y >> 3) * 29) & 255, 255]; break;
        case 'transparent': px = [10, 20, 30, 0]; break;
        default: px = [0, 0, 0, 255];
      }
      b[i] = px[0]; b[i + 1] = px[1]; b[i + 2] = px[2]; b[i + 3] = px[3];
    }
    out.push(b);
  }
  return out;
}
const fnv = (u) => { let h = 0x811c9dc5; for (let i = 0; i < u.length; i++) { h ^= u[i]; h = Math.imul(h, 0x01000193) >>> 0; } return h; };
const hexs = (u) => Array.from(u, (v) => v.toString(16).padStart(2, '0')).join('');
const sum = (u) => ({ len: u.length, fnv: fnv(u), head: hexs(u.subarray(0, 24)), tail: hexs(u.subarray(Math.max(0, u.length - 24))) });
const cases = [];
const run = (name, c, fn) => { let out; try { out = fn(); } catch (e) { out = { error: e.message }; } cases.push({ name, ...c, out }); };
const R = (kind, w, h, n, seed = 1, k = 3) => ({ kind, w, h, n, seed, k });
// gifDelays
for (const [n, ms] of [[0, 100], [1, 66.7], [10, 66.7], [24, 41.6667], [5, 0], [5, 5], [4, 655350], [4, 1e9], [3, -50], [3, 33.33]]) run('delays ' + n + ' ' + ms, { api: 'delays', n, ms }, () => G.gifDelays(n, ms));
// palettes
for (const [kind, w, h, n, seed, k] of [['flat', 4, 4, 3, 5, 3], ['few', 10, 10, 2, 7, 5], ['few', 16, 16, 1, 9, 256], ['few', 16, 16, 2, 9, 300], ['noise', 20, 20, 2, 3, 1], ['gradient', 32, 24, 3, 1, 1], ['blocks', 40, 40, 2, 1, 1], ['noise', 64, 64, 1, 11, 1], ['fewa', 12, 12, 2, 4, 6], ['transparent', 4, 4, 1, 1, 1], ['noisea', 24, 24, 2, 8, 1], ['few', 3, 3, 0, 1, 1]]) {
  for (const transparent of [false, true]) {
    const r = R(kind, w, h, n, seed, k);
    run(`palette ${kind} ${w}x${h} n${n} k${k} t${transparent}`, { api: 'palette', recipe: r, transparent }, () => G.gifPalette(frames(r), { transparent }));
  }
}
// bytes
for (const [kind, w, h, n, seed, k, ms, loop] of [['flat', 1, 1, 1, 1, 1, 100, 0], ['flat', 8, 8, 3, 2, 2, 66.7, 0], ['few', 16, 16, 3, 3, 4, 100, 3], ['few', 33, 17, 2, 4, 17, 40, 0], ['few', 33, 17, 2, 4, 255, 40, 0], ['few', 30, 30, 2, 5, 256, 40, 65535],
  ['gradient', 32, 24, 4, 1, 1, 50, 0], ['noise', 40, 30, 2, 6, 1, 33, 0], ['noise', 100, 80, 1, 7, 1, 100, 0], ['blocks', 64, 48, 3, 1, 1, 25, 0], ['noise', 200, 150, 1, 9, 1, 100, 0], ['few', 150, 120, 2, 3, 2, 100, 0], ['flat', 300, 200, 2, 3, 2, 100, 0], ['noisea', 24, 24, 3, 8, 1, 100, 0], ['few', 5, 7, 3, 3, 3, 0, 0], ['few', 5, 7, 40, 3, 9, 66.7, 1]]) {
  const r = R(kind, w, h, n, seed, k);
  run(`bytes ${kind} ${w}x${h} n${n} k${k}`, { api: 'bytes', recipe: r, ms, loop }, () => sum(G.gifBytes(frames(r), { w, h, delayMs: ms, loop })));
}
// encoder: transparent, own delays, no loop, errors
const enc = (name, r, o, own) => run(name, { api: 'enc', recipe: r, opts: o, own }, () => {
  const fr = frames(r);
  const palette = o.palette || G.gifPalette(fr, { transparent: !!o.transparent });
  const e = G.gifEncoder({ w: o.w ?? r.w, h: o.h ?? r.h, palette, delayMs: o.delayMs ?? 100, loop: o.loop === undefined ? 0 : o.loop, transparent: !!o.transparent });
  fr.forEach((f, i) => e.add(f, own ? own[i] : undefined));
  return { ...sum(e.finish()), palette: palette.length };
});
enc('enc transparent fewa', R('fewa', 12, 12, 3, 4, 6), { transparent: true, delayMs: 50 });
enc('enc transparent noisea', R('noisea', 24, 24, 2, 8, 1), { transparent: true, delayMs: 50 });
enc('enc transparent all clear', R('transparent', 4, 4, 2, 1, 1), { transparent: true });
enc('enc own delays', R('few', 10, 10, 4, 2, 5), { delayMs: 100 }, [30, 70, 5, 1000]);
enc('enc own delays partial', R('few', 10, 10, 4, 2, 5), { delayMs: 100 }, [30, undefined, 5, undefined]);
enc('enc no loop', R('few', 10, 10, 2, 2, 5), { loop: null });
enc('enc loop 7', R('few', 10, 10, 2, 2, 5), { loop: 7 });
enc('enc depth 8 palette 255', R('few', 16, 16, 1, 9, 255), { transparent: false });
enc('enc transparent 255 colors', R('few', 16, 16, 1, 9, 255), { transparent: true });
enc('enc palette 2', R('few', 8, 8, 2, 1, 2), {});
enc('enc palette 1', R('flat', 8, 8, 2, 1, 1), {});
enc('enc palette 257', R('few', 8, 8, 1, 1, 3), { palette: Array.from({ length: 257 }, (_, i) => [i & 255, 0, 0]) });
enc('enc palette empty', R('few', 8, 8, 1, 1, 3), { palette: [] });
enc('enc size 0', R('few', 8, 8, 1, 1, 3), { w: 0 });
enc('enc size 65536', R('few', 8, 8, 1, 1, 3), { h: 65536 });
enc('enc frame size', R('few', 8, 8, 1, 1, 3), { w: 9 });
enc('enc delay big', R('few', 8, 8, 2, 1, 3), { delayMs: 1e9 });
enc('enc delay nan', R('few', 8, 8, 2, 1, 3), { delayMs: NaN });
enc('enc explicit palette near', R('noise', 12, 12, 2, 5, 1), { palette: [[0, 0, 0], [255, 255, 255], [255, 0, 0], [0, 255, 0], [0, 0, 255]] });
run('bytes no frames', { api: 'bytes', recipe: R('few', 8, 8, 0, 1, 3), ms: 100, loop: 0, w: 8, h: 8 }, () => sum(G.gifBytes([], { w: 8, h: 8, delayMs: 100 })));
process.stdout.write(JSON.stringify({ frames: 0, cases }) + '\n');
