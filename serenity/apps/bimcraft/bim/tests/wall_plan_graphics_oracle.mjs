// The Node oracle for wall-plan-graphics.js (BimCraft 0.17.0): wallPlanGraphics (every detail, the layer priority at junctions, tapered, curved,
// sketch walls, bad recipes), layerPrimitives, colorRgb, wallPlanEdges, clip / clipSlant / slantSegments / boundarySegments.
// The joined outlines come from the JavaScript's own wallOutlines and are recorded with the scene. Writes wall_plan_graphics_oracle.json and
// wall_plan_graphics2_oracle.json (the random scenes).
//   node tests/wall_plan_graphics_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const REL = path.resolve(process.argv[4] || '.');
const imp = (f) => import(pathToFileURL(path.join(REL, 'app', f)).href);
const G = await imp('wall-plan-graphics.js'), MW = await imp('model-walls.js'), J = await imp('walls/joins.js');
const out = process.argv[2] || '.'; fs.mkdirSync(out, { recursive: true });
const clean = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' ? (Number.isFinite(v) ? v : null) : v === undefined ? null : v)));
let seed = 4242; const rnd = () => { seed = (seed * 1664525 + 1013904223) >>> 0; return seed / 4294967296; };
const pick = (a) => a[Math.floor(rnd() * a.length)], between = (a, b) => a + rnd() * (b - a), roundTo = (x, d) => Math.round(x / d) * d;
const mats = [
  { id: 'brick', name: 'Brick', color: '#aa5533', fill: 'solid', fillColor: '#552211' }, { id: 2, name: 'Gypsum', color: '#eeeeee', fill: 'diagonal', fillColor: '#999999' },
  { id: 'ins', name: 'Insulation', color: '#ffee88', fill: 'crosshatch', fillColor: '#887700' }, { id: 'air', name: 'Air', color: '#ffffff', fill: 'none', fillColor: '#000000' },
  { id: 'pat', name: 'Pattern', color: '#cccccc', fill: 'pattern', fillColor: '#444444', patternLines: [{ angle: 45, x: 0, y: 0, dx: 0, dy: 3, dashes: [] }, { angle: 135, x: 0, y: 0, dx: 0, dy: 3, dashes: [2, 1] }] },
  { id: 'big', name: 'Big', color: '#bbbbbb', fill: 'pattern', fillColor: '#333333', patternLines: [{ angle: 0, x: 0, y: 0, dx: 0, dy: 100, dashes: [] }] },
  { id: 'plain', name: 'Plain', color: '#dddddd', fill: 'solid' },
];
const L = (materialId, t, extra = {}) => ({ materialId, t, ...extra });
const recipes = {
  a: [L('brick', 100, { function: 'finish' }), L('ins', 60, { function: 'insulation' }), L('gyp', 12.5)].map((l) => (l.materialId === 'gyp' ? L(2, 12.5, { function: 'finish' }) : l)),
  b: [L(2, 12.5, { function: 'finish' }), L('pat', 90, { function: 'structure', core: true }), L(2, 12.5, { function: 'finish' })],
  c: [L('brick', 100, { function: 'finish' }), L('air', 40, { kind: 'cavity' }), L('big', 140, { function: 'structure', core: true }), L('plain', 10, { function: 'finish' })],
  d: [L('brick', 90), L('plain', 0, { function: 'membrane' }), L('big', 110, { core: true })],
  e: [L('brick', 200, { core: true })],
  f: [L('brick', 100), L('ins', 100)],
};
const sum = (r) => r.reduce((s, l) => s + l.t, 0);
let nextId = 1;
const W = (guid, a, b, recipe, o = {}) => ({ id: nextId++, guid, a, b, t: recipe ? sum(recipe) : 200, bulge: 0, extSide: 'left', assembly: recipe ? { layers: recipe, ...(o.lod ? { lod: o.lod } : {}) } : (o.lod ? { lod: o.lod } : undefined), ...o });
function scene(name, walls, openings, o = {}) {
  const outlines = MW.wallOutlines(walls.map((w) => ({ key: w.guid, a: w.a, b: w.b, t: w.t, bulge: w.bulge, off: w.joinOff, ts: w.ts, te: w.te, fix: w.fix })));
  const ol = {};
  for (const w of walls) { const p = outlines.get(w.guid); if (p) ol[w.guid] = { poly: [...p], bulged: p.bulged || null, ends: p.ends ? [p.ends.a, p.ends.b] : null }; }
  return { name, walls, openings, outlines: ol, outMap: outlines, materials: o.materials === undefined ? mats : o.materials };
}
const cases = [];
function run(sc, opts) {
  let res;
  try { res = { ok: G.wallPlanGraphics(sc.walls, sc.outMap, sc.openings, sc.materials, opts) }; } catch (e) { res = { threw: String(e.message) }; }
  const { outMap, ...rest } = sc;
  cases.push(clean({ scene: sc.name, opts, result: res }));
  return res;
}
const scenes = {};
const reg = (sc) => { scenes[sc.name] = (({ outMap, ...r }) => r)(sc); return sc; };
const details = ['coarse', 'medium', 'fine'];
const D = (guid, wall, offset, width, extra = {}) => ({ wall, guid, offset, width, sill: 0, height: 2100, kind: 'door', face: 'left', ...extra });
// ---------------------------------------------------------------- a room of layered walls with openings
{
  const walls = [W('R1', [0, 0], [5000, 0], recipes.a, { extSide: 'right' }), W('R2', [5000, 0], [5000, 3500], recipes.a, { extSide: 'right' }), W('R3', [5000, 3500], [0, 3500], recipes.b, { extSide: 'right' }), W('R4', [0, 3500], [0, 0], recipes.c, { extSide: 'right' })];
  const ops = [D('d1', walls[0].id, 800, 900), D('w1', walls[1].id, 1200, 1200, { sill: 900, height: 1200, kind: 'window' }), D('w2', walls[2].id, 2000, 800, { sill: 1500, height: 600, kind: 'window', head: { kind: 'arch', rise: 300, radius: 0 } }), D('n1', walls[3].id, 1000, 600, { kind: 'niche', sill: 100, height: 1500, face: 'left', depth: 60 }), D('hi', walls[0].id, 3000, 800, { sill: 1500, height: 1500, kind: 'window' })];
  const sc = reg(scene('room', walls, ops));
  for (const d of details) for (const pr of [false, true]) for (const cutZ of [1200, 2300]) run(sc, { detail: d, priority: pr, cutZ, scale: d === 'fine' ? 400 : 100 });
  run(sc, { detail: 'fine', keyBase: 1000, scale: 0, sketch: false, cutZ: 2300 });
  run(sc, { detail: 'bogus' });
  const joined = walls.map((w) => ({ ...w })); // the file's join records (readWalls)
  const recs = J.deriveJoins(walls.map((w) => ({ guid: w.guid, a: w.a, b: w.b, t: w.t, bulge: w.bulge, joinOff: w.joinOff })));
  for (const r of recs) { const A = joined.find((w) => w.guid === r.a.guid), B = joined.find((w) => w.guid === r.b.guid); (A.joins ||= []).push({ key: r.key, kind: r.kind, pos: r.a.pos, other: r.b.guid, otherPos: r.b.pos }); (B.joins ||= []).push({ key: r.key, kind: r.kind, pos: r.b.pos, other: r.a.guid, otherPos: r.a.pos }); }
  const sj = reg({ ...scene('room-joins', joined, ops), });
  run(sj, { detail: 'medium', priority: true }); run(sj, { detail: 'fine', priority: true, scale: 400 });
}
// ---------------------------------------------------------------- T and X junctions
{
  const ws = [W('T1', [0, 0], [6000, 0], recipes.a), W('T2', [3000, 0], [3000, 4000], recipes.b), W('T3', [-1000, 2000], [7000, 2000], recipes.c), W('T4', [0, 5000], [4000, 5000], recipes.f), W('T5', [4000, 5000], [4000, 8000], recipes.f)];
  const sc = reg(scene('junctions', ws, []));
  for (const d of details) run(sc, { detail: d, priority: true, scale: 400 });
  const x = [W('X1', [0, 0], [5000, 0], recipes.a), W('X2', [2500, -2500], [2500, 2500], recipes.b)];
  const xs = reg(scene('cross', x, []));
  for (const d of ['medium', 'fine']) run(xs, { detail: d, priority: true, scale: 400 });
  const xj = x.map((w) => ({ ...w, joins: [{ key: 'X1|X2', kind: 'X', pos: 'mid', other: w.guid === 'X1' ? 'X2' : 'X1', otherPos: 'mid', style: 'butt', through: w.guid === 'X2' }] }));
  const xjs = reg(scene('cross-joins', xj, []));
  run(xjs, { detail: 'medium', priority: true });
}
// ---------------------------------------------------------------- curved, tapered, sketch, bad recipes
{
  const curved = [W('C1', [0, 0], [1600, 0], recipes.e, { bulge: 0.3 }), W('C2', [0, 3000], [1200, 3000], recipes.f, { bulge: -0.25, extSide: 'right' })];
  const cs = reg(scene('curved', curved, [D('cd', curved[0].id, 400, 500), D('cw', curved[1].id, 500, 300, { sill: 800, height: 1200, kind: 'window' }), D('cn', curved[1].id, 900, 200, { kind: 'niche', depth: 50 })]));
  for (const d of ['coarse', 'medium']) run(cs, { detail: d, priority: true, scale: 400 });
  const tp = [W('P1', [0, 0], [5000, 0], [L('brick', 100, { function: 'finish' }), L('big', 150, { core: true }), L(2, 12.5, { function: 'finish' })], { ts: 300, te: 150, fix: 'left', t: 225 }), W('P2', [0, 2000], [5000, 2000], [L('brick', 100), L('big', 120, { core: true })], { ts: 200, te: 400, fix: 'right', t: 300, extSide: 'right' }), W('P3', [0, 4000], [4000, 4000], [L('brick', 100), L('plain', 0, { function: 'membrane' }), L('big', 60, { core: true })], { ts: 190, te: 130, fix: 'left', t: 160 }), W('P4', [0, 6000], [4000, 6000], [L('brick', 100), L('big', 20, { core: true })], { ts: 300, te: 40, fix: 'left', t: 120 })];
  const ts = reg(scene('tapered', tp, [D('td', tp[0].id, 1500, 900), D('tn', tp[1].id, 2000, 600, { kind: 'niche', depth: 80, sill: 0, height: 2000, face: 'right' })]));
  for (const d of details) run(ts, { detail: d, priority: true, scale: 400 });
  const sk = [W('S1', [0, 0], [4000, 0], recipes.a, { lod: 100 }), W('S2', [4000, 0], [4000, 3000], recipes.a, { lod: 200 }), W('S3', [4000, 3000], [0, 3000], recipes.a, { lod: 300 }), W('S4', [0, 3000], [0, 0], null, { lod: 100 })];
  const ss = reg(scene('sketch', sk, [D('sd', sk[0].id, 500, 900)]));
  for (const d of details) { run(ss, { detail: d, priority: true, scale: 400 }); }
  run(ss, { detail: 'fine', sketch: false, priority: true, scale: 400 });
  const bad = [W('B1', [0, 0], [3000, 0], null), W('B2', [0, 1000], [3000, 1000], recipes.a, { t: 400 }), W('B3', [0, 2000], [3000, 2000], [L('nope', 200)]), W('B4', [0, 3000], [3000, 3000], [L('brick', -5), L('brick', 205)]), W('B5', [0, 4000], [3000, 4000], [L('brick', 100), L('air', 100, { kind: 'cavity' })]), W('B6', [0, 5000], [3000, 5000], [L('brick', 100), L('air', 0, { kind: 'cavity' })]), W('B7', [0, 6000], [3000, 6000], [])];
  const bs = reg(scene('bad', bad, []));
  for (const d of details) run(bs, { detail: d, priority: true });
  reg(scene('membrane', [W('M1', [0, 0], [3000, 0], recipes.d)], []));
  const nm = reg(scene('no-materials', bad.slice(1, 2), [], { materials: null }));
  run(nm, { detail: 'medium' }); run(nm, { detail: 'coarse' });
}
const body1 = { scenes, cases };
// ---------------------------------------------------------------- primitives, colours, edges, clips (from the room's rows)
const prims = [];
{
  const sc = scenes.room, sc0 = scene('room', sc.walls, sc.openings);
  const rows = G.wallPlanGraphics(sc.walls, sc0.outMap, sc.openings, mats, { detail: 'fine', priority: true });
  for (const r of rows) {
    prims.push(clean({ fn: 'layerPrimitives', row: r.guid, mark: false, result: G.layerPrimitives(r) }));
    prims.push(clean({ fn: 'layerPrimitives', row: r.guid, mark: true, result: G.layerPrimitives(r, (l) => ({ idx: l.index, fill: l.fill })) }));
  }
  const memb = G.wallPlanGraphics(scenes.bad.walls, scene('bad', scenes.bad.walls, []).outMap, [], mats, { detail: 'medium' });
  const dw = scene('d', scenes.membrane.walls, []);
  const mr = G.wallPlanGraphics(dw.walls, dw.outMap, [], mats, { detail: 'fine' });
  prims.push(clean({ fn: 'layerPrimitives', row: 'M1', mark: true, result: G.layerPrimitives(mr[0], () => 'x') }), clean({ fn: 'layerPrimitives', row: 'M1', mark: false, result: G.layerPrimitives(mr[0]) }));
  void memb;
  for (const c of ['#ff8000', '#000000', '#FFFFFF', '#12ab9z', '#', '', 'red', '#1', '#abcdef12', 'ff0000', '#gg0000', '#0g0000']) prims.push(clean({ fn: 'colorRgb', color: c, result: G.colorRgb(c) }));
}
const edgeCases = [];
{
  // touching pieces: the room, a long run of boxes (a big group), isolated arcs
  const sc = scenes.room, sc0 = scene('room', sc.walls, sc.openings);
  const rows = G.wallPlanGraphics(sc.walls, sc0.outMap, sc.openings, mats, { detail: 'medium' });
  edgeCases.push(clean({ name: 'room', rows: rows.map((r) => ({ pieces: r.pieces })), result: G.wallPlanEdges(rows) }));
  const jf = rows.map((r, i) => ({ pieces: r.pieces, ...(i === 1 ? { joinFill: [[[5100, 100], [5300, 100], [5300, 300], [5100, 300]]] } : {}) }));
  edgeCases.push(clean({ name: 'joinfill', rows: jf, result: G.wallPlanEdges(jf) }));
  const boxes = [];
  for (let i = 0; i < 40; i++) boxes.push({ pieces: [[[i * 1000, 0], [(i + 1) * 1000, 0], [(i + 1) * 1000, 200], [i * 1000, 200]]] });
  for (let i = 0; i < 12; i++) boxes.push({ pieces: [[[i * 3000, 200], [i * 3000 + 200, 200], [i * 3000 + 200, 3000], [i * 3000, 3000]]] });
  edgeCases.push(clean({ name: 'big', rows: boxes, result: G.wallPlanEdges(boxes) }));
  const arcs = [{ pieces: [Array.from({ length: 40 }, (_, k) => [10000 + 500 * Math.cos(k / 40 * 6.2832), 500 * Math.sin(k / 40 * 6.2832)])] }, { pieces: [[[0, 0], [100, 0], [100, 100]], []] }, { pieces: [] }];
  edgeCases.push(clean({ name: 'arcs', rows: arcs, result: G.wallPlanEdges(arcs) }));
  edgeCases.push(clean({ name: 'empty', rows: [], result: G.wallPlanEdges([]) }));
  const ov = [{ pieces: [[[0, 0], [1000, 0], [1000, 1000], [0, 1000]]] }, { pieces: [[[500, 500], [1500, 500], [1500, 1500], [500, 1500]]] }, { pieces: [[[1500, 0], [2500, 0], [2500, 700], [1500, 700]]] }];
  edgeCases.push(clean({ name: 'overlap', rows: ov, result: G.wallPlanEdges(ov) }));
}
const b1 = JSON.stringify(body1);
fs.writeFileSync(path.join(out, 'wall_plan_graphics_oracle.json'), b1);
// ---------------------------------------------------------------- random scenes
seed = 777;
const cases2 = [], scenes2 = {};
for (let k = 0; k < 14; k++) {
  nextId = 1;
  const n = 2 + Math.floor(rnd() * 4), walls = [];
  let p = [roundTo(between(0, 3000), 100), roundTo(between(0, 3000), 100)];
  for (let i = 0; i < n; i++) {
    const ang = pick([0, Math.PI / 2, Math.PI, -Math.PI / 2, Math.PI / 4, rnd() * 6.28]), len = roundTo(between(1500, 4000), 100);
    const q = [roundTo(p[0] + Math.cos(ang) * len, 1), roundTo(p[1] + Math.sin(ang) * len, 1)];
    const recipe = rnd() < 0.1 ? null : pick(Object.values(recipes)).map((l) => ({ ...l }));
    const bulge = 0;
    const w = W('G' + k + '_' + i, p, q, recipe, { bulge, extSide: pick(['left', 'right']), ...(rnd() < 0.1 ? { lod: pick([100, 200, 300, 350]) } : {}) });
    if (recipe && !bulge && rnd() < 0.15) { const ts = roundTo(w.t * between(1.1, 1.6), 5), te = roundTo(w.t * between(0.7, 0.95), 5); Object.assign(w, { ts, te, fix: pick(['left', 'right']), t: (ts + te) / 2 }); }
    walls.push(w); p = rnd() < 0.7 ? q : [roundTo(between(0, 5000), 100), roundTo(between(0, 5000), 100)];
  }
  const ops = [];
  for (const w of walls) if (rnd() < 0.6) { const len = Math.hypot(w.b[0] - w.a[0], w.b[1] - w.a[1]); const width = roundTo(between(500, 1200), 50); ops.push(D('o' + w.guid, w.id, roundTo(between(100, Math.max(150, len - width - 100)), 10), width, pick([{}, { sill: 900, height: 1200, kind: 'window' }, { kind: 'niche', depth: 60, face: pick(['left', 'right']), height: 1800 }, { sill: 900, height: 1200, kind: 'window', head: pick([{ kind: 'arch', rise: 200, radius: 0 }, { kind: 'circle', rise: 0, radius: 300 }]) }]))); }
  const sc = scene('r' + k, walls, ops);
  scenes2[sc.name] = (({ outMap, ...r }) => r)(sc);
  for (const d of (k % 3 === 0 ? ['medium', 'fine'] : ['medium'])) {
    const opts = { detail: d, priority: rnd() < 0.6, cutZ: pick([1200, 1200, 300, 2000]), scale: d === 'fine' ? 400 : pick([50, 100, 20]) };
    let res; try { res = { ok: G.wallPlanGraphics(sc.walls, sc.outMap, sc.openings, sc.materials, opts) }; } catch (e) { res = { threw: String(e.message) }; }
    cases2.push(clean({ scene: sc.name, opts, result: res }));
  }
}
const b2 = JSON.stringify({ scenes: scenes2, cases: cases2 });
fs.writeFileSync(path.join(out, 'wall_plan_graphics2_oracle.json'), b2);
const b3 = JSON.stringify({ prims, edgeCases });
fs.writeFileSync(path.join(out, 'wall_plan_graphics3_oracle.json'), b3);
const cnt = (cs) => cs.filter((c) => c.result.ok).length;
console.log('bytes', b1.length, b2.length, b3.length, 'cases', body1.cases.length, cnt(body1.cases), cases2.length, cnt(cases2), 'threw', [...body1.cases, ...cases2].filter((c) => c.result.threw).map((c) => c.result.threw).join(' | '));
