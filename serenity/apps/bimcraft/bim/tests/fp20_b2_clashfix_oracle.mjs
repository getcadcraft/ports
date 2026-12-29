// Node oracle for clashfix/sandbox.js, geom.js, disciplines.js and services.js (BimCraft 0.17.0): validate, applyActions, checks, evaluate,
// findClashes, nearest, whichMoves, mergeJogs, rebaseValves, valveInJog.
// Writes <out-dir>/fp20_b2_clashfix_oracle.json.
//   node tests/fp20_b2_clashfix_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const out = process.argv[2], REL = path.resolve(process.argv[3]);
const imp = (f) => import(pathToFileURL(path.join(REL, 'app', f)).href);
const SB = await imp('clashfix/sandbox.js'), G = await imp('clashfix/geom.js'), D = await imp('clashfix/disciplines.js'), SV = await imp('clashfix/services.js');
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v instanceof Set ? [...v] : v instanceof Map ? [...v] : v === undefined ? null : v)));
let seed = 12345; const rnd = () => { seed |= 0; seed = (seed + 0x6D2B79F5) | 0; let t = Math.imul(seed ^ (seed >>> 15), 1 | seed); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
const pick = (a) => a[Math.floor(rnd() * a.length)];
const base = () => [
  { id: 'D1', kind: 'duct', path: [[0, 0, 2800], [6000, 0, 2800], [6000, 4000, 2800]], section: { w: 400, h: 300 }, insulation: 25, bend: 150, level: 0 },
  { id: 'D2', kind: 'duct', path: [[0, 2500, 2700], [5000, 2500, 2700]], section: { w: 300, h: 300, round: true }, level: 0, group: 'g1' },
  { id: 'P1', kind: 'pipe', system: 'cw', path: [[3000, -2000, 2800], [3000, 2000, 2800]], section: { w: 100, round: true }, level: 0, bend: 100, valves: [{ s: 1500, half: 60 }] },
  { id: 'P2', kind: 'pipe', system: 'san', drain: true, slope: 0.01, path: [[1000, -1000, 2700], [1000, 1000, 2700]], section: { w: 100, round: true } },
  { id: 'P3', kind: 'pipe', system: 'chw', path: [[4500, -500, 2750], [4500, 800, 2750]], section: { w: 80, round: true }, fixedEnds: [false, false], age: 2 },
  { id: 'P4', kind: 'pipe', system: 'cw', path: [[2000, 600, 2800], [3000, 600, 2800]], section: { w: 60, round: true }, fixedEnds: [true, false] },
  { id: 'P5', kind: 'pipe', system: 'hw', path: [[3000, 1200, 2800], [4000, 1200, 2800]], section: { w: 60, round: true }, fixedEnds: [false, false] },
  { id: 'T1', kind: 'tray', path: [[0, 500, 3000], [5000, 500, 3000]], section: { w: 300, h: 100 }, fixedEnds: [true, false], level: 0 },
  { id: 'T2', kind: 'conduit', path: [[0, 900, 3300], [0, 900, 3600], [2000, 900, 3600]], section: { w: 50, round: true } },
  { id: 'B1', kind: 'beam', box: [2500, -3000, 2900, 3500, 3000, 3300] },
  { id: 'B2', kind: 'beam', box: [3000, 3900, 2900, 6000, 4100, 3300] },
  { id: 'B3', kind: 'beam', box: [-300, 3000, 2600, 200, 4500, 3000] },
  { id: 'C1', kind: 'column', box: [5800, 3800, 0, 6200, 4200, 3000] },
  { id: 'C2', kind: 'column', box: [-200, -200, 0, 200, 200, 3000] },
  { id: 'W1', kind: 'wall', box: [-2000, 1200, 0, 8000, 1400, 3000], loadBearing: false, fireRated: true },
  { id: 'W2', kind: 'wall', box: [7000, -2000, 0, 7200, 6000, 3000], loadBearing: true },
  { id: 'W3', kind: 'wall', box: [1500, 4800, 0, 4500, 5000, 3000] },
  { id: 'S1', kind: 'slab', box: [-3000, -3000, 3300, 9000, 7000, 3500] },
];
const VOIDS = [{ x0: -100, y0: -100, x1: 7000, y1: 5000, lo: 2600, hi: 3300 }, { x0: -500, y0: -500, x1: 500, y1: 500, lo: 2700, hi: 3100 }];
const act = (op, element, o = {}) => ({ op, element, ...o });
const IDS = ['D1', 'D2', 'P1', 'P2', 'P3', 'P4', 'P5', 'T1', 'T2', 'B1', 'B2', 'B3', 'C1', 'C2', 'W1', 'W2', 'W3', 'S1', 'nope'];
const OPS = ['shift', 'crossover', 'resize', 'move_column', 'move_wall', 'opening', 'weird'];
const NUMS = [0, 1, 5, 40, 100, 150, 300, 301, 450, 600, 601, 999, -50, -400, 2000, 3000, 6000, 12.5];
const DISC = ['mechanical', 'plumbing', 'electrical', 'structure', 'architecture', 'nonsense'];
const randAct = () => {
  const op = pick(OPS), el = pick(IDS);
  const o = {};
  if (op === 'shift') Object.assign(o, { dx: pick(NUMS), dy: pick(NUMS), dz: pick(NUMS) });
  if (op === 'crossover') Object.assign(o, { segment: pick([0, 0, 1, 2, -1, 0.5]), from: pick([0, 100, 500, 1000, 1500, 2000, 3000]), to: pick([300, 800, 1200, 2000, 2600, 4000, 5900]), dz: pick([200, 400, -300, 600, 700, 0, 3]) });
  if (op === 'resize') Object.assign(o, { w: pick([100, 200, 300, 400, 600, 900, 50, 0]), h: pick([100, 150, 200, 300, 600, 50, 0]) });
  if (op === 'move_column' || op === 'move_wall') Object.assign(o, { dx: pick(NUMS), dy: pick(NUMS) });
  if (op === 'opening') Object.assign(o, { through: pick(IDS), h: pick([0, 100, 300, 5000, 150]) });
  return act(op, el, o);
};
const proposals = [
  { clash: 'D1|P1', discipline: 'plumbing', actions: [act('crossover', 'P1', { segment: 0, from: 1000, to: 3000, dz: -400 })] },
  { clash: 'D1|P1', discipline: 'plumbing', actions: [act('crossover', 'P1', { segment: 0, from: 2000, to: 3000, dz: 300 })] },
  { clash: 'D1|P1', discipline: 'plumbing', actions: [act('crossover', 'P1', { segment: 0, from: 2400, to: 3700, dz: -350 })] },
  { clash: 'D1|P1', discipline: 'mechanical', actions: [act('crossover', 'D1', { segment: 0, from: 2500, to: 3500, dz: 400 })] },
  { clash: 'D1|P1', discipline: 'mechanical', actions: [act('crossover', 'D1', { segment: 0, from: 2500, to: 3500, dz: 400 }), act('crossover', 'D1', { segment: 0, from: 3600, to: 4000, dz: 500 })] },
  { clash: 'D1|P1', discipline: 'mechanical', actions: [act('crossover', 'D1', { segment: 0, from: 2500, to: 3500, dz: 400 }), act('crossover', 'D1', { segment: 0, from: 3600, to: 4000, dz: -500 })] },
  { clash: 'D1|P1', discipline: 'mechanical', actions: [act('crossover', 'D1', { segment: 0, from: 500, to: 800, dz: 300 }), act('crossover', 'D1', { segment: 0, from: 1500, to: 1800, dz: 300 }), act('crossover', 'D1', { segment: 0, from: 2500, to: 2800, dz: 300 })] },
  { clash: 'D1|B1', discipline: 'mechanical', actions: [act('shift', 'D1', { dx: 0, dy: 0, dz: -300 })] },
  { clash: 'T1|W1', discipline: 'electrical', actions: [act('shift', 'T1', { dx: 0, dy: 0, dz: 100 })] },
  { clash: 'D1|P1', discipline: 'mechanical', actions: [act('resize', 'D1', { w: 600, h: 200 })] },
  { clash: 'D1|P1', discipline: 'mechanical', actions: [act('resize', 'D1', { w: 800, h: 100 })] },
  { clash: 'C1|B2', discipline: 'structure', actions: [act('move_column', 'C1', { dx: 250, dy: 0 })] },
  { clash: 'C1|B2', discipline: 'structure', actions: [act('move_column', 'C1', { dx: -250, dy: 100 })] },
  { clash: 'W1|T1', discipline: 'architecture', actions: [act('move_wall', 'W1', { dx: 0, dy: 150 })] },
  { clash: 'W2|T1', discipline: 'architecture', actions: [act('move_wall', 'W2', { dx: 100, dy: 0 })] },
  { clash: 'B1|P1', discipline: 'structure', actions: [act('opening', 'B1', { through: 'P1', h: 0 })] },
  { clash: 'B1|P1', discipline: 'structure', actions: [act('opening', 'B1', { through: 'P1', h: 100 })] },
  { clash: 'W1|T1', discipline: 'architecture', actions: [act('opening', 'W1', { through: 'T1' })] },
  { clash: 'S1|T2', discipline: 'architecture', actions: [act('opening', 'S1', { through: 'T2' })] },
  { clash: 'P2|D1', discipline: 'plumbing', actions: [act('crossover', 'P2', { segment: 0, from: 100, to: 900, dz: 300 })] },
  { clash: 'D1|P1', discipline: 'plumbing', actions: [act('shift', 'D1', { dz: 100 })] },
  { clash: 'D1|P1', discipline: 'robot', actions: [act('shift', 'D1', { dz: 100 })] },
  { clash: 'D1|P1', discipline: 'plumbing', actions: [] },
  { clash: 'P3|D1', discipline: 'plumbing', actions: [act('shift', 'P3', { dz: 300 })] },
  { clash: '', discipline: 'plumbing', actions: [act('crossover', 'P1', { segment: 0, from: 800, to: 2400, dz: 300 })] },
];
for (let i = 0; i < 90; i++) { const n = 1 + Math.floor(rnd() * 3), d = pick(DISC); proposals.push({ clash: pick(['D1|P1', 'B1|P1', 'T1|W1', 'C1|B2', 'x|y', '']), discipline: d, actions: Array.from({ length: n }, randAct) }); }
const FOLLOWS = { none: undefined, move: (runs, mv) => { for (const m of mv) { m.run.points[m.end ? m.run.points.length - 1 : 0] = m.to.slice(); } return true; }, fail: () => false, square: (runs, mv) => { for (const m of mv) { if (m.end) m.run.points.push(m.to.slice()); else m.run.points.unshift(m.to.slice()); } return true; } };
const cases = [];
const mk = (follow, voids, allowed, limits) => ({ elements: base(), allowed: new Set(allowed), voids: voids ? VOIDS : undefined, follow: FOLLOWS[follow], limits });
const configs = [['none', true, [], undefined], ['square', true, [], undefined], ['move', false, ['D1|P1'], undefined], ['fail', true, [], undefined], ['square', true, [], { gap: 40, crossover: { minLeg: 400, perRun: 1 }, shift: { dz: 300, dxy: 50 } }]];
const lim = (o) => (o ? D.mergeLimits(o) : D.LIMITS);
for (const [ci, [follow, voids, allowed, limits]] of configs.entries()) {
  const L = lim(limits);
  const baseline = clean(G.findClashes(mk(follow, voids, allowed).elements, { tolerance: L.tolerance }));
  const rec = { config: { follow, voids, allowed, limits: limits ?? null }, baseline, props: [] };
  for (const p of proposals) {
    const r = { p };
    const model = mk(follow, voids, allowed, limits ? L : undefined);
    try { r.validate = clean(SB.validate(model, p, L)); } catch (e) { r.validateThrew = String(e.message); }
    try {
      const a = SB.applyActions(mk(follow, voids, allowed, limits ? L : undefined), p.actions);
      r.apply = clean({ changed: a.changed, moved: a.moved, added: a.added, fittings: a.fittings, byOp: a.byOp, stuck: a.stuck ?? null, allowed: [...a.allowed].sort(), paths: Object.fromEntries(a.elements.filter((e) => a.changed.has(e.id)).map((e) => [e.id, { path: e.path ?? null, box: e.box ?? null, section: e.section ?? null }])) });
      try { r.checks = clean(SB.checks(model, a, a.changed, p.actions, L)); } catch (e) { r.checksThrew = String(e.message); }
    } catch (e) { r.applyThrew = String(e.message); }
    try { const ev = SB.evaluate(model, p, { limits: L, baseline: baseline.slice(0, 3 + (ci % 2)) }); const { clash, discipline, actions, ...rest } = ev; r.evaluate = clean(rest); } catch (e) { r.evalThrew = String(e.message); }
    rec.props.push(r);
  }
  cases.push(rec);
}
const geo = [];
{
  const els = base();
  const gp = (f) => clean(f);
  geo.push({ fn: 'findClashes', r: gp(G.findClashes(els, { tolerance: 10 })) }, { fn: 'findClashes5', r: gp(G.findClashes(els, { tolerance: 0, among: ['D1'] })) }, { fn: 'findClashesAllowed', r: gp(G.findClashes(els, { tolerance: 0, allowed: new Set(['D1|P1', 'B1|D1']) })) });
  geo.push({ fn: 'nearest', r: els.map((e) => [e.id, gp(G.nearest(e, els, { within: 500 }))]) });
  geo.push({ fn: 'pieces', r: els.map((e) => [e.id, gp(G.piecesOf(e)), gp(G.boxOf(e)), G.pathLength(e), gp(G.runVertices(e)), gp(G.halfSection(e))]) });
  const slanted = { id: 's', kind: 'duct', path: [[0, 0, 0], [3000, 1000, 500], [3000, 1000, 2000]], section: { w: 200, h: 100 }, slope: 0.02 };
  geo.push({ fn: 'slanted', r: [gp(G.piecesOf(slanted)), G.pathLength(slanted)] });
  geo.push({ fn: 'gap', r: [G.gapBetween(els[0], els[2]), G.gapBetween(els[0], els[7]), G.gapBetween(els[4], els[10])] });
  const order = D.DISCIPLINE_IDS.length ? [['drain', 'pipe'], ['x', 'tray', 'tray'], []] : [];
  geo.push({ fn: 'serviceOrder', r: order.map((o) => [o, SV.serviceOrder(o)]) });
  geo.push({ fn: 'serviceOf', r: els.map((e) => [e.id, SV.serviceOf(e), SV.rankOf(e), SV.rankOf(e, ['tray', 'pipe'])]) });
  const pairs = []; for (let i = 0; i < els.length; i++) for (let j = i + 1; j < els.length; j++) if (els[i].path && els[j].path) for (const at of [null, [0, 0], [4500, 0], [100, 100]]) { const w = SV.whichMoves(els[i], els[j], SV.SERVICE_ORDER, at); pairs.push([els[i].id, els[j].id, at, w.move ? w.move.id : null, w.stay ? w.stay.id : null, w.why]); }
  geo.push({ fn: 'whichMoves', r: pairs });
  geo.push({ fn: 'ifc', r: ['IfcBeam', 'IfcPipeSegment', 'IfcCableSegment', 'IfcWall', 'IfcSpace', 'IfcPlate', 'IfcValve', 'IfcCovering'].map((c) => [c, D.kindOfIfc(c), D.disciplineOfIfc(c)]) });
  geo.push({ fn: 'run', r: [['pipe', 'chw'], ['pipe', 'cw'], ['tray', null], ['duct', 'supply'], ['hvac_pipe', null]].map(([k, s]) => [k, s, D.disciplineOfRun(k, s), D.runKind(k, s)]) });
  geo.push({ fn: 'owner', r: els.map((e) => [e.id, D.ownerOf(e), D.isDrain(e)]) });
  geo.push({ fn: 'tools', r: DISC.map((d) => [d, D.toolsOf(d), D.scopeTags(d).length]) });
  const voidsT = [[0, 0, 2800], [600, 600, 2800], [-90, 0, 3350], [0, 0, 1000], [450, 450, 2900]].map(([x, y, z]) => [x, y, z, clean(SV.voidAt(VOIDS, x, y, z))]);
  geo.push({ fn: 'voidAt', r: voidsT });
  const p1 = els[2];
  geo.push({ fn: 'valveInJog', r: [[0, 1000, 1800, 0], [0, 100, 500, 0], [0, 1000, 1800, 100], [0, 1500, 2000, 50]].map((a) => [a, clean(SV.valveInJog(p1, ...a))] ) });
  const oldP = [[0, 0, 0], [1000, 0, 0], [1000, 1000, 0]], newP = [[0, 0, 0], [400, 0, 0], [400, 0, 300], [700, 0, 300], [700, 0, 0], [1000, 0, 0], [1000, 1000, 0]];
  geo.push({ fn: 'rebase', r: [clean(SV.rebaseValves(oldP, newP, [{ s: 200, half: 10 }, { s: 1500, half: 10 }])), clean(SV.rebaseValves(oldP, newP, [{ s: 2500, half: 10 }])), clean(SV.rebaseValves(oldP, oldP, [])), clean(SV.rebaseValves(oldP, [[0, 5, 5], [1, 5, 5]], [{ s: 10, half: 1 }]))] });
  const mj = (acts, el = els) => { const by = new Map(el.map((e) => [e.id, e])); const m = SV.mergeJogs(acts, by, D.LIMITS); return clean({ actions: m.actions, clash: m.clash, dense: m.dense }); };
  geo.push({ fn: 'mergeJogs', r: [mj([act('crossover', 'D1', { segment: 0, from: 100, to: 500, dz: 300 }), act('crossover', 'D1', { segment: 0, from: 520, to: 900, dz: 400 })]), mj([act('crossover', 'D1', { segment: 0, from: 100, to: 500, dz: 300 }), act('crossover', 'D1', { segment: 0, from: 520, to: 900, dz: -400 })]), mj([act('shift', 'D1', {}), act('crossover', 'P1', { segment: 0, from: 0, to: 100, dz: 200 })]), mj([])] });
}
fs.writeFileSync(path.join(out, 'fp20_b2_clashfix_oracle.json'), JSON.stringify({ cases, geo, scene: base(), voids: VOIDS }));
const n = (f) => cases.reduce((s, c) => s + c.props.filter(f).length, 0);
console.log('bytes', fs.statSync(path.join(out, 'fp20_b2_clashfix_oracle.json')).size, 'validate-empty', n((r) => r.validate && !r.validate.length), 'eval-ok', n((r) => r.evaluate?.ok), 'eval-threw', n((r) => r.evalThrew), 'apply-threw', n((r) => r.applyThrew), 'stuck', n((r) => r.apply?.stuck), 'breaks', n((r) => r.evaluate?.breaks?.length), 'checksThrew', n((r) => r.checksThrew));
