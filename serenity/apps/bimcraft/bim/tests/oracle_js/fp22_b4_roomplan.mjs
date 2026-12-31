// Node oracle for room-plan.js (BimCraft 0.17.0). Writes data/fp22_b4_roomplan_oracle.json:
//   node tests/oracle_js/fp22_b4_roomplan.mjs tests/data <bimcraft-0.17.0 release folder>
import { run, save } from '../fp22_b2_lib.mjs';
import { impPatched } from './fp22_b4_lib.mjs';
const P = await impPatched('room-plan.js', ['sharedWalls', 'doorTree', 'outerSide', 'shapeOff', 'climb', 'copyTree', 'innerNodes', 'leafSlots', 'fit', 'cut', 'halve', 'strip', 'search', 'score']);
// a refusal is a result here: { refused: key, fill }
const R = (f) => (...a) => { try { return { ok: f(...a) }; } catch (e) { if (e.key) return { refused: e.key, fill: e.fill ?? null }; throw e; } };
const inf = (x) => (x === Infinity ? 'Infinity' : x);
const rm = (name, area, width = 0, depth = 0) => ({ name, area, width, depth });
// ---- expandRooms
const lists = {
  basic: [{ name: 'Hall', area: 8 }, { name: 'Bedroom', count: 3, area: 12 }, { name: 'Bath', width: 2, depth: 3 }],
  spaces: [{ name: '  Big   Room\t', area: 20 }, { name: 'x'.repeat(100), area: 5 }], numName: [{ name: 5, area: 5 }], objName: [{ name: { a: 1 }, area: 5 }],
  empty: [], none: null, undef: undefined, str: 'abc', emptyStr: '', num: 5, obj: {}, nullRow: [null], numRow: [5], strRow: ['room'], noName: [{ area: 5 }], blankName: [{ name: '   ', area: 5 }],
  countStr: [{ name: 'A', area: 5, count: '2' }], countFrac: [{ name: 'A', area: 5, count: 1.5 }], countZero: [{ name: 'A', area: 5, count: 0 }], countBig: [{ name: 'A', area: 5, count: 61 }], count60: [{ name: 'A', area: 5, count: 60 }], countNeg: [{ name: 'A', area: 5, count: -1 }], countEmpty: [{ name: 'A', area: 5, count: '' }], countNull: [{ name: 'A', area: 5, count: null }], countBad: [{ name: 'A', area: 5, count: 'x' }], countBool: [{ name: 'A', area: 5, count: true }],
  many: [{ name: 'A', area: 5, count: 40 }, { name: 'B', area: 5, count: 21 }], manyOk: [{ name: 'A', area: 5, count: 40 }, { name: 'B', area: 5, count: 20 }],
  sides: [{ name: 'S', width: 3, depth: 4 }, { name: 'S2', width: '3', depth: '4', count: 2 }], sideSmall: [{ name: 'S', width: 0.4, depth: 4 }], sideBig: [{ name: 'S', width: 201, depth: 4 }], sideOnlyW: [{ name: 'S', width: 3 }], sideOnlyD: [{ name: 'S', depth: 3 }], sideBad: [{ name: 'S', width: 'x', depth: 3 }], sideNeg: [{ name: 'S', width: -3, depth: 3 }], sideZeroEmpty: [{ name: 'S', width: '', depth: '', area: 9 }], sideNullArea: [{ name: 'S', width: null, depth: 3, area: 9 }],
  areaSmall: [{ name: 'S', area: 0.4 }], areaBig: [{ name: 'S', area: 10001 }], areaMax: [{ name: 'S', area: 10000 }], areaStr: [{ name: 'S', area: '12.5' }], areaNone: [{ name: 'S' }], areaBad: [{ name: 'S', area: 'x' }], areaInf: [{ name: 'S', area: 'Infinity' }], areaNeg: [{ name: 'S', area: -4 }], areaHalf: [{ name: 'S', area: 0.5 }],
  big: [{ name: 'S', width: 200, depth: 50 }], dup: [{ name: 'A', area: 5, count: 2 }, { name: 'A', area: 6 }],
};
for (const k of Object.keys(lists)) run('expandRooms', [k], R((n) => P.expandRooms(lists[n])));
// ---- entranceIndex
const rs = {
  hall: [rm('Kitchen', 12), rm('Hall', 5), rm('Bed', 14)], hall2: [rm('Kitchen', 12), rm('Hall 2', 5), rm('Hall 1', 5)], entry: [rm('Kitchen', 12), rm('Main Entry', 6)], none: [rm('Kitchen', 12), rm('Bed', 14), rm('Bath', 5)], tie: [rm('A', 10), rm('B', 10)],
  words: [rm('Entrance', 5), rm('The Lobby!', 5), rm('Corridor', 5)], lobby: [rm('Lobby 3', 9), rm('K', 12)], corridor: [rm('K', 12), rm('long-corridor', 6)], unicode: [rm('Ünï Hall', 4), rm('B', 5)], accent: [rm('Hállo', 4), rm('Entry\u0301', 5), rm('X', 20)], ws: [rm('  hall  7 ', 4), rm('A', 9)], digits: [rm('Bed 12', 4), rm('Bed 2', 5)], upper: [rm('HALL', 4), rm('B', 5)],
  sigma: [rm('ΣΑΣ', 4), rm('σας', 5)], one: [rm('Only', 5)], hallMid: [rm('Hallway', 8), rm('Hall way', 6)],
};
const names = [undefined, null, '', ' ', 'Hall', 'hall', 'HALL ', 'Hall 2', 'hall 1', 'Bed', 'bed 2', 'Nope', 5, 0, true, ['Hall'], { a: 1 }, 'x'.repeat(100), 'σας', 'ΣΑΣ', 'ünï hall'];
for (const k of Object.keys(rs)) for (const [i, nm] of names.entries()) run('entranceIndex', [k, i], R((n, j) => P.entranceIndex(rs[n], names[j])));
// ---- mergeRuns
const cutsets = {
  basic: [{ v: true, at: 3, s0: 0, s1: 4 }, { v: true, at: 3, s0: 4, s1: 8 }, { v: false, at: 2, s0: 0, s1: 3 }, { v: false, at: 2, s0: 5, s1: 6 }, { v: true, at: 3.0000001, s0: 8, s1: 9 }, { v: true, at: 5, s0: 0, s1: 1 }],
  order: [{ v: true, at: 5, s0: 3, s1: 4 }, { v: true, at: 5, s0: 1, s1: 3 }, { v: true, at: 2, s0: 0, s1: 1 }, { v: false, at: 1, s0: 0, s1: 1 }, { v: false, at: 1, s0: 0.5, s1: 2 }], empty: [], overlap: [{ v: true, at: 1, s0: 0, s1: 10 }, { v: true, at: 1, s0: 2, s1: 3 }, { v: true, at: 1, s0: 11, s1: 12 }], touch: [{ v: true, at: 1, s0: 0, s1: 1 }, { v: true, at: 1, s0: 1.0000009, s1: 2 }, { v: true, at: 1, s0: 2.1, s1: 3 }], near: [{ v: true, at: 1, s0: 0, s1: 1 }, { v: true, at: 1.0000009, s0: 0.5, s1: 2 }, { v: true, at: 1.000002, s0: 0.5, s1: 2 }],
};
for (const k of Object.keys(cutsets)) run('mergeRuns', [k], (n) => P.mergeRuns(cutsets[n]));
// ---- trees
const trees = { leaf: 0, two: { v: true, a: 0, b: 1 }, three: { v: false, a: { v: true, a: 0, b: 1 }, b: 2 }, four: { v: true, a: { v: false, a: 0, b: 1 }, b: { v: false, a: 2, b: 3 } }, deepL: { v: true, a: { v: false, a: { v: true, a: 0, b: 1 }, b: 2 }, b: 3 }, deepR: { v: true, a: 0, b: { v: false, a: 1, b: { v: true, a: 2, b: 3 } } }, five: { v: true, a: { v: false, a: 0, b: { v: true, a: 1, b: 2 } }, b: { v: false, a: 3, b: 4 } } };
const nj = (n) => JSON.parse(JSON.stringify(n));
for (const k of Object.keys(trees)) {
  run('copyTree', [k], (n) => { const t = nj(trees[n]); const c = P.copyTree(t); return { tree: c, same: c === t }; });
  run('innerNodes', [k], (n) => P.innerNodes(nj(trees[n])).map(nj));
  run('leafSlots', [k], (n) => P.leafSlots(nj(trees[n])).map(([p, kk]) => [nj(p), kk]));
}
// ---- fitting
const ctxOf = (rooms, o = {}) => ({ rooms, to: o.to ?? 0.184, ti: o.ti ?? 0.114, door: o.door ?? 0.914, entrance: o.entrance ?? 0, outline: o.outline ?? null, evals: 0 });
const rooms3 = [rm('Hall', 8), rm('Kitchen', 14), rm('Bed', 12)];
const rooms4 = [rm('Hall', 6), rm('Living', 24), rm('Kitchen', 12), rm('Bath', 5)];
const roomsW = [rm('Hall', 6), rm('Living', 24, 6, 4), rm('Kitchen', 12), rm('Bath', 6, 2, 3)];
const rooms5 = [rm('Hall', 7), rm('Living', 22), rm('Kitchen', 11), rm('Bed 1', 13), rm('Bath', 5)];
const fitCases = [
  ['three-auto', rooms3, trees.three, {}, 1.5], ['three-wide', rooms3, trees.three, {}, 3], ['four-auto', rooms4, trees.four, {}, 1.5], ['four-deepL', rooms4, trees.deepL, {}, 1.2], ['four-deepR', rooms4, trees.deepR, { entrance: 1 }, 1.8], ['four-outline', rooms4, trees.four, { outline: { width: 9, depth: 8 } }, 9 / 8], ['W-auto', roomsW, trees.four, {}, 1.5], ['W-outline', roomsW, trees.four, { outline: { width: 10, depth: 8.5 } }, 10 / 8.5], ['W-tight', roomsW, trees.deepL, { outline: { width: 8, depth: 7 } }, 8 / 7], ['W-big', roomsW, trees.deepR, { outline: { width: 14, depth: 12 } }, 14 / 12], ['five-auto', rooms5, trees.five, {}, 1.5], ['five-thick', rooms5, trees.five, { to: 0.3, ti: 0.2, door: 1 }, 1.35], ['two', [rm('A', 10), rm('B', 20)], trees.two, {}, 1.5], ['two-outline', [rm('A', 10), rm('B', 20)], trees.two, { outline: { width: 7, depth: 5 } }, 1.4], ['tiny', [rm('A', 0.5), rm('B', 0.5)], trees.two, {}, 1.5], ['huge', [rm('A', 5000), rm('B', 2000)], trees.two, {}, 1],
];
const fitOf = (c) => { const [, rooms, tree, o, asp] = c; return { ctx: ctxOf(rooms, o), tree: nj(tree), asp }; };
for (const [i, c] of fitCases.entries()) {
  run('fit', [i], (k) => { const { ctx, tree, asp } = fitOf(fitCases[k]); return P.fit(tree, ctx, asp); });
  run('cutLines', [i], (k) => { const { ctx, tree, asp } = fitOf(fitCases[k]); const f = P.fit(tree, ctx, asp); const cells = [], cuts = []; P.cut(tree, f.demand, f.dom[0], f.dom[1], f.dom[2], f.dom[3], cells, cuts); return { cells, cuts }; });
  for (const door of [0.5, 0.914, 2]) {
    run('sharedWalls', [i, door], (k, d) => { const { ctx, tree, asp } = fitOf(fitCases[k]); return P.sharedWalls(P.fit(tree, ctx, asp), d); });
    run('outerSide', [i, door], (k, d) => { const { ctx, tree, asp } = fitOf(fitCases[k]); const f = P.fit(tree, ctx, asp); return ctx.rooms.map((_, r) => P.outerSide(f, r, d)); });
  }
  run('doorTree', [i], (k) => { const { ctx, tree, asp } = fitOf(fitCases[k]); const f = P.fit(tree, ctx, asp); const r = P.doorTree(P.sharedWalls(f, ctx.door), ctx.rooms, ctx.entrance); return { cost: r.cost.map(inf), via: r.via }; });
  run('score', [i], (k) => { const { ctx, tree, asp } = fitOf(fitCases[k]); const s = P.score(tree, ctx, asp); return { s, evals: ctx.evals }; });
  run('climb', [i, 300], (k, b) => { const { ctx, tree, asp } = fitOf(fitCases[k]); const s = P.climb(tree, ctx, asp, b); return { s, evals: ctx.evals, tree }; });
}
const shapeRooms = [rm('A', 10), rm('B', 12, 4, 3), rm('C', 12, 3, 4), rm('D', 9, 3, 3)];
for (const [i] of shapeRooms.entries()) for (const r of [[0, 0, 3, 4], [0, 0, 8, 2], [0, 0, 0, 5], [0, 0, 5, -1], [1, 1, 5, 4], [0, 0, 4, 3], [0, 0, 9, 1], [0, 0, 1, 9], [0, 0, 3, 3], [0, 0, NaN, 3].map((x) => (Number.isNaN(x) ? 'NaN' : x))]) run('shapeOff', [i, r], (k, rr) => P.shapeOff(shapeRooms[k], rr.map((x) => (x === 'NaN' ? NaN : x))));
// ---- halve / strip / search
const orders = { id3: [0, 1, 2], id4: [0, 1, 2, 3], big5: [1, 0, 2, 4, 3], one: [2], two: [3, 1] };
for (const [on, o] of Object.entries(orders)) for (const [rn, rooms] of [['r5', rooms5], ['rW', roomsW]]) for (const [w, h] of [[1.5, 1], [1, 1], [1, 2], [3, 3]]) {
  const ok = o.every((i) => i < rooms.length);
  if (!ok) continue;
  run('halve', [on, rn, w, h], (a, b, ww, hh) => P.halve(orders[a], { rooms: { r5: rooms5, rW: roomsW }[b] }, ww, hh));
  run('strip', [on, rn, w, h], (a, b, ww, hh) => P.strip(orders[a], { rooms: { r5: rooms5, rW: roomsW }[b] }, ww, hh));
}
const searchCases = [['one-auto', [rm('Studio', 25)], {}], ['one-W', [rm('Studio', 20, 5, 4)], {}], ['one-outline', [rm('Studio', 25)], { outline: { width: 6, depth: 5 } }], ['three', rooms3, {}], ['four', rooms4, {}], ['W', roomsW, {}], ['W-outline', roomsW, { outline: { width: 10, depth: 8.5 } }], ['five', rooms5, { entrance: 1 }], ['hall-named', rooms5, { entrance: 0 }]];
for (const [i] of searchCases.entries()) run('search', [i], (k) => { const [, rooms, o] = searchCases[k]; const ctx = ctxOf(rooms, o); const r = P.search(ctx); return { tree: r.tree, aspect: r.aspect, s: r.s ?? null, evals: ctx.evals }; });
// ---- planRooms
const plans = {
  flat: { rooms: [{ name: 'Hall', area: 8 }, { name: 'Living', area: 24 }, { name: 'Kitchen', area: 12 }, { name: 'Bedroom', count: 2, area: 14 }, { name: 'Bath', area: 5 }] },
  typed: { rooms: [{ name: 'Hall', area: 6 }, { name: 'Living', width: 6, depth: 4 }, { name: 'Kitchen', area: 12 }, { name: 'Bath', width: 2, depth: 3 }] },
  single: { rooms: [{ name: 'Studio', area: 25 }] }, singleW: { rooms: [{ name: 'Studio', width: 5, depth: 4 }] }, two: { rooms: [{ name: 'A', area: 10 }, { name: 'B', area: 20 }] },
  outline: { rooms: [{ name: 'Hall', area: 6 }, { name: 'Living', area: 24 }, { name: 'Kitchen', area: 12 }, { name: 'Bath', area: 5 }], outline: { width: 9, depth: 8 } },
  outlineSmall: { rooms: [{ name: 'Hall', area: 6 }, { name: 'Living', area: 24 }, { name: 'Kitchen', area: 12 }], outline: { width: 5, depth: 5 } }, outlineBig: { rooms: [{ name: 'Hall', area: 6 }, { name: 'Living', area: 24 }], outline: { width: 15, depth: 12 } },
  outlineBad: { rooms: [{ name: 'A', area: 10 }], outline: { width: 'x', depth: 5 } }, outlineHuge: { rooms: [{ name: 'A', area: 10 }], outline: { width: 1001, depth: 5 } }, outlineOneSide: { rooms: [{ name: 'A', area: 10 }], outline: { width: 6 } }, outlineEmpty: { rooms: [{ name: 'A', area: 10 }, { name: 'B', area: 12 }], outline: {} }, outlineZero: { rooms: [{ name: 'A', area: 10 }, { name: 'B', area: 12 }], outline: { width: 0, depth: 0 } }, outlineThin: { rooms: [{ name: 'A', area: 10 }, { name: 'B', area: 10 }], outline: { width: 20, depth: 1 } },
  walls: { rooms: [{ name: 'Hall', area: 7 }, { name: 'Living', area: 20 }, { name: 'Kitchen', area: 11 }], wall: { outer: 0.3, inner: 0.2 }, door: { width: 1 } }, wallsBad: { rooms: [{ name: 'Hall', area: 7 }, { name: 'Living', area: 20 }], wall: { outer: -1, inner: 'x' }, door: { width: 0 } }, wallsNull: { rooms: [{ name: 'Hall', area: 7 }, { name: 'Living', area: 20 }], wall: null, door: null },
  entrance: { rooms: [{ name: 'Kitchen', area: 12 }, { name: 'Hall', area: 5 }, { name: 'Bed', area: 14 }, { name: 'Bath', area: 5 }], entrance: 'Kitchen' }, entranceBad: { rooms: [{ name: 'Kitchen', area: 12 }], entrance: 'Nope' }, entranceBare: { rooms: [{ name: 'Bed', count: 3, area: 12 }, { name: 'Living', area: 25 }], entrance: 'bed' },
  none: { rooms: [] }, undef: {}, thin: { rooms: [{ name: 'A', area: 0.5 }, { name: 'B', area: 0.5 }] }, wc: { rooms: [{ name: 'Hall', area: 6 }, { name: 'WC', area: 3 }, { name: 'Wc 2', area: 3 }, { name: 'Cwc', area: 3 }, { name: 'Living', area: 20 }, { name: 'Store', area: 4 }, { name: 'Pantry', area: 4 }] },
  seven: { rooms: [{ name: 'Hall', area: 8 }, { name: 'Living', area: 30 }, { name: 'Kitchen', area: 14 }, { name: 'Master', area: 18 }, { name: 'Bed', count: 2, area: 12 }, { name: 'Bath', count: 2, area: 6 }, { name: 'Closet', area: 3 }] },
  tall: { rooms: [{ name: 'A', area: 40 }, { name: 'B', area: 5 }, { name: 'C', area: 5 }, { name: 'D', area: 5 }] }, equal: { rooms: [{ name: 'R', count: 6, area: 10 }] }, mixed: { rooms: [{ name: 'Hall', area: 6 }, { name: 'Open', width: 8, depth: 3 }, { name: 'Room', width: 3, depth: 8 }, { name: 'Sq', width: 4, depth: 4 }, { name: 'Free', area: 15 }] },
  twelve: { rooms: [{ name: 'Hall', area: 9 }, { name: 'Living', area: 28 }, { name: 'Dining', area: 16 }, { name: 'Kitchen', area: 14 }, { name: 'Study', area: 10 }, { name: 'Bedroom', count: 4, area: 13 }, { name: 'Bath', count: 3, area: 6 }] },
  twentyfive: { rooms: [{ name: 'Lobby', area: 20 }, { name: 'Office', count: 20, area: 15 }, { name: 'Meeting', count: 3, area: 25 }, { name: 'WC', count: 2, area: 6 }] },
  strDims: { rooms: [{ name: 'A', area: '12' }, { name: 'B', area: '9' }, { name: 'C', area: 10 }] },
};
for (const k of Object.keys(plans)) run('planRooms', [k], R((n) => P.planRooms(plans[n])));
run('planRooms', ['noArg'], R(() => P.planRooms()));
// ---- parseRoomLines
const texts = {
  basic: 'Hall; 8\nLiving; 24 m2\nBedroom; 2; 14\nBath; 2 x 3\nStudy\t3,5 × 4\tfoo\nOffice;5*4\n', crlf: 'Hall; 8\r\nLiving; 24\r\n\r\n', comments: '# note\nHall; 8\n  # indented\n\n   \nLiving;24', units: 'A; 12 sqm\nB; 12 SQFT\nC; 12 ft2\nD; 12ft²\nE; 12 m²\nF; 12,5 m2\nG; 12m\nH; 1.5.5', sizes: 'A; 2m x 3m\nB; 2 M X 3 M\nC; 2,5 x 3,5\nD; 2 x 3 x 4\nE; x 3\nF; 2 x\nG; 0 x 3\nH; -2 x 3\nI; 2 ×  3\nJ; 2*3\nK; 2 *\t3',
  counts: 'A; 1; 5\nB; 2; 5\nC; 0; 5\nD; 1.5; 5\nE; x; 5\nF; 3; 2 x 3\nG; 61; 5\nH; 60; 5\nI;;5\nJ; 2;', bad: 'justname\nA; B; C; D\nA;\n;5\n; ; 5\nA; -5\nA; 0\nA; abc\nA; 5 x', semis: 'A;;;5\nB;5;;\n;;;', tabs: 'A\t5\nB\t2\t6\nC \t 4 x 5', long: 'x'.repeat(100) + ';zzz', unicode: 'Küche; 12\nÜber; 3 × 4', empty: '', nulls: null, num: 12, spaces: '  A ;  5  \n', trailing: 'A; 5 m2 \n', hash: '#A; 5\n A; 5 #', multi: 'A; 5 m2m2\nB; 5 m\nC; 4 m x 4 m\nD; 4m×4m', big: Array.from({ length: 150 }, (_, i) => `Room ${i}; ${i + 1}`).join('\n'), xs: 'A; 3 xx 4\nB; 3 x x 4\nC; 3x4\nD; 3 X 4\nE; 3 x\t4', mixed: 'A; 5\n\tB; 6\n\nC;7\r\nD;8\rE;9',
};
for (const k of Object.keys(texts)) run('parseRoomLines', [k], (n) => (n === 'big' ? (() => { const r = P.parseRoomLines(texts.big); return { n: r.rooms.length, first: r.rooms[0], last: r.rooms.at(-1), skipped: r.skipped }; })() : P.parseRoomLines(texts[n])));
// ---- errorFill (room-plan-bim.js)
try {
  const { imp } = await import('../fp22_b2_lib.mjs');
  const B = await imp('room-plan-bim.js');
  const fills = [null, undefined, {}, { need: 10, have: 8, rooms: 7 }, { need: 0, have: 1 }, { name: 'x' }, { need: 'a', have: null, rooms: 3, extra: 5 }, 5, 'str'];
  for (const [i] of fills.entries()) run('errorFill', [i], (k) => B.errorFill(fills[k], (v) => 'A' + String(v)));
} catch (e) { console.error('errorFill not run:', e.message); }
save('fp22_b4_roomplan_oracle.json', { lists, rs, names, cutsets, trees, fitCases: fitCases.map(([n, rooms, tree, o, asp]) => ({ n, rooms, tree, o, asp })), shapeRooms, searchCases, plans, texts: { ...texts, big: null } });
