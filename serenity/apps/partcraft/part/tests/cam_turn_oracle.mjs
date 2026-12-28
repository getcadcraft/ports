// The Node oracle for the stand-alone parts of cam-turn.js (PartCraft 0.17.0): spunProfile, toolShape, dropShape, LatheStock
// (stamp, sweep, volume, gouges, maxIn), findGrooves, latheState, isLatheTool and the private thin2, undercut, dropFor,
// outline. The module is copied to the OS temp directory with its imports made absolute and the private names exported; the
// JS under test is unchanged. Meshes are turned solids made here (rings of 20 points, Float32 positions as the kernel's mesh
// has them). Long arrays are summarised. Writes tests/data/cam_turn_oracle.json, read by tests/cam_turn_oracle.rs.
//   node tests/cam_turn_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_turn_oracle.json
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node cam_turn_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const langDir = new URL('../lang/', import.meta.url);
const I18N = await import(new URL('i18n.js', appDir).href);
I18N.init({ locale: 'en', strings: { ...JSON.parse(readFileSync(new URL('0.14.0/en.json', langDir), 'utf8')), ...JSON.parse(readFileSync(new URL('en.json', langDir), 'utf8')) } });
let src = readFileSync(new URL('cam-turn.js', appDir), 'utf8').replace(/from '\.\/([^']+)'/g, (m, f) => `from '${new URL(f, appDir).href}'`) + '\nexport { thin2, undercut, dropFor, outline };\n';
const dir = mkdtempSync(join(tmpdir(), 'ct-'));
const file = join(dir, 'cam-turn-copy.mjs');
writeFileSync(file, src);
const T = await import('file://' + file);
const sm = (a) => { const f = Array.from(a); const fin = f.filter(Number.isFinite); return { n: f.length, nInf: f.length - fin.length, sum: fin.reduce((q, v) => q + v, 0), wsum: fin.reduce((q, v, i) => q + v * (i % 17), 0), head: f.slice(0, 4), tail: f.slice(-4) }; };
const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? '$undef' : typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? '$NaN' : x > 0 ? '$Inf' : '$-Inf') : (x instanceof Float64Array || x instanceof Float32Array ? Array.from(x) : x))) ?? 'null');
const cases = [];
const run = (fn, input, f) => { let out; try { out = { ok: f() }; } catch (e) { out = { error: e.message }; } cases.push({ fn, input: enc(input), out: enc(out) }); };

// ---- turned solids: profile = [[z, r] ...] from the back to the front; 20 points per ring, caps at both ends
const turned = (prof, cx = 0, cy = 0, sides = 20, flip = false) => {
  const pos = [], idx = [];
  for (const [z, r] of prof) for (let s = 0; s < sides; s++) { const a = (2 * Math.PI * s) / sides; pos.push(cx + r * Math.cos(a), cy + r * Math.sin(a), z); }
  const rings = prof.length;
  for (let k = 0; k + 1 < rings; k++) for (let s = 0; s < sides; s++) { const a = k * sides + s, b = k * sides + ((s + 1) % sides), c = (k + 1) * sides + s, d = (k + 1) * sides + ((s + 1) % sides); idx.push(a, b, d, a, d, c); }
  pos.push(cx, cy, prof[0][0]); const bc = rings * sides; pos.push(cx, cy, prof[rings - 1][0]); const tc = bc + 1;
  for (let s = 0; s < sides; s++) { idx.push(bc, ((s + 1) % sides), s); const o = (rings - 1) * sides; idx.push(tc, o + s, o + ((s + 1) % sides)); }
  if (flip) for (let i = 0; i < idx.length; i += 3) { const t = idx[i + 1]; idx[i + 1] = idx[i + 2]; idx[i + 2] = t; }
  return { mesh: { positions: Float32Array.from(pos), indices: Uint32Array.from(idx) } };
};
const profs = {
  stepped: [[-20, 8], [-12, 8], [-12, 12], [-5, 12], [-5, 9], [0, 9], [0, 6]],
  grooved: [[-30, 10], [-20, 10], [-20, 6], [-14, 6], [-14, 10], [-8, 10], [-8, 7], [-5, 7], [-5, 10], [0, 10]],
  cone: [[-25, 5], [-10, 12], [0, 14]],
  plain: [[-20, 10], [0, 10]],
  dove: [[-30, 10], [-18, 10], [-20, 6], [-12, 6], [-14, 10], [0, 10]],
};
const models = {};
for (const [n, p] of Object.entries(profs)) models[n] = turned(p, 1, 2);
models.flipped = turned(profs.grooved, 1, 2, 20, true);
const under = turned([[-30, 10], [-20, 10], [-20, 6], [-14, 6], [-14, 10], [-8, 10]], 0, 0);
models.under = under;
models.dove = turned(profs.dove, 1, 2);
models.doveFlip = turned(profs.dove, 1, 2, 20, true);
const meshes = {};
for (const [n, m] of Object.entries(models)) meshes[n] = { positions: Array.from(m.mesh.positions), indices: Array.from(m.mesh.indices) };
run('meshes', {}, () => meshes);
const profOf = (m, c, zA, zB, dz) => T.spunProfile(m, c, zA, zB, dz);
const summP = (p) => ({ z0: p.z0, dz: p.dz, n: p.n, r: sm(p.r) });
for (const [n, m] of Object.entries(models)) for (const dz of [0.1, 0.25, 0.5]) run('spunProfile', { n, dz }, () => summP(profOf(m, [1, 2], -35, 2, dz)));
run('spunProfile', { n: 'stepped', dz: 1, off: true }, () => summP(profOf(models.stepped, [1, 2], -8, -3, 1)));

// ---- tools
const tools = {
  turn: { id: 't1', kind: 'turn', d: 10, cornerR: 0.4, lead: 93, angle: 55 }, turnSharp: { id: 't2', kind: 'turn', d: 10, cornerR: 0.8, lead: 80, angle: 35 }, turnOpen: { id: 't3', kind: 'turn', d: 10, cornerR: 0.2, lead: 95, angle: 30 }, turn179: { id: 't4', kind: 'turn', d: 10, cornerR: 0.4, lead: 179, angle: 0 },
  groove: { id: 'g1', kind: 'groove', d: 3, cornerR: 0.5 }, grooveSq: { id: 'g2', kind: 'groove', d: 2.5, cornerR: 0 }, grooveNoR: { id: 'g3', kind: 'groove', d: 2.5 }, grooveBig: { id: 'g4', kind: 'groove', d: 2, cornerR: 5 }, drill: { id: 'd1', kind: 'drill', d: 8 }, mill: { id: 'm1', kind: 'flat', d: 6 },
};
run('tools', {}, () => tools);
for (const [n, tool] of Object.entries(tools)) {
  run('isLatheTool', { n }, () => T.isLatheTool(tool));
  if (n === 'mill') continue;
  for (const grow of [undefined, 0, 0.3]) {
    run('toolShape', { n, grow }, () => {
      const s = grow === undefined ? T.toolShape(tool) : T.toolShape(tool, grow);
      return { kind: s.kind, w: s.w, rn: s.rn, tip: s.tip, uMin: s.uMin, uMax: s.uMax, b: [-8, -3, -1.5, -1, -0.5, -0.2, 0, 0.2, 0.5, 1, 1.25, 1.5, 2, 3, 6].map((u) => s.b(u)) };
    });
  }
}
// ---- dropShape / dropFor
const lathes = {};
for (const [n, m] of Object.entries(models)) lathes[n] = { c: [1, 2], prof: profOf(m, [1, 2], -35, 2, 0.25) };
for (const [mn, L] of Object.entries(lathes)) for (const tn of ['turn', 'turnSharp', 'turnOpen', 'groove', 'grooveSq', 'drill']) for (const grow of [0, 0.3]) {
  if (mn !== 'grooved' && mn !== 'stepped' && tn !== 'turn') continue;
  run('dropShape', { mn, tn, grow }, () => sm(T.dropShape(L.prof, T.toolShape(tools[tn], grow))));
}
// ---- LatheStock
const stockRun = (mn, tn, moves, rStock = 14, zTop = 0) => {
  const L = lathes[mn], S = new T.LatheStock(L.prof, rStock, zTop), sh = T.toolShape(tools[tn]);
  for (const [a, b] of moves) S.sweep(sh, a, b);
  return S;
};
const moveSets = {
  face: [[[1, 14], [1, 0]], [[0.5, 13], [0.5, 0]]],
  turnDown: [[[0, 16], [0, 11]], [[0, 11], [-12, 11]], [[-12, 11], [-12, 14]], [[-12, 9.2], [-30, 9.2]]],
  gouge: [[[0, 5], [-25, 5]]],
  groove: [[[-17, 12], [-17, 5]], [[-17, 5], [-17, 12]]],
  empty: [],
};
run('moveSets', {}, () => moveSets);
for (const [mn, tn, ms, rStock, zTop] of [['stepped', 'turn', 'face', 14, 0], ['stepped', 'turn', 'turnDown', 14, 0], ['grooved', 'turn', 'gouge', 14, 0], ['grooved', 'groove', 'groove', 12, 0], ['cone', 'turnSharp', 'turnDown', 16, -2], ['plain', 'turnOpen', 'face', 12, 0], ['stepped', 'turn', 'empty', 14, -6]]) {
  run('latheStock', { mn, tn, ms, rStock, zTop }, () => { const S = stockRun(mn, tn, moveSets[ms], rStock, zTop); return { S: sm(S.S), volume: S.volume(), gouges: sm(S.gouges().flat()), gouges2: S.gouges(0.5).length, maxIn: [[-10, 3], [0, 0.5], [-20, 8], [-40, 2], [5, 1]].map(([z, h]) => S.maxIn(z, h)), kOf: [-100, -10, 0, 1, 10].map((z) => S.kOf(z)), zOf: [0, 5, 100].map((k) => S.zOf(k)) }; });
}
run('stamp', { one: true }, () => { const S = new T.LatheStock(lathes.stepped.prof, 14, 0), sh = T.toolShape(tools.turn); S.stamp(sh, -6, 10); S.stamp(sh, -6, 3); S.stamp(sh, -100, 3); return sm(S.S); });
// ---- grooves
for (const [mn, bottom, top, minDepth] of [['grooved', -30, 0, 1], ['grooved', -30, 0, 5], ['grooved', -18, -6, 0.5], ['stepped', -20, 0, 0.5], ['cone', -25, 0, 0.1], ['plain', -20, 0, 0.1], ['grooved', -10, -9, 0], ['grooved', 5, 6, 1], ['under', -30, -8, 1]]) run('findGrooves', { mn, bottom, top, minDepth }, () => T.findGrooves(lathes[mn].prof, bottom, top, minDepth));
for (const mn of ['under', 'grooved', 'flipped', 'dove', 'doveFlip']) for (const g of [{ za: -20, zb: -14, level: 10, floor: 6 }, { za: -8, zb: -5, level: 10, floor: 7 }, { za: -30, zb: -28, level: 10, floor: 9 }, { za: -20, zb: -12, level: 10, floor: 6 }]) run('undercut', { mn, g }, () => T.undercut(models[mn], [1, 2], g));
// ---- thin2 / outline / dropFor
for (const n of [0, 2, 3, 12, 60]) for (const eps of [0, 0.01, 0.5]) { const pts = Array.from({ length: n }, (_, i) => [-i * 0.4, 5 + Math.floor(i / 7) * 0.8 + (i % 3) * 0.002]); run('thin2', { pts, eps }, () => T.thin2(pts, eps)); }
run('thin2', { same: true }, () => T.thin2([[1, 1], [1, 1], [1, 1], [1, 1]], 0.1));
// ---- latheState and the things made from it
const mkCtx = (mn, stock, extra = {}) => ({ shared: {}, model: { ...models[mn], stock, top: 0, bottom: -20, ...extra } });
const cyl = { kind: 'cylinder', c: [1, 2], r: 13, min: [-12, -11, -32], max: [14, 15, 2] }, bx = { kind: 'box', min: [-12, -11, -32], max: [14, 15, 2] };
run('latheStateIn', {}, () => ({ cyl, bx }));
for (const [mn, sn, extra] of [['stepped', 'cyl', {}], ['grooved', 'bx', {}], ['cone', 'cyl', { top: 0, bottom: -25 }], ['plain', 'bx', { bottom: -5 }]]) {
  const st = sn === 'cyl' ? cyl : bx;
  run('latheState', { mn, sn, extra }, () => {
    const ctx = mkCtx(mn, st, extra);
    const L = T.latheState(ctx);
    const again = T.latheState(ctx) === L;
    const rc = T.dropFor(L, tools.turn, 0.2), rc2 = T.dropFor(L, { ...tools.turn }, 0.2);
    const o = T.outline(L, rc, -25, 0.02), o2 = T.outline(L, T.dropFor(L, tools.groove, 0), -5, 0.1);
    return { c: L.c, rStock: L.rStock, n: L.prof.n, dz: L.prof.dz, z0: L.prof.z0, r: sm(L.prof.r), S: sm(L.stock.S), top: L.top, bottom: L.bottom, stockTop: L.stockTop, box: L.box, again, same: rc === rc2, drops: L.drops.size, rc: sm(rc), outline: sm(o.flat()), outlineN: o.length, outline2: sm(o2.flat()), outline2N: o2.length };
  });
}
// stock0 and mainModel
run('latheState', { mn: 'stepped', sn: 'stock0' }, () => { const ctx = { shared: {}, mainModel: { ...models.stepped, stock: bx, stock0: cyl, top: 0, bottom: -20 }, model: { stock: bx } }; const L = T.latheState(ctx); return { c: L.c, rStock: L.rStock, n: L.prof.n, box: L.box, stockTop: L.stockTop }; });
writeFileSync(outArg, JSON.stringify(cases));
console.log(cases.length, 'cases');
