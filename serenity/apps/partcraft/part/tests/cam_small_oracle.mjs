// The Node oracle for four small CAM modules of PartCraft 0.17.0: cam-pattern.js (parsePlaces, shiftMove, placeSections,
// placeProblems, placedModel, placedCell), cam-relief.js (reliefAt, relieveLoop), cam-holes.js (inDiameterRange, orderHoles,
// travelOf, threadsForDrill, holeSizes) and cam-fixes.js (the record makers, fixLabel, fixWho, applyFix). The JS under test
// is unchanged. Writes tests/data/cam_small_oracle.json, read by tests/cam_small_oracle.rs (numbers compared at 1e-9).
//   node tests/cam_small_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_small_oracle.json
import { readFileSync, writeFileSync } from 'node:fs';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node cam_small_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const langDir = new URL('../lang/', import.meta.url);
const I18N = await import(new URL('i18n.js', appDir).href);
const json05 = JSON.parse(readFileSync(new URL('en.json', langDir), 'utf8'));
const json014 = JSON.parse(readFileSync(new URL('0.14.0/en.json', langDir), 'utf8'));
I18N.init({ locale: 'en', strings: { ...json014, ...json05 } });
const O = await import(new URL('cam-offset.js', appDir).href);
const P = await import(new URL('cam-pattern.js', appDir).href);
const R = await import(new URL('cam-relief.js', appDir).href);
const H = await import(new URL('cam-holes.js', appDir).href);
const F = await import(new URL('cam-fixes.js', appDir).href);

const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? '$undef' : typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? '$NaN' : x > 0 ? '$Inf' : '$-Inf') : x)) ?? 'null');
const cases = [];
const run = (fn, input, f) => { let out; try { out = { ok: f() }; } catch (e) { out = { error: e.constructor.name }; } cases.push({ fn, input: enc(input), out: enc(out) }); };
const clone = (v) => JSON.parse(JSON.stringify(v));

// ---------------------------------------------------------------- cam-pattern.js
for (const text of ['1, 2\n3 4', '', '  \n\n', '1;2\r\n3,4\r\n', '1 2 3', 'a b', '1 2\nx', '5000 5000', '5001 0', '-5000,5000', '0x10 1e2', '1,,2', ' 7  ,  8 ', 'Infinity 1', '1\n2', '1 2\n\n3 4\n\n\n5', '1,2\n3,4,5', '\t1\t2\t', '1e400 1', '.5 -.5', '1 2\n \n9 9'])
  run('parsePlaces', { text }, () => P.parsePlaces(text));
const moves = [{ k: 'rapid', p: [1, 2, 3] }, { k: 'feed', p: [4, 5], f: 100 }, { k: 'arc', p: [1, 1, 0], c: [0, 1], sw: 1.5, f: 50 }, { k: 'cycle', kind: 'drill', init: 8, holes: [{ at: [1, 1], top: 0, z: -3 }, { at: [2, 2, 5], top: 0, z: -3 }] }, { k: 'dwell', s: 1 }, { k: 'rapid', p: [0, 0, 0], c: null }, { k: 'x', holes: [] }];
for (const m of moves) for (const [x, y] of [[0, 0], [10, -5], [0.5, 1e-9], [-3, 3]]) run('shiftMove', { m, x, y }, () => P.shiftMove(m, x, y));
const mk = (id, mv, extra = {}) => ({ op: { id, type: 'contour', ...(extra.opType ? { type: extra.opType } : {}) }, moves: mv, warnings: ['w'], info: { a: 1 }, fixes: [{ at: 0, fix: {} }], ...extra.rest });
const secs = [mk('a', moves.slice(0, 3)), mk('b', [], {}), mk('c', moves.slice(3, 4), { opType: 'probe' }), { op: { id: 'm', type: 'manual' }, kind: 'manual', moves: [], text: 'G4' }, mk('d', moves.slice(1, 3), { rest: { breaks: [{ a: [0, 0, 1], b: [1, 1, 1], n: 'x' }] } }), { op: { id: 'p', type: 'probe' }, moves: [{ k: 'probe', p: [0, 0, 0] }] }, { op: { id: 'z', type: 'pocket' } }];
const places3 = [{ n: 1, x: 0, y: 0, on: true }, { n: 2, x: 20, y: 0, on: true }, { n: 3, x: 0, y: 30, on: false }, { n: 4, x: 20, y: 30, on: true }];
for (const order of ['op', 'place', undefined, 'zzz']) for (const pl of [places3, places3.slice(0, 1), [{ n: 1, x: 0, y: 0, on: false }], []]) run('placeSections', { order, places: pl, secs }, () => P.placeSections(clone(secs), pl, order));
const box = { min: [0, 0, 0], max: [10, 10, 5] }, stock = { min: [-1, -1, 0], max: [31, 41, 6] };
for (const pl of [places3, places3.slice(0, 2), [{ n: 1, x: 0, y: 0, on: true }, { n: 2, x: 9, y: 0, on: true }], [{ n: 1, x: 0, y: 0, on: true }, { n: 2, x: 10, y: 10, on: true }], [{ n: 1, x: 0, y: 0, on: true }, { n: 2, x: 9.999999, y: 0, on: true }], [], [{ n: 1, x: 30.0000001, y: 0, on: true }, { n: 5, x: -2, y: 41, on: true }]])
  run('placeProblems', { pl }, () => P.placeProblems(box, stock, pl));
run('placeProblems', { pl: 'nan' }, () => P.placeProblems({ min: [NaN, 0, 0], max: [1, 1, 1] }, stock, places3));
const model = { box, plate: stock, places: places3, name: 'm', stock: { min: [0, 0, 0], max: [1, 1, 1] } };
const hf = (x, y) => (x > 5 && y > 5 ? 3 : x * 0.1 + y * 0.01);
const pm = P.placedModel({ ...model, heightAt: hf });
run('placedModel', model, () => { const m = P.placedModel({ ...model, heightAt: hf }); return { stock: m.stock, box: m.box, places: m.places }; });
run('placedModel', { places: [] }, () => { const m = P.placedModel({ ...model, places: [] }); return { stock: m.stock, box: m.box }; });
const hpts = []; for (let x = -3; x <= 35; x += 2.5) for (let y = -3; y <= 45; y += 3.5) hpts.push([x, y]);
run('placedHeightAt', { n: hpts.length }, () => hpts.map(([x, y]) => pm.heightAt(x, y)));
for (const [s, one] of [[stock, 0.5], [stock, 10], [{ min: [0, 0, 0], max: [1e4, 1e4, 0] }, 0.1], [{ min: [0, 0, 0], max: [100, 100, 0] }, 0.2]]) run('placedCell', { s, one }, () => P.placedCell(s, one));

// ---------------------------------------------------------------- cam-relief.js
const L = O.line;
const rect = (x0, y0, x1, y1) => [L([x0, y0], [x1, y0]), L([x1, y0], [x1, y1]), L([x1, y1], [x0, y1]), L([x0, y1], [x0, y0])];
const lsh = [L([0, 0], [20, 0]), L([20, 0], [20, 8]), L([20, 8], [8, 8]), L([8, 8], [8, 20]), L([8, 20], [0, 20]), L([0, 20], [0, 0])];
const rnd = [L([4, 0], [16, 0]), O.arc([16, 4], 4, -Math.PI / 2, Math.PI / 2), L([20, 4], [20, 16]), O.arc([16, 16], 4, 0, Math.PI / 2), L([16, 20], [4, 20]), O.arc([4, 16], 4, Math.PI / 2, Math.PI / 2), L([0, 16], [0, 4]), O.arc([4, 4], 4, Math.PI, Math.PI / 2)];
const tri = [L([0, 0], [20, 0]), L([20, 0], [0, 15]), L([0, 15], [0, 0])];
const shapes = { rect: [rect(0, 0, 30, 20)], lsh: [lsh], rnd: [rnd], tri: [tri], holeRect: [rect(0, 0, 40, 30), O.reverseLoop(rect(10, 8, 30, 22))] };
for (const [name, region] of Object.entries(shapes)) for (const style of ['dogbone', 'tbone', 'none', 'bogus']) for (const side of ['long', 'short']) for (const [Rr, d] of [[1.5, 1.5], [3, 3], [2, 2.4]]) {
  const grow = false;
  const paths = O.offsetRegion(region, d);
  const opts = { style, side, R: Rr, d, outline: region };
  run('relieveLoop', { name, style, side, R: Rr, d }, () => paths.map((l) => R.relieveLoop(l, opts)));
  if (side === 'long' && Rr === 1.5) { run('relieveLoopOpen', { name, style, side, R: Rr, d }, () => paths.map((l) => R.relieveLoop(l, opts, false))); for (const l of paths) l.forEach((a, k) => { const b = l[(k + 1) % l.length]; run('reliefAt', { a, b, opts: { ...opts, outline: name } }, () => R.reliefAt(a, b, opts)); }); }
}
run('relieveLoop', { name: 'nullopts' }, () => R.relieveLoop(rect(0, 0, 3, 3), null));
run('relieveLoop', { name: 'nostyle' }, () => R.relieveLoop(rect(0, 0, 3, 3), { R: 1 }));
run('reliefAt', { a: 'arc' }, () => R.reliefAt(rnd[1], rnd[2], { style: 'dogbone', R: 1, d: 1, outline: shapes.rnd }));
run('reliefAt', { a: 'straight' }, () => R.reliefAt(L([0, 0], [1, 0]), L([1, 0], [2, 0]), { style: 'dogbone', R: 1, d: 1, outline: shapes.rect }));

// ---------------------------------------------------------------- cam-holes.js
const holes = [[10, 5], [0, 0], [10, 0.3], [5, 5], [5, 5.4], [20, 10], [0, 10.2], [15, 2], [3, 9], [12, 12], [5, 5]].map(([x, y], i) => ({ c: [x, y], id: i }));
for (const how of ['near', 'x', 'y', 'picked', undefined, 'zzz']) for (const start of [[0, 0], [15, 15], [10, 0]]) run('orderHoles', { how, start, holes }, () => (how === undefined ? H.orderHoles(holes, undefined, start) : H.orderHoles(holes, how, start)).map((h) => h.id));
run('orderHoles', { how: 'near', holes: [] }, () => H.orderHoles([], 'near'));
run('orderHoles', { how: 'x', holes: [] }, () => H.orderHoles([], 'x'));
run('orderHoles', { how: 'near', one: 1 }, () => H.orderHoles(holes.slice(0, 1)));
run('orderHoles', { how: 'x', dup: 1 }, () => H.orderHoles([{ c: [1, 1], id: 'a' }, { c: [1, 1], id: 'b' }, { c: [0, 1], id: 'c' }, { c: [2, 1.5], id: 'd' }, { c: [3, 1.5], id: 'e' }], 'x').map((h) => h.id));
for (const list of [holes, holes.slice(0, 3), holes.slice(0, 1), []]) run('travelOf', { n: list.length }, () => H.travelOf(list));
for (const [d, lo, hi] of [[5, 0, 0], [5, 5, 0], [5, 6, 0], [4.9995, 5, 0], [5, 0, 5], [5.0005, 0, 5], [5.01, 0, 5], [5, 4, 6], [0, 0, 0], [-1, 0, 0], [5, 5, -1]]) run('inDiameterRange', { d, lo, hi }, () => H.inDiameterRange(d, lo, hi));
const table = [{ name: 'M3', drill: 2.5 }, { name: 'M3.5', drill: 2.9 }, { name: '#6-32 UNC', drill: 2.85 }, { name: 'M4', drill: 3.3 }, { name: 'X', drill: 2.6 }, { name: 'Y', drill: 2.6 }];
for (const d of [2.5, 2.7, 2.8, 3.3, 3.45, 9, 2.6, 2.4, NaN]) run('threadsForDrill', { d, table }, () => H.threadsForDrill(d, table));
const hs = [{ d: 5 }, { d: 5.0005 }, { d: 5.002 }, { d: 3.3 }, { d: 2.5 }, { d: 2.6 }, { d: 8.5 }];
for (const [lo, hi] of [[0, 0], [3, 6], [0, 3], [5, 0]]) run('holeSizesTable', { lo, hi, hs, table }, () => { const groups = []; for (const h of hs.slice().sort((a, b) => a.d - b.d)) { const g = groups[groups.length - 1]; if (g && h.d - g.d < 1e-3) g.n++; else groups.push({ d: h.d, n: 1 }); } const ranged = lo > 0 || hi > 0; return groups.map((g) => ({ ...g, threads: H.threadsForDrill(g.d, table), inRange: ranged && H.inDiameterRange(g.d, lo, hi) })); });
// holeSizes itself with the module's own table, summarised by its group diameters and counts only
run('holeSizesGroups', { hs }, () => H.holeSizes(hs).map((g) => [g.d, g.n]));
run('tapDrills', {}, () => { const t = H.tapDrills(); return { n: t.length, sum: t.reduce((s, x) => s + x.drill, 0), first: t[0], last: t[t.length - 1], names: t.map((x) => x.name) }; });
run('holeSizesFull', { hs }, () => H.holeSizes(hs, 3, 6));

// ---------------------------------------------------------------- cam-fixes.js
const tools = () => [{ id: 't1', number: 1, d: 6, fluteLen: 20, holder: { stickout: 30 }, feed: 800 }, { id: 't2', number: 2, d: 3, fluteLen: 8, feed: null }, { id: 't3', number: 3, d: 10, fluteLen: 30, holder: { stickout: 40 } }, { id: 't4', number: 5, d: 4, fluteLen: 12 }];
const study = () => ({ tools: tools(), ops: [{ id: 'o1', name: 'Rough', tool: 't1' }, { id: 'o2', tool: 't1' }, { id: 'o3', name: 'Finish', tool: 't2' }], setup: { pattern: { kind: 'grid', nx: 2, ny: 2, dx: 12, dy: 12, list: [], order: 'op', off: [] }, sides: { overlap: 0.5 }, machine: { def: { feedMax: 2000, pockets: 4 } } } });
const T = tools();
for (const tool of [T[0], T[1], null, undefined]) for (const r of [{ status: 'hit', clears: 55.2, stickout: 30 }, { status: 'hit', clears: 500, stickout: 30 }, { status: 'hit', clears: 500.1, stickout: 30 }, { status: 'hit', clears: 30, stickout: 30 }, { status: 'ok', clears: 40, stickout: 30 }, { status: 'hit', clears: 40.0000000001, stickout: 30 }, { status: 'hit', clears: NaN, stickout: 30 }]) run('stickoutFix', { tool, r }, () => F.stickoutFix(tool, r));
for (const tool of [T[0], T[1], null]) for (const depth of [5, 20, 20.0000000001, 21, 33.3, 499, 500, 501, NaN]) run('fluteFix', { tool, depth }, () => F.fluteFix(tool, depth));
for (const tool of [T[0], T[1], { d: 200 }]) for (const overlap of [0, 1, 2.9, 3, 5, 60]) run('overlapFix', { tool, overlap }, () => F.overlapFix(tool, overlap));
const pat = { kind: 'grid', nx: 2, ny: 3, dx: 12, dy: -12 };
for (const pattern of [pat, { ...pat, nx: 1 }, { ...pat, ny: 1 }, { ...pat, kind: 'list' }, { ...pat, dx: -4 }, null, undefined]) for (const bx of [{ min: [0, 0, 0], max: [10.2, 20.5, 3] }, null, undefined]) for (const cutterD of [6, 0, 12.5]) run('spacingFix', { pattern, bx, cutterD }, () => F.spacingFix(pattern, bx, cutterD));
for (const [path, max] of [[{ tool: T[0], op: { id: 'o1' }, speeds: { feed: 3000 } }, 2000], [{ tool: T[1], op: { id: 'o3' }, speeds: { feed: 100 } }, 1500], [{ op: { id: 'o3' }, speeds: { feed: 100 } }, 1500], [{ tool: T[0], op: { id: 'o1' }, speeds: { feed: 3000 } }, 0], [{ tool: T[0], op: { id: 'o1' }, speeds: { feed: 3000 } }, NaN]]) run('feedFix', { path, max }, () => F.feedFix(path, max));
for (const [path, pockets] of [[{ tool: T[0] }, 4], [{ tool: T[3] }, 3], [{}, 4]]) run('pocketFix', { path, pockets }, () => F.pocketFix(path, pockets));
const S = study();
for (const fix of [{ kind: 'stickout', tool: 't1', from: 30, to: 60 }, { kind: 'flute', tool: 't1', from: 20, to: 25 }, { kind: 'sides_overlap', from: 0.5, to: 3 }, { kind: 'spacing', nx: 2, ny: 3, from: [12, -12], to: [11, -21] }, { kind: 'spacing', nx: 2, ny: 1, from: [12, 5], to: [11, 5] }, { kind: 'spacing', nx: 1, ny: 3, from: [12, 5], to: [11, 5] }, { kind: 'feed', tool: 't1', from: 3000, toolFeed: 800, to: 2000 }, { kind: 'pocket', tool: 't4', from: 5, pockets: 4 }, { kind: 'pocket', tool: 't1', from: 1, pockets: 1 }, { kind: 'pocket', tool: 'nope', from: 1, pockets: 4 }, { kind: 'zzz' }, { kind: 'stickout', tool: 't1', from: 31, to: 60 }])
  { run('fixLabel', { fix }, () => F.fixLabel(fix, S)); run('fixWho', { fix }, () => F.fixWho(S, fix)); }
const mut = (f) => { const s = study(); return f(s); };
const applyCases = [
  ['stickout ok', { kind: 'stickout', tool: 't1', from: 30, to: 60 }, null], ['stickout stale', { kind: 'stickout', tool: 't1', from: 31, to: 60 }, null], ['stickout noholder', { kind: 'stickout', tool: 't2', from: 30, to: 60 }, null],
  ['stickout limit', { kind: 'stickout', tool: 't1', from: 30, to: 600 }, null], ['stickout zero', { kind: 'stickout', tool: 't1', from: 30, to: 0 }, null], ['stickout notool', { kind: 'stickout', tool: 'zz', from: 30, to: 40 }, null],
  ['flute ok', { kind: 'flute', tool: 't1', from: 20, to: 25 }, null], ['flute near', { kind: 'flute', tool: 't1', from: 20.0000001, to: 25 }, null], ['flute limit', { kind: 'flute', tool: 't1', from: 20, to: 501 }, null], ['flute stale', { kind: 'flute', tool: 't1', from: 21, to: 25 }, null],
  ['overlap ok', { kind: 'sides_overlap', from: 0.5, to: 3 }, null], ['overlap stale', { kind: 'sides_overlap', from: 0.6, to: 3 }, null], ['overlap limit', { kind: 'sides_overlap', from: 0.5, to: 51 }, null], ['overlap none', { kind: 'sides_overlap', from: 0.5, to: 3 }, (s) => { delete s.setup.sides; }],
  ['spacing ok', { kind: 'spacing', nx: 2, ny: 2, from: [12, 12], to: [15, 14], box: [10, 12] }, null], ['spacing overlap', { kind: 'spacing', nx: 2, ny: 2, from: [12, 12], to: [5, 5], box: [10, 12] }, null], ['spacing stale', { kind: 'spacing', nx: 3, ny: 2, from: [12, 12], to: [15, 14], box: [10, 12] }, null],
  ['spacing zero', { kind: 'spacing', nx: 2, ny: 2, from: [12, 12], to: [0, 14], box: [10, 12] }, null], ['spacing list', { kind: 'spacing', nx: 2, ny: 2, from: [12, 12], to: [15, 14], box: [10, 12] }, (s) => { s.setup.pattern.kind = 'list'; }], ['spacing nopattern', { kind: 'spacing', nx: 2, ny: 2, from: [12, 12], to: [15, 14], box: [10, 12] }, (s) => { delete s.setup.pattern; }],
  ['feed ok', { kind: 'feed', tool: 't1', from: 3000, toolFeed: 800, to: 2000 }, null], ['feed nullfeed', { kind: 'feed', tool: 't2', from: 3000, toolFeed: null, to: 2000 }, null], ['feed nofeed', { kind: 'feed', tool: 't3', from: 3000, to: 2000 }, null], ['feed stale', { kind: 'feed', tool: 't1', from: 3000, toolFeed: 700, to: 2000 }, null], ['feed stale2', { kind: 'feed', tool: 't1', from: 3000, toolFeed: 800, to: 1999 }, null], ['feed nodef', { kind: 'feed', tool: 't1', from: 3000, toolFeed: 800, to: 2000 }, (s) => { delete s.setup.machine; }],
  ['pocket ok', { kind: 'pocket', tool: 't4', from: 5, pockets: 4 }, null], ['pocket full', { kind: 'pocket', tool: 't4', from: 5, pockets: 3 }, (s) => { s.setup.machine.def.pockets = 3; }], ['pocket stale', { kind: 'pocket', tool: 't4', from: 6, pockets: 4 }, null], ['pocket nofree', { kind: 'pocket', tool: 't4', from: 5, pockets: 2 }, (s) => { s.setup.machine.def.pockets = 2; }],
  ['bad kind', { kind: 'zzz' }, null], ['null fix', null, null], ['no tool id', { kind: 'flute', from: 20, to: 25 }, null],
];
for (const [name, fix, f] of applyCases) run('applyFix', { name, fix }, () => { const s = study(); if (f) f(s); const r = F.applyFix(s, fix); return { r, tools: s.tools, setup: s.setup }; });
run('applyFix', { name: 'nullstudy' }, () => F.applyFix(null, { kind: 'flute', tool: 't1', from: 20, to: 25 }));
writeFileSync(outArg, JSON.stringify(cases));
console.log(cases.length, 'cases');
