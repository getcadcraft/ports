// Node oracle for boardpanel.js and boardopenings.js (0.17.0): boards planned across many sizes, screw holes, print-bed splits, slots and openings.
//   node tests/boardpanel_oracle.mjs <partcraft-0.17.0>/app > tests/data/boardpanel_oracle.json
// (cutPlaces and keepOff are not exported: the splits and openings reach them through boardPlan.)
const appDir = new URL((process.argv[2] || '.').replace(/\/?$/, '/'), 'file://' + process.cwd() + '/');
const B = await import(new URL('boardpanel.js', appDir).href);
const O = await import(new URL('boardopenings.js', appDir).href);
const Hd = await import(new URL('hardware.js', appDir).href);
const W = await import(new URL('wallmount.js', appDir).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? 'NaN' : x > 0 ? 'Inf' : '-Inf') : x === undefined ? null : x)));
const kit = { holeOf: Hd.bracketHole, screws: Hd.SCREWS };
const D = { kind: 'boardpanel', ...W.WALLMOUNT_DEFAULTS.boardpanel, width: 80, height: 60 };
const plans = [];
// big opening lists are kept as a summary (count, corners, sums of the coordinates and of the areas, first and last polygon): the Rust test sums the same way
const summary = (o) => { let verts = 0, sx = 0, sy = 0, sxx = 0, sa = 0; for (const p of o) { verts += p.length; for (const q of p) { sx += q[0]; sy += q[1]; sxx += q[0] * q[0] + 2 * q[1] * q[1]; } sa += O.polyArea(p); } return { n: o.length, verts, sx, sy, sxx, sa, first: o[0] ?? null, last: o[o.length - 1] ?? null }; };
const plan = (f, sides) => { let out; try { out = B.boardPlan(f, kit, sides); if (out.openings && JSON.stringify(out.openings).length > 3000) out = { ...out, openings: summary(out.openings) }; out = jn(out); } catch (e) { out = { threw: String(e.message) }; } plans.push({ f: jn(f), sides: sides ?? null, out }); };
const base = [D, { ...D, screwHoles: true }, { ...D, screwHoles: true, holeMode: 'typed', hole: 5 }, { ...D, screwHoles: true, holeShape: 'plain', standoff: 0 }, { ...D, screwHoles: true, screwSpacing: 25.4, width: 130, height: 90 },
  { ...D, screwHoles: true, screwSpacing: 50.8, width: 160, height: 100, bossD: 12 }, { ...D, boardHoles: 'slot', slotW: 5, slotH: 15, spacing: 20, spacingUp: 25, wall: 2 }, { ...D, boardHoles: 'slot', slotW: 5, slotH: 15, spacing: 20, spacingUp: 25, wall: 2, screwHoles: true },
  { ...D, boardHoles: 'slot', slotW: 15, slotH: 5, spacing: 25, spacingUp: 20, wall: 2 }, { ...D, boardHoles: 'round' }, { ...D, boardHoles: 'x' }];
for (const f of base) { plan(f); plan(f, 16); plan(f, 32); }
const nums = ['width', 'height', 'boardT', 'holeD', 'spacing', 'margin', 'radius', 'screwSpacing', 'bossD', 'standoff', 'bedW', 'bedD'];
for (const f of [D, base[1], base[6]]) for (const k of nums) for (const x of [0, -1, 0.5, 3, 10, 40, 1e9]) plan({ ...f, [k]: x }, 16);
for (const f of [{ ...D, width: 200, height: 150 }, { ...D, width: 200, height: 150, screwHoles: true, screwSpacing: 50.8 }, { ...base[6], width: 200, height: 150 }]) for (const [bw, bd] of [[0, 0], [100, 0], [0, 80], [100, 80], [60, 60], [50, 40], [30, 30], [15, 15], [5, 5], [9, 0], [25.4, 25.4], [76.2, 50.8], [130, 75], [201, 151], [199, 149]]) plan({ ...f, bedW: bw, bedD: bd }, 16);
for (const f of [{ ...D, screwHoles: true, width: 200, height: 150, screwSpacing: 76.2 }, { ...D, screwHoles: true, width: 200, height: 150, screwSpacing: 50.8, standoff: 5 }]) for (const [bw, bd] of [[100, 80], [60, 60], [50, 40], [76.2, 50.8], [130, 75]]) plan({ ...f, bedW: bw, bedD: bd }, 16);
for (const f of [{ ...D, screwHoles: 'yes' }, { ...D, holeMode: 'x' }, { ...D, holeShape: 'x' }, { ...D, screw: 'M9', screwHoles: true }, { ...D, width: 'a' }, { ...D, width: 1e6, spacing: 1 }, { ...D, width: 3000, height: 3000, spacing: 8, holeD: 3, margin: 1, screwHoles: true }]) plan(f, 16);
// openings
const open = (o, f = D) => plan({ ...f, openings: o }, 16);
const od = O.OPENING_DEFAULTS;
for (const kind of O.OPENING_KINDS) {
  for (const f of [D, { ...D, screwHoles: true }, { ...D, radius: 12 }, { ...D, radius: 0, margin: 2 }, base[6], { ...D, width: 150, height: 90, bedW: 80, bedD: 50 }, { ...D, screwHoles: true, width: 150, height: 90, bedW: 100, screwSpacing: 50.8 }]) {
    for (const o of [{ kind, ...od }, { kind, ...od, seed: 7 }, { kind, ...od, rib: 1, size: 8, ring: 1 }, { kind, ...od, size: 20, ring: 5 }, { kind, ...od, rib: 5 }, { kind, ...od, size: 4, rib: 1, ring: 0.5 }]) open(o, f);
  }
  for (const bad of [{ rib: 0.1 }, { size: 1 }, { ring: 0.1 }, { seed: -1 }, { seed: 1.5 }, { rib: NaN }, { size: 'x' }]) open({ kind, ...od, ...bad });
}
open({ kind: 'x', ...od }); open(null); open(5); open({ ...od }); open({ kind: 'random', rib: 0.8, size: 3, ring: 0.4, seed: 3 }, { ...D, width: 300, height: 300 });
open({ kind: 'diamond', rib: 0.8, size: 3, ring: 0.4 }, { ...D, width: 300, height: 300 });
const problems = [], pcall = (o) => { problems.push({ o: jn(o), out: jn(O.openingsProblem(o)) }); };
for (const o of [{ kind: 'random', ...od }, { kind: 'diamond', ...od }, { kind: 'octagon', rib: 0.8, size: 3, ring: 0.4 }, { kind: 'x' }, null, undefined, 3, 'a', { kind: 'random', ...od, seed: 1e9 }, { kind: 'random', ...od, seed: 1e9 + 1 }, { kind: 'random', ...od, seed: '1' }]) pcall(o);
const polys = [], pa = (p) => polys.push({ p, area: jn(O.polyArea(p)), width: jn(O.polyWidth(p)) });
for (const p of [[[0, 0], [4, 0], [4, 3], [0, 3]], [[0, 0], [10, 0], [5, 8]], [[0, 0], [1, 0], [0, 1]], [[0, 0], [20, 0], [20, 0.5], [0, 0.5]], [[0, 0]], [], [[0, 0], [3, 0]], [[0, 0], [5, 0], [5, 5], [0, 5]].reverse()]) pa(p);
const seg = [], sd = (p, a, b) => seg.push({ p, a, b, out: jn(O.polySegDist(p, a, b)) });
const sq = [[0, 0], [4, 0], [4, 4], [0, 4]], tri = [[0, 0], [6, 0], [3, 5]];
for (const p of [sq, tri]) for (const [a, b] of [[[2, 2], [3, 3]], [[5, 2], [8, 2]], [[-3, -3], [7, 7]], [[-3, 2], [7, 2]], [[5, 5], [5, 5]], [[2, 2], [2, 2]], [[-2, -1], [-2, 9]], [[1, 6], [6, 6]], [[-1, 4.5], [5, 4.5]], [[0, -1], [0, 10]]]) sd(p, a, b);
const parts = [{ features: [{ type: 'hardware', kind: 'boardpanel', openings: { kind: 'random' } }] }, { features: [{ type: 'hardware', kind: 'boardpanel' }] }, { features: [{ type: 'hardware', kind: 'bracket', openings: {} }] }, { features: [] }, { features: [{ type: 'box', openings: 1 }] }];
const uses = parts.map((p) => ({ p, out: O.usesBoardOpenings ? null : B.usesBoardOpenings(p) }));
const sides = [0, 1, 7, 8, 16, 24, 64, 90, 128, 300, undefined].map((r) => ({ r: r ?? null, out: B.boardSides(r) }));
const outl = [], io = (...a) => outl.push({ a, out: jn(B.insideOutline(...a)) });
for (const a of [[0, 0, 10, 8, 2], [5, 4, 10, 8, 2], [4.9, 3.9, 10, 8, 2], [6, 0, 10, 8, 2], [4, 3, 10, 8, 0], [-4.5, -3.5, 10, 8, 3], [9, 9, 10, 8, 2], [0, 0, 10, 8, 5]]) io(...a);
const idx = [];
for (const nn of [0, 1, 2, 3, 5, 8, 12]) for (const sp of [10, 25.4]) for (const S of [0, -1, 10, 25.4, 30, 50.8, 76.2, 100, 200, 1e9]) idx.push({ a: [nn, sp, S], out: jn(B.screwIndices(nn, sp, S)) });
console.log(JSON.stringify({ plans, problems, polys, seg, uses, sides, outl, idx }));
