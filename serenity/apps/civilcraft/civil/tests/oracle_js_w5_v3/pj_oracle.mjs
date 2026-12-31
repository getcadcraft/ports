// APP=<0.17.0 app folder> node --import ../oracle_js_w4_v4/loader.mjs pj_oracle.mjs > ../../../io-civil/tests/data/pretty_json_parts_oracle.json   (APP defaults to ./app; run from tests/oracle_js_w5_v3)
// ifc-native.js prettyJsonParts(project, obj) (not exported: this script imports a copy of the file with one export line added, in a temporary folder
// that links every other file of the app): the project file written with the points row by row, for no points, a few awkward ones and more than one
// block (4096 rows); the text is given as its length, hash64 and first and last characters (the whole text is megabytes).
import { resolve, join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { readFileSync, writeFileSync, mkdtempSync, readdirSync, symlinkSync } from 'node:fs';
import { tmpdir } from 'node:os';
const APP = resolve(process.env.APP || './app');
const tmp = mkdtempSync(join(tmpdir(), 'ccn-'));
for (const f of readdirSync(APP)) if (f !== 'ifc-native.js') symlinkSync(join(APP, f), join(tmp, f));
writeFileSync(join(tmp, 'ifc-native.js'), readFileSync(join(APP, 'ifc-native.js'), 'utf8') + '\nexport { prettyJsonParts };\n');
const imp = (f) => import(pathToFileURL(resolve(tmp, f)).href);
const I = await imp('i18n.js'); I.init({ strings: JSON.parse(readFileSync(resolve(APP, 'lang/en.json'), 'utf8')) });
const PJ = await imp('project.js'), NA = await imp('ifc-native.js');
const cases = [];
const big = []; for (let i = 0; i < 4200; i++) big.push({ n: 'P' + i, x: 1000 + i * 0.5, y: 2000 - i * 0.25, z: i % 7 === 0 ? null : 100 + (i % 13) / 10, d: i % 5 === 0 ? 'TREE' : 'G' });
const sets = {
  none: [],
  few: [{ n: '1', x: 0, y: 0, z: 100, d: 'G' }, { n: 'a "q" \\ b', x: -1.5e-7, y: 1e21, z: null, d: 'Ünï\u2028code' }, { n: '3', x: 12345.678901234567, y: -0, z: 0.1, d: '', blk: { name: 'Tree', rot: 30 } }, { n: '4', x: 5, y: 6, z: 7, d: 'x\ny\ttab' }],
  big,
};
for (const [name, pts] of Object.entries(sets)) {
  const p = new PJ.Project();
  p.state.name = 'Parts ' + name;
  p.setPoints(pts, 'ground');
  const obj = p.toJSON({ pointsAs: null });
  obj.saved = '2026-01-02T03:04:05.000Z';
  const { saved, ...rest } = obj;
  const t = NA.prettyJsonParts(p, { ...rest, saved }).string();
  cases.push({ name, points: pts, obj: { ...rest, saved }, len: t.length, hash: NA.hash64(t), head: t.slice(0, 400), tail: t.slice(-300) });
}
console.log(JSON.stringify({ cases }));
