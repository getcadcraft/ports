// The Node oracle for the layout half of res-stair.js (BimCraft 0.17.0).
//   node tests/fp19f2_e_oracle.mjs <out-file> <bimcraft-0.17.0 release folder> <scratch dir>
// `meanOf`, `atLevel`, `turnTreadsOf` and `winderFigures` are private in the JS: a copy of the unchanged source is written into the scratch
// dir with its relative imports made absolute and one `export { ... }` line added; that copy is the oracle for them.
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const src = fs.readFileSync(path.join(APP, 'res-stair.js'), 'utf8').replace(/from '(\.\.?\/[^']+)'/g, (m, p) => `from '${pathToFileURL(path.resolve(APP, p)).href}'`) + '\nexport { meanOf, atLevel, turnTreadsOf, winderFigures };\n';
const copy = path.join(path.resolve(process.argv[4]), 'res-stair-x.mjs');
fs.writeFileSync(copy, src);
const RS = await import(pathToFileURL(copy).href);
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const cases = [];
const dc = (a) => (a === undefined ? undefined : JSON.parse(JSON.stringify(a)));
const add = (fn, args, f) => { let out; try { out = clean(f(...args.map(dc))); } catch (e) { out = { $throws: true }; } cases.push({ fn, args: clean(args), out }); };
const IN = 25.4;
// a digest of a layout (the long lists summed, so the file stays small): the same figures the Rust test makes of its own layout
const sum = (a) => a.reduce((t, x) => t + x, 0);
const polySum = (p) => p.reduce((t, q, i) => t + (i + 1) * (q[0] + 2 * q[1]), 0);
const dig = (L) => {
  if (L.error) return L;
  const pcs = L.pieces.map((pc) => { const es = pc.kind === 'landing' ? [pc] : (pc.treads || []); return [pc.kind, es.length, sum(es.map((e) => e.z)), sum(es.map((e) => polySum(e.poly || []))), sum(es.map((e) => (e.solids || []).length)), sum(es.flatMap((e) => (e.solids || []).map((b) => b.z0 + b.h + polySum(b.poly)))), pc.kind === 'post' ? [pc.c, pc.r, pc.z0, pc.z1] : null, pc.risers ?? null, pc.n ?? null]; });
  return { n: L.n, riser: L.riser, tread: L.tread, treads: L.treads, run: L.run, pcs, sides: L.sides.map((s) => [s.length, sum(s.map((q) => q[0] + 2 * q[1] + 3 * q[2]))]), outline: L.outline.map(polySum), walk: L.walk, checks: L.checks, built: L.built, base: L.base, winders: L.winders, spiral: L.spiral, curved: L.curved };
};
const base = (o) => ({ start: [1000, 2000], angle: 0, height: 2700, ...o });
const LIMS = [null, { riserMax: 190, treadMin: 250, widthMin: 900, railMin: 900, railMax: 1000 }, { treadMin: 280 }, {}];
const SPECS = [
  base({ kind: 'straight' }), base({ kind: 'straight', angle: 37, turn: 'right', width: 1000, riserMax: 180, tread: 260 }), base({ kind: 'straight', railings: 'left' }), base({ kind: 'straight', railings: 'right', railHeight: 1500 }), base({ kind: 'straight', railings: 'none' }),
  base({ kind: 'straight', height: 100 }), base({ kind: 'straight', height: 0 }), base({ kind: 'straight', height: 6000, minRisers: 40 }), base({ kind: 'straight', minRisers: 20 }), base({ kind: 'straight', height: undefined }),
  base({ kind: 'l' }), base({ kind: 'l', turn: 'right', angle: 90 }), base({ kind: 'l', split: 0.3 }), base({ kind: 'l', split: 0.9 }), base({ kind: 'l', railings: 'left' }), base({ kind: 'l', railings: 'right', turn: 'right' }),
  base({ kind: 'u' }), base({ kind: 'u', turn: 'right', gap: 100 }), base({ kind: 'u', split: 0.4, width: 900, tread: 270 }), base({ kind: 'u', railings: 'left' }), base({ kind: 'u', railings: 'right' }),
  base({ kind: 'winder' }), base({ kind: 'winder', turn: 'right', angle: 45 }), base({ kind: 'winder', split: 0.2 }), base({ kind: 'winder', railings: 'left' }), base({ kind: 'winder', railings: 'none' }),
  base({ kind: 'u', uturn: 'winders', height: 3300 }), base({ kind: 'u', uturn: 'winders', height: 3300, turn: 'right', gap: 0 }), base({ kind: 'u', uturn: 'winders', height: 3300, gap: 300, angle: 20 }), base({ kind: 'u', uturn: 'winders', height: 3300, width: 700 }), base({ kind: 'u', uturn: 'winders', height: 3300, railings: 'left' }), base({ kind: 'u', uturn: 'winders', height: 3300, railings: 'right', turn: 'right' }), base({ kind: 'u', uturn: 'winders', height: 2000 }),
  base({ kind: 'l', height: 700 }), base({ kind: 'u', height: 600 }), base({ kind: 'winder', height: 500 }), base({ kind: 'l', keepAfter: 3 }), base({ kind: 'l', keepAfter: 3, minRisers: 20 }), base({ kind: 'u', keepAfter: 4, minRisers: 22 }), base({ kind: 'winder', keepAfter: 2, minRisers: 18 }), base({ kind: 'u', uturn: 'winders', height: 3300, keepAfter: 3, minRisers: 25 }), base({ kind: 'straight', minRisers: 18, keepAfter: 5 }),
  base({ kind: 'spiral', height: 2700 }), base({ kind: 'spiral', turn: 'right', width: 800, tread: 200 }), base({ kind: 'spiral', height: 4000, post: 200 }), base({ kind: 'spiral', railings: 'none', angle: 90 }), base({ kind: 'spiral', railings: 'left' }), base({ kind: 'spiral', height: 600, tread: 600 }), base({ kind: 'spiral', built: 'folded' }),
  base({ kind: 'curved', start: [0, 0], through: [1000, 1500], end: [3000, 2500] }), base({ kind: 'curved', start: [0, 0], through: [1000, 1500], end: [3000, 2500], land: 4 }), base({ kind: 'curved', start: [0, 0], through: [1000, -1500], end: [3000, -2500], railings: 'left' }), base({ kind: 'curved', start: [0, 0], through: [1000, 0], end: [3000, 0] }), base({ kind: 'curved', start: [0, 0], through: [10, 5], end: [20, 10], land: 0 }), base({ kind: 'curved', start: [0, 0], through: [1000, 1500] }), base({ kind: 'curved', start: [0, 0], through: [3000, 3000], end: [0, 6000], land: 2, railings: 'right' }), base({ kind: 'curved', start: [0, 0], through: [1500, 800], end: [3000, 2500], land: 99 }), base({ kind: 'curved', start: [0, 0], through: [1500, 800], end: [3000, 2500], land: 1.5 }),
  base({ kind: 'zzz' }), base({ kind: 'straight', width: 1200, tread: 300, riserMax: 170, turn: 'weird' }), base({ kind: 'straight', start: undefined }),
];
const FULL = new Set([0, 1, 10, 16, 21, 26, 33, 36, 41, 47, 48, 52, 55, 58]);
for (const lim of LIMS) for (const [i, sp] of SPECS.entries()) if (lim === null || i % 4 === LIMS.indexOf(lim) % 4) add(FULL.has(i) && lim === null ? 'stairLayout' : 'stairLayoutDigest', [lim, sp], (l, s) => { RS.useStairLimits(l); try { const L = RS.stairLayout(s); return FULL.has(i) && l === null ? L : dig(L); } finally { RS.useStairLimits(null); } });
// built as (folded, cantilever, stringers) over every kind of flight
for (const b of ['folded', 'cantilever', 'stringers', 'solid', 'bogus']) for (const sp of [SPECS[0], SPECS[1], SPECS[10], SPECS[16], SPECS[21], SPECS[26], SPECS[47], SPECS[52]]) for (const extra of [{}, { plate: 80, embed: 150, wallSide: 'right', sdepth: 200, open: true }, { open: false, sdepth: 100, plate: 30 }, { wallSide: 'left', embed: -4, plate: -1 }]) add('stairLayoutDigest', [null, { ...sp, built: b, ...extra }], (l, s) => dig(RS.stairLayout(s)));
// a foot on the ground: the layout is raised by baseOffset
for (const dz of [-300, 250, 0, 12.5]) for (const sp of [SPECS[0], SPECS[10], SPECS[16], SPECS[26], SPECS[47]]) { add('stairLayoutDigest', [null, { ...sp, baseOffset: dz }], (l, s) => dig(RS.stairLayout(s))); add('stairLayoutDigest', [null, { ...sp, baseOffset: dz, built: 'folded' }], (l, s) => dig(RS.stairLayout(s))); }
// frontEdge
const SQ = [[0, 0], [100, 0], [100, 100], [0, 100]], REC = [[0, 0], [250, 0], [250, 1000], [0, 1000]], TRI = [[0, 0], [1000, 0], [500, 500]], TINY = [[0, 0], [0.5, 0], [0.5, 0.5], [0, 0.5]];
for (const [p, pv, f] of [[SQ, null, [0, 0]], [SQ, null, [100, 100]], [REC, [[0, -250], [250, -250], [250, 0], [0, 0]], [0, 0]], [REC, [[300, 0], [550, 0], [550, 1000], [300, 1000]], [0, 0]], [TRI, null, [500, 0]], [TRI, [[0, 0], [1000, 0], [500, -500]], [0, 0]], [TINY, null, [0, 0]], [SQ, [[500, 500], [600, 500], [600, 600]], [0, 0]], [REC.slice().reverse(), [[0, -250], [250, -250], [250, 0], [0, 0]], [0, 0]]]) add('frontEdge', [p, pv, f], RS.frontEdge);
for (const p of [SQ, TRI, REC]) add('meanOf', [p], RS.meanOf);
// the foot search: the ground is a plane  g(x, y) = g0 + gx * x + gy * y  (or a table)
const GROUNDS = [{ g0: 0 }, { g0: -600 }, { g0: -1500, gx: 0.2 }, { g0: 300, gx: -0.1, gy: 0.05 }, { g0: -400, gy: 0.3 }, { g0: -3000 }, { g0: 5000 }, { g0: 0, gx: 1 }, { none: true }, { g0: -250, gx: 0.05, nullBelow: -500 }, { g0: NaN }];
const groundOf = (G) => (x, y) => { if (G.none) return null; const g = (G.g0 ?? 0) + (G.gx || 0) * x + (G.gy || 0) * y; if (G.nullBelow !== undefined && x < G.nullBelow) return null; return Number.isNaN(g) ? NaN : g; };
const FS = [base({ kind: 'straight', levelStart: [0, 0] }), base({ kind: 'straight', angle: 30, levelStart: [500, 500], width: 1000, tread: 280 }), base({ kind: 'l', levelStart: [0, 0], groundFoot: true }), base({ kind: 'u', turn: 'right', levelStart: [0, 0] }), base({ kind: 'winder', angle: 90 }), base({ kind: 'u', uturn: 'winders', levelStart: [0, 0] }), base({ kind: 'straight', riserMax: 150, tread: 300, levelStart: [0, 0] }), base({ kind: 'l', baseOffset: 5, minRisers: 3, keepAfter: 2, start: [9, 9], levelStart: [0, 0] })];
for (const G of GROUNDS) for (const [i, sp] of FS.entries()) for (const top of [2700, 3300, 1500]) if ((i + top) % 3 !== 1) add('findStairFoot', [sp, top, G], (s, t, g) => RS.findStairFoot(s, t, groundOf(g)));
for (const sp of FS) { add('atLevel', [sp], RS.atLevel); add('turnTreadsOf', [sp], RS.turnTreadsOf); }
for (const [k, u] of [['straight', ''], ['u', 'winders'], ['u', 'landing'], ['winder', ''], ['l', ''], ['spiral', '']]) add('turnTreadsOf', [{ kind: k, uturn: u }], RS.turnTreadsOf);
for (const k of ['straight', 'l', 'u', 'winder', 'spiral', 'curved', '', null, undefined]) add('canFootOnGround', [k], RS.canFootOnGround);
for (const [e, t] of [['res.err.stairshort', 'rise'], ['res.err.stairshort', 'level'], ['res.err.stairshort', undefined], ['other', 'rise'], [undefined, 'rise']]) add('stairErrorKey', [e, t], RS.stairErrorKey);
for (const st of [{ start: [0, 0], angle: 0, turn: 'left' }, { start: [100, 200], angle: 45, turn: 'right' }, { start: [-500, 30], angle: 270 }, { start: [1, 1], turn: 'left', angle: 12.3456 }]) add('defaultArc', [st], RS.defaultArc);
for (const lim of LIMS) add('stairLimits', [lim], (l) => { RS.useStairLimits(l); try { return RS.stairLimits(); } finally { RS.useStairLimits(null); } });
fs.writeFileSync(process.argv[2], JSON.stringify({ generator: 'fp19f2_e_oracle.mjs', cases }));
console.log('cases', cases.length, fs.statSync(process.argv[2]).size);
