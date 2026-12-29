// Node oracle for family-thin.js, family-points.js, family-loft.js and family-tables.js (BimCraft 0.17.0). Writes data/fp21b4_a_oracle.json:
//   node tests/fp21b4_a_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const OUT = process.argv[2], APP = path.join(path.resolve(process.argv[3]), 'app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
const TH = await imp('family-thin.js'), P = await imp('family-points.js'), L = await imp('family-loft.js'), T = await imp('family-tables.js');
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const cases = [];
const run = (fn, args, f) => { let out; try { out = clean(f(...args)); } catch (e) { out = { throws: String(e.key ?? e.message) }; } cases.push({ fn, args: clean(args), out }); };

// ---- family-thin
const lines = {
  straight: [[0, 0], [1000, 0]],
  l: [[0, 0], [1000, 0], [1000, 800]],
  z: [[0, 0], [500, 0], [500, 300], [1000, 300]],
  u: [[0, 0], [600, 0], [600, 400], [0, 400]],
  arc: [[0, 0, 0.5], [800, 0]],
  arc2: [[0, 0, -0.4142135623730951], [800, 0], [800, 600]],
  arcline: [[0, 0], [500, 0, 0.3], [900, 300], [900, 900]],
  sharp: [[0, 0], [1000, 0], [20, 30]],
  dup: [[0, 0], [0, 0], [500, 0, 0.2], [500, 0.00001], [900, 200]],
  loop: [[0, 0], [1000, 0], [1000, 1000], [-200, 1000], [-200, -200], [500, -200]],
  tight: [[0, 0, 1], [100, 0]],
  semi: [[0, 0, 1], [1000, 0]],
  strings: [['0', '0'], ['500', 0], [500, '300']],
};
for (const [n, line] of Object.entries(lines)) for (const side of ['left', 'right', 'center']) for (const ends of ['square', 'round']) for (const t of [20, 150, 600]) run('thinRing', [line, { t, side, ends }], TH.thinRing);
run('thinRing', [[[0, 0]], { t: 10 }], TH.thinRing);
run('thinRing', [[], { t: 10 }], TH.thinRing);
run('thinRing', [null, { t: 10 }], TH.thinRing);
run('thinRing', [lines.l, { t: 0.005 }], TH.thinRing);
run('thinRing', [lines.l, { t: NaN }], TH.thinRing);
run('thinRing', [lines.l, { t: 10, side: 'up', ends: 'x' }], TH.thinRing);
run('thinRing', [[[0, 0], ['a', 3]], { t: 10 }], TH.thinRing);

// ---- family-points
const sq = [[0, 0, 0], [1000, 0, 0], [1000, 800, 0], [0, 800, 0]];
const pts3 = [[0, 0, 0], [1000, 0, 0], [500, 700, 100]];
run('pointNames', [3], P.pointNames); run('pointNames', [0], P.pointNames); run('pointNames', [1], P.pointNames);
run('pointEnv', [pts3], P.pointEnv); run('pointEnv', [[]], P.pointEnv);
run('samePoints', [[[0, 0, 0], [5, 5, 5], [0.2, 0.2, 0.2]]], P.samePoints); run('samePoints', [pts3], P.samePoints);
for (const g of [[[10, 10, 10], [20, 10, 10]], [['1', 2, 3], [4, 5, 6]], [[1, 2], [3, 4, 5]], [[1, 2, 3]], [[1, 2, 3], [1e8, 0, 0]], 'x', [[1, 2, 3], null], [[null, 1, 2], [4, 5, 'z']]]) run('cleanPoints', [g, 2], P.cleanPoints);
run('relative', [pts3], P.relative);
run('defaultPoints', [{ points: pts3.map((at) => ({ at })) }], P.defaultPoints);
for (const f of [{}, { points: [] }, { points: [{ at: [0, 0, 0] }] }, null]) run('isPointFamily', [f], P.isPointFamily);
for (const rot of [0, 30, -90, 180]) { run('toLevel', [[100, 200, 300], rot, pts3], P.toLevel); run('toLocal', [rot, pts3.map((p) => [p[0] + 50, p[1] + 20, p[2]])], P.toLocal); }
const poly = [[0, 0], [4, 0], [4, 4], [2, 1], [0, 4]];
run('earClip', [poly], P.earClip); run('earClip', [[[0, 0], [1, 0], [1, 1]]], P.earClip); run('earClip', [[[0, 0], [0, 1], [1, 1], [1, 0]]], P.earClip);
run('earClip', [[[0, 0], [2, 0], [2, 2], [1, 1], [1, 3], [0, 3]]], P.earClip);
for (const [a, b, roll, tw] of [[[0, 0, 0], [1000, 0, 0], 0, 'x'], [[0, 0, 0], [0, 0, 1000], 0, 'x'], [[0, 0, 0], [0, 0, 1000], 30, 'y'], [[0, 0, 0], [300, 400, 500], 45, 'x'], [[0, 0, 0], [0, 0, -1000], 0, 'y']]) run('barFrame', [a, b, roll, tw], P.barFrame);
const spans = [
  [[0, 0, 0], [2000, 0, 0], { shape: 'rect', width: 100, height: 50, start: 0, end: 0, roll: 0, toward: 'x', name: 'A' }],
  [[0, 0, 0], [0, 0, 3000], { shape: 'round', radius: 40, start: 100, end: 200, roll: 20, toward: 'y', name: 'B' }],
  [[0, 0, 0], [1000, 1000, 500], { shape: 'outline', profile: [[-50, -50], [50, -50], [50, -20], [-20, -20], [-20, 50], [-50, 50]], start: 0, end: 0, roll: 90, toward: 'x', name: 'C' }],
  [[0, 0, 0], [0.5, 0, 0], { shape: 'rect', width: 100, height: 50, start: 0, end: 0, roll: 0, toward: 'x', name: 'short' }],
  [[0, 0, 0], [500, 0, 0], { shape: 'rect', width: 100, height: 50, start: 300, end: 250, roll: 0, toward: 'x', name: 'ends' }],
  [[0, 0, 0], [500, 0, 0], { shape: 'rect', width: 0, height: 50, start: 0, end: 0, roll: 0, toward: 'x', name: 'flat' }],
  [[0, 0, 0], [500, 0, 0], { shape: 'round', radius: 0.001, start: 0, end: 0, roll: 0, toward: 'x', name: 'thin' }],
  [[0, 0, 0], [500, 0, 0], { shape: 'outline', profile: [[0, 0], [10, 10], [10, 0], [0, 10]], start: 0, end: 0, roll: 0, toward: 'x', name: 'bow' }],
  [[0, 0, 0], [500, 0, 0], { shape: 'outline', profile: [[0, 0], [10, 0], [20, 0]], start: 0, end: 0, roll: 0, toward: 'x', name: 'line' }],
  [[0, 0, 0], [500, 0, 0], { shape: 'outline', profile: [[0, 0], [0, 10], [10, 10], [10, 0]], start: 0, end: 0, roll: 0, toward: 'x', name: 'cw' }],
];
for (const [a, b, spec] of spans) run('spanMesh', [a, b, spec], P.spanMesh);
run('meshVolume', [P.spanMesh(...spans[0]).mesh], P.meshVolume);
const panels = [
  [sq, { thickness: 50, side: 'front', name: 'p' }], [sq, { thickness: 50, side: 'back', name: 'p' }], [sq, { thickness: 50, side: 'middle', name: 'p' }],
  [pts3, { thickness: 20, side: 'front', name: 't' }], [pts3.slice().reverse(), { thickness: 20, side: 'middle', name: 't' }],
  [[[0, 0, 0], [1000, 0, 0], [1000, 800, 200], [0, 800, 0]], { thickness: 30, side: 'front', name: 'warp' }],
  [[[0, 0, 0], [1000, 0, 100], [1000, 800, 0], [0, 800, 100]], { thickness: 30, side: 'back', name: 'warp2' }],
  [[[0, 0, 0], [1000, 800, 0], [1000, 0, 0], [0, 800, 0]], { thickness: 30, side: 'front', name: 'bow' }],
  [[[0, 0, 0], [500, 0, 0], [1000, 0, 0]], { thickness: 30, side: 'front', name: 'line' }],
  [[[0, 0, 0], [500, 0, 0], [0, 0, 700]], { thickness: 30, side: 'front', name: 'wall' }],
  [sq, { thickness: 0.001, side: 'front', name: 'thin' }],
  [[[0, 0, 0], [1000, 0, 0], [1000, 0, 800], [0, 0, 800]], { thickness: 60, side: 'front', name: 'vert' }],
  [[[0, 0, 0], [1000, 0, 0], [1000, 800, 0], [500, 300, 0], [0, 800, 0]].slice(0, 4), { thickness: 60, side: 'front', name: 'dent' }],
];
for (const [q, spec] of panels) run('panelMesh', [q, spec], P.panelMesh);
run('hull2', [[[0, 0, 0], [10, 0, 0], [10, 10, 5], [0, 10, 5], [5, 5, 9], [10.02, 0.01, 1]]], P.hull2); run('hull2', [[[0, 0, 0], [1, 1, 1]]], P.hull2);

// ---- family-loft
const rect = (w, h) => [[-w / 2, -h / 2], [w / 2, -h / 2], [w / 2, h / 2], [-w / 2, h / 2]];
const circle = (r, n = 12) => Array.from({ length: n }, (_, i) => [r * Math.cos(i * 2 * Math.PI / n), r * Math.sin(i * 2 * Math.PI / n)]);
const tri = [[-100, -50], [100, -50], [0, 120]];
const sum = (m) => ({ points: m.points.length, faces: m.faces.length, tris: m.tris.length, vol: P.meshVolume(m), p0: m.points[0], pl: m.points[m.points.length - 1], p7: m.points[Math.floor(m.points.length / 2)], faceLens: m.faces.slice(0, 12).map((f) => f.length), t0: m.tris[0], tl: m.tris[m.tris.length - 1], triSum: m.tris.reduce((s, t) => s + t[0] * 3 + t[1] * 5 + t[2] * 7, 0), faceSum: m.faces.reduce((s, f) => s + f.reduce((a, b, i) => a + b * (i + 1), 0), 0) });
const loft = (a) => { const r = L.loftMesh(a); return r.ok ? { ok: true, ends: r.ends, ...sum(r.mesh) } : r; };
const S = (at, profile) => ({ at, profile });
const lofts = {
  box: { sections: [S(0, rect(200, 100)), S(1, rect(200, 100))], path: [[0, 0, 0], [0, 0, 1000]], smooth: true },
  taper: { sections: [S(0, rect(200, 200)), S(1, rect(100, 60))], path: [[0, 0, 0], [0, 0, 1000]], smooth: false },
  level: { sections: [S(0, rect(100, 100)), S(1, rect(100, 100))], path: [[0, 0, 0], [1000, 0, 0]], smooth: true },
  three: { sections: [S(0, circle(100)), S(0.5, circle(150)), S(1, circle(80))], path: [[0, 0, 0], [0, 0, 500], [0, 0, 1000]], smooth: true },
  bent: { sections: [S(0, rect(100, 100)), S(1, rect(100, 100))], path: [[0, 0, 0], [0, 0, 500], [500, 0, 1000]], smooth: true },
  mitre: { sections: [S(0, rect(100, 100)), S(1, rect(100, 100))], path: [[0, 0, 0], [0, 0, 500], [500, 0, 500]], smooth: false },
  curve: { sections: [S(0, circle(60)), S(0.5, circle(90)), S(1, circle(60))], path: [[0, 0, 0], [400, 0, 400], [800, 400, 600], [800, 800, 1000]], smooth: true },
  mixed: { sections: [S(0, rect(200, 100)), S(1, tri)], path: [[0, 0, 0], [0, 0, 1000]], smooth: true },
  mixed2: { sections: [S(0, circle(100, 8)), S(0.4, rect(120, 120)), S(1, tri)], path: [[0, 0, 0], [0, 0, 600], [0, 300, 1000]], smooth: true },
  rev: { sections: [S(0, rect(200, 100).reverse()), S(1, tri.slice().reverse())], path: [[0, 0, 0], [0, 0, 1000]], smooth: true },
  partial: { sections: [S(0.2, rect(100, 100)), S(0.8, rect(100, 100))], path: [[0, 0, 0], [0, 0, 500], [0, 400, 1000]], smooth: true },
  down: { sections: [S(0, rect(100, 100)), S(1, rect(60, 60))], path: [[0, 0, 1000], [0, 0, 0]], smooth: true },
  aligned: { sections: [S(0, [[0, 0], [100, 0], [100, 10], [0, 10]]), S(1, [[0, 0], [100, 0], [100, 10], [0, 10]])], path: [[0, 0, 0], [0, 0, 500]], smooth: true, aligned: true },
  align2: { sections: [S(0, [[0, 0], [100, 0], [100, 10], [0, 10]]), S(1, tri)], path: [[0, 0, 0], [0, 0, 500]], smooth: true, aligned: true },
  one: { sections: [S(0, rect(100, 100))], path: [[0, 0, 0], [0, 0, 500]] },
  badpath: { sections: [S(0, rect(100, 100)), S(1, rect(100, 100))], path: [[0, 0, 0]] },
  order: { sections: [S(0.6, rect(100, 100)), S(0.3, rect(100, 100))], path: [[0, 0, 0], [0, 0, 500]] },
  range: { sections: [S(-0.5, rect(100, 100)), S(1, rect(100, 100))], path: [[0, 0, 0], [0, 0, 500]] },
  samept: { sections: [S(0, rect(100, 100)), S(1, rect(100, 100))], path: [[0, 0, 0], [0, 0, 0.001]] },
  bow: { sections: [S(0, [[0, 0], [10, 10], [10, 0], [0, 10]]), S(1, rect(100, 100))], path: [[0, 0, 0], [0, 0, 500]] },
  two: { sections: [S(0, [[0, 0], [10, 0]]), S(1, rect(100, 100))], path: [[0, 0, 0], [0, 0, 500]] },
  hairpin: { sections: [S(0, rect(100, 100)), S(1, rect(100, 100))], path: [[0, 0, 0], [0, 0, 500], [0, 0.1, 0.5]], smooth: false },
  tight: { sections: [S(0, rect(400, 400)), S(1, rect(400, 400))], path: [[0, 0, 0], [0, 0, 100], [100, 0, 100], [100, 0, 0]], smooth: true },
  unsm: { sections: [S(0, rect(100, 100)), S(0.5, rect(150, 100)), S(1, rect(100, 100))], path: [[0, 0, 0], [0, 0, 500], [0, 0, 1000]], smooth: false },
  nosmooth: { sections: [S(0, rect(100, 100)), S(1, rect(100, 100))], path: [[0, 0, 0], [0, 0, 1000]] },
  tilted: { sections: [S(0, circle(50)), S(1, circle(50))], path: [[0, 0, 0], [300, 300, 300]], smooth: true },
};
for (const [n, a] of Object.entries(lofts)) run('loftMesh', [{ ...a, name: n }], loft);

// ---- family-tables
const tab = (name, columns, rows, keys) => ({ name, columns, rows, ...(keys ? { keys } : {}) });
const pipe = tab('Pipes', [{ key: 'DN', kind: 'number' }, { key: 'Class', kind: 'words' }, { key: 'OD', kind: 'length' }, { key: 'Wall', kind: 'length' }],
  [[15, 'PN16', 21.3, 2.0], [20, 'PN16', 26.9, 2.3], [25, 'PN16', 33.7, 2.6], [25, 'PN40', 33.7, 3.2], [50, 'PN16', 60.3, null], [80, 'PN16', 88.9, 3.2], [20, 'PN16', 27.0, 2.4]], ['DN', 'Class']);
const cleaned = T.cleanTables([pipe, { name: 'pipes', columns: [{ key: 'a' }], rows: [] }, null, { name: '', columns: [] }, { name: 'X', columns: [{ key: 'a', kind: 'weird' }, { key: 'A' }, { key: 'b', kind: 'number' }, 'x'], rows: [[1, 2, '3'], 'bad', [' w\u0001 ord ', 'x', 1e9], ['', null, '7.5']], keys: ['B', 'zz', 'b', 'a', 5] }, { name: 'Y', columns: [{ key: 'q', kind: 'length' }], rows: [[Infinity], ['1e3'], [true], [[]]] }]);
run('cleanTables', [[pipe, { name: 'pipes', columns: [{ key: 'a' }], rows: [] }, null, { name: '', columns: [] }, { name: 'X', columns: [{ key: 'a', kind: 'weird' }, { key: 'A' }, { key: 'b', kind: 'number' }, 'x'], rows: [[1, 2, '3'], 'bad', [' w\u0001 ord ', 'x', 1e9], ['', null, '7.5']], keys: ['B', 'zz', 'b', 'a', 5] }, { name: 'Y', columns: [{ key: 'q', kind: 'length' }], rows: [[Infinity], ['1e3'], [true], [[]]] }]], T.cleanTables);
run('cleanTables', [{}], T.cleanTables); run('cleanTables', [Array.from({ length: 30 }, (_, i) => tab('t' + i, [{ key: 'a' }], [['x']]))], (x) => T.cleanTables(x).length);
const PT = cleaned[0];
const lk = (read, keys, match) => run('lookup', [PT, { read, keys, match }], (t, o) => T.lookup(t, o));
lk('OD', [{ col: 'DN', value: 25 }, { col: 'Class', value: 'PN40' }], undefined);
lk('OD', [{ col: 'Class', value: 'PN16' }, { col: 'DN', value: 25 }], 'exact');
lk('od', [{ col: 'class', value: 'pn16' }, { col: 'dn', value: 30 }], 'exact');
for (const m of ['exact', 'lower', 'higher', 'between']) for (const v of [10, 15, 17.5, 20, 22, 40, 60, 80, 90, 25.0000001]) lk('OD', [{ col: 'Class', value: 'PN16' }, { col: 'DN', value: v }], m);
for (const m of ['lower', 'between', 'higher']) lk('Wall', [{ col: 'Class', value: 'PN16' }, { col: 'DN', value: 40 }], m);
lk('Wall', [{ col: 'Class', value: 'PN16' }, { col: 'DN', value: 50 }], 'exact');
lk('Class', [{ col: 'DN', value: 20 }], 'between'); lk('Class', [{ col: 'DN', value: 22 }], 'between'); lk('Class', [{ col: 'DN', value: 15 }], 'higher');
lk('OD', [{ col: 'Class', value: 'PN99' }, { col: 'DN', value: 20 }], 'lower');
lk('OD', [{ col: 'Class', value: 'PN16' }, { col: 'DN', value: 'abc' }], 'exact');
lk('OD', [{ col: 'Class', value: 'PN16' }, { col: 'DN', value: null }], 'exact');
lk('OD', [{ col: 'Class', value: 'PN16' }, { col: 'DN', value: '25' }], 'exact');
lk('OD', [{ col: 'Class', value: 12 }, { col: 'DN', value: 25 }], 'exact');
lk('OD', [{ col: 'Nope', value: 1 }], 'exact'); lk('Nope', [{ col: 'DN', value: 1 }], 'exact'); lk('OD', [], 'exact'); lk('OD', [{ col: 'DN', value: 1 }, { col: 'x', value: 2 }], 'exact');
lk('OD', [{ col: 'Class', value: '  pn16 ' }, { col: 'DN', value: 80 }], 'exact');
lk('OD', [{ col: 'DN', value: 25 }], 'exact');
run('lookup', [null, { read: 'a', keys: [] }], (t, o) => T.lookup(t, o));
run('lookup', [{ name: 'E', columns: [{ key: 'a', kind: 'number' }], rows: [] }, { read: 'a', keys: [{ col: 'a', value: 1 }] }], (t, o) => T.lookup(t, o));
const dup = T.cleanTables([tab('D', [{ key: 'k', kind: 'number' }, { key: 'v', kind: 'number' }, { key: 'w', kind: 'words' }], [[1, 10, 'a'], [2, 20, 'b'], [2, 30, 'c'], [3, 40, ''], [null, 5, 'z'], [4, null, 'q']])])[0];
for (const m of ['exact', 'lower', 'higher', 'between']) for (const v of [0, 1, 1.5, 2, 2.5, 3, 3.5, 4, 5]) run('lookup', [dup, { read: 'v', keys: [{ col: 'k', value: v }], match: m }], (t, o) => T.lookup(t, o));
run('lookup', [dup, { read: 'w', keys: [{ col: 'k', value: 2 }], match: 'lower' }], (t, o) => T.lookup(t, o));
run('lookup', [dup, { read: 'w', keys: [{ col: 'k', value: 3 }], match: 'exact' }], (t, o) => T.lookup(t, o));
// tableKeys, formulaLookup
const fam = { params: [{ key: 'dn', kind: 'number', lookup: { table: 'pipes', keys: [{ col: 'DN', param: 'dn' }, { col: 'Class', param: 'cls' }] } }, { key: 'od', kind: 'length', label: 'Outside' }, { key: 'x', lookup: { table: 'PIPES', keys: [{ col: 'DN', param: 'dn' }] } }], tables: cleaned };
run('tableKeys', [fam, PT], T.tableKeys);
run('tableKeys', [{ params: [], tables: [] }, PT], T.tableKeys);
run('tableKeys', [{ params: [], tables: [] }, { ...PT, keys: ['DN', 'Nope'] }], T.tableKeys);
run('tableKeys', [{ params: [], tables: [] }, { name: 'Z', columns: PT.columns, rows: [] }], T.tableKeys);
const node = (table, column, keys) => ({ k: 'lookup', table: { k: 'str', v: table }, column: { k: 'str', v: column }, keys });
const S_ = (v) => ({ k: 'str', v }), V_ = (name) => ({ k: 'var', name }), N_ = (v) => ({ k: 'num', v });
const words = (n) => n === 'cls';
const fl = (f, n) => run('formulaLookup', [f, n], (a, b) => T.formulaLookup(a, b, words));
fl(fam, node('Pipes', 'OD', [V_('dn'), V_('cls')])); fl(fam, node('pipes', 'od', [V_('dn'), V_('cls'), S_('LOWER')])); fl(fam, node('pipes', 'od', [V_('dn'), V_('cls'), S_('around')]));
fl(fam, node('pipes', 'od', [V_('dn')])); fl(fam, node('pipes', 'od', [V_('dn'), V_('cls'), V_('x')])); fl(fam, node('pipes', 'od', [V_('cls'), V_('dn')])); fl(fam, node('pipes', 'od', [S_('PN16'), V_('dn')]));
fl(fam, node('nope', 'od', [V_('dn')])); fl(fam, node('pipes', 'zz', [V_('dn')])); fl(fam, node('pipes', 'Class', [V_('dn')])); fl(fam, node('pipes', 'od', [V_('dn'), N_(1)]));
const nofam = { params: [], tables: cleaned };
fl(nofam, node('X', 'b', [V_('q')])); fl(nofam, node('X', 'b', [S_('x')])); fl(nofam, node('X', 'b', [S_('x'), S_('between')])); fl(nofam, node('X', 'b', [N_(1), S_('higher')])); fl(nofam, node('Pipes', 'OD', [V_('dn'), V_('cls'), V_('a'), V_('b'), V_('c')]));
fl(nofam, node('Pipes', 'OD', [V_('a'), V_('b'), V_('c'), V_('d'), V_('e')]));
fl(nofam, node('Pipes', 'OD', [N_(1), S_('exact')])); fl(nofam, node('Pipes', 'OD', [S_('x')]));
// text
const TXT = ['DN\tOD\tClass\n15\t21.3\tPN16\n20\t26,9\tPN16\n25\t33.7 mm\tPN40\n', 'Name,Size\nA,1\nB,2\n', 'A;B\n1;2\n3;\n', 'a,b\n1,x\n', '', '\n\n', 'a,a\n1,2\n', ',b\n1,2', 'a,b\n1 in,2\n', 'x,y\n1,5\n2,\n3,7.5', 'x\n1e3\n-2\n+3', 'Pipe,Size\n12,"3,5"\n', 'x,y\n1,abc\n2,def\n', 'q\n1,5 mm\n', 'a\n=1+2\n'];
for (const t of TXT) for (const units of ['mm', 'in']) run('tableFromText', [t, { units, params: [{ key: 'od', label: 'OD', kind: 'length' }, { key: 'dn', kind: 'integer' }, { key: 'x', kind: 'number' }] }], T.tableFromText);
run('tableFromText', ['a,b\n1,2', { name: 'My\u0001 table ' }], T.tableFromText);
run('tableFromText', ['a,b\n' + '1,2\n'.repeat(2001)], T.tableFromText); cases[cases.length - 1].args = [{ prefix: 'a,b\n', unit: '1,2\n', times: 2001 }];
run('tableFromText', [Array.from({ length: 31 }, (_, i) => 'c' + i).join(',') + '\n1'], T.tableFromText);
run('tableFromText', ['a'.repeat(1048577)], (s) => T.tableFromText(s)); cases[cases.length - 1].args = [{ prefix: '', unit: 'a', times: 1048577 }];
run('tableFromText', [null], T.tableFromText);
run('tableFromText', [undefined], T.tableFromText);
const mixed = T.cleanTables([tab('M', [{ key: 'n', kind: 'number' }, { key: 'l', kind: 'length' }, { key: 'w', kind: 'words' }], [[1, 25.4, 'a'], [2.5, null, 'b'], [3, 0.5, '12'], [null, 7, '']])])[0];
for (const [c, k] of [['n', 'length'], ['n', 'words'], ['l', 'number'], ['l', 'words'], ['w', 'number'], ['w', 'length'], ['n', 'number'], ['q', 'number'], ['L', 'bogus']]) for (const units of ['mm', 'in']) run('convertColumn', [mixed, c, k, units], T.convertColumn);
for (const d of [',', ';', '\t']) run('tableToCsv', [mixed, { delimiter: d }], T.tableToCsv);
run('tableToCsv', [T.cleanTables([tab('F', [{ key: '=a', kind: 'words' }, { key: 'b,c', kind: 'words' }, { key: 'd', kind: 'length' }], [['=1+2', 'x"y', 5], ['-3', '+cmd', 2.5], ['-3 mm', '@x', 1e-7], ['a\nb', '-1e3x', null], ['-5', '-5.5e', 1]])])[0]], T.tableToCsv);
run('tableToCsv', [PT], T.tableToCsv);
// types
const sizeParams = [{ key: 'od', kind: 'length', label: 'Outside' }, { key: 'wall', kind: 'length' }, { key: 'dn', kind: 'number' }, { key: 'cls', kind: 'text' }, { key: 'note', kind: 'text' }, { key: 'pen', kind: 'pen' }];
run('typesFromTable', [fam, PT, sizeParams], T.typesFromTable);
run('typesFromTable', [{ params: [], tables: [] }, PT, sizeParams], T.typesFromTable);
run('typesFromTable', [{ params: [], tables: [] }, T.cleanTables([tab('S', [{ key: 'name', kind: 'words' }, { key: 'OD', kind: 'length' }, { key: 'wall', kind: 'number' }], [['A', 1, 2], ['a', 3, 4], ['B', null, 5], ['', 7, 8], [null, 1, 1]])])[0], sizeParams], T.typesFromTable);
// mergeTypes
const mt = (sizes, made, blank, opt) => run('mergeTypes', [sizes, made, blank, opt ? { key: 'values-json', ...opt } : undefined], (s, m, b, o) => {
  const o2 = o && { key: (v) => JSON.stringify(Object.keys(v).sort().map((k) => [k, v[k]])), auto: (z) => /^Auto/.test(z.name || '') };
  return T.mergeTypes(s, m, b, o2);
});
const sz = [{ guid: 'g1', name: 'Auto 1', values: { od: 21.3, wall: 2 }, count: 3, was: 'x' }, { guid: 'g2', name: 'Keep', values: { od: 99 }, count: 0, was: null }, { guid: null, name: '', values: { od: 5 }, count: 1, was: null }];
mt(sz, [{ name: 'DN15', values: { od: 21.3, wall: 2 } }, { name: 'keep', values: { wall: 3 } }, { name: 'New', values: { od: 1 } }], { od: 0, wall: 0 });
mt(sz, [{ name: 'DN15', values: { od: 21.3, wall: 2 } }, { name: 'keep', values: { wall: 3 } }, { name: 'New', values: { od: 1 } }], { od: 0, wall: 0 }, {});
mt(sz, [{ name: 'Dup', values: { od: 99 } }, { name: 'X', values: { od: 5 } }], { od: 0 }, {});
mt([], [{ name: 'a', values: { od: 1 } }, { name: 'b', values: { od: 1 } }], { od: 0 }, {});
mt([], [{ name: 'a', values: { od: 1 } }, { name: 'b', values: { od: 2 } }], { od: 0, wall: 4 }, {});
mt(sz, [], {}, {});
fs.writeFileSync(path.join(OUT, 'fp21b4_a_oracle.json'), JSON.stringify({ cases }));
console.log('cases', cases.length, 'bytes', fs.statSync(path.join(OUT, 'fp21b4_a_oracle.json')).size);
