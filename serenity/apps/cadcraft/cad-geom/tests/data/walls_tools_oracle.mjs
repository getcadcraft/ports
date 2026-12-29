// node walls_tools_oracle.mjs > walls_tools_oracle.json
// Runs app/walls-tools.js (CadCraft 0.17.0): joString, libWall, wallAt, linesIn, openingsOf, cornerNear, openingAtDimEnd, slideOpening.
// A loader hook appends an export line for the helpers the module keeps to itself.
import { register } from 'node:module';
const A = process.env.CC_APP || 'cadcraft-0.17.0/app';
const hooks = `export async function load(url, ctx, next){ const r = await next(url, ctx); if (url.endsWith('/walls-tools.js')) r.source = String(r.source)+'\\nexport { libWall, joString, wallAt, linesIn, cornerNear, openingsOf, wallsOf };'; return r; }`;
register('data:text/javascript,' + encodeURIComponent(hooks));
const T = await import(A + '/walls-tools.js');
const { withWallData, model } = await import(A + '/plan2d/walls.js');
const S = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x)));
const out = {};
const wallE = (id, ax, ay, bx, by, extra = {}, place = {}) => withWallData({ id, type: 'insert', layer: '0', block: 'W', x: ax, y: ay, rot: 0, sx: 1, sy: 1, ...place }, { v: 1, a: [0, 0], b: [bx - ax, by - ay], t: 200, f: '', ops: [], ...extra });
const op = (at, w, extra = {}) => ({ at, w, k: 'door', sw: 1, ...extra });
const ents = [
  wallE(1, 0, 0, 10000, 0, { g: 'gwall1', jn: [{ o: 'gwall2', me: 'end', ot: 'start', k: 'L' }, { o: 'gwall5', me: 'mid', ot: 'start', k: 'T' }], ops: [op(2000, 900), op(5000, 1200, { k: 'window' }), op(9500, 1500)] }),
  wallE(2, 10000, 0, 10000, 8000, { g: 'gwall2', jn: [{ o: 'gwall1', me: 'start', ot: 'end', k: 'L' }, { o: 'gwall3', me: 'end', ot: 'start', k: 'L' }], ops: [op(4000, 1000)] }),
  wallE(3, 10000, 8000, 0, 8000, { g: 'gwall3', jn: [{ o: 'gwall2', me: 'start', ot: 'end', k: 'L' }] , jo: 'a' }),
  wallE(4, 0, 8000, 0, 0, { jn: [] }),
  wallE(5, 5000, 0, 5000, 8000, { g: 'gwall5', jn: [{ o: 'gwall1', me: 'start', ot: 'mid', k: 'T' }], jo: 'b' }),
  wallE(6, 3, 3, 3, 3, { g: 'gwall6' }),
  wallE(7, 20000, 0, 21000, 0, { g: 'gwall7', jn: [{ o: 'gwall8', me: 'end', ot: 'start', k: 'L' }] }, { rot: 0.5, sx: 2, sy: 2 }),
  wallE(8, 21000, 100, 22000, 100, { g: 'gwall8', jn: [{ o: 'gwall7', me: 'start', ot: 'end', k: 'L' }, { o: 'gwall9', me: 'start', ot: 'end', k: 'L' }] }),
  wallE(9, 23000, 0, 21000, 100, { g: 'gwall9', jn: [{ o: 'gwall8', me: 'end', ot: 'start', k: 'L' }] }),
  wallE(10, 30000, 0, 31000, 0, { g: 'gwall10', jn: [{ o: 'gwallx', me: 'start', ot: 'end', k: 'L' }] }),
];
const models = ents.map(model);
out.models = S(models);
const lines = [
  { id: 20, type: 'line', x1: 0, y1: 0, x2: 10, y2: 5 }, { id: 21, type: 'poly', pts: [{ x: 0, y: 0 }, { x: 10, y: 0, b: 0.5 }, { x: 10, y: 10 }], closed: false }, { id: 22, type: 'poly', pts: [{ x: 0, y: 0 }, { x: 4, y: 0, b: -1 }, { x: 4, y: 4 }], closed: true },
  { id: 23, type: 'poly', pts: [] }, { id: 24, type: 'poly', pts: [{ x: 1, y: 1 }], closed: true }, { id: 25, type: 'poly' }, { id: 26, type: 'circle', cx: 0, cy: 0, r: 1 }, { id: 27, type: 'line', x1: 'a', y1: 1, x2: 2 },
];
const doc = { space: new Map([...ents, ...lines].map((e) => [e.id, e])), editable: () => true, visible: () => true };
const c = { doc };
out.lines = { space: S([...ents, ...lines]), r: [[1, false], [1, true], [25.4, true]].map(([k, walls]) => ({ k, walls, r: S(T.linesIn(c, k, walls)) })) };
out.jo = [[true, true], [true, false], [false, true], [false, false]].map(([a, b]) => ({ a, b, r: T.joString({ a, b }) })).concat([{ none: true, r: T.joString(undefined) }]);
out.libWall = models.map((w, i) => ({ id: w.id, k: 25.4, r: S(T.libWall(w, 25.4)) })).concat([{ id: 0, k: 1, r: S(T.libWall({ id: 12, a: { x: 1, y: 2 }, b: { x: 3, y: 4 }, t: 5, jo: 'ab', g: '' }, 1)) }]);
out.wallAt = [];
for (const p of [{ x: 5000, y: 0 }, { x: 5000, y: 50 }, { x: 5000, y: 300 }, { x: 5000, y: 4000 }, { x: -50, y: 0 }, { x: -500, y: 0 }, { x: 10000, y: 0 }, { x: 3, y: 3 }, { x: 5000, y: 8000 }, { x: 99999, y: 0 }, { x: 21000, y: 100 }]) for (const reach of [0, 100, 1000]) {
  const r = T.wallAt(c, p, reach);
  out.wallAt.push({ p, reach, r: r ? r.e.id : null });
}
out.openings = models.map((w) => ({ id: w.id, r: S(T.openingsOf(w, 2)) }));
out.corner = [];
for (const p of [{ x: 10000, y: 0 }, { x: 10050, y: 100 }, { x: 0, y: 0 }, { x: 0, y: 8000 }, { x: 5000, y: 0 }, { x: 5000, y: 8000 }, { x: 10000, y: 8000 }, { x: 99999, y: 99999 }, { x: 30000, y: 0 }, { x: 21000, y: 100 }, { x: 22000, y: 100 }, { x: 3, y: 3 }, { x: 10000, y: 300 }]) {
  const r = T.cornerNear(c, p);
  out.corner.push({ p, r: r.err ? { err: r.err } : { w: r.w.id, end: r.end, o: r.o.id, oend: r.oend, rec: S(r.rec) } });
}
const hs = ents.map((e) => ({ e, w: model(e) }));
out.dimEnd = [];
for (const p of [{ x: 2000, y: 0 }, { x: 1550, y: 0 }, { x: 2450, y: 0 }, { x: 2000, y: 700 }, { x: 2000, y: 900 }, { x: 5000, y: 0 }, { x: 5600, y: -50 }, { x: 9500, y: 0 }, { x: 10000, y: 4000 }, { x: 10000, y: 3500 }, { x: 4000, y: 8000 }, { x: 0, y: 0 }]) for (const dir of [{ x: 1, y: 0 }, { x: 0, y: 1 }, { x: Math.SQRT1_2, y: Math.SQRT1_2 }, { x: -1, y: 0 }]) for (const reach of [1, 25]) {
  const r = T.openingAtDimEnd(hs, p, dir, reach);
  out.dimEnd.push({ p, dir, reach, r: r ? { id: r.w.id, i: r.i, s: r.s } : null });
}
out.slide = [];
for (const w of models.filter((x) => x.ops.length)) for (let i = 0; i < w.ops.length; i++) for (const dir of [{ x: 1, y: 0 }, { x: 0, y: 1 }, { x: -1, y: 0 }]) for (const shift of [0, 100, -100, 1500, -3000, 50000, 1e-12]) {
  out.slide.push({ id: w.id, i, dir, shift, r: S(T.slideOpening(w, i, dir, shift)) });
}
process.stdout.write(JSON.stringify(out));
