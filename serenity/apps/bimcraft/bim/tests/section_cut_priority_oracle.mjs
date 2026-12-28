// The Node oracle for section-cut-priority.js (and walls/layerjoin.js subtractConvex / segmentOutside) of BimCraft 0.17.0
// (draw/section_cut_priority.rs). Writes <out>/section_cut_priority_oracle.json.
//   node tests/section_cut_priority_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const REL = path.resolve(process.argv[3]);
const imp = (f) => import(pathToFileURL(path.join(REL, 'app', f)).href);
const S = await imp('section-cut-priority.js'), LJ = await imp('walls/layerjoin.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const clean = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v === undefined ? null : v))));
const tryit = (fn) => { try { return { ok: clean(fn()) }; } catch (e) { return { threw: String(e.message) }; } };
const sq = (x, y, w, h) => [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
const types = { t1: 950, t2: 100, t3: 'x', t4: 1500, t5: -5, t6: 12.5 }, cats = { wall: 100, roof: 'q', other: 5000 };
const els = [null, {}, { priority: 300 }, { priority: 1200 }, { priority: -3 }, { priority: 'a' }, { priority: 12.5 }, { typeKey: 't1' }, { typeKey: 't3', category: 'wall' }, { typeKey: 't9', category: 'column' }, { category: 'beam' }, { category: 'nope' }, { category: 'wall', priority: NaN }, { typeKey: 't6' }, { typeKey: 't4' }, { typeKey: 't5', category: 'floor' }];
const cp = [];
for (const e of els) for (const [t, c] of [[null, null], [types, null], [null, cats], [types, cats]]) cp.push({ el: e, types: t, cats: c, out: tryit(() => S.cutPriority(e, t, c)) });
const cls = ['IfcColumn', 'IfcBeam', 'IfcMember', 'IfcWall', 'IfcWallStandardCase', 'IfcSlab', 'IfcFooting', 'IfcPlate', 'IfcRoof', 'IfcCovering', 'IfcDoor', '', null, undefined, 'IfcColumnBeam', 'IfcRoofSlab'].map((c) => ({ cls: c ?? null, out: tryit(() => S.categoryOfClass(c)) }));
const face = (key, category, loops, extra = {}) => ({ element: key === null ? undefined : { key, category }, category: undefined, loops, ...extra });
const sets = [
  [face('w', 'wall', [sq(0, 0, 10, 10)]), face('c', 'column', [sq(8, 4, 5, 5)])],
  [face('w', 'wall', [sq(0, 0, 10, 10)]), face('c', 'column', [sq(4, 4, 2, 2)])],
  [face('w', 'wall', [sq(0, 0, 10, 10)]), face('c', 'column', [sq(-1, -1, 12, 12)])],
  [face('w', 'wall', [sq(0, 0, 10, 10)]), face('w2', 'wall', [sq(5, 0, 10, 10)])],
  [face('f', 'floor', [sq(0, 0, 10, 10), sq(20, 0, 5, 5)]), face('r', 'roof', [sq(5, 5, 10, 10)])],
  [face('w', 'wall', [sq(0, 0, 10, 10)]), face('c', 'column', [sq(8, 4, 5, 5)], { priority: 100 })],
  [face('w', 'wall', [sq(0, 0, 10, 10)], { typeKey: 't1' }), face('b', 'beam', [sq(5, 5, 10, 10)])],
  [face('w', 'wall', [sq(0, 0, 10, 10)]), face('c', 'column', [[[4, 4], [8, 4], [8, 8], [6, 5], [4, 8]]]), face('x', 'finish', [sq(0, 0, 20, 20)])],
  [face('a', 'wall', [[[0, 0], [10, 0], [10, 10]]]), face('b', 'beam', [[[0, 0], [10, 10], [0, 10]]])],
  [face('a', 'wall', [sq(0, 0, 10, 10)]), face('b', 'beam', [sq(2, 2, 3, 3)]), face('c', 'column', [sq(1, 1, 2, 2)]), face('d', 'other', [sq(0, 0, 4, 4)])],
  [face('a', 'wall', [sq(0, 0, 10, 10)])], [], [face('a', 'wall', []), face('b', 'column', [sq(0, 0, 1, 1)])],
  [face('a', 'wall', [sq(0, 0, 10, 10)]), face(null, undefined, [sq(5, 5, 10, 10)])],
  [face('a', 'wall', [sq(0, 0, 10, 10)]), face('b', 'wall', [sq(5, 5, 10, 10)], { priority: 601 })],
];
const rc = [];
sets.forEach((faces, si) => {
  for (const [use, t, c, skip] of [[true, null, null, null], [false, null, null, null], [true, types, cats, null], [true, null, { wall: 999 }, null], [true, null, null, ['b|a', 'c|a', 'a|b', 'w|c', 'c|w', 'f|r', 'r|f']]]) {
    rc.push({ set: si, use, types: t, cats: c, skip, out: tryit(() => S.resolveCuts(faces, { use, types: t, cats: c, skip: skip ? new Set(skip) : null })) , faces});
  }
});
const cuts = [
  { key: 'w1', cls: 'IfcWall', loops: [sq(0, 0, 10, 10)] }, { key: 'c1', cls: 'IfcColumn', loops: [sq(8, 4, 5, 5)] }, { key: 's1', cls: 'IfcSlab', loops: [sq(-5, -5, 30, 4)], typeKey: 'tA' }, { key: 'm1', cls: 'IfcMember', loops: [sq(0, 0, 3, 3)] },
];
const vc = [];
for (const list of [cuts, cuts.slice(0, 2), cuts.slice(0, 1), [], cuts.slice(1)]) for (const pr of [{}, { use: false }, { own: { w1: 950 }, types: { tA: 650 }, typeOf: { s1: 'tA' }, cats: { wall: 100 } }, { own: { c1: 10 }, skip: ['w1|c1', 'c1|w1'] }, { types: { tA: 650 }, typeOf: { s1: 'tA' } }])
  vc.push({ cuts: list, pr, out: tryit(() => S.resolveViewCuts(list, { ...pr, skip: pr.skip ? new Set(pr.skip) : undefined })) });
const sub = [];
const polys = [sq(0, 0, 10, 10), sq(0, 0, 10, 10).reverse(), [[0, 0], [10, 0], [5, 8]], [[0, 0], [10, 0], [10, 3], [3, 3], [3, 10], [0, 10]]];
for (const p of polys) for (const c of [sq(2, 2, 3, 3), sq(2, 2, 3, 3).reverse(), sq(-5, -5, 30, 30), sq(20, 20, 1, 1), sq(5, -2, 10, 20), [[4, -1], [12, 5], [4, 12]], sq(0, 0, 10, 10), [[0, 0], [10, 0]], []]) sub.push({ poly: p, cut: c, out: tryit(() => LJ.subtractConvex(p, c)) });
const segs = [];
for (const s of [[[-5, 5], [15, 5]], [[2, 2], [4, 4]], [[0, 0], [10, 0]], [[-5, -5], [-1, -5]], [[3, -5], [3, 15]], [[0, 5], [20, 5]], [[5, 5], [5, 5]], [[-3, 2], [4, 9]]]) for (const c of [sq(0, 0, 10, 10), sq(0, 0, 10, 10).reverse(), [[2, 2], [8, 2], [5, 8]], sq(100, 100, 1, 1)]) segs.push({ seg: s, cut: c, out: tryit(() => LJ.segmentOutside(s, c)) });
fs.writeFileSync(path.join(out, 'section_cut_priority_oracle.json'), JSON.stringify({ cp, cls, rc: rc.map(({ faces, ...r }) => ({ ...r, faces: clean(faces) })), vc, sub, segs }));
console.log('bytes', fs.statSync(path.join(out, 'section_cut_priority_oracle.json')).size);
