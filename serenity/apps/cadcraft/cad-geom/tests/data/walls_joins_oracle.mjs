// node walls_joins_oracle.mjs > walls_joins_oracle.json
// Runs app/walls-joins.js and app/walls/joins.js (CadCraft 0.17.0): unitsToMm, newGuid (with a fixed byte source), rowOf, deriveJoins,
// reconcile, joinsIndex, adoptJoins, dedupeGuids, giveGuids, pruneJoins, refreshJoins, mirrorStyles, joinedPredicate, joinedOf,
// squareRows, kindOfChange.
const A = process.env.CC_APP || 'cadcraft-0.17.0/app';
let calls = 0;
const bytesFor = (n, r) => { for (let i = 0; i < r.length; i++) r[i] = (n * 37 + i * 11 + 5) & 255; };
Object.defineProperty(globalThis, 'crypto', { value: { getRandomValues(r) { calls++; bytesFor(calls, r); return r; } }, configurable: true });
const W = await import(A + '/walls-joins.js');
const J = await import(A + '/walls/joins.js');
const S = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x)));
const clone = (o) => JSON.parse(JSON.stringify(o));
const out = {};
// --- units / guids
out.units = [[undefined, undefined], [2, ''], [2, 'millimeters'], [2, 'Meters'], [1, ''], [4, ''], [3, 'inches'], [2, 'furlongs'], [0, 'feet'], [5, 'x'], [2, 'kilometers']].map(([l, u]) => ({ lunits: l ?? null, units: u ?? null, r: W.unitsToMm({ meta: { ...(l === undefined ? {} : { lunits: l }), ...(u === undefined ? {} : { units: u }) } }) }));
out.units.push({ lunits: null, units: null, none: true, r: W.unitsToMm({}) }, { lunits: null, units: null, none: true, nometa: true, r: W.unitsToMm({ meta: { lunits: null, units: null } }) });
calls = 0;
out.guids = Array.from({ length: 5 }, () => W.newGuid());
// --- rowOf / deriveJoins
const wall = (id, ax, ay, bx, by, extra = {}) => ({ id, a: { x: ax, y: ay }, b: { x: bx, y: by }, t: 200, jn: [], ...extra });
const ws = [wall(1, 0, 0, 1000, 0, { g: 'g1', jo: '' }), wall(2, 1000, 0, 1000, 800, { g: 'g2', jo: 'b' }), wall(3, 500, 0, 500, 600, { g: 'g3', jo: 'ab' }), wall(4, 0, 300, 1000, 300, { g: 'g4', jo: 'x' })];
out.rows = ws.map((w) => ({ w, r: S(W.rowOf(w, 25.4)) }));
const rowSets = [];
const rw = (guid, a, b, extra = {}) => ({ guid, a, b, t: 200, bulge: 0, joinOff: { a: false, b: false }, ...extra });
const sets = [
  [rw('a', [0, 0], [1000, 0]), rw('b', [1000, 0], [1000, 800])],
  [rw('a', [0, 0], [1000, 0]), rw('b', [1000.5, 0.5], [1000, 800])],
  [rw('a', [0, 0], [1000, 0]), rw('b', [1002, 0], [1000, 800])],
  [rw('a', [0, 0], [1000, 0]), rw('b', [500, 0], [500, 800])],
  [rw('a', [0, 0], [1000, 0]), rw('b', [500, 50], [500, 800])],
  [rw('a', [0, 0], [1000, 0]), rw('b', [500, 101], [500, 800])],
  [rw('a', [0, 0], [1000, 0]), rw('b', [500, 100.9], [500, 800])],
  [rw('a', [0, -500], [1000, 500]), rw('b', [0, 500], [1000, -500])],
  [rw('a', [0, 0], [1000, 0]), rw('b', [500, -400], [500, 400])],
  [rw('a', [0, 0], [1000, 0]), rw('b', [1000, 0], [2000, 0])],
  [rw('a', [0, 0], [1000, 0], { bulge: 0.3 }), rw('b', [500, 0], [500, 800])],
  [rw('a', [0, 0], [1000, 0]), rw('b', [500, 0], [500, 800], { bulge: -1 })],
  [rw('a', [0, 0], [1000, 0], { joinOff: { a: false, b: true } }), rw('b', [1000, 0], [1000, 800])],
  [rw('a', [0, 0], [1000, 0], { joinOff: { a: true, b: true } }), rw('b', [500, 0], [500, 800], { joinOff: { a: true, b: false } })],
  [rw('a', [0, 0], [0, 0]), rw('b', [0, 0], [10, 0]), rw('c', [0, 0], [0, 0])],
  [rw('b', [1000, 0], [1000, 800]), rw('a', [0, 0], [1000, 0]), rw('c', [1000, 800], [0, 800]), rw('d', [0, 800], [0, 0])],
  [rw('a', [0, 0], [1000, 0], { t: 0 }), rw('b', [500, 1], [500, 800], { t: 0 })],
  [rw('a', [0, 0], [1000, 0], { t: undefined }), rw('b', [500, 0.5], [500, 800])],
  [rw('a:start', [0, 0], [1000, 0]), rw('a', [0, 0], [10, 10])],
  [rw('É', [0, 0], [1000, 0]), rw('😀', [1000, 0], [1000, 800]), rw('z', [1000, 800], [0, 0])],
  [rw('a', [0, 0], [1000, 0]), rw('a', [1000, 0], [1000, 800])],
  [rw('a', [0, 0], [1000, 0]), rw('b', [500, 0], [500, 800])].map((r) => ({ ...r, a: [r.a[0], r.a[1]] })),
  [],
];
out.derive = [];
for (const tol of [undefined, 1, 0, 5]) for (const s of sets) {
  const r = tol === undefined ? J.deriveJoins(s) : J.deriveJoins(s, { tol });
  out.derive.push({ rows: S(s), tol: tol ?? 1, r: S(r) });
}
const all = out.derive.flatMap((d) => d.r);
out.reconcile = [];
for (let i = 0; i + 3 < all.length && i < 12; i += 3) out.reconcile.push({ derived: all.slice(i, i + 3), stored: all.slice(i + 1, i + 5).concat([{ key: 'zz', a: { guid: 'q', pos: 'start' }, b: { guid: 'r', pos: 'end' }, kind: 'L' }]), r: S(J.reconcile(all.slice(i, i + 3), all.slice(i + 1, i + 5).concat([{ key: 'zz', a: { guid: 'q', pos: 'start' }, b: { guid: 'r', pos: 'end' }, kind: 'L' }]))) });
out.index = [all.slice(0, 5), all.slice(3, 12), []].map((recs) => ({ recs, r: [...J.joinsIndex(recs)] }));
out.keys = [['a', 'start', 'b', 'end'], ['b', 'end', 'a', 'start'], ['a', 'start', 'a', 'start'], ['x:y', 'mid', 'x', 'y:mid'], ['É', 'start', 'z', 'end']].map(([g1, p1, g2, p2]) => ({ g1, p1, g2, p2, r: J.joinKey({ guid: g1, pos: p1 }, { guid: g2, pos: p2 }) }));
out.kinds = [['start', 'end'], ['start', 'mid'], ['mid', 'end'], ['mid', 'mid'], ['x', 'y'], ['mid', '']].map(([p, q]) => ({ p, q, r: J.kindOf(p, q) }));
// --- scenarios on a drawing
const mapOf = (list) => new Map(list.map((w) => [w.id, w]));
const dump = (cur) => S([...cur.values()]);
const floors = { 1: 'L1', 2: 'L1', 3: 'L1', 4: 'L1', 5: 'L1', 6: 'L2', 7: 'L2', 8: 'L1', 9: 'L1', 10: 'L1' };
const floorOf = (id) => floors[id] ?? '';
const house = () => [
  wall(1, 0, 0, 10000, 0), wall(2, 10000, 0, 10000, 8000), wall(3, 10000, 8000, 0, 8000), wall(4, 0, 8000, 0, 0),
  wall(5, 5000, 0, 5000, 8000), wall(6, 0, 0, 10000, 0), wall(7, 10000, 0, 10000, 8000), wall(8, 2000, 4000, 8000, 4000), wall(9, 20000, 0, 21000, 0), wall(10, 6000, -3000, 6000, 3000),
];
const stateOf = (list, name) => ({ name, walls: S(list) });
const adopt = [];
for (const [name, k, preSet] of [['plain', 1, []], ['inch', 25.4, []], ['pre', 1, [5, 8]], ['preAll', 1, [1, 2, 3, 4, 5, 8, 10]]]) {
  const list = house();
  const cur = mapOf(list);
  const pre = new Map();
  for (const id of preSet) { const w = clone(cur.get(id)); w.a.x += 300; w.b.y += 200; pre.set(id, w); }
  calls = 0;
  const touched = W.adoptJoins(cur, pre, k, floorOf);
  adopt.push({ name, k, in: S(house()), pre: S([...pre.values()]), touched: [...touched], r: dump(cur) });
}
// some walls already with ids
{
  const list = house().map((w, i) => (i % 3 === 0 ? { ...w, g: 'old' + i, jn: [] } : w));
  const cur = mapOf(list); calls = 0;
  const before = S(list);
  const touched = W.adoptJoins(cur, new Map(), 1, floorOf);
  adopt.push({ name: 'mixed', k: 1, in: before, pre: [], touched: [...touched], r: dump(cur) });
  const done = mapOf(house().map((w) => ({ ...w, g: 'g' + w.id })));
  const doneBefore = S([...done.values()]);
  const t2 = W.adoptJoins(done, new Map(), 1, floorOf);
  adopt.push({ name: 'none', k: 1, in: doneBefore, pre: [], touched: [...t2], r: dump(done) });
}
out.adopt = adopt;
// refresh
const base = () => { const list = house().map((w) => ({ ...w, g: 'g' + w.id })); const cur = mapOf(list); calls = 0; W.adoptJoins(mapOf(house()), new Map(), 1, floorOf); return list; };
const refresh = [];
const withJoins = () => { const cur = mapOf(house()); calls = 0; W.adoptJoins(cur, new Map(), 1, floorOf); return [...cur.values()]; };
for (const [name, edit, subjects] of [
  ['unchanged', () => {}, [1, 5]],
  ['moved', (m) => { m.get(5).a.x = 7000; m.get(5).b.x = 7000; }, [5]],
  ['movedFar', (m) => { m.get(5).a.x = 50000; m.get(5).b.x = 50000; }, [5]],
  ['movedBack', (m) => { m.get(9).a.x = 0; m.get(9).a.y = 8000; m.get(9).b.x = 0; m.get(9).b.y = 4000; }, [9]],
  ['two', (m) => { m.get(1).b.x = 9000; m.get(2).a.x = 9000; }, [1, 2]],
  ['floorsApart', (m) => { m.get(6).a.y = 4000; m.get(6).b.y = 4000; }, [6]],
  ['unknownId', () => {}, [99, 1]],
  ['noGuid', (m) => { delete m.get(8).g; }, [8, 9]],
  ['missingOther', (m) => { m.get(1).jn.push({ o: 'ghost', me: 'start', ot: 'end', k: 'L' }); }, [1]],
  ['joinOff', (m) => { m.get(5).jo = 'a'; }, [5]],
  ['thick', (m) => { m.get(10).t = 20000; }, [10]],
]) {
  const list = withJoins(); const cur = mapOf(list);
  edit(cur);
  const before = S([...cur.values()]);
  const touched = W.refreshJoins(cur, new Set(subjects), floorOf, 1);
  refresh.push({ name, in: before, subjects, touched: [...touched], r: dump(cur) });
}
out.refresh = refresh;
// dedupe / give / prune
const dd = [];
{
  const mk = () => [{ ...wall(1, 0, 0, 10, 0), g: 'same', jn: [{ o: 'x', me: 'end', ot: 'start', k: 'L' }], h: [{ to: { wall: 'x' } }] }, { ...wall(2, 0, 0, 10, 0), g: 'same', jn: [{ o: 'y', me: 'end', ot: 'start', k: 'L' }] }, { ...wall(3, 5, 5, 6, 6), g: 'same' }, { ...wall(4, 5, 5, 6, 6), g: 'other', jn: [] }, wall(5, 1, 1, 2, 2), { ...wall(6, 0, 0, 1, 1), g: 'other', jn: [] }];
  for (const isNewIds of [[], [1], [1, 2], [3, 6]]) {
    const cur = mapOf(mk()); calls = 0;
    const touched = W.dedupeGuids(cur, (id) => isNewIds.includes(id));
    dd.push({ fn: 'dedupe', isNew: isNewIds, in: S(mk()), touched: [...touched], r: dump(cur) });
  }
  const cur = mapOf(mk()); calls = 0;
  const t = W.giveGuids(cur);
  dd.push({ fn: 'give', in: S(mk()), touched: [...t], r: dump(cur) });
  const mkp = () => [{ ...wall(1, 0, 0, 10, 0), g: 'a', jn: [{ o: 'b', me: 'end', ot: 'start', k: 'L' }, { o: 'gone', me: 'start', ot: 'end', k: 'L' }], h: [{ to: { wall: 'b' } }, { to: { wall: 'gone' } }, { to: {} }, { to: { wall: '' } }, {}, { to: { wall: 7 } }] }, { ...wall(2, 0, 0, 10, 0), g: 'b', jn: [{ o: 'a', me: 'start', ot: 'end', k: 'L' }], h: [{ to: { wall: 'zz' } }] }, { ...wall(3, 0, 0, 10, 0), jn: [] , h: [{ to: { wall: 'nope' } }] }, { ...wall(4, 0, 0, 10, 0), g: 'd', jn: [], h: [{ to: { wall: 'nope' } }] }, { ...wall(5, 0, 0, 10, 0), g: 'e', jn: [{ o: 'qq', me: 'end', ot: 'end', k: 'L' }] }];
  const curp = mapOf(mkp());
  const tp = W.pruneJoins(curp);
  dd.push({ fn: 'prune', in: S(mkp()), touched: [...tp], r: dump(curp) });
}
out.guard = dd;
// mirror styles
const mir = [];
{
  const L = (g, other, me, ot, extra = {}) => ({ o: other, me, ot, k: 'L', ...extra });
  const mk = () => [
    { ...wall(1, 0, 0, 10, 0), g: 'g1', jn: [L('g1', 'g2', 'end', 'start', { st: 'miter', th: 1 }), L('g1', 'g4', 'start', 'start', { st: 'butt', th: 0 })] },
    { ...wall(2, 10, 0, 10, 10), g: 'g2', jn: [L('g2', 'g1', 'start', 'end', { st: 'butt', th: 0 }), { o: 'g3', me: 'end', ot: 'mid', k: 'T', st: 'x', th: 1 }] },
    { ...wall(3, 5, 5, 10, 10), g: 'g3', jn: [{ o: 'g2', me: 'mid', ot: 'end', k: 'T' }] },
    { ...wall(4, 0, 0, 0, 10), g: 'g4', jn: [L('g4', 'g1', 'start', 'start', { st: 'butt', th: 1 })] },
    { ...wall(5, 0, 0, 0, 10), g: 'g5', jn: [L('g5', 'g6', 'end', 'start')] }, { ...wall(6, 0, 0, 0, 10), g: 'g6', jn: [L('g6', 'g5', 'start', 'end', { st: 'round', th: 0 })] },
    wall(7, 0, 0, 1, 1),
  ];
  for (const drivers of [[1], [2], [1, 2], [2, 1], [3], [4], [1, 4], [5], [6], [5, 6], [7, 99], []]) {
    const cur = mapOf(mk());
    const touched = W.mirrorStyles(cur, new Set(drivers));
    mir.push({ drivers, in: S(mk()), touched: [...touched], r: dump(cur) });
  }
}
out.mirror = mir;
// joined
{
  const list = withJoins();
  const cur = mapOf(list);
  out.joined = { in: S(list), pairs: [], of: [] };
  for (const a of [1, 2, 5, 9, 99]) for (const b of [1, 2, 3, 5, 8, 9, 99]) out.joined.pairs.push([a, b, W.joinedPredicate(cur)(a, b)]);
  for (const w of list) out.joined.of.push([w.id, W.joinedOf(cur, w).map((x) => x.id)]);
  out.joined.of.push(['none', W.joinedOf(cur, { id: 0 }).map((x) => x.id)]);
  // squareRows
  const fid = new Map(Object.entries(floors).map(([k, v]) => [Number(k), v]));
  const pre = new Map([[5, { ...clone(cur.get(5)), a: { x: 4000, y: 0 }, b: { x: 4000, y: 8000 } }]]);
  out.square = [['L1', 1, false], ['L2', 25.4, true], [null, 1, true], ['none', 1, false]].map(([f, k, usePre]) => ({ floor: f, k, usePre, r: S(W.squareRows(cur, fid, f, k, usePre ? pre : new Map())) }));
  out.square_in = { pre: S([...pre.values()]) };
}
// kindOfChange
const P = (x, y) => ({ x, y });
const changes = [
  { a0: P(0, 0), b0: P(10, 0), a1: P(5, 5), b1: P(15, 5) }, { a0: P(0, 0), b0: P(10, 0), a1: P(0, 0), b1: P(0, 0) }, { a0: P(0, 0), b0: P(10, 0), a1: P(0, 0), b1: P(20, 0) }, { a0: P(0, 0), b0: P(10, 0), a1: P(-5, 0), b1: P(10, 0) },
  { a0: P(0, 0), b0: P(10, 0), a1: P(0, 0), b1: P(10, 5) }, { a0: P(0, 0), b0: P(10, 0), a1: P(0, 3), b1: P(10, 3.0000001) }, { a0: P(0, 0), b0: P(0, 0), a1: P(1, 1), b1: P(2, 2) }, { a0: P(0, 0), b0: P(10, 10), a1: P(0, 0), b1: P(20, 20) },
  { a0: P(0, 0), b0: P(10, 10), a1: P(0, 0), b1: P(20, 19) }, { a0: P(1e6, 1e6), b0: P(1e6 + 10, 1e6), a1: P(1e6, 1e6), b1: P(1e6 + 30, 1e6 + 1e-9) }, { a0: P(0, 0), b0: P(10, 0), a1: P(0, 0), b1: P(10 + 1e-8, 0) }, { a0: P(0, 0), b0: P(10, 0), a1: P(1e-8, 0), b1: P(10, 0) },
  { a0: P(0, 0), b0: P(10, 0), a1: P(NaN, 0), b1: P(10, 0) },
];
out.change = changes.map((c) => ({ c: S(c), r: S(W.kindOfChange(c)) }));
process.stdout.write(JSON.stringify(out));
