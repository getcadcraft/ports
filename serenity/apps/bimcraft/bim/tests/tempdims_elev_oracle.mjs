// The Node oracle for tempdims-elev.js (BimCraft 0.17.0): the figures of what is picked in an elevation, faceEndsFrom, crossingSpans,
// alongWall, wallInFrame. Every apply(mm) is run against mock operations that record what they were sent. Writes tempdims_elev_oracle.json.
//   node tests/tempdims_elev_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const REL = path.resolve(process.argv[4] || '.');
const T = await import(pathToFileURL(path.join(REL, 'app/tempdims-elev.js')).href);
const out = process.argv[2] || '.'; fs.mkdirSync(out, { recursive: true });
const clean = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' ? (Number.isFinite(v) ? v : null) : v === undefined ? null : v)));
let seed = 987654; const rnd = () => { seed = (seed * 1664525 + 1013904223) >>> 0; return seed / 4294967296; };
const pick = (a) => a[Math.floor(rnd() * a.length)], between = (a, b) => a + rnd() * (b - a), round = (x, d = 0) => Math.round(x * 10 ** d) / 10 ** d;
const cases = [];
const log = [];
const mk = (op) => (...args) => ({ op, args });
const ops = {
  changeWall: (g, c) => ({ op: 'changeWall', args: [g, c] }), changeOpening: (g, c) => ({ op: 'changeOpening', args: [g, c] }), changeWallOpening: (g, c) => ({ op: 'changeWallOpening', args: [g, c] }),
  changeDerived: (gs, c) => ({ op: 'changeDerived', args: [gs, c] }), changeLevel: (g, c) => ({ op: 'changeLevel', args: [g, c] }), changeColumn: (g, c) => ({ op: 'changeColumn', args: [g, c] }), changeBeam: (g, c) => ({ op: 'changeBeam', args: [g, c] }),
  setLengthGrow: (ws, g, mm, from, grow) => ({ setLengthGrow: [g, mm, from, grow] }),
  changeWallsBy: (g, fn) => ({ op: 'changeWallsBy', args: [g, fn('WALLS')] }),
};
const ctxOf = (o = {}) => ({
  fmt: (mm) => String(round(mm, 1)), t: (k, v) => (v ? k + ':' + v.name : k), run: (op, what) => { log.push({ run: what, op: op.op, args: op.args }); return null; },
  from: o.from, grow: o.grow, sizeName: ({ Width, Height }) => `${Width}x${Height}`, ...(o.refuse === false ? {} : { refuse: (k) => log.push({ refuse: k }) }), ops,
});
const MMS = [150.5, 1200, -50];
const figs = (sel, view, model, o = {}) => {
  const f = T.elevFigures(sel, view, model, ctxOf(o));
  return f.map((x) => ({ id: x.id, a: x.a, b: x.b, off: x.off, text: x.text, value: x.value, min: x.min, apply: x.apply ? MMS.map((mm) => { log.length = 0; x.apply(mm); return log[0] ?? null; }) : null }));
};
// ------------------------------------------------------------------------------------------------ models
const levels = [{ id: 1, guid: 'L1', name: 'Ground', elevation: 0, height: 3000 }, { id: 2, guid: 'L2', name: 'First', elevation: 3200, height: 2800 }, { id: 3, guid: 'L3', name: 'Roof', elevation: 6200 }];
function model(k) {
  const walls = [], openings = [];
  const W = (guid, a, b, o = {}) => { const w = { guid, id: walls.length + 1, a, b, t: o.t ?? 200, bulge: o.bulge ?? 0, storey: o.storey ?? 1, ...o }; walls.push(w); return w; };
  const h = W('W1', [0, 0], [6000, 0], { holes: [{ guid: 'H1', offset: 3600, width: 600, height: 700, sill: 1500 }, { guid: 'H2', offset: 4500, width: 400, height: 500, sill: 400 }] });
  W('W2', [6000, 0], [6000, 4000]); W('W3', [6000, 4000], [0, 4000]); W('W4', [0, 4000], [0, 0], { joinOff: { a: false, b: true } });
  W('X1', [2000, 0], [2000, 3000], { t: 150 });   // butts into W1 from the inside
  W('X2', [3000, -1500], [3000, 1500], { t: 120 });   // crosses W1
  W('C1', [0, 0], [6000, 0], { storey: 2, bulge: 0.3 });
  W('T1', [1000, 6000], [5000, 6200], { ts: 300, te: 150, fix: 'left', t: 225 });
  W('U1', [0, 8000], [6000, 8000], { baseOffset: 100, height: 2600, topLevel: 'L2', topOffset: -200, extSide: 'right' });
  W('M1', [0, 9000], [0.5, 9000.2]);   // too short
  W('U2', [0, 10000], [4000, 10000], { storey: 3 });
  const O = (guid, wall, kind, offset, width, height, sill, face = 'left') => openings.push({ guid, wall, kind, offset, width, height, sill, face });
  O('D1', 1, 'door', 800, 900, 2100, 0); O('WN1', 1, 'window', 3300, 500, 1200, 900, 'right'); O('D5', 1, 'door', 2200, 500, 2100, 0); O('WN2', 1, 'window', 5000, 600, 1200, 900); O('D2', 2, 'door', 1500, 900, 2100, 0);
  O('D3', 3, 'door', 3000, 900, 2100, 0); O('WN3', 9, 'window', 2000, 1500, 1500, 700, 'right'); O('D4', 9, 'door', 3500, 900, 2100, 0);
  return { levels, walls, openings, floors: [{ guid: 'F1', storey: 1, thickness: 200, offset: 0, x0: 0, x1: 6000 }, { guid: 'F2', storey: 2, thickness: 250, offset: 50, x0: 1000, x1: 5000 }, { guid: 'F3', storey: 3, thickness: 300, offset: 0, x0: 7000, x1: 9000 }, { guid: 'F0', storey: 99, thickness: 100, x0: 0, x1: 1000 }],
    columns: [{ guid: 'K1', storey: 1, at: [1000, 500], width: 300, h: 3000, baseOffset: 0 }, { guid: 'K2', storey: 2, at: [2000, 500], width: 400, h: 3300, baseOffset: 200, topLevel: 'L3', topOffset: -100 }, { guid: 'K3', storey: 77, at: [0, 0], h: 100 }],
    beams: [{ guid: 'B1', storey: 1, a: [0, 0], b: [3000, 100], width: 200, top: 2700, topOffset: -300 }, { guid: 'B2', storey: 2, a: [1000, 0], b: [0, 500], width: 0, top: 2500 }, { guid: 'B3', storey: 55, a: [0, 0], b: [1, 1], top: 1 }] };
}
const M = model();
const views = [{ right: [1, 0], dir: [0, 1], base: 0 }, { right: [-1, 0], dir: [0, -1], base: 100 }, { right: [0, 1], dir: [-1, 0], base: -500, levelX: 12 }, { right: [0.8, 0.6], dir: [-0.6, 0.8], base: 3200, levelX: -5 }, { right: [1, 0], dir: [0, 1], base: 50, levelX: 0 }];
const optsList = [{}, { from: 'inside', grow: 'end' }, { from: 'outside', grow: 'centre' }, { from: 'bogus', grow: 'bogus', refuse: false }];
let nf = 0;
const add = (fn, args, res) => cases.push(clean([fn, args, res]));
const sels = [];
for (const w of M.walls) { sels.push({ wall: w.guid }); sels.push({ cross: w.guid }); }
for (const o of M.openings) sels.push({ opening: o.guid });
for (const h of ['H1', 'H2', 'nohole']) sels.push({ hole: h });
for (const f of M.floors) sels.push({ floor: f.guid });
for (const c of M.columns) sels.push({ column: c.guid });
for (const b of M.beams) sels.push({ beam: b.guid });
for (const l of ['L1', 'L2', 'L3', 'none']) sels.push({ level: l });
sels.push({ wall: 'missing' }, {}, { opening: 'missing' });
let ci = 0;
for (const sel of sels) for (const vi of [0, 1, 2, 3]) { const o = optsList[(ci++) % optsList.length]; const r = figs(sel, views[vi], M, o); nf += r.length; add('elevFigures', [sel, vi, 'model', { from: o.from ?? null, grow: o.grow ?? null, refuse: o.refuse !== false }], r); }
// a second set: a level with a wall without a level, and hostile snapshots
const M2 = { levels: [{ id: 1, guid: 'A', name: 'A', elevation: 0 }], walls: [{ guid: 'N', id: 1, a: [0, 0], b: [5000, 0], t: 200, storey: 2 }, { guid: 'P', id: 2, a: [0, 0], b: [5000, 0], t: 200, storey: 1 }], openings: [{ guid: 'O', wall: 2, kind: 'window', offset: 1000, width: 500, height: 500, sill: 500, face: 'left' }] };
for (const sel of [{ wall: 'N' }, { wall: 'P' }, { opening: 'O' }, { level: 'A' }]) add('elevFigures', [sel, 0, 'model2', { from: null, grow: null, refuse: true }], figs(sel, views[0], M2));
for (const [sel, mdl] of [[{ wall: 'P' }, null], [null, M], [{ wall: 'P' }, undefined]]) add('elevFigures-null', [sel, mdl === undefined ? null : mdl === null ? null : mdl], clean(T.elevFigures(sel, views[0], mdl ?? null, ctxOf())));
// ------------------------------------------------------------------------------------------------ the helpers
for (const w of M.walls) for (const face of ['left', 'right']) add('faceEndsFrom', [w.guid, face], T.faceEndsFrom(M.walls, w, face));
for (const w of M.walls) { add('crossingSpans', [w.guid, null, null], T.crossingSpans(M, w)); add('crossingSpans', [w.guid, 0, 2000], T.crossingSpans(M, w, 0, 2000)); add('crossingSpans', [w.guid, 5000, 9000], T.crossingSpans(M, w, 5000, 9000)); }
for (const o of M.openings) {
  const w = M.walls.find((x) => x.id === o.wall);
  const r = T.alongWall(M, w, o).map((d) => ({ id: d.id, s0: d.s0, s1: d.s1, value: d.value, offsets: MMS.map((m) => d.offset(m)), fits: MMS.map((m) => d.fits(d.offset(m))) }));
  add('alongWall', [o.guid, false], r);
}
for (const q of M.walls) for (const h of q.holes || []) add('alongWall', [h.guid, true], T.alongWall(M, q, h, true).map((d) => ({ id: d.id, s0: d.s0, s1: d.s1, value: d.value, offsets: MMS.map((m) => d.offset(m)), fits: MMS.map((m) => d.fits(d.offset(m))) })));
for (const w of M.walls) for (let vi = 0; vi < views.length; vi++) { const r = T.wallInFrame(views[vi], M, w); add('wallInFrame', [w.guid, vi], r && { u: r.u, len: r.len, along: r.along, xa: r.xa, x0: r.x0, x1: r.x1, floor: r.floor, parallel: r.parallel, at: [0, 100, 2500].map((s) => r.at(s)) }); }
add('PARALLEL_SIN', [], T.PARALLEL_SIN);
const body = JSON.stringify({ model: M, model2: M2, views, cases });
fs.writeFileSync(path.join(out, 'tempdims_elev_oracle.json'), body);
console.log('cases', cases.length, 'figures', nf, 'bytes', body.length);
