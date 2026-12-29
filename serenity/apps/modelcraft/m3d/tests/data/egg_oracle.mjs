// node egg_oracle.mjs > egg_oracle.json   (env JSAPP = the ModelCraft 0.17.0 app folder; default ./app)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const app = path.resolve(process.env.JSAPP || './app');
const E = await import(pathToFileURL(path.join(app, 'shapes-shelf-egg.js')).href);
const D = { radius: 0.35, height: 1, make: 0, hollow: 0, wall: 0.0016, split: 0, joint: 0, clearance: 0.0002, edge: 0, teeth: 12, toothd: 0.004, base: 0, basew: 0.4, hole: 0, holed: 0.003 };
const cases = {
  plain: {}, hollow: { hollow: 1 }, base: { base: 1 }, hole: { hole: 1 }, baseHole: { base: 1, hole: 1 }, hollowAll: { hollow: 1, base: 1, hole: 1 },
  hollowThick: { hollow: 1, wall: 0.05 },
  h0: { make: 1 }, h0base: { make: 1, base: 1, hole: 1, holed: 0.01 }, h1: { make: 1, joint: 1 }, h1slit: { make: 1, joint: 1, wall: 0.002 }, h1all: { make: 1, joint: 1, wall: 0.003, base: 1, hole: 1 },
  h2: { make: 1, joint: 2 }, h2base: { make: 1, joint: 2, base: 1, wall: 0.002 },
  c0: { make: 1, edge: 1 }, c1: { make: 1, edge: 1, joint: 1, teeth: 5, toothd: 0.01 }, c0t40: { make: 1, edge: 1, teeth: 40, toothd: 0.0005, clearance: 0.001 }, c1slit: { make: 1, edge: 1, joint: 1, wall: 0.0025 },
  split5: { make: 1, split: 0.5, joint: 1 }, split3t: { make: 1, split: 0.3, joint: 2 },
  small: { make: 1, radius: 0.01, height: 0.03 }, smallHollow: { hollow: 1, radius: 0.004, height: 0.01 },
  autoSplit: { make: 1, split: 0.9 }, autoSplit2: { make: 1, split: 0.05, joint: 1 },
  threadcrack: { make: 1, edge: 1, joint: 2 }, bigHole: { hole: 1, holed: 0.5 }, baseHoleBad: { base: 1, hole: 1, holed: 0.3, basew: 0.1 },
  sm1: { make: 1, radius: 0.02, height: 0.05, wall: 0.006 }, sm2: { make: 1, joint: 1, radius: 0.03, height: 0.1, wall: 0.008 }, sm3: { make: 1, split: 0.97 }, sm4: { hollow: 1, radius: 0.02, height: 0.05, wall: 0.0065 }, sm5: { make: 1, radius: 0.1, height: 0.3, wall: 0.02, joint: 2 }, sm6: { make: 1, split: 0.1, radius: 0.1, height: 0.3, wall: 0.004 },
  smallA: { make: 1, radius: 0.0055, height: 0.0165, edge: 1 }, smallB: { make: 1, radius: 0.0055, height: 0.0165, edge: 1, base: 1 }, splitA: { make: 1, radius: 0.006, height: 0.018, split: 0.95 }, splitB: { make: 1, radius: 0.006, height: 0.018, split: 0.5, joint: 2 }, holeA: { hollow: 1, radius: 0.0055, height: 0.0165, hole: 1 }, wallA: { make: 1, radius: 0.0055, height: 0.0165, wall: 0.002 },
  tiny: { make: 1, radius: 0.02, height: 0.06, wall: 0.0008 }, flat: { hollow: 1, radius: 1, height: 0.2 },
};
const fnv = (faces) => { let h = 2166136261; for (const f of faces) { h = Math.imul(h ^ f.length, 16777619) >>> 0; for (const i of f) h = Math.imul(h ^ i, 16777619) >>> 0; } return h; };
const mesh = (m) => {
  const s = [0, 0, 0, 0];
  m.pts.forEach(([x, y, z], i) => { s[0] += x * (1 + (i % 5)); s[1] += y * (1 + (i % 7)); s[2] += z * (1 + (i % 3)); s[3] += Math.abs(x) + Math.abs(y) + Math.abs(z); });
  const hist = {}; for (const f of m.faces) hist[f.length] = (hist[f.length] || 0) + 1;
  return { np: m.pts.length, nf: m.faces.length, sharp: m.sharp, fnv: fnv(m.faces), sums: s, hist, first: m.pts.slice(0, 3), last: m.pts.slice(-3) };
};
const KEYS = ['R', 'H', 'halves', 'hollow', 'w', 'hr', 'joint', 'cracked', 'zBase', 'zi0', 'zi1', 'split', 'amp', 'zLo', 'zHi', 'c', 'pitch', 'depth', 'bead', 'collarH', 'top', 'ledge', 'tc', 'ro', 'rci', 'slits', 'zCh'];
const out = { plain: {}, plan: {}, solid: {}, crack: {}, sizes: D, cases };
for (const [k, o] of Object.entries(cases)) {
  const p = { ...D, ...o };
  out.plain[k] = E.eggPlain(p);
  const q = E.eggPlan(p);
  const pl = { problem: q.problem === undefined ? 'undef' : q.problem };
  for (const f of KEYS) pl[f] = q[f];
  pl.rin = typeof q.rin === 'function' ? [q.rin(0.3), q.rin(0.5), q.rin(0.9)] : null;
  out.plan[k] = pl;
  if (!E.eggPlain(p)) { try { out.solid[k] = mesh(E.eggSolid(p)); } catch (e) { out.solid[k] = { threw: String(e.message).slice(0, 40) }; } }
}
for (const [t, d] of [[12, 0.004], [5, 1], [40, 0.0005], [1, 0.1], [3, 0]]) out.crack[t + ',' + d] = E.crackLine(t, d);
out.consts = [E.EGG_SIDES, E.EGG_WHOLE_SIDES];
console.log(JSON.stringify(out, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? String(v) : v)));
