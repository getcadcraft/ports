// Node oracle for the pure part of res-seat.js (BimCraft 0.17.0). The file's source is evaluated here with its imports cut off (the
// functions tested do not use them); halfOf (which asks the MEP section table) is replaced by the half-width given with each run.
// Writes data/fp21b4_i_oracle.json:
//   node tests/fp21b4_i_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
const OUT = process.argv[2], APP = path.join(path.resolve(process.argv[3]), 'app');
let src = fs.readFileSync(path.join(APP, 'res-seat.js'), 'utf8').split('\n').filter((l) => !l.startsWith('import ')).join('\n').replace(/^export /gm, '');
src = src.replace(/^const halfOf = .*$/m, 'const halfOf = (r) => r.half;');
const S = new Function(src + '\nreturn { seatSpot, isRiser, planLen, okWall, ITEM_KIND, eqKind, straight, runLine, crossing, onLeg, same, follows, followsRiser, clamp };')();
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
let seed = 31337; const rnd = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };
const pick = (a) => a[Math.floor(rnd() * a.length)];
const cases = [];
const add = (fn, args, f) => { let out; try { out = clean(f()); } catch (e) { out = { throws: String(e.message) }; } cases.push({ fn, args, out }); };
for (const v of [undefined, null, '', 'x', 5, '7', 0, -3, 5000, 1e9, true, NaN, [], {}, '  8 ']) for (const [lo, hi, d] of [[50, 5000, 600], [0, 1000, 0], [0, 1000, 25]]) add('clamp', [v === undefined ? null : v, lo, hi, d], () => S.clamp(v, lo, hi, d));
const W = (guid, a, b, t) => ({ guid, a, b, t });
for (const h of [W('w', [0, 0], [100, 0], 200), W('', [0, 0], [100, 0], 200), W('w', [0, 0], [100], 200), W('w', [0, 0], [100, 'x'], 200), W('w', [0, 0], [100, 0], 0), W('w', [0, 0], [100, 0], '5'), W('w', [0, 0], [100, 0], null), null, { guid: 'w', a: [0, 0], b: [1, 1, 1], t: 5 }, { guid: 5, a: [0, 0], b: [1, 1], t: 5 }, { guid: 'w', a: [0, 0], b: [1, 1] }]) add('okWall', [h], () => S.okWall(h));
for (const c of ['IFCSANITARYTERMINAL', 'IfcFurniture', 'IFCFURNISHINGELEMENT', 'ifcspaceheater', 'IFCAIRTERMINAL', 'IFCBUILDINGELEMENTPROXY', '', 'IfcFlowTerminal']) add('ITEM_KIND', [c], () => S.ITEM_KIND(c));
for (const k of ['radiator', 'convector', 'diffuser-round', 'grille', 'terminal-x', 'boiler', 'Diffuser', '', 'xdiffuser']) add('eqKind', [k], () => S.eqKind(k));
const walls = [W('w1', [0, 0], [8000, 0], 200), W('w2', [8000, 0], [8000, 5000], 300), W('w3', [8000, 5000], [0, 5000], 200), W('w4', [0, 5000], [0, 0], 250), W('w5', [0, 0], [3000, 3000], 200), W('short', [100, 100], [100.5, 100], 200)];
const boxes = [[-300, -200, 300, 200], [0, 0, 600, 300], [-150, 0, 150, 400], [0, -50, 1200, 0]];
for (let k = 0; k < 160; k++) { const sh = { at: [Math.round(rnd() * 9000 - 500), Math.round(rnd() * 6000 - 500)], rot: pick([0, 90, 180, -90, 45, 33.3, rnd() * 360 - 180]), box: pick(boxes), back: pick([null, 90, -90, 0, 180]) }; const ws = pick([walls, walls.slice(0, 1), walls.slice(0, 4), walls.slice(4)]); const reach = pick([100, 600, 2000, 5000, 50]), gap = pick([0, 25, 100, -30]); add('seatSpot', [ws, sh, { reach, gap }], () => S.seatSpot(ws, sh, { reach, gap })); }
const R = (points, o = {}) => ({ kind: 'pipe', storey: 's1', points, slope: 0, ends: [null, null], half: 25, ...o });
for (const pts of [[[0, 0, 0], [10, 0, 0]], [[0, 0, 0], [1, 1, 5]], [[0, 0, 0], [0, 0, 3000]], [[0, 0, 0], [5, 0, 3000], [0, 5, 100]], [[0, 0, 0]], []]) add('planLen', [pts], () => S.planLen(pts)), add('isRiser', [R(pts)], () => S.isRiser(R(pts)));
const lines = [];
for (const pts of [[[1000, 300, 2500], [5000, 300, 2500]], [[1000, 300, 2500], [2000, 300, 2500], [5000, 300, 2500]], [[1000, 300, 2500], [5000, 330, 2500]], [[1000, 300, 2500], [3000, 300, 2500], [3000, 900, 2500]], [[0, 0, 0], [50, 0, 0]], [[5000, 300, 0], [1000, 300, 0]], [[1000, 300, 0], [3000, 300, 0], [2500, 301, 0]], [[1000, 300, 2500]]]) add('straight', [R(pts)], () => S.straight(R(pts)));
for (let k = 0; k < 140; k++) {
  const y = pick([150, 300, 700, 1500, -300, 3000]), x0 = pick([500, 1000, 2000, 7000]), len = pick([300, 1500, 4000, 7000]), tilt = pick([0, 0, 0, 20, 60, 150]);
  const pts = [[x0, y, 2500], [x0 + len, y + tilt, 2500]]; const run = R(pts, { half: pick([0, 25, 60, 110]) });
  const reach = pick([200, 600, 2000]), clearance = pick([0, 25, 50]), ws = pick([walls, walls.slice(0, 1), walls.slice(0, 4), []]);
  add('runLine', [ws, run, { reach, clearance }], () => { const r = S.runLine(ws, run, { reach, clearance }); if (r.f) { const c = { ...r }; delete c.f; return c; } return r; });
}
// runs joined to a run that is moved
const sets = [];
const mkSet = () => {
  const x0 = 1000 + Math.round(rnd() * 500), x1 = x0 + 3000 + Math.round(rnd() * 2000), y = pick([300, 330, 500, 700]);
  const main = R([[x0, y, 2500], [x1, y + pick([0, 0, 10]), 2500]], { slope: pick([0, 0, 0.02]), half: pick([25, 60]) });
  const list = [main];
  if (rnd() < 0.8) list.push(R([[x0, y, 2500], [x0, y + pick([1500, 2500, 400]), 2500]], { ends: [null, pick([null, null, { eq: 'a' }])] }));
  if (rnd() < 0.7) list.push(R([[x0 + 2000, y + 2000, 2500], [x0 + 2000, y, 2500]], { ends: [pick([null, null, { eq: 'b' }]), null] }));
  if (rnd() < 0.5) list.push(R([[x1, y, 2500], [x1 + 1500, y, 2500]]));
  if (rnd() < 0.4) list.push(R([[x1, y, 2500], [x1, y, 0]], { kind: 'pipe' }));
  if (rnd() < 0.3) list.push(R([[x0 + 1000, y + 800, 2400], [x0 + 1000, y + 800, 100]]));
  if (rnd() < 0.3) list.push(R([[x1 + 500, y, 2500], [x1 + 500, y + 1000, 2500]], { kind: 'duct' }));
  if (rnd() < 0.25) list[0].ends[pick([0, 1])] = { eq: 'm' };
  return list;
};
for (let k = 0; k < 150; k++) {
  const set = mkSet(), ports = rnd() < 0.2 ? [{ storey: 's1', p: [set[0].points[0][0], set[0].points[0][1], 2500] }] : [];
  const rl = S.runLine(walls.slice(0, 1), set[0], { reach: 2000, clearance: pick([0, 25, 50]) });
  if (rl.why) { add('follows', [set, 0, { o: [0, 0], u: [1, 0] }, ports], () => 0); cases.pop(); continue; }
  const line = { o: rl.o, u: rl.u };
  add('follows', [set, 0, line, ports.map((p) => ({ storey: p.storey, p: p.p }))], () => { const m = S.follows(set, set[0], line, ports); return m && [...m].map(([r, pts]) => [set.indexOf(r), pts]); });
}
for (let k = 0; k < 70; k++) {
  const set = mkSet().slice(1); if (!set.length) continue;
  const ri = set.findIndex((r) => S.isRiser(r)); const rr = ri >= 0 ? ri : 0; if (ri < 0 && rnd() < 0.7) continue;
  const at = [set[rr].points[0][0] + pick([0, 0.2, 100, 400, -300]), set[rr].points[0][1] + pick([0, 1, 200, -500])];
  const ports = rnd() < 0.15 ? [{ storey: 's1', p: [set[rr].points[0][0], set[rr].points[0][1], 2500] }] : [];
  add('followsRiser', [set, rr, at, ports], () => { const m = S.followsRiser(set, set[rr], at, ports); return m && [...m].map(([r, pts]) => [set.indexOf(r), pts]); });
}
// a riser with runs ending on it
for (let k = 0; k < 24; k++) {
  const x = 3000, y = 2000, riser = R([[x, y, 0], [x, y, 2500]]);
  const set = [riser, R([[x, y, 2500], [x + 2000, y, 2500]]), R([[x - 1500, y, 0], [x, y, 0]]), R([[x - 1000, y, 2500], [x + 1000, y, 2500]])].slice(0, pick([2, 3, 4]));
  if (rnd() < 0.4) set[1].ends[0] = { eq: 'z' };
  const at = [x + pick([0, 300, 800, -200]), y + pick([0, 0, 40])];
  add('followsRiser', [set, 0, at, []], () => { const m = S.followsRiser(set, set[0], at, []); return m && [...m].map(([r, pts]) => [set.indexOf(r), pts]); });
}
const ptsOn = (x) => x; void ptsOn;
for (const [a, b, q, sl, e] of [[[0, 0, 0], [1000, 0, 0], [500, 0, 0], false, 1], [[0, 0, 0], [1000, 0, 0], [0.5, 0, 0], false, 1], [[0, 0, 0], [1000, 0, 0], [500, 2, 0], false, 1], [[0, 0, 0], [1000, 0, 0], [500, 4, 0], false, 1], [[0, 0, 0], [1000, 0, 500], [500, 0, 250], false, 1], [[0, 0, 0], [1000, 0, 500], [500, 0, 0], true, 1], [[0, 0, 0], [1000, 0, 500], [500, 0, 0], false, 1], [[0, 0, 0], [0.5, 0, 0], [0.2, 0, 0], false, 1], [[0, 0, 0], [1000, 0, 0], [0, 0, 0], false, 0], [[0, 0, 0], [1000, 0, 0], [1, 0, 0], false, 1], [[0, 0, 0], [1000, 0, 0], [500, 0], false, 1], [[0, 0], [1000, 0], [500, 0], false, 1]]) add('onLeg', [a, b, q, sl, e], () => S.onLeg(a, b, q, sl, e));
for (const [p, q, sl] of [[[0, 0, 0], [1, 1, 1], false], [[0, 0, 0], [3, 0, 0], false], [[0, 0, 0], [3.1, 0, 0], false], [[0, 0, 0], [0, 0, 200], true], [[0, 0, 0], [0, 0, 200], false], [[0, 0], [0, 0, 0], false], [[0, 0, 1], [0, 0], false]]) add('same', [p, q, sl], () => S.same(p, q, sl));
for (const [o, u, p, q] of [[[0, 0], [1, 0], [500, -500, 0], [500, 500, 0]], [[0, 0], [1, 0], [0, 10, 0], [1000, 10, 0]], [[0, 0], [1, 0], [0, 10, 0], [1000, 400, 0]], [[0, 100], [0.6, 0.8], [500, -500, 0], [500, 500, 0]], [[0, 0], [1, 0], [5, 5, 0], [5.2, 5.1, 0]], [[0, 0], [1, 0], [500, -500, 0], [600, 500, 0]]]) add('crossing', [o, u, p, q], () => S.crossing(o, u, p, q));
fs.writeFileSync(path.join(OUT, 'fp21b4_i_oracle.json'), JSON.stringify({ cases }));
const nn = cases.filter((c) => c.fn === 'follows' && c.out).length, nr = cases.filter((c) => c.fn === 'followsRiser' && c.out).length;
console.log('cases', cases.length, 'bytes', fs.statSync(path.join(OUT, 'fp21b4_i_oracle.json')).size, 'follows non-null', nn, 'of', cases.filter((c) => c.fn === 'follows').length, 'riser non-null', nr, 'of', cases.filter((c) => c.fn === 'followsRiser').length);
