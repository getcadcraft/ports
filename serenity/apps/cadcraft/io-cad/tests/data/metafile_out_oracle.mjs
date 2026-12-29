// CC_APP=<0.17.0 app folder> node metafile_out_oracle.mjs > metafile_out_oracle.json
// Runs app/metafile-out.js contourPts (reached through a loader hook that exports it) on TrueType-like contours and two maps.
import { register } from 'node:module';
const A = process.env.CC_APP || 'cadcraft-0.17.0/app';
const hooks = `export async function load(url, ctx, next){ const r = await next(url, ctx); if (url.endsWith('/metafile-out.js')) r.source = String(r.source)+'\\nexport { contourPts };'; return r; }`;
register('data:text/javascript,' + encodeURIComponent(hooks));
const M = await import(A + '/metafile-out.js');
const J = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x)));
const contours = [
  [[0, 0, 1], [1000, 0, 1], [1000, 1000, 1], [0, 1000, 1]], [[0, 0, 1], [500, 1000, 0], [1000, 0, 1]], [[0, 0, 0], [500, 1000, 0], [1000, 0, 0]], [[0, 0, 0], [1000, 0, 0]], [[0, 0, 1]], [], [[100, 100, 1], [100, 100, 1]],
  [[0, 0, 1], [300, 600, 0], [600, 600, 0], [900, 0, 1]], [[0, 0, 0], [0, 800, 1], [800, 800, 0], [800, 0, 0], [400, -200, 0]], [[0, 0, 1], [20000, 20000, 0], [40000, 0, 1]], [[0, 0, 1], [1, 2, 0], [2, 0, 1]],
  [[0, 0, 1], [500, 500, 0], [1000, 0, 0], [1500, 500, 0], [2000, 0, 1]], [[5, 5, 0], [5, 5, 0], [5, 5, 0]],
];
const maps = [[(x, y) => [x, y], 'id'], [(x, y) => [x * 0.002 + 3, 10 - y * 0.002], 'scale'], [(x, y) => [x * 1e-6, y * 1e-6], 'tiny']];
const out = { rows: [] };
for (const c of contours) for (const [T, name] of maps) out.rows.push({ name, c, r: J(M.contourPts(c, T)) });
console.log(JSON.stringify(out));
