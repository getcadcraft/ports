// Node oracle for plainbearing.js (0.17.0).
//   node tests/plainbearing_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/plainbearing_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const PB = await import(pathToFileURL(path.join(appDir, 'plainbearing.js')).href);
const plain = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const cases = [];
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : plain(v) }; } catch (e) { return { err: String(e.message) }; } };
const C = (op, f, fn) => cases.push({ op, f: plain(f), out: run(fn) });
const base = { bore: 8, od: 22, width: 7, clearance: 0.3, ridge: 1.2, chamfer: 0.5, wall: 2 };
const variants = [{}, { bore: 10, od: 26, width: 8 }, { bore: 12, od: 28, width: 8 }, { bore: 15, od: 32, width: 9 }, { bore: 20, od: 42, width: 12 }, { bore: 8, od: 22, width: 7.5 }, { bore: 9, od: 22, width: 7 }];
for (const [k, vs] of Object.entries({ bore: [0, -1, 1, 8, 30, NaN, Infinity, '8', null], od: [0, 10, 12, 16.9, 17, 22, 40, NaN, null], width: [0, 1, 3, 7, 30], clearance: [-0.1, 0, 0.05, 0.1, 0.099999999, 0.3, 1, 2, 5], ridge: [0, 0.2, 0.3, 0.31, 1, 1.2, 2, 2.4, 2.5, 3, 5], chamfer: [0, 0.5, 1, 1.5, 2, 3, 9], wall: [0, 0.5, 1, 2, 3, 5, 10] })) for (const v of vs) variants.push({ [k]: v });
for (const o of [{ clearance: 0.1, ridge: 0.5 }, { clearance: 0.5, ridge: 0.6, od: 30 }, { od: 30, wall: 4 }, { od: 18, bore: 6, wall: 1.5 }, { width: 14, ridge: 5 }, { ridge: 1.6, width: 8 }]) variants.push(o);
for (const v of variants) {
  const f = { ...base, ...v };
  C('plainProblem', f, () => PB.plainProblem(f));
  if (!Object.values(f).every((x) => typeof x === 'number' && Number.isFinite(x))) continue;   // a null or a text in a sum is the JS's own coercion: only the refusal is compared
  C('plainGeometry', f, () => PB.plainGeometry(f));
  C('plainSections', f, () => PB.plainSections(f));
  C('plainFacts', f, () => PB.plainFacts(f));
  C('plainSizeOf', f, () => PB.plainSizeOf(f));
}
for (const f of [{ ...base, wall: undefined }, { ...base, ridge: undefined }, {}]) C('plainProblem', f, () => PB.plainProblem(f));
for (const s of PB.PLAIN_SIZES) C('plainSizeId', { s }, () => PB.plainSizeId(s));
C('consts', {}, () => ({ PLAIN_MIN_GAP: PB.PLAIN_MIN_GAP, PLAIN_MIN_BEHIND: PB.PLAIN_MIN_BEHIND, PLAIN_DEFAULTS: PB.PLAIN_DEFAULTS, PLAIN_SIZES: PB.PLAIN_SIZES }));
for (const part of [{ features: [] }, { features: [{ type: 'hardware', kind: 'knob' }] }, { features: [{ type: 'hardware', kind: 'plainbearing' }] }, { features: [{ type: 'extrude', kind: 'plainbearing' }] }]) C('usesPlainBearing', part, () => PB.usesPlainBearing(part));
console.log(JSON.stringify({ cases }));
