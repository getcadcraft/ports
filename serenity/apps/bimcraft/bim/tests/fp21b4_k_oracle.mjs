// Node oracle for the pure parts of app/fence-bim.js (BimCraft 0.17.0). Writes data/fp21b4_k_oracle.json:
//   node tests/fp21b4_k_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
// fence-bim.js imports the model writer and the IFC reader, which load wasm; the oracle evaluates the file's own source with those imports
// replaced by stubs, so the functions run exactly as shipped.
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const OUT = process.argv[2], APP = path.join(path.resolve(process.argv[3]), 'app');
const FN = await import(pathToFileURL(path.join(APP, 'fence', 'index.js')).href);
const adv = [];
let src = fs.readFileSync(path.join(APP, 'fence-bim.js'), 'utf8');
src = src.replace(/^import .*$/gm, '').replace(/^export (async )?(function|const)/gm, '$1$2 ').replace(/^addGroundFollower\(.*$/m, '');
const mk = new Function('FN', 'round', 'advise', 'tr', 'ModelWriter', 'railingItems', 'ids', 'val', 'groundLookup', 'addGroundFollower', src + '\nreturn { fenceRecord, buildFence, partsMm, fenceAdvice, radiusThrough, pathPieces };');
const L = mk(FN, (x) => x, (kind, items, about) => { adv.push({ kind, items, about }); return items.map(([what, vars]) => ({ code: 'advice.' + kind + '.' + what, kind, vars, about })); }, (k) => k, class {}, () => [], () => [], (x) => x, () => null, () => {});
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const cases = [];
const add = (fn, args, f) => { let out; try { out = clean(f()); } catch (e) { out = { throws: String(e.key || e.message) }; } cases.push({ fn, args, out }); };
const gz = (z) => (z ? (x, y) => (z.kind === 'plane' ? z.a * x + z.b * y + z.c : z.kind === 'hole' ? (x > z.x ? null : 0.01 * x) : 0) : null);
const zs = [null, { kind: 'plane', a: 0.05, b: 0.02, c: 100 }, { kind: 'plane', a: 0.2, b: 0, c: -500 }, { kind: 'hole', x: 8000 }];
const pathsets = [[[0, 0], [10000, 0]], [[0, 0], [10000, 0], [10000, 8000]], [[0, 0], [8000, 0], [8000, 6000], [0, 6000]], [[0, 0], [6000, 3000], [12000, 0], [18000, 4000]]];
const optsets = [{}, { closed: true }, { style: 'rails', height: 1500, terrain: 'stepped' }, { id: 'fc7', name: 'Garden', height: -5 }, { bulges: [0.3, 0], gates: [{ s: 2000, width: 1000, name: 'G' }, { s: 4000, width: 900 }] }, { bulges: [0.3, 0], smooth: true }, { bulges: [0, 0] }, { bulges: [0, 'x', 0.2] }, { smooth: true, closed: true }];
for (const pts of pathsets) for (const o of optsets) add('fenceRecord', [pts, o], () => L.fenceRecord(pts, o));
for (const pts of pathsets) for (const o of [optsets[0], optsets[2], optsets[4]]) { const rec = L.fenceRecord(pts, o); for (const z of zs.slice(0, pts.length > 2 ? 2 : 4)) add('buildFence', [rec, z], () => L.buildFence(rec, gz(z))); }
const items = [{ kind: 'type', name: 'T', uuid: 'abcdef12-1234', type: { element: 'barrier', barrier: { subtype: 'fence', height: 1500, style: 'rails', rails: 3, postSize: 120 } } }, { kind: 'type', name: 'Guard', type: { element: 'barrier', barrier: { subtype: 'guard' } } }, null];
for (const pts of pathsets.slice(0, 3)) for (const it of items) for (const z of [zs[0], zs[1]]) { const rec = L.fenceRecord(pts, { style: 'pickets', gates: [{ s: 1500, width: 1000, name: 'Front' }] }); add('partsMm', [rec, it, z], () => L.partsMm(rec, it, gz(z))); }
add('partsMm', [{ id: 'bad' }, null, null], () => L.partsMm({ id: 'bad' }, null, null));
for (const probs of [[], [{ code: 'gap.wide', gap: 0.2, limit: 0.15 }, { code: 'gap.wide', gap: 0.3, limit: 0.15 }, { code: 'gap.ground', by: 0.0123 }, { code: 'ground.off', count: 4 }, { code: 'gap.ground', by: 1 }, { code: 'x' }], [{ code: 'ground.off', count: 2 }], null]) for (const about of [null, { id: 'abc', label: 'F' }]) add('fenceAdvice', [probs, about], () => L.fenceAdvice(probs, about).map((a) => ({ code: a.code, kind: a.kind, vars: a.vars })));
const rr = [];
for (const [a, b, r, s] of [[[0, 0], [1000, 0], 600, [500, 100]], [[0, 0], [1000, 0], 600, [500, -100]], [[0, 0], [1000, 0], 500, [500, 100]], [[0, 0], [1000, 0], 400, [0, 0]], [[0, 0], [0, 0], 400, [0, 0]], [[100, 50], [-700, 900], 5000, [0, 0]], [[0, 0], [1000, 0], 499.9999995, [500, 100]]]) add('radiusThrough', [a, b, r, s], () => L.radiusThrough(a, b, r, s));
for (const pts of [...pathsets, [[0, 0]], []]) for (const [bl, sm, cl, n] of [[null, false, false, 24], [[0.4, 0], false, false, 8], [[0.4, 0, -0.3], false, true, 24], [null, true, false, 12], [[0.3], true, true, 24], [[0, 0, 0, 0], false, true, 5]]) add('pathPieces', [pts, bl, sm, cl, n], () => L.pathPieces(pts, bl, sm, cl, n));
fs.writeFileSync(path.join(OUT, 'fp21b4_k_oracle.json'), JSON.stringify({ cases }));
console.log('cases', cases.length, 'bytes', fs.statSync(path.join(OUT, 'fp21b4_k_oracle.json')).size);
