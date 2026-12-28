// The Node oracle for dim-ends.js (BimCraft 0.17.0): cleanEnds, setActiveDrawing / activeEnds / dashFor / hasDash / applyDashes, endShape.
//   node tests/fp19f3_dimends_oracle.mjs <out-file> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { load, clean } from './fp19f3_lib.mjs';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const D = await load(APP, 'dim-ends.js');
const cases = [];
const cleanIn = [undefined, null, {}, { kind: 'arrow' }, { kind: 'dot', size: 3 }, { kind: 'open', size: '4.456' }, { kind: 'bogus', size: 2 }, { kind: 'tick', size: 0 }, { kind: 'tick', size: -3 }, { kind: 'arrow', size: 0.1 }, { kind: 'arrow', size: 99 },
  { kind: 'dot', size: null }, { kind: 'dot', size: true }, { kind: 'dot', size: [] }, { kind: 'dot', size: [7] }, { kind: 'dot', size: 'x' }, { kind: 'dot', size: 1e-9 }, { kind: 'dot', size: 5.005 }, { kind: ['tick'] }, 5, 'arrow', []];
for (const e of cleanIn) cases.push({ fn: 'cleanEnds', e: e === undefined ? { $undef: 1 } : e, out: clean(D.cleanEnds(e)) });
const drawings = [undefined, null, {}, { ends: { kind: 'arrow', size: 2 } }, { ends: 0 }, { ends: { kind: 'dot' }, dashes: { hidden: 3, center: [8, 2], zero: 0 } }, { dashes: 5 }, { dashes: 'abc' }, { dashes: [1, 2] }, { ends: 'x', dashes: { hidden: 2 } }];
const items = () => [{ t: 'line', lk: 'hidden', dash: 5 }, { t: 'line', lk: 'hidden', dash: 5, ownDash: true }, { t: 'line', lk: 'hidden' }, { t: 'line', dash: 5 }, { t: 'text', lk: 'hidden', dash: 5 }, { t: 'line', lk: 'center', dash: 1 }, { t: 'line', lk: 'zero', dash: 1 }, { t: 'line', lk: 'other', dash: 1 }, { t: 'line', lk: 7, dash: 1 }];
for (const d of drawings) {
  D.setActiveDrawing(d);
  const its = items();
  D.applyDashes(its);
  cases.push({ fn: 'drawing', d: d === undefined ? { $undef: 1 } : d, ends: clean(D.activeEnds()), dash: ['hidden', 'center', 'zero', 'x'].map((k) => clean([D.dashFor(k, 9), D.hasDash(k)])), items: clean(its), in: items() });
}
const ends = [];
for (const kind of ['tick', 'arrow', 'open', 'dot', 'bogus']) for (const into of [1, -1]) for (const unit of [1, 0.35, 2.5]) {
  const u = [0.6, 0.8], n = [-0.8, 0.6], q = [123.4, -56.7];
  ends.push({ kind, size: 2.5, q, u, n, into, unit, out: clean(D.endShape(kind, 2.5, q, u, n, into, unit)) });
}
ends.push({ kind: 'arrow', size: 1, q: [0, 0], u: [1, 0], n: [0, 1], into: undefined, unit: undefined, out: clean(D.endShape('arrow', 1, [0, 0], [1, 0], [0, 1])) });
fs.writeFileSync(path.resolve(process.argv[2]), JSON.stringify({ cases, ends }));
console.log(cases.length, ends.length);
