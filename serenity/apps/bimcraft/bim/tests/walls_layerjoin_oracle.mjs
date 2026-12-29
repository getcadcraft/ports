// The Node oracle for lib/walls layerjoin.js (layerPriority, layerBands, cleanJunction) and lod.js (BimCraft 0.17.0). Writes walls_layerjoin_oracle.json.
//   node tests/walls_layerjoin_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const REL = path.resolve(process.argv[4] || '.');
const imp = (f) => import(pathToFileURL(path.join(REL, 'app/walls', f)).href);
const J = await imp('layerjoin.js'), L = await imp('lod.js');
const out = process.argv[2] || '.'; fs.mkdirSync(out, { recursive: true });
const clean = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' ? (Number.isFinite(v) ? v : null) : v === undefined ? null : v)));
const tryit = (fn) => { try { const r = fn(); return { ok: r === undefined ? null : r }; } catch (e) { return { threw: String(e.message) }; } };
const cases = [];
const rec = (fn, args, res) => cases.push(clean([fn, args, res]));
// a small seeded generator
let seed = 12345; const rnd = () => { seed = (seed * 1664525 + 1013904223) >>> 0; return seed / 4294967296; };
const pick = (a) => a[Math.floor(rnd() * a.length)];
// ------------------------------------------------------------------------------------------------ layerPriority / layerBands
const layers = [
  { function: 'finish', t: 12.7, mat: 'gypsum' }, { function: 'structure', t: 139.7, mat: 'studs', core: true }, { function: 'substrate', t: 12.7, materialId: 'osb' }, { function: 'insulation', t: 50, mat: 'foam' },
  { function: 'membrane', t: 0, mat: 'wrap' }, { kind: 'cavity', t: 25 }, { function: 'finish', t: 100, mat: 'brick', priority: 700 }, { function: 'finish', t: 20, mat: 'plaster', priority: 1000 }, { function: 'finish', t: 20, mat: 'p2', priority: 12.5 },
  { function: 'weird', t: 30, mat: 'x' }, { function: 'finish', t: 15, materialId: null, mat: 'fallback' }, { function: 'finish', t: 15 }, { function: 'structure', t: 200, materialId: 7 }, { t: 10, mat: 'plain' }, { function: 'finish', t: -5, mat: 'neg' }, { function: 'structure', t: 90, priority: 0, mat: 'zero' },
];
for (const l of layers) rec('layerPriority', [l], tryit(() => J.layerPriority(l)));
const recipes = [[layers[0], layers[1], layers[2]], [layers[6], layers[5], layers[1], layers[0]], [layers[0], layers[3], layers[1], layers[4], layers[2]], [layers[12]], [layers[7], layers[8], layers[9], layers[10]], [layers[13], layers[14], layers[15], layers[11]], []];
for (const r of recipes) for (const e of ['left', 'right', undefined]) rec('layerBands', [r, e ?? null], tryit(() => J.layerBands(r, e)));
rec('layerBands', [null, null], tryit(() => J.layerBands(null)));
// ------------------------------------------------------------------------------------------------ cleanJunction
const unit = (a) => { const l = Math.hypot(a[0], a[1]); return [a[0] / l, a[1] / l]; };
const add = (a, b, k = 1) => [a[0] + b[0] * k, a[1] + b[1] * k];
const left = (u) => [-u[1], u[0]];
const rect = (a, b, lo, hi) => { const u = unit([b[0] - a[0], b[1] - a[1]]), n = left(u); return [add(a, n, lo), add(b, n, lo), add(b, n, hi), add(a, n, hi)]; };
const mk = (key, a, b, recipe, ext, o = {}) => {
  const bands = J.layerBands(recipe, ext);
  return { key, a, b, bands, ...(o.body ? { body: rect(a, b, bands.length ? bands[0].lo : 0, bands.length ? bands[bands.length - 1].hi : 0) } : {}), end: o.end ?? null, ...(o.face ? { face: o.face } : {}) };
};
const faceAt = (p, u, bands) => { const n = left(u), lo = bands[0].lo, hi = bands[bands.length - 1].hi; return [add(p, n, hi), add(p, n, lo)]; };
let count = 0;
const junction = (kind, rec1, rec2, angle, o = {}) => {
  const e1 = pick(['left', 'right']), e2 = pick(['left', 'right']);
  const uA = [1, 0], uB = [Math.cos(angle), Math.sin(angle)], P = [o.px ?? 1000, o.py ?? 500];
  let A, B;
  if (kind === 'L') {
    const a0 = add(P, uA, -3000), b1 = add(P, uB, 2500);
    const bandsA = J.layerBands(rec1, e1), bandsB = J.layerBands(rec2, e2);
    const faceA = bandsA.length ? faceAt(P, uA, bandsA) : undefined, faceB = bandsB.length ? faceAt(P, unit([b1[0] - P[0], b1[1] - P[1]]), bandsB) : undefined;
    A = mk('A', a0, P, rec1, e1, { end: 'b', face: o.noFace ? undefined : faceA, body: o.body });
    B = mk('B', P, b1, rec2, e2, { end: 'a', face: o.noFace ? undefined : (o.sharedFace ? faceA : faceB), body: o.body });
  } else if (kind === 'T') {
    const hostA = add(P, uB, -2000), hostB = add(P, uB, 2000), bandsH = J.layerBands(rec2, e2);
    const stemEnd = add(P, left(uB), (bandsH.length ? bandsH[0].lo : 0) - 0), stemStart = add(stemEnd, left(uB), -2500);
    const bandsS = J.layerBands(rec1, e1), uS = unit([stemEnd[0] - stemStart[0], stemEnd[1] - stemStart[1]]);
    A = mk('stem', stemStart, stemEnd, rec1, e1, { end: 'b', face: bandsS.length && !o.noFace ? faceAt(stemEnd, uS, bandsS) : undefined, body: o.body });
    B = mk('host', hostA, hostB, rec2, e2, { end: null, body: o.body });
  } else {
    A = mk('A', add(P, uA, -2500), add(P, uA, 2500), rec1, e1, { body: o.body });
    B = mk('B', add(P, uB, -2000), add(P, uB, 2200), rec2, e2, { body: o.body });
  }
  const args = { kind, walls: [A, B], ...(o.through ? { through: o.through } : {}) };
  rec('cleanJunction', [args], tryit(() => J.cleanJunction(args)));
  count++;
};
const angles = [Math.PI / 2, Math.PI / 3, 2 * Math.PI / 3, Math.PI / 4, 3 * Math.PI / 4, -Math.PI / 2, Math.PI / 2 + 0.03, 0.05, 0.12, Math.PI];
for (const kind of ['L', 'T', 'X']) for (let r1 = 0; r1 < recipes.length; r1++) for (let r2 = 0; r2 < recipes.length; r2++) {
  const angle = angles[(r1 * 7 + r2 * 3 + kind.charCodeAt(0)) % angles.length];
  junction(kind, recipes[r1], recipes[r2], angle, { body: (r1 + r2) % 2 === 0 });
  if ((r1 + r2) % 3 === 0) junction(kind, recipes[r1], recipes[r2], Math.PI / 2, { sharedFace: true });
}
for (const kind of ['L', 'T', 'X']) for (const a of angles) junction(kind, recipes[0], recipes[1], a, { body: true });
junction('X', recipes[0], recipes[1], Math.PI / 2, { through: 'B' }); junction('X', recipes[1], recipes[2], Math.PI / 3, { through: 'A' }); junction('X', recipes[2], recipes[0], Math.PI / 2, { through: 'nope' });
junction('L', recipes[0], recipes[1], Math.PI / 2, { noFace: true }); junction('T', recipes[0], recipes[1], Math.PI / 2, { noFace: true });
// refused shapes
const ok = mk('A', [0, 0], [1000, 0], recipes[0], 'left', { end: 'b' });
const bad = [{ kind: 'L', walls: [ok] }, { kind: 'L', walls: [] }, { kind: 'L' }, { kind: 'L', walls: [ok, { ...ok, key: 'Z', bands: [] }] }, { kind: 'L', walls: [ok, { ...ok, key: 'Z', a: [5, 5], b: [5, 5] }] }, { kind: 'Q', walls: [ok, mk('B', [1000, 0], [1000, 1000], recipes[0], 'left', { end: 'a' })] }, { kind: 'L', walls: [ok, null] }];
for (const b of bad) rec('cleanJunction', [b], tryit(() => J.cleanJunction(b)));
rec('cleanJunction', [null], tryit(() => J.cleanJunction()));
// ------------------------------------------------------------------------------------------------ lod.js
for (const v of [100, 200, 300, 350, 400, 500, 0, 150, 300.5, NaN, -1]) { rec('isLod', [v], tryit(() => L.isLod(v))); rec('lodLabel', [v], tryit(() => L.lodLabel(v))); rec('lodBand', [v], tryit(() => L.lodBand(v))); rec('parseLod', [v], tryit(() => L.parseLod(v))); }
for (const v of ['300', 'LOD 300', 'lod300', ' Lod  350 ', 'LOD', '30', '3000', 'lod 999', '', '  ', 'abc', '100x', 'lod-300', '٣٠٠', '\u00a0200\u00a0', 'LOD300 ']) rec('parseLod', [v], tryit(() => L.parseLod(v)));
for (const v of [null, true, [], {}]) rec('parseLod', [v], tryit(() => L.parseLod(v)));
const lv = [null, 100, 200, 300, 500, 123];
for (const e of lv) for (const t of lv) { rec('lodOf', [e, t], tryit(() => L.lodOf(e === null ? {} : { lod: e }, t === null ? null : { lod: t }))); rec('lodChange', [e, t], tryit(() => L.lodChange(e, t))); }
fs.writeFileSync(path.join(out, 'walls_layerjoin_oracle.json'), JSON.stringify(cases));
console.log('cases', cases.length, 'junctions', count, 'bytes', fs.statSync(path.join(out, 'walls_layerjoin_oracle.json')).size, 'non-empty', cases.filter((c) => c[0] === 'cleanJunction' && c[2].ok && (c[2].ok.adds.length || c[2].ok.cuts.length)).length);
