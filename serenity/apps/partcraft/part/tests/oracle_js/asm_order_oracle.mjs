// Node oracle for asm-order.js (0.17.0). The module keeps cmpName, stacksOf and headDirection private: a copy of it with an export line added
// is written to a temporary folder beside symlinks to the other modules of the app.
//   node tests/oracle_js/asm_order_oracle.mjs <partcraft-0.17.0>/app > tests/data/asm_order_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
import fs from 'node:fs';
import os from 'node:os';
const appDir = path.resolve(process.argv[2] || '.');
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'asm-order-'));
for (const f of fs.readdirSync(appDir)) if (f !== 'asm-order.js') fs.symlinkSync(path.join(appDir, f), path.join(tmp, f));
fs.writeFileSync(path.join(tmp, 'asm-order.js'), fs.readFileSync(path.join(appDir, 'asm-order.js'), 'utf8') + '\nexport { cmpName, stacksOf, headDirection, offLine, boxOf };\n');
const I18N = await import(pathToFileURL(path.join(tmp, 'i18n.js')).href);
I18N.init({ locale: 'en', strings: {} });
const O = await import(pathToFileURL(path.join(tmp, 'asm-order.js')).href);
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (v instanceof Map ? Object.fromEntries(v) : typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const clone = (x) => JSON.parse(JSON.stringify(x));
const run = (fn) => { try { return { ok: J(fn()) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [];
const K = (op, args, fn) => cases.push({ op, args: J(args), out: run(fn) });
const box = (a, b) => ({ min: a, max: b });
// spanAlong, pullOf
const boxes = [box([0, 0, 0], [1, 1, 1]), box([-2, 3, 1], [4, 5, 9]), box([0, 0, 0], [0, 0, 0]), box([1, 2, 3], [1, 2, 3.5]), box([-1e6, -1e6, -1e6], [1e6, 1e6, 1e6])];
const dirs = [[1, 0, 0], [0, 1, 0], [0, 0, 1], [0, -1, 0], [0.6, 0.8, 0], [-0.57735, 0.57735, 0.57735], [0, 0, 0]];
for (const b of boxes) for (const d of dirs) { K('spanAlong', [b, d], () => O.spanAlong(b, d)); K('pullOf', [b, d], () => O.pullOf(b, d)); }
// cmpName: every pair of a list of names
const names = ['Part1', 'part1', 'Part2', 'Part10', 'part 10', 'Part 2', 'part_2', 'Part-2', 'a', 'A', 'b', 'B', 'a1', 'a01', 'a001', 'a10', 'a9', '', ' ', '1', '10', '2', '007', '7', 'Bolt M3x10', 'Bolt M3x8', 'bolt m3x8', 'Bolt (2)', 'Bolt 2', 'Bolt.2', 'Bolt,2', 'x/y', 'x\\y', 'x+y', 'x$y', 'x~y', 'zz', 'Zz', 'ZZ', 'zZ', 'Nut', 'nut', 'Nut1a', 'Nut1B', '99999999999999999999', '99999999999999999998'];
for (const a of names) for (const b of names) K('cmpName', [a, b], () => Math.sign(O.cmpName(a, b)));
// boxesOf
const asm1 = { instances: [{ id: 'i1', part: 'p1', place: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 5, 6, 7, 1] }, { id: 'i2', part: 'p1' }, { id: 'i3', part: 'p2', place: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 1, 1, 1, 1] }, { id: 'i4', part: 'zz', place: [0, 1, 0, 0, -1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1] }] };
const builds1 = { p1: { stats: { bbox: box([0, 0, 0], [2, 3, 4]) } }, p2: {} };
const world1 = { i2: [0, 1, 0, 0, -1, 0, 0, 0, 0, 0, 1, 0, 10, 0, 0, 1], i3: [2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 1] };
K('boxesOf', ['asm1', 'builds1', 'world1'], () => O.boxesOf(asm1, new Map(Object.entries(builds1)), new Map(Object.entries(world1))));
// stacksOf
const ax = (o, d, b) => ({ o, d, box: b });
const stackCases = [
  { asm: { joints: [] }, ids: ['a', 'b', 'c'], axes: { a: ax([0, 0, 0], [0, 1, 0], box([-1, 0, -1], [1, 5, 1])), b: ax([0, 0, 0], [0, 1, 0], box([-1, 5.02, -1], [1, 7, 1])), c: ax([3, 0, 0], [0, 1, 0], box([2, 0, -1], [4, 5, 1])) } },
  { asm: { joints: [{ a: { inst: 'a' }, b: { inst: 'c' } }] }, ids: ['a', 'b', 'c', 'd'], axes: { a: ax([0, 0, 0], [0, 1, 0], box([-1, 0, -1], [1, 5, 1])), b: ax([0, 0, 0], [0, 1, 0], box([-1, 9, -1], [1, 10, 1])), c: ax([3, 0, 0], [1, 0, 0], box([2, 0, -1], [4, 5, 1])) } },
  { asm: { joints: [{ a: { inst: 'x' }, b: { inst: 'a' } }, { a: { inst: 'a' }, b: { inst: 'b' } }] }, ids: ['b', 'a'], axes: {} },
  { asm: { joints: [] }, ids: [], axes: {} },
  { asm: { joints: [] }, ids: ['p', 'q'], axes: { p: ax([0, 0, 0], [1, 0, 0], box([0, -1, -1], [3, 1, 1])), q: ax([1, 0.04, 0], [-1, 0, 0], box([3.04, -1, -1], [6, 1, 1])) } },
];
stackCases.forEach((s, i) => K('stacksOf', [i, s], () => O.stacksOf(s.asm, s.ids, new Map(Object.entries(s.axes)))));
// headDirection
const mesh = { positions: [0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 5, 1, 0, 5, 0, 1, 5, 0.1, 0, 2, 0.1, 0.1, 2] };
const heads = [{ W: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1], o: [0, 0, 0], d: [0, 0, 1] }, { W: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1], o: [0, 0, 5], d: [0, 0, -1] }, { W: [1, 0, 0, 0, 0, 0, 1, 0, 0, -1, 0, 0, 2, 2, 2, 1], o: [0, 0, 0], d: [0, 0, 1] }];
for (const h of heads) for (const m of [mesh, { positions: [0, 0, 0, 0, 0, 3] }, { positions: [] }]) K('headDirection', [m, h], () => O.headDirection({ mesh: m }, h.W, { o: h.o, d: h.d }));
// stored order, reconcile, frames, outOfOrder, walkOffsets
const F = (inst, kind = 'screw', out = [0, 1, 0]) => ({ inst, kind, name: 'M3', out, len: 8 });
const steps1 = [
  { adds: ['i1'], fasteners: [], onto: null, dir: [0, -1, 0] },
  { adds: ['i2', 'i3'], fasteners: [F('f1'), F('f2', 'nut')], onto: 'i1', dir: [0, -1, 0], dirs: { i3: [1, 0, 0] }, joint: 'J1', title: 'Fit the two', note: 'carefully', how: 'press' },
  { adds: ['g1a', 'g1b'], fasteners: [], onto: 'i1', dir: [1, 0, 0], sub: 'G1', inner: [{ adds: ['g1a'], fasteners: [F('f3')], onto: null, dir: [0, -1, 0] }, { adds: ['g1b'], fasteners: [], onto: 'g1a', dir: [0, -1, 0], guess: true }] },
  { adds: [], fasteners: [F('f9')], onto: null, dir: [0, -1, 0], loose: true },
];
K('storedOrder', ['steps1'], () => O.storedOrder(steps1));
K('storedOrder', [[]], () => O.storedOrder([]));
K('frames', ['steps1'], () => O.frames(steps1));
K('frames', [[]], () => O.frames([]));
K('outOfOrder', ['steps1'], () => O.outOfOrder(steps1));
const bad = [{ adds: ['a'], fasteners: [], onto: 'c' }, { adds: ['b'], fasteners: [], onto: 'a' }, { adds: ['c'], fasteners: [], onto: 'b' }, { adds: ['d'], onto: 'zz', fasteners: [] }, { adds: ['e'], onto: 'e', fasteners: [] }];
K('outOfOrder', ['bad'], () => O.outOfOrder(bad));
const info = (steps) => { const m = new Map(); const walk = (l) => { for (const s of l) { for (const f of s.fasteners) m.set(f.inst, { ...f, fastener: true }); for (const id of s.adds) if (!s.sub) m.set(id, { inst: id, dir: s.dirs?.[id] || s.dir, onto: s.onto, guess: !!s.guess }); if (s.inner) walk(s.inner); } }; walk(steps); return m; };
const fresh1 = { steps: steps1, loose: ['f9'], info: info(steps1) };
const asmR = { instances: ['i1', 'i2', 'i3', 'g1a', 'g1b', 'n1', 'n2'].map((id) => ({ id })) };
const freshR = { steps: [...steps1, { adds: ['n1', 'n2'], fasteners: [F('f7')], onto: 'i1', dir: [0, 0, -1] }], loose: [], info: info([...steps1, { adds: ['n1', 'n2'], fasteners: [F('f7')], onto: 'i1', dir: [0, 0, -1] }]) };
const saveds = {
  same: storedOrder(steps1), reordered: { edited: true, steps: [{ adds: ['i2'], fasteners: ['f1'], title: 'T' }, { adds: ['i1'], fasteners: [] }, { adds: ['i3', 'gone'], fasteners: ['f2', 'f2', 'nope'], loose: true, note: 'n', how: 'h' }] },
  sub: { edited: true, steps: [{ adds: ['g1a', 'g1b'], fasteners: ['f3'], sub: 'G1', title: 'Sub' }, { adds: ['i1'], fasteners: [] }, { adds: ['x'], fasteners: ['y'], sub: 'GONE' }] },
  empty: { edited: true, steps: [] }, dup: { edited: true, steps: [{ adds: ['i1', 'i1'], fasteners: [] }, { adds: ['i1'], fasteners: ['f9'] }] },
};
function storedOrder(s) { return O.storedOrder(s); }
for (const [n, sv] of Object.entries(saveds)) for (const [fn, fr, as] of [['fresh1', fresh1, { instances: asmR.instances.slice(0, 5) }], ['freshR', freshR, asmR], ['freshR', freshR, { instances: [] }]])
  K('reconcile', [n, fn, as.instances.length], () => O.reconcile(clone(sv), fr, as));
K('reconcile', ['empty', 'empty', 0], () => O.reconcile({ steps: [] }, { steps: [], loose: [], info: new Map() }, { instances: [] }));
// walkOffsets
const bx = { i1: box([0, 0, 0], [2, 1, 2]), i2: box([0, 1, 0], [1, 2, 1]), i3: box([1, 1, 0], [2, 2, 1]), f1: box([0.4, 1, 0.4], [0.6, 3, 0.6]), f2: box([0.4, -1, 0.4], [0.6, 0, 0.6]), g1a: box([0, 0, 0], [1, 1, 1]), g1b: box([1, 0, 0], [3, 1, 1]), f3: box([0, 0, 0], [1, 1, 1]) };
const wsteps = [steps1[1], steps1[0], steps1[2], { adds: [], fasteners: [F('f1')], onto: null, dir: [0, -1, 0] }, { adds: ['i2', 'zz'], fasteners: [F('f1'), F('nobox')], dir: [0, -1, 0], dirs: { i2: [0, 0, 1] } }, { adds: ['i2'], fasteners: [] }];
wsteps.forEach((s, i) => { for (const t of [0, 0.25, 0.6, 0.8, 1, -0.5, 1.5]) K('walkOffsets', [i, t], () => O.walkOffsets(s, new Map(Object.entries(bx)), t)); });
process.stdout.write(JSON.stringify({ asm1, builds1, world1, stackCases, steps1, bad, saveds, freshs: { fresh1: { steps: fresh1.steps, info: Object.fromEntries(fresh1.info) }, freshR: { steps: freshR.steps, info: Object.fromEntries(freshR.info) }, empty: { steps: [], info: {} } }, asmR, boxes: bx, wsteps, cases }) + '\n');
