// The Node oracle for opening-heads.js (MW.266, BimCraft 0.17.0): the pure head geometry and readHead / openingArea on a model.
// Writes <out-dir>/opening_heads_oracle.json.
//   node tests/opening_heads_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, quiet } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const H = await B.imp('opening-heads.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const tryit = (fn) => { try { return { ok: clean(quiet(fn)) }; } catch (e) { return { threw: String(e.message) }; } };
const outlines = [
  [[0, 0], [1000, 0], [1000, 1500, 0.5], [0, 1500]], [[0, 0], [900, 0], [900, 1200], [450, 1800], [0, 1200]], [[0, 0], [1000, 0, -0.3], [1000, 1000], [0, 1000]], [[0, 0, 1], [1000, 0, 1]],
  [[-100, -50], [900, -50], [900, 1000, 0.4], [-100, 1000]], [[0, 0], [10, 0], [10, 10]], [[0, 0], [100, 0], [100, 100], [60, 100], [60, 40], [40, 40], [40, 100], [0, 100]], [[0, 0], [1000, 0], [1000, 1000, 1.2], [0, 1000]], [[5, 5], [5, 5]],
  [[0, 0], [800, 0], [800, 800], [400, 1200, 0.2], [0, 800]],
];
const heads = [null, undefined, { kind: 'flat' }, { kind: 'bogus' }, { kind: 'arch', rise: 300 }, { kind: 'arch', rise: 5 }, { kind: 'arch', rise: 600 }, { kind: 'arch', rise: 1000 }, { kind: 'arch' }, { kind: 'halfround' }, { kind: 'rounded', radius: 200 }, { kind: 'rounded', radius: 5 }, { kind: 'rounded', radius: 600 },
  { kind: 'rounded' }, { kind: 'circle' }, ...outlines.map((pts) => ({ kind: 'outline', pts })), { kind: 'outline' }, { kind: 'outline', pts: [[0, 0]] }, { kind: 'arch', rise: 450 }];
const sizes = [[1000, 2100], [900, 1200], [1200, 1200], [600, 1000], [1000, 400], [800, 800], [1000, 2100.4], [0, 0]];
const cases = [];
for (const hd of heads) for (const [w, h] of sizes) {
  const c = { head: hd ?? null, w, h };
  c.clean = tryit(() => H.cleanHead(hd)); c.problem = tryit(() => H.headProblem(hd, w, h)); c.path = tryit(() => H.headPath(hd, w, h));
  c.area = tryit(() => H.headArea(hd, w, h)); c.reveal = tryit(() => H.revealLength(hd, w, h));
  c.spans = [-5, 0, w / 3, w / 2, w - 0.0000001, w, w + 1, w * 2].map((x) => tryit(() => H.headSpanAt(hd, w, h, x)));
  c.widths = [-5, 0, h / 3, h / 2, h * 0.9, h - 1e-7, h, h + 1].map((y) => tryit(() => H.headWidthAt(hd, w, h, y)));
  cases.push(c);
}
const fac = [];
for (const kind of ['flat', 'arch', 'halfround', 'rounded', 'circle', 'outline', 'bogus']) for (const [w, h] of [[1000, 2100], [900, 900], [600, 1000]]) for (const step of [undefined, 0.1, 0.5, 4 * Math.PI / 180]) for (const dia of [undefined, 0, 700]) {
  const o = { rise: 300, radius: 150, dia, pts: outlines[0] };
  fac.push({ kind, w, h, step: step ?? null, dia: dia ?? null, out: tryit(() => H.headOutline(kind, w, h, o, step)) });
}
const boxes = outlines.map((pts) => ({ pts, box: tryit(() => H.outlineBox(pts)), simple: tryit(() => H.outlineSimple(pts)), points: tryit(() => H.outlinePoints(pts)), area: tryit(() => H.headArea({ kind: 'outline', pts }, 1, 1)) }));
const holes = [], cuts = [];
const openings = [{ offset: 100, width: 1000, sill: 0, height: 1500 }, { offset: 100, width: 1000, sill: 0, height: 1500, head: { kind: 'arch', rise: 400 } }, ...outlines.map((pts, i) => ({ offset: 50 * i, width: 900, sill: 20 * i, height: 1200, head: { kind: 'outline', pts } }))];
for (const o of openings) { holes.push({ o, out: tryit(() => H.holeOf(o)) }); for (const z of [-10, 0, 100, 700, 1100, 1400, 1500, 1700]) cuts.push({ o, z, out: tryit(() => H.atCut(o, z)) }); }
// readHead / openingArea from the file's own property sets (any element carries one)
const base = B.fixtures.adoptFixture();
const ids = [...base.matchAll(/#(\d+)=IFCCARTESIANPOINT/g)].map((m) => Number(m[1])).slice(0, 14);
const shapes = [{ Head: 'arch', Rise: 400 }, { Head: 'rounded', Radius: 120 }, { Head: 'halfround' }, { Head: 'circle' }, { Head: 'flat' }, { Head: 'bogus' }, { Head: 'outline', Outline: JSON.stringify(outlines[0]) }, { Head: 'outline', Outline: '{bad' },
  { Head: 'outline', Outline: JSON.stringify(outlines[1]) }, { Head: 'outline', Outline: JSON.stringify([[0, 0]]) }, { Head: 'arch' }, { Head: 'arch', Rise: 5 }, { Head: 'outline', Outline: JSON.stringify([[0, 0, 0], [900, 0, '0.4'], [900, 900], [0, 900, 0.1]]) }];
const ed0 = await B.load(base);
const w0 = new B.ModelWriter(B.WebIFC, ed0.api, ed0.mid);
quiet(() => w0.run(() => { shapes.forEach((s, i) => { w0.upsertPset(ids[i], 'CadCraft_OpeningShape', Object.entries(s).map(([k, v]) => [k, typeof v === 'number' ? 'IFCLENGTHMEASURE' : 'IFCTEXT', v])); }); }));
const text = new TextDecoder().decode(ed0.save());
const reads = [];
for (let i = 0; i <= shapes.length; i++) for (const [wd, ht] of [[1000, 2100], [900, 900]]) {
  const id = ids[i];
  reads.push(await B.readOp(`readHead-${i}`, text, (w) => H.readHead(w, id), { id, shape: shapes[i] ?? null }));
  reads.push(await B.readOp(`openingArea-${i}-${wd}x${ht}`, text, (w) => H.openingArea(w, id, wd, ht), { id, wd, ht, shape: shapes[i] ?? null }));
}
fs.writeFileSync(path.join(out, 'opening_heads_oracle.json'), JSON.stringify({ cases, fac, boxes, holes, cuts, text, reads }));
console.log('bytes', fs.statSync(path.join(out, 'opening_heads_oracle.json')).size, 'cases', cases.length, 'reads threw', reads.filter((r) => r.threw).length);
