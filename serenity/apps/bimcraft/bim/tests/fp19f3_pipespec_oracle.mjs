// The Node oracle for mep/pipe-specs.js (BimCraft 0.17.0) fittings table: cleanSpec, specToCsv, specFromCsv, specElbow, specTee, specReducer,
// hasFittings, specStamp, specBendRadius.
//   node tests/fp19f3_pipespec_oracle.mjs <out-file> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { load, clean } from './fp19f3_lib.mjs';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const P = await load(APP, 'mep/pipe-specs.js');
const sizes = [
  { name: '1', od: 33.4, wall: 3.38, e90: 38.1, teeRun: 29, teeBranch: 29 },
  { name: '2', od: 60.3, wall: 3.91, e90: 76.2, teeRun: 64, teeBranch: 64 },
  { name: '1/2', od: 21.3, wall: 2.77, e90: 38, teeRun: 25, teeBranch: 25 },
  { name: '3', od: 88.9, wall: 5.49, e90: '114,3', teeRun: '86', teeBranch: 86 },
];
const base = { name: 'Steel fit', material: 'steel', sizes };
const raws = [
  base,
  { ...base, pairs: [{ from: '2', to: '1', length: 76, run: 64, branch: 60 }, { from: '1/2', to: '1', length: 51 }, { from: '3', to: '2', run: 80, branch: 76 }] },
  { ...base, pairs: [{ from: '1', to: '2', length: 76 }] },
  { ...base, pairs: [{ from: '1', to: '1', length: 76 }] },
  { ...base, pairs: [{ from: '1', to: '9', length: 76 }] },
  { ...base, pairs: [{ from: '1', to: '2', length: 76 }, { from: '2', to: '1', length: 70 }] },
  { ...base, pairs: [{ from: '1', to: '2', length: -3 }] },
  { ...base, pairs: [{ from: '1', to: '2', length: '' }] },
  { ...base, pairs: [{ from: '1', to: '2' }, 5] },
  { ...base, pairs: [null] },
  { ...base, pairs: Array.from({ length: 241 }, () => ({ from: '1', to: '2', length: 1 })) },
  { ...base, sizes: [{ ...sizes[0], e90: 10 }] },
  { ...base, sizes: [{ ...sizes[0], e90: 16.7 }] },
  { ...base, sizes: [{ ...sizes[0], e90: 16.71 }] },
  { ...base, sizes: [{ ...sizes[0], teeRun: 0 }] },
  { ...base, sizes: [{ ...sizes[0], teeRun: 20001 }] },
  { ...base, sizes: [{ ...sizes[0], teeRun: 'abc' }] },
  { ...base, sizes: [{ ...sizes[0], teeRun: null, e90: undefined, teeBranch: '' }] },
  { ...base, sizes: [{ ...sizes[0], teeRun: NaN }] },
  { ...base, sizes: [{ ...sizes[0], teeBranch: 12.34567 }] },
  { name: 'No table', sizes: [sizes[0]].map(({ name, od, wall }) => ({ name, od, wall })) },
  { name: 'Only pairs', sizes: [{ name: 'a', od: 20, wall: 2 }, { name: 'b', od: 30, wall: 2 }], pairs: [{ from: 'a', to: 'b', length: 40 }] },
  { name: 'Equal od', sizes: [{ name: 'a', od: 20, wall: 2 }, { name: 'b', od: 20, wall: 2.5 }], pairs: [{ from: 'a', to: 'b', run: 40, branch: 30 }] },
];
raws.forEach((r, i) => { if (r.name === 'Steel fit') raws[i] = { ...r, name: 'Steel fit ' + i }; });   // one id each, so the registry holds them all
const cases = [];
const cleaned = [];
raws.forEach((r, i) => { const c = P.cleanSpec(r); cases.push({ fn: 'clean', raw: r, out: clean(c) }); if (c.spec) cleaned.push([i, c.spec]); });
const sizeNames = ['1', '2', '1/2', '3', 'a', 'b', 'zz'];
for (const [i, s] of cleaned) {
  cases.push({ fn: 'csv', raw: raws[i], out: P.specToCsv(s), has: P.hasFittings(s) });
  const back = P.specFromCsv(P.specToCsv(s), { unit: 'mm' });
  cases.push({ fn: 'fromcsv', csv: P.specToCsv(s), unit: 'mm', name: '', out: clean(back) });
  for (const a of sizeNames) {
    cases.push({ fn: 'elbow', raw: raws[i], a, out: clean(P.specElbow(s, a)) });
    for (const b of sizeNames) {
      cases.push({ fn: 'tee', raw: raws[i], a, b, out: clean(P.specTee(s, a, b)) });
      cases.push({ fn: 'reducer', raw: raws[i], a, b, out: clean(P.specReducer(s, a, b)) });
    }
  }
}
// registry: stamp and bend radius
P.setModelSpecs(raws);
for (const [i, s] of cleaned) {
  cases.push({ fn: 'stamp', id: s.id, i, out: P.specStamp(s.id) });
  for (const a of sizeNames) cases.push({ fn: 'bend', id: s.id, size: a, od: 1.315, out: P.specBendRadius({ spec: s.id, size: a, od: 1.315 }) });
}
// hand-made CSV text
const csvs = [
  'Size,OD (mm),Wall (mm),Elbow (mm),Tee run,Tee branch\n1,33.4,3.38,38.1,29,29\n2,60.3,3.91,76.2,64,64\nFrom,To,Reducer (mm),Tee run,Tee branch\n2,1,76,64,60\n',
  '# name: Imp\n# second source: http://example.org/x\n# tees: no\nSize;OD;Wall;e90\n1;1.315 in;0.133 in;1-1/2 in\n',
  'Size,OD,Wall,Elbow\n1,33.4,3.38,abc\n',
  'Size,OD,Wall\n1,33.4,3.38\nFrom,To,Reducer\n2,1,x\n',
  'Size,OD,Wall\n1,33.4,3.38\n2,60.3,3.91\nFrom,To,Reducer (in),Tee run (mm)\n2,1,3,64\n,,,\n1,2,1.5,\n',
  'Size,OD,Wall,Run,Branch\n1,33.4,3.38,29,29\n',
];
for (const c of csvs) for (const unit of ['mm', 'in']) cases.push({ fn: 'fromcsv', csv: c, unit, name: 'N', out: clean(P.specFromCsv(c, { unit, name: 'N' })) });
fs.writeFileSync(path.resolve(process.argv[2]), JSON.stringify(cases));
console.log(cases.length);
