// CC_APP=<0.17.0 app folder> node autocomplete_oracle.mjs > autocomplete_oracle.json
// Runs app/autocomplete.js (CadCraft 0.17.0): recentEntities on a fake drawing (layers on / off / locked), suggestionsFor on 30 drawings
// (studs, grouped copies, stairs, rectangles and chains that close, mixed layers, hostile objects), pickSuggestion, applySuggestion on a
// recording fake drawing, and nextPoint on 40 point lists.
const A = process.env.CC_APP || 'cadcraft-0.17.0/app';
const AC = await import(A + '/autocomplete.js');
const J = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x)));
const ln = (x1, y1, x2, y2, layer = '0') => ({ type: 'line', layer, color: null, x1, y1, x2, y2 });
const pl = (pts, closed = false, layer = '0', extra = {}) => ({ type: 'poly', layer, color: null, closed, pts: pts.map(([x, y, b]) => (b === undefined ? { x, y } : { x, y, b })), ...extra });
const ci = (cx, cy, r, layer = '0') => ({ type: 'circle', layer, color: null, cx, cy, r });
const ar = (cx, cy, r, a0, a1, layer = '0') => ({ type: 'arc', layer, color: null, cx, cy, r, a0, a1 });
const tx = (x, y, s, layer = '0') => ({ type: 'text', layer, color: null, x, y, h: 2.5, s });
const pt = (x, y, layer = '0') => ({ type: 'point', layer, color: null, x, y });
const ins = (x, y, block = 'B', layer = '0') => ({ type: 'insert', layer, color: null, block, x, y, rot: 0, sx: 1, sy: 1 });
const withIds = (list) => list.map((e, i) => ({ ...e, id: i + 1 }));
const studs = (n, dx, flip = false) => Array.from({ length: n }, (_, i) => (flip && i % 2 ? ln(i * dx, 2400, i * dx, 0) : ln(i * dx, 0, i * dx, 2400)));
const zig = (n, rise = 175, run = 280) => { const pts = [[0, 0]]; for (let i = 0; i < n; i++) { const [x, y] = pts[pts.length - 1]; pts.push([x, y + rise]); pts.push([x + run, y + rise]); } return pts; };
const scenarios = {
  studs4: studs(4, 400), studsFlip: studs(5, 400, true), studs2: studs(2, 400), studs1: studs(1, 400), studsUneven: [ln(0, 0, 0, 2400), ln(400, 0, 400, 2400), ln(900, 0, 900, 2400)],
  pairs: [ln(0, 0, 100, 0), ci(50, 20, 5), ln(300, 0, 400, 0), ci(350, 20, 5), ln(600, 0, 700, 0), ci(650, 20, 5)], circles: [ci(0, 0, 5), ci(30, 0, 5), ci(60, 0, 5), ci(90, 0, 5)], texts: [tx(0, 0, 'A'), tx(0, -10, 'B'), tx(0, -20, 'C')],
  points: [pt(0, 0), pt(5, 5), pt(10, 10)], inserts: [ins(0, 0), ins(100, 0), ins(200, 0)], arcs: [ar(0, 0, 5, 0, 1), ar(20, 0, 5, 0, 1), ar(40, 0, 5, 0, 1)], polys: [pl([[0, 0], [10, 0], [10, 5]]), pl([[20, 0], [30, 0], [30, 5]]), pl([[40, 0], [50, 0], [50, 5]])],
  bulgePolys: [pl([[0, 0, 0.5], [10, 0, 0], [10, 5]]), pl([[20, 0, 0.5], [30, 0, 0], [30, 5]])],
  stair: [pl(zig(4))], stair2: [pl(zig(3, 175, 280))], stairClosed: [pl(zig(4), true)], stairBulge: [pl(zig(4).map(([x, y], i) => [x, y, i === 2 ? 0.2 : 0]))], stairIrregular: [pl([[0, 0], [0, 175], [280, 175], [280, 360], [560, 360], [560, 540]])],
  stairPeriod4: [pl([[0, 0], [0, 100], [100, 100], [100, 150], [200, 150], [200, 250], [300, 250], [300, 300], [400, 300], [400, 400], [500, 400], [500, 450], [600, 450], [600, 550]])],
  rect2: [ln(0, 0, 100, 0), ln(100, 0, 100, 50)], rect2b: [ln(0, 0, 100, 0), ln(0, 0, 0, 50)], rect2skew: [ln(0, 0, 100, 0), ln(100, 0, 150, 50)], rectPoly: [pl([[0, 0], [100, 0], [100, 50]])], rectPolyClosed: [pl([[0, 0], [100, 0], [100, 50]], true)],
  chain3: [ln(0, 0, 100, 0), ln(100, 0, 100, 50), ln(100, 50, 0, 50)], chain4: [ln(0, 0, 100, 0), ln(100, 0, 150, 60), ln(150, 60, 50, 100), ln(50, 100, 0, 60)], poly4: [pl([[0, 0], [100, 0], [100, 50], [0, 50]])], poly5: [pl([[0, 0], [100, 0], [140, 40], [100, 80], [0, 80]])],
  closedAlready: [ln(0, 0, 100, 0), ln(100, 0, 100, 50), ln(100, 50, 0, 50), ln(0, 50, 0, 0)], bowtie: [pl([[0, 0], [100, 100], [100, 0], [0, 100]])], zigzagNoClose: [pl([[0, 0], [100, 0], [100, 50], [200, 50], [200, 100]])], reversed: [ln(100, 50, 100, 0), ln(100, 0, 0, 0)],
  mixedLayers: [...studs(3, 400).map((e) => ({ ...e, layer: 'Studs' })), pl(zig(3), false, 'Stair'), ln(5000, 0, 5100, 0, 'Room'), ln(5100, 0, 5100, 50, 'Room')],
  mixedChain: [ln(0, 0, 100, 0), pl([[100, 0], [100, 50], [0, 50]]), ln(0, 50, 0, 10)],
  empty: [], single: [ln(0, 0, 1, 1)], zeroStep: [ln(0, 0, 1, 1), ln(0, 0, 1, 1), ln(0, 0, 1, 1)], nanStep: [ln(0, 0, 1, 1), ln(NaN, 0, 1, 1)], hatch: [{ type: 'hatch', layer: '0', loops: [[0, 0, 1, 0, 1, 1]] }], bigDrawing: Array.from({ length: 100 }, (_, i) => ln(i * 10, 0, i * 10, 5)),
};
const out = { scenarios: [] };
for (const [name, list] of Object.entries(scenarios)) {
  const recent = withIds(list);
  let r; try { r = J(AC.suggestionsFor(null, { recent })); } catch (e) { r = { threw: String(e).slice(0, 50) }; }
  out.scenarios.push({ name, recent: J(recent), r });
}
// picks
out.picks = [];
for (const name of ['studs4', 'mixedLayers', 'pairs']) {
  const recent = withIds(scenarios[name]), list = AC.suggestionsFor(null, { recent });
  for (const cursor of [{ x: 0, y: 0 }, { x: 1600, y: 1200 }, { x: 5100, y: 0 }, { x: 99999, y: 99999 }, { x: 1600, y: 0 }, { x: 5100, y: 100 }]) for (const reach of [0, 50, 500, 1e9]) for (const dis of [false, true]) {
    const dismissed = dis && list.length ? new Set([list[0].key]) : null;
    const p = AC.pickSuggestion(list, cursor, reach, dismissed);
    out.picks.push({ name, cursor, reach, dismissed: dismissed ? [...dismissed][0] : null, idx: p ? list.indexOf(p) : null });
  }
}
// apply: a recording fake drawing
out.apply = [];
for (const name of ['studs4', 'rect2', 'rectPoly', 'poly4', 'chain3', 'stair', 'pairs']) {
  const recent = withIds(scenarios[name]), list = AC.suggestionsFor(null, { recent });
  list.forEach((s, i) => {
    const map = new Map(recent.map((e) => [e.id, e])); let next = recent.length + 1, label = null;
    const doc = { change: (l, f) => { label = l; f(); }, update: (id, e) => { map.set(id, { ...e, id }); }, add: (e) => { const x = { ...e, id: next++ }; map.set(x.id, x); return x; } };
    const ids = AC.applySuggestion(doc, s, 'AC');
    out.apply.push({ name, i, label, ids, map: J([...map.values()]) });
  });
}
// recentEntities on a fake drawing
const fake = (list, hidden = new Set(), locked = new Set()) => { const m = new Map(list.map((e, i) => [i + 1, { ...e, id: i + 1 }])); return { entities: m, nextId: list.length + 1, visible: (e) => !hidden.has(e.layer), editable: (e) => !locked.has(e.layer) }; };
const rec = [ln(0, 0, 1, 1, 'A'), { type: 'hatch', layer: 'A', loops: [] }, ln(0, 0, 1, 2, 'Off'), ln(0, 0, 1, 3, 'Lock'), tx(0, 0, 'x', 'A'), ci(0, 0, 1, 'A'), { type: 'dim', layer: 'A' }, pt(1, 1, 'A'), ins(1, 1, 'B', 'A'), ln(0, 0, 1, 4, 'A')];
out.recent = [];
for (const [ids, want] of [[480, 64], [3, 64], [100, 2], [100, 0], [0, 5], [1, 1]]) { const d = fake(rec, new Set(['Off']), new Set(['Lock'])); out.recent.push({ ids, want, r: J(AC.recentEntities(d, ids, want).map((e) => e.id)) }); }
out.recent.push({ ids: 480, want: 64, empty: true, r: J(AC.recentEntities(fake([]))) });
out.recentDoc = J(rec);
// nextPoint
const P = (...a) => a.map(([x, y]) => ({ x, y }));
const lists = {
  none: [], one: P([0, 0]), two: P([0, 0], [1, 1]), rect: P([0, 0], [100, 0], [100, 50]), rect4: P([0, 0], [100, 0], [100, 50], [0, 50]), rectOff: P([0, 0], [100, 0], [101, 50]), stair: P([0, 0], [0, 175], [280, 175], [280, 350]), stair5: P([0, 0], [0, 175], [280, 175], [280, 350], [560, 350]),
  repeat: P([0, 0], [10, 0], [20, 0]), repeat2: P([0, 0], [10, 5], [20, 10], [30, 15]), close4: P([0, 0], [100, 0], [150, 60], [50, 100]), close5: P([0, 0], [100, 0], [140, 40], [100, 80], [0, 80]), cross: P([0, 0], [100, 100], [100, 0], [0, 100]), zero: P([0, 0], [0, 0], [10, 10]),
  nan: [{ x: 0, y: 0 }, { x: NaN, y: 1 }, { x: 5, y: 5 }], back: P([0, 0], [100, 0], [0, 0]), line3: P([0, 0], [10, 0], [25, 0]), notarray: null, big: P([0, 0], [1e6, 0], [1e6, 5e5]), tiny: P([0, 0], [1e-5, 0], [1e-5, 5e-6]), concave: P([0, 0], [100, 0], [100, 100], [50, 50], [0, 100]), tri: P([0, 0], [100, 0], [50, 80]), tri4: P([0, 0], [100, 0], [50, 80], [10, 60]),
};
out.next = Object.entries(lists).map(([name, pts]) => ({ name, pts: J(pts), r: J(AC.nextPoint(pts)) }));
out.consts = [AC.LOOK_IDS, AC.LOOK_ENTS, AC.MAX_PERIOD];
console.log(JSON.stringify(out));
