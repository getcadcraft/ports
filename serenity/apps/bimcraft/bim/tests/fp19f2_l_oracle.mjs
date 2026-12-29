// The Node oracle for the plain-data functions of views-model.js (BimCraft 0.17.0): parseViewKey, checkRange, cropOf, calloutsInside, parseChoice.
//   node tests/fp19f2_l_oracle.mjs <out-file> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const VM = await import(pathToFileURL(path.join(APP, 'views-model.js')).href);
const line = fs.readFileSync(path.join(APP, 'views-model.js'), 'utf8').split('\n').find((l) => l.startsWith('const parseChoice'));
const PC = await import('data:text/javascript,' + encodeURIComponent(`${line}\nexport { parseChoice };`));
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const cases = [];
const add = (fn, args, f) => { let out; try { out = clean(f(...JSON.parse(JSON.stringify(args)))); } catch (e) { out = { $throws: true, key: e.key ?? null }; } cases.push({ fn, args, out }); };
for (const k of ['plan:abc', 'rcp:x', 'callout:callout-1', 'section:s', 'elevation:north', 'elevation:up', 'elevation:', 'plan:', 'x:y', '', null, undefined, 5, 'plan:a:b', 'plan:a\nb', 'elevation:south', 'drafting:drafting-1', 'PLAN:abc']) add('parseViewKey', [k ?? null], VM.parseViewKey);
const RS = [{ bottom: 0, cut: 1200, top: 3000, depth: 0 }, { bottom: 0, cut: 3000, top: 0, depth: 100 }, { bottom: 100, cut: 50, top: 3000, depth: 0 }, { bottom: 0, cut: 4000, top: 3000, depth: 0 }, { bottom: 0, cut: 1200, top: 3000, depth: -1 }, { bottom: 0, cut: 1200, top: 0, depth: 0 }, { bottom: 0, cut: 'x', top: 3000, depth: 0 }, { bottom: 0, cut: 1200, top: 3000 }, { bottom: -500, cut: 0, top: 2000, depth: 500 }, { bottom: 0, cut: 3000, top: 3000, depth: 0 }];
for (const r of RS) for (const h of [undefined, 3000, 2500, 0]) add('checkRange', [r, h ?? null], (a, b) => VM.checkRange(a, b ?? undefined));
for (const c of [[0, 0, 1000, 1000], [1000, 1000, 0, 0], [0, 0, 99, 1000], [0, 0, 100, 100], [0, 0, 0, 0], [1, 2, 3], [0, 0, 1000, 1000, 5], 'x', null, ['0', '0', '500', '500'], [0, 0, 'a', 1000], [0, 0, null, 1000], [-500, -500, 500, 500], [0, 0, 1000, NaN], [1e9, 0, -1e9, 1], [0, 0, 100.0001, 99.9999], [5, 5, 5, 5]]) add('cropOf', [c], VM.cropOf);
const CO = [{ id: 'callout-1', parent: 'plan:L1' }, { id: 'callout-2', parent: 'callout:callout-1' }, { id: 'callout-3', parent: 'callout:callout-2' }, { id: 'callout-4', parent: 'callout:callout-1' }, { id: 'callout-5', parent: 'plan:L2' }, { id: 'callout-6', parent: 'callout:callout-6' }, { id: 'callout-7', parent: 'callout:callout-8' }, { id: 'callout-8', parent: 'callout:callout-7' }];
for (const id of ['callout-1', 'callout-2', 'callout-5', 'callout-6', 'callout-7', 'nope', 'callout-3']) add('calloutsInside', [CO, id], VM.calloutsInside);
add('calloutsInside', [[], 'x'], VM.calloutsInside);
for (const v of ['{"a":"x","b":"y"}', '{"a":1,"b":"y","":"z"}', '[]', '[1]', 'null', 'x', '', null, undefined, 5, '{"a":"1"}', JSON.stringify(Object.fromEntries(Array.from({ length: 60 }, (_, i) => ['k' + i, 'v' + i]))), '{"1":"a","b":"c","0":"d"}', '"s"', '{"a":null}']) add('parseChoice', [v ?? null], PC.parseChoice);
fs.writeFileSync(process.argv[2], JSON.stringify({ generator: 'fp19f2_l_oracle.mjs', cases }));
console.log('cases', cases.length, fs.statSync(process.argv[2]).size);
