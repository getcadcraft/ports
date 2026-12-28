// Shared by the fp19f3 oracles: a scratch copy of a BimCraft 0.17.0 module with its relative imports pointing into the release (and
// some imports replaced by a stub module), plus extra exports for private functions, so the JavaScript itself is what runs.
import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import { pathToFileURL } from 'node:url';
export const stubFile = path.join(os.tmpdir(), 'fp19f3-stub.mjs');
fs.writeFileSync(stubFile, "export class ModelWriter {}\nexport const op = () => { throw new Error('op is not run by the oracle'); };\nexport const round = (x, d = 0) => Math.round(x * 10 ** d) / 10 ** d;\n");
export async function load(appDir, mod, { exports = [], stubs = [] } = {}) {
  let src = fs.readFileSync(path.join(appDir, mod), 'utf8');
  src = src.replace(/from '\.\/([^']+)'/g, (m, f) => `from '${stubs.includes(f) ? pathToFileURL(stubFile).href : pathToFileURL(path.join(appDir, f)).href}'`);
  if (exports.length) src += `\nexport { ${exports.join(', ')} };\n`;
  const out = path.join(os.tmpdir(), `fp19f3-${process.pid}-${mod.replace(/\W/g, '_')}.mjs`);
  fs.writeFileSync(out, src);
  try { return await import(pathToFileURL(out).href); } finally { fs.rmSync(out, { force: true }); }
}
export const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v instanceof Set ? [...v] : v instanceof Map ? Object.fromEntries(v) : v)));
export function recorder(cases) {
  return (fn, args, f) => { let out; try { out = clean(f(...JSON.parse(JSON.stringify(args)))); } catch (e) { out = { $throws: true, key: e.key ?? null }; } cases.push({ fn, args, out }); };
}

// Shims for the two bare imports of tin.js (the vendored Delaunator and robust-predicates are not in the source tree): exact predicates (BigInt,
// with a float filter) and a brute-force Delaunay triangulation over them: the unique Delaunay triangulation of points with no four on a circle.
const PRED = `
const dv = new DataView(new ArrayBuffer(8));
const big = (x) => { if (x === 0) return 0n; dv.setFloat64(0, x); const b = dv.getBigUint64(0); const neg = b >> 63n; const ex = Number((b >> 52n) & 0x7ffn); let m = b & 0xfffffffffffffn; let e; if (ex === 0) e = -1074; else { m |= 1n << 52n; e = ex - 1075; } const v = m << BigInt(e + 1074); return neg ? -v : v; };
const sgn = (v) => (v > 0n ? 1 : v < 0n ? -1 : 0);
export const orient2d = (ax, ay, bx, by, cx, cy) => {
  const l = (ay - cy) * (bx - cx), r = (ax - cx) * (by - cy), d = l - r;
  if (Math.abs(d) > 1e-9 * (Math.abs(l) + Math.abs(r))) return d;
  const [AX, AY, BX, BY, CX, CY] = [ax, ay, bx, by, cx, cy].map(big);
  return sgn((AY - CY) * (BX - CX) - (AX - CX) * (BY - CY));
};
export const incircle = (ax, ay, bx, by, cx, cy, dx, dy) => {
  const adx = ax - dx, ady = ay - dy, bdx = bx - dx, bdy = by - dy, cdx = cx - dx, cdy = cy - dy;
  const al = adx * adx + ady * ady, bl = bdx * bdx + bdy * bdy, cl = cdx * cdx + cdy * cdy;
  const t1 = al * (bdx * cdy - cdx * bdy), t2 = bl * (cdx * ady - adx * cdy), t3 = cl * (adx * bdy - bdx * ady), d = t1 + t2 + t3;
  if (Math.abs(d) > 1e-9 * (Math.abs(t1) + Math.abs(t2) + Math.abs(t3))) return d;
  const [AX, AY, BX, BY, CX, CY, DX, DY] = [ax, ay, bx, by, cx, cy, dx, dy].map(big);
  const ADX = AX - DX, ADY = AY - DY, BDX = BX - DX, BDY = BY - DY, CDX = CX - DX, CDY = CY - DY;
  return sgn((ADX * ADX + ADY * ADY) * (BDX * CDY - CDX * BDY) + (BDX * BDX + BDY * BDY) * (CDX * ADY - ADX * CDY) + (CDX * CDX + CDY * CDY) * (ADX * BDY - BDX * ADY));
};`;
export const shimRobust = path.join(os.tmpdir(), 'fp19f3-robust.mjs');
fs.writeFileSync(shimRobust, PRED);
export const shimDelaunator = path.join(os.tmpdir(), 'fp19f3-delaunator.mjs');
fs.writeFileSync(shimDelaunator, `import { orient2d, incircle } from ${JSON.stringify(pathToFileURL(shimRobust).href)};
export default class Delaunator {
  constructor(coords) {
    const n = coords.length / 2, tri = [], X = (i) => coords[2 * i], Y = (i) => coords[2 * i + 1];
    for (let i = 0; i < n; i++) for (let j = i + 1; j < n; j++) for (let k = j + 1; k < n; k++) {
      const os = -orient2d(X(i), Y(i), X(j), Y(j), X(k), Y(k));   // > 0: counter-clockwise in the coordinates as given
      if (os === 0) continue;
      const [p, q, r] = os > 0 ? [i, j, k] : [i, k, j];
      let ok = true;
      for (let m = 0; m < n && ok; m++) { if (m === i || m === j || m === k) continue; if (incircle(X(p), Y(p), X(q), Y(q), X(r), Y(r), X(m), Y(m)) > 0) ok = false; }
      if (ok) tri.push(p, r, q);   // Delaunator's triangles are clockwise in the coordinates it is given
    }
    this.coords = coords; this.triangles = Uint32Array.from(tri); this.halfedges = new Int32Array(tri.length).fill(-1);
    const at = new Map();
    for (let e = 0; e < tri.length; e++) at.set(tri[e] + '_' + tri[e % 3 === 2 ? e - 2 : e + 1], e);
    for (let e = 0; e < tri.length; e++) { const o = at.get(tri[e % 3 === 2 ? e - 2 : e + 1] + '_' + tri[e]); if (o !== undefined) this.halfedges[e] = o; }
    this.hull = new Uint32Array(0);
  }
}`);
/** Several modules copied together (so a copy imports its sibling copies), bare imports of tin.js pointed at the shims. Returns the first. */
export async function loadSet(appDir, mods, { stubs = [], exports = {} } = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'fp19f3-set-'));
  process.on('exit', () => fs.rmSync(dir, { recursive: true, force: true }));
  {
    for (const mod of mods) {
      let src = fs.readFileSync(path.join(appDir, mod), 'utf8');
      src = src.replace(/from '\.\/([^']+)'/g, (m, f) => `from '${stubs.includes(f) ? pathToFileURL(stubFile).href : mods.includes(f) ? pathToFileURL(path.join(dir, f)).href : pathToFileURL(path.join(appDir, f)).href}'`);
      src = src.replace(/from "\.\/([^"]+)"/g, (m, f) => `from "${pathToFileURL(path.join(appDir, f)).href}"`);
      src = src.replace("from 'delaunator'", `from '${pathToFileURL(shimDelaunator).href}'`).replace("from 'robust-predicates'", `from '${pathToFileURL(shimRobust).href}'`);
      if (exports[mod]) src += `\nexport { ${exports[mod].join(', ')} };\n`;
      fs.writeFileSync(path.join(dir, mod), src);
    }
    const out = {};
    for (const mod of mods) out[mod] = await import(pathToFileURL(path.join(dir, mod)).href);
    return out;
  }
}
