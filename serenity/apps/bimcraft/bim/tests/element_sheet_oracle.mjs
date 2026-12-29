// The Node oracle for the pure and file-reading parts of element-sheet.js (BimCraft 0.17.0): longSide, uprightDir, extents, viewLines, axonElements,
// overallNotes, overallPlanDims, levelTurn, linePart, readElementSheets, onlySet. The model is the house of data/cutters_sync_oracle.json with an
// ElementSheets property set written on its project. Writes tests/data/element_sheet_oracle.json.
//   node tests/element_sheet_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, quiet } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const E = await B.imp('element-sheet.js'), { ids } = await B.imp('ifc-util.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const tryit = (fn) => { try { return { ok: clean(quiet(fn)) }; } catch (e) { return { threw: String(e.message) }; } };
const house = JSON.parse(fs.readFileSync(path.join(out, 'cutters_sync_oracle.json'), 'utf8'));
let seed = 11; const rnd = () => { seed = (seed * 1664525 + 1013904223) >>> 0; return seed / 4294967296; };
const cloud = (n, a) => Array.from({ length: n }, () => { const x = rnd() * 4000, y = rnd() * 1500; return [x * Math.cos(a) - y * Math.sin(a) + 500, x * Math.sin(a) + y * Math.cos(a) - 300]; });
const cases = { long: [], upright: [], extents: [], lines: [], axon: [], notes: [], dims: [], turn: [], part: [], read: null, only: [] };
const fmt = (v) => String(Math.round(v));
for (const [n, a] of [[4, 0], [5, 0.5], [20, 1.2], [30, 2.5], [12, -0.7], [3, 3]]) { const pts = cloud(n, a); cases.long.push({ pts, out: tryit(() => E.longSide(pts)) }); }
cases.long.push({ pts: [], out: tryit(() => E.longSide([])) }, { pts: [[1, 1]], out: tryit(() => E.longSide([[1, 1]])) }, { pts: [[0, 0], [10, 0]], out: tryit(() => E.longSide([[0, 0], [10, 0]])) });
for (const u of [[1, 0], [-1, 0], [0, 1], [0, -1], [-0.6, 0.8], [0.6, -0.8], [-1e-10, -1], [1e-10, 5]]) cases.upright.push({ u, out: E.uprightDir(u) });
const els = [{ key: 'a', cls: 'IfcWall', tris: Array.from(cloud(9, 0.4).flatMap(([x, y], i) => [x, y, i * 100])) }, { key: 'b', cls: 'IfcSlab', tris: [0, 0, -300, 6000, 0, 0, 6000, 4000, 100] }];
for (const u of [[1, 0], [0.6, 0.8], [0, 1], [-0.28, 0.96]]) {
  const ex = tryit(() => E.extents(els, u)); cases.extents.push({ els, u, out: ex });
  cases.lines.push({ u, E: ex.ok, out: tryit(() => E.viewLines(ex.ok, u)) });
  for (const chains of [false, true]) cases.dims.push({ els, u, chains, out: tryit(() => E.overallPlanDims(els, u, fmt, chains)) });
}
for (const [d, r] of [[30, 45], [0, 0], [90, 180], [45, -30], [10, 360]]) cases.axon.push({ els, down: d, round: r, out: tryit(() => E.axonElements(els, d, r).map((e) => ({ key: e.key, cls: e.cls, tris: Array.from(e.tris) }))) });
cases.axon.push({ els, down: null, round: null, out: tryit(() => E.axonElements(els).map((e) => ({ key: e.key, cls: e.cls, tris: Array.from(e.tris) }))) });
for (const b of [null, { x0: 0, y0: 0, x1: 100, y1: 50 }, { x0: 0, y0: 0, x1: 0.3, y1: 50 }, { x0: 5, y0: 5, x1: 5, y1: 5 }]) cases.notes.push({ b, out: tryit(() => E.overallNotes(b, fmt)) });
for (const u of [[1, 0], [0, 1], [-1, 0], [0.6, 0.8], [0.99999, 0.0001], [0.8, -0.6], [1, 0.0001]]) cases.turn.push({ u, out: E.levelTurn(u) });
for (const n of ['E1', 'E1F', 'E12S', 'S3', 'S3F', 'E1X', 'x', '', null, 'e1', 'E1FF']) cases.part.push({ n, out: E.linePart(n) });
// the model
const ed = await B.load(house.base), w = new B.ModelWriter(B.WebIFC, ed.api, ed.mid);
const pj = ids(ed.api, ed.mid, 'IFCPROJECT')[0];
const rec = (o) => JSON.stringify(o);
const rows = [['es-1', 'IFCTEXT', rec({ only: ['a', 'b', 3], title: 'Wall sheet', down: 20, round: 90 })], ['es-2', 'IFCTEXT', rec({ only: ['x'], title: 'x'.repeat(130), down: 200, round: -500, parts: false, axon: false })],
  ['es-3', 'IFCTEXT', '{not json'], ['es-4', 'IFCTEXT', rec({ only: 'abc' })], ['es-x', 'IFCTEXT', rec({ only: ['q'] })], ['es-5', 'IFCTEXT', rec({ only: [], down: 'a', round: '45.5' })], ['es-6', 'IFCTEXT', 'null'], ['es-7', 'IFCTEXT', '[1]'], ['es-8', 'IFCTEXT', rec({ only: ['', 'k'], parts: 0, axon: null })]];
quiet(() => w.run((w) => { w.upsertPset(pj, 'CadCraft_ElementSheets', rows); return {}; }));
const text = new TextDecoder().decode(ed.save());
cases.read = { text, out: tryit(() => [...E.readElementSheets(new B.ModelWriter(B.WebIFC, ed.api, ed.mid)).values()]) };
for (const chosen of [house.info.walls.slice(0, 1), house.info.walls, ['nope'], []]) cases.only.push({ chosen, out: tryit(() => { const s = E.onlySet(new B.ModelWriter(B.WebIFC, ed.api, ed.mid), chosen); return { guids: [...s.guids].sort(), ids: [...s.ids].sort((a, b) => a - b) }; }) });
const file = path.join(out, 'element_sheet_oracle.json');
fs.writeFileSync(file, JSON.stringify({ cases }));
console.log('bytes', fs.statSync(file).size);
