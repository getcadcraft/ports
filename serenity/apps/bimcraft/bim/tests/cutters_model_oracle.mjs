// The Node oracle for the rules and numbers of cutters-model.js (BimCraft 0.17.0): frameOf, sleeveSize, profilePoints, cornersOf (not "from
// a solid"), ptsText, ptsOf, check. Writes tests/data/cutters_model_oracle.json.
//   node tests/cutters_model_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
import { boot, clean, quiet } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const C = await B.imp('cutters-model.js');
{
  const src = fs.readFileSync(path.join(B.APP, 'cutters-model.js'), 'utf8').replace(/(from|import) '\.\/([^']+)'/g, (m, k, f) => `${k} '${pathToFileURL(path.join(B.APP, f)).href}'`) + '\nexport { ptsText, ptsOf, check };\n';
  fs.writeFileSync(path.join(process.argv[3], '_cutters_priv17.mjs'), src);
}
const P = await import(pathToFileURL(path.resolve(process.argv[3], '_cutters_priv17.mjs')).href);
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const tryit = (fn) => { try { return { ok: clean(quiet(fn)) }; } catch (e) { return { threw: String(e.message) }; } };
let seed = 5; const rnd = () => { seed = (seed * 1664525 + 1013904223) >>> 0; return seed / 4294967296; };
const cases = { frame: [], sleeve: [], profile: [], corners: [], pts: [], ptsOf: [], check: [] };
const angs = [[0, 0, 0], [90, 0, 0], [0, 90, 0], [0, 0, 90], [30, 45, 60], [-15, 200, 359.5], [180, 180, 180], [0.1, 0.2, 0.3], [90, 90, 90]];
for (const a of angs) for (const o of [[0, 0, 0], [1000, -2500.5, 3000]]) cases.frame.push({ origin: o, angles: a, out: clean(C.frameOf(o, a)) });
for (let i = 0; i < 40; i++) cases.frame.push({ origin: [rnd() * 5000, rnd() * 5000, rnd() * 3000], angles: [rnd() * 720 - 360, rnd() * 720 - 360, rnd() * 720 - 360], out: null }), cases.frame[cases.frame.length - 1].out = clean(C.frameOf(cases.frame[cases.frame.length - 1].origin, cases.frame[cases.frame.length - 1].angles));
const shapes = [
  { shape: 'box', width: 600, depth: 400, height: 2000 }, { shape: 'cylinder', diameter: 150, height: 300 }, { shape: 'outline', height: 500, points: [[0, 0], [1000, 0], [1000, 500], [0, 500]] }, { shape: 'outline', height: 500, points: [[-300, -200], [400, 100], [100, 700]] },
  { shape: 'box', width: 0, depth: 0, height: 10 }, { shape: 'cylinder', diameter: 0.5, height: 1 },
];
for (const s of shapes) for (const cl of [undefined, 0, 10, 25]) cases.sleeve.push({ c: s, clearance: cl ?? null, out: tryit(() => C.sleeveSize(s, cl)) });
for (const s of shapes) cases.profile.push({ c: s, out: tryit(() => C.profilePoints(s)) });
for (const s of shapes) for (const a of angs.slice(0, 6)) { const M = C.frameOf([100, 200, 300], a); cases.corners.push({ c: s, M, out: tryit(() => C.cornersOf(s, M)) }); }
for (const p of [[[0, 0], [1.23456, 2.00049], [1e-7, -3.5]], [], [[1000.0005, 0.0004]], [[-0.0005, 12345678.9]], [[0.5, 0.5]], [[1e21, 1]]]) cases.pts.push({ p, out: tryit(() => P.ptsText(p)) });
for (const s of ['0,0;1,2;3.5,-4', '', 'a,b;1,2', '1,2,3;4,5', ';;1,1;', '1e3,2;  3 , 4', 'Infinity,1;2,3', '1,;2,3', ',1;2,3', undefined, null]) cases.ptsOf.push({ s: s ?? null, out: tryit(() => P.ptsOf(s)) });
const sq = [[0, 0], [100, 0], [100, 100], [0, 100]];
const specs = [
  { shape: 'box', width: 100, depth: 100, height: 100 }, { width: 100, depth: 100, height: 100 }, { shape: 'weird', width: 100, depth: 100, height: 100 }, { shape: 'box', width: 0, depth: 100, height: 100 }, { shape: 'box', width: 100, depth: 100, height: 0 },
  { shape: 'box', width: '100', depth: '100', height: '100' }, { shape: 'box', height: 100 }, { shape: 'cylinder', diameter: 50, height: 100 }, { shape: 'cylinder', diameter: 0, height: 100 }, { shape: 'cylinder', height: 100 },
  { shape: 'solid', source: 'abc' }, { shape: 'solid' }, { shape: 'solid', source: 'x', height: -5 },
  { shape: 'outline', height: 100, points: sq }, { shape: 'outline', height: 100, points: [...sq].reverse() }, { shape: 'outline', height: 100, points: [[0, 0], [100, 100], [100, 0], [0, 100]] }, { shape: 'outline', height: 100, points: [[0, 0], [100, 0]] },
  { shape: 'outline', height: 100, points: [[0, 0], [5, 0], [5, 5], [0, 5]] }, { shape: 'outline', height: 100, points: [['0', '0'], ['100', '0'], ['100', '100']] }, { shape: 'outline', height: 100 }, { shape: 'outline', height: 100, points: [[0, 0], [10, 0], [10, 10], [0, 10], [0, 0]] },
  { shape: 'outline', height: 100, points: [[0, 0], [100, 0], [100, 100], [50, 50], [0, 100]] },
];
for (const s of specs) cases.check.push({ spec: s, out: tryit(() => P.check(s)) });
fs.writeFileSync(path.join(out, 'cutters_model_oracle.json'), JSON.stringify({ cases }));
console.log('bytes', fs.statSync(path.join(out, 'cutters_model_oracle.json')).size, Object.entries(cases).map(([k, v]) => k + ':' + v.length + '/' + v.filter((c) => c.out?.threw).length).join(' '));
