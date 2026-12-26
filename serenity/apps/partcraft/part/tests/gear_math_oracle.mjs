// The Node oracle for gear-math.js (PartCraft 0.16.0): dims, bore, refusals, cycloidal and involute outlines, racks and
// rings, bevel, crown, worm, wheel, the pair plan, the ratchet wheel and the face coupling. Long polygons are saved as a
// summary computed here (count, area, coordinate sums, first, middle and last point), short ones whole. A copy of the
// source with its private functions exported is made under the OS temp directory (the JS under test is unchanged).
// Writes tests/data/gear_math_oracle.json, which tests/gear_math_oracle.rs reads and compares at 1e-9 (relative).
//   node tests/gear_math_oracle.mjs /path/to/js-apps/partcraft-0.16.0/app tests/data/gear_math_oracle.json
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node gear_math_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
let src = readFileSync(new URL('gear-math.js', appDir), 'utf8');
src = src.replace(/from '\.\/([^']+)'/g, (m, f) => `from '${new URL(f, appDir).href}'`);
src += '\nexport { boreProblem, plusSide, ratchetTooth, ratchetFillet, ratchetNums, wormCommon };\n';
const dir = mkdtempSync(join(tmpdir(), 'gm-'));
const file = join(dir, 'gear-math-copy.mjs');
writeFileSync(file, src);
const G = await import('file://' + file);

const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? '$undef' : typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? '$NaN' : x > 0 ? '$Inf' : '$-Inf') : x)) ?? 'null');
const cases = [];
const run = (fn, input, f) => { let out; try { out = { ok: f() }; } catch (e) { out = { error: e.constructor.name }; } cases.push({ fn, input: enc(input), out: enc(out) }); };
const sum = (poly) => poly === null ? null : ({ n: poly.length, area: G.area(poly), sx: poly.reduce((s, p) => s + p[0], 0), sy: poly.reduce((s, p) => s + p[1], 0), sxx: poly.reduce((s, p, i) => s + p[0] * (i % 7), 0), first: poly[0], mid: poly[poly.length >> 1], last: poly[poly.length - 1] });
const sumSegs = (segs) => segs === null ? null : segs.map((s) => [s.type, s.id, s.a, s.b, s.c ?? null, s.mid ?? null, s.r ?? null]);
const sum3 = (v) => v.map((p) => p.map((x) => x));

const BASE = {
  spur: { kind: 'spur', module: 2, teeth: 20, pressure: 20, width: 10, backlash: 0.1, bore: 6, boreShape: 'round', boreClear: 0.1, flat: 5 },
  spurD: { kind: 'spur', module: 1.5, teeth: 24, pressure: 20, width: 8, backlash: 0, bore: 8, boreShape: 'd', boreClear: 0.2, flat: 7 },
  spurDD: { kind: 'spur', module: 1.5, teeth: 30, pressure: 25, width: 8, backlash: 0.05, bore: 8, boreShape: 'dd', boreClear: 0.1, flat: 6.5 },
  spurSpline: { kind: 'spur', module: 2, teeth: 30, pressure: 20, width: 8, bore: 10, boreShape: 'spline', boreClear: 0.1, splines: 12, splineRoot: 8 },
  fewTeeth: { kind: 'spur', module: 2, teeth: 8, pressure: 20, width: 5 },
  fewTeeth2: { kind: 'spur', module: 1, teeth: 3, pressure: 14.5, width: 5 },
  manyTeeth: { kind: 'spur', module: 0.5, teeth: 150, pressure: 20, width: 5 },
  steep: { kind: 'spur', module: 2, teeth: 12, pressure: 35, width: 5, backlash: 0.8 },
  helical: { kind: 'helical', module: 2, teeth: 20, pressure: 20, width: 10, helix: 15, hand: 'left', bore: 5 },
  herring: { kind: 'herringbone', module: 2, teeth: 24, pressure: 20, width: 12, helix: 30 },
  ring: { kind: 'ring', module: 2, teeth: 40, pressure: 20, width: 10, rim: 5, backlash: 0.1 },
  rack: { kind: 'rack', module: 2, teeth: 8, pressure: 20, width: 10, rim: 4, backlash: 0.05 },
  cyc: { kind: 'spur', module: 2, teeth: 24, pressure: 20, width: 10, form: 'cycloidal', bore: 5 },
  cycRoll: { kind: 'spur', module: 2, teeth: 20, pressure: 20, width: 10, form: 'cycloidal', roll: 14, backlash: 0.1 },
  cycBig: { kind: 'spur', module: 2, teeth: 14, pressure: 20, width: 10, form: 'cycloidal', roll: 40 },
  cycRack: { kind: 'rack', module: 2, teeth: 6, pressure: 20, width: 10, rim: 4, form: 'cycloidal' },
  cycRack2: { kind: 'rack', module: 2, teeth: 6, pressure: 20, width: 10, rim: 4, form: 'cycloidal', roll: 4 },
  bevel: { kind: 'bevel', module: 2, teeth: 20, mate: 30, shaft: 90, pressure: 20, width: 8, bore: 5 },
  bevel2: { kind: 'bevel', module: 1.5, teeth: 24, mate: 24, shaft: 70, pressure: 20, width: 30, backlash: 0.1 },
  crown: { kind: 'crown', module: 2, teeth: 30, mate: 12, pressure: 20, width: 8, base: 4, bore: 5 },
  crown2: { kind: 'crown', module: 2, teeth: 24, pressure: 25, width: 30, base: 3 },
  worm: { kind: 'worm', module: 1.5, starts: 1, wormDia: 20, pressure: 20, width: 25, mate: 30, bore: 6 },
  worm2: { kind: 'worm', module: 2, starts: 3, wormDia: 24, pressure: 20, width: 30, backlash: 0.1, hand: 'left' },
  wheel: { kind: 'wheel', module: 1.5, teeth: 30, starts: 1, wormDia: 20, pressure: 20, width: 8, bore: 6 },
  wheelT: { kind: 'wheel', module: 1.5, teeth: 30, starts: 2, wormDia: 20, pressure: 20, width: 8, throat: 8, hand: 'left' },
  ratchet: { kind: 'ratchet', outer: 40, teeth: 12, depth: 3, rake: 0, tipLand: 0.4, rootR: 0.5, width: 5, bore: 8 },
  ratchetL: { kind: 'ratchet', outer: 40, teeth: 24, depth: 4, rake: 10, tipLand: 0, rootR: 1.5, width: 5, hand: 'left' },
  ratchetF: { kind: 'ratchet', outer: 30, teeth: 6, depth: 6, rake: -5, tipLand: 1, rootR: 0, width: 5 },
  ratchetMany: { kind: 'ratchet', outer: 30, teeth: 80, depth: 1.5, rake: 0, tipLand: 0.2, rootR: 0.3, width: 5 },
  ratchetBad: { kind: 'ratchet', outer: 20, teeth: 60, depth: 8, rake: 25, tipLand: 3, rootR: 3, width: 5 },
  face: { kind: 'face', teeth: 24, outer: 40, inner: 20, tooth: 60, base: 4, crest: 2, rootflat: 2, clearance: 0.1, bore: 6 },
  faceM: { kind: 'face', teeth: 18, outer: 60, inner: 30, tooth: 90, base: 3, crest: 1, rootflat: 3, clearance: 0.2, mating: true },
  faceCut: { kind: 'face', teeth: 12, outer: 40, inner: 10, tooth: 40, base: 2, crest: 0, rootflat: 0, clearance: 1 },
};
const NUM_FIELDS = ['module', 'teeth', 'pressure', 'width', 'backlash', 'helix', 'rim', 'bore', 'boreClear', 'flat', 'roll', 'mate', 'shaft', 'base', 'starts', 'wormDia', 'throat', 'splines', 'splineRoot', 'outer', 'depth', 'rake', 'tipLand', 'rootR', 'inner', 'tooth', 'crest', 'rootflat', 'clearance'];
const HOSTILE = [0, -1, 1e6, 3.5, 'x', null, 13];
const variants = [];
for (const [name, b] of Object.entries(BASE)) {
  variants.push([name, b]);
  for (const k of NUM_FIELDS) {
    if (!(k in b) && !['bore', 'backlash', 'roll', 'throat', 'clearance'].includes(k)) continue;
    for (const v of HOSTILE) variants.push([`${name}.${k}=${v}`, { ...b, [k]: v }]);
    variants.push([`${name}.${k}=undef`, { ...b, [k]: undefined }]);
  }
  for (const [k, vs] of Object.entries({ boreShape: ['d', 'dd', 'spline', 'x', undefined], hand: ['left', 'right', 'x', undefined], form: ['involute', 'cycloidal', 'x', undefined], kind: ['spur', 'helical', 'ring', 'rack', 'bevel', 'crown', 'worm', 'wheel', 'ratchet', 'zzz'], mating: [true, false], boreClear: [0, 5, 5.1] }))
    for (const v of vs) variants.push([`${name}.${k}=${v}`, { ...b, [k]: v }]);
}
const ok = (p) => { try { return G.gearProblem(p) === null; } catch { return false; } };

// ---- cheap everywhere (the inputs are saved once, in the first case, and referred to by number)
const vid = new Map(); const vlist = [];
const V = (p) => { const k = JSON.stringify(enc(p)); if (!vid.has(k)) { vid.set(k, vlist.length); vlist.push(enc(p)); } return vid.get(k); };
const runV = (fn, p, extra, f) => run(fn, { v: V(p), ...extra }, f);
let vi = 0;
// a string or null where a number belongs makes the JS concatenate or count it as 0 inside arithmetic: the refusals are
// checked on those, the numbers only on variants with real numbers
const clean = (p) => !Object.entries(p).some(([k, v]) => v === null || (typeof v === 'string' && !['kind', 'boreShape', 'hand', 'form', 'id'].includes(k)));
for (const [name, p] of variants) {
  const kind = p.kind; vi++;
  runV('gearProblem', p, {}, () => G.gearProblem(p));
  if (vi % 4 === 0 && clean(p)) runV('gearDims', p, {}, () => G.gearDims(p));
  if (clean(p) && ((kind === 'spur' && vi % 2 === 0) || kind === 'ratchet' || kind === 'face')) {
    runV('boreProblem', p, { wallR: 3 }, () => G.boreProblem(p, 3));
    runV('boreProblem', p, { wallR: 100 }, () => G.boreProblem(p, 100));
    runV('boreHole', p, {}, () => G.boreHole(p));
    runV('boreShapeOf', p, {}, () => G.boreShapeOf(p));
  }
  if (kind === 'ratchet') { runV('ratchetProblem', p, {}, () => G.ratchetProblem(p)); if (clean(p)) runV('ratchetNums', p, {}, () => G.ratchetNums(p)); }
  if (kind === 'face') { runV('faceProblem', p, {}, () => G.faceProblem(p)); if (clean(p)) runV('faceDims', p, {}, () => G.faceDims(p)); }
  if (kind === 'worm' || kind === 'wheel') { if (clean(p)) runV('wormDims', p, {}, () => G.wormDims(p)); runV('wormProblem', p, {}, () => G.wormProblem(p)); runV('wheelProblem', p, {}, () => G.wheelProblem(p)); if (clean(p)) runV('wheelSpec', p, {}, () => G.wheelSpec(p)); }
  if (kind === 'bevel') { if (clean(p)) runV('bevelDims', p, {}, () => G.bevelDims(p)); runV('bevelProblem', p, {}, () => G.bevelProblem(p)); }
  if (kind === 'crown') { runV('crownProblem', p, {}, () => G.crownProblem(p)); if (clean(p)) runV('crownAsFace', p, {}, () => G.crownAsFace(p)); }
}
// ---- constants and small functions
for (const a of [5, 14.5, 20, 25, 35, 0.1]) run('undercutLimit', a, () => G.undercutLimit(a));
for (const a of [0, 0.3, 1, -1, 1.5]) run('inv', a, () => G.inv(a));
for (const [name, p] of Object.entries(BASE)) if (ok(p) && !['ratchet', 'face'].includes(p.kind)) {
  const d = G.gearDims(p);
  for (const f of [1.0, 1.01, 1.1, 1.3, 2]) for (const base of [d.rb, d.rf, d.ra, d.rp]) if (Number.isFinite(base) && base > 0) run('halfAngle', { p, r: base * f }, () => G.halfAngle(G.gearDims(p), base * f));
  for (const hi of [d.ra, d.ra * 2, d.ra * 10]) run('pointRadius', { p, hi }, () => G.pointRadius(G.gearDims(p), hi));
  run('twistOf', { p, w: 10, h: 15 }, () => G.twistOf(d, 10, 15));
}
for (const [name, p] of Object.entries(BASE)) {
  run('splineStar', p, () => G.splineStar({ ...p, bore: p.bore ?? 8 }));
  for (const res of [8, 24, 64, 7.4]) run('boreLoop', { p, res }, () => G.boreLoop(p, res));
  run('boreSegs', p, () => sumSegs(G.boreSegs(p)));
}
for (const [k, vs] of Object.entries({ splines: [3, 4, 25, 60, 61, 2.5, undefined], splineRoot: [undefined, 1, 5, 9.5, 10], boreClear: [0, 1], bore: [0, 4, 10] })) for (const v of vs) {
  const p = { ...BASE.spurSpline, [k]: v };
  run('splineCount', p, () => G.splineCount(p)); run('splineRootOf', p, () => G.splineRootOf(p)); run('splineStar', p, () => G.splineStar(p)); run('boreSegs', p, () => sumSegs(G.boreSegs(p))); run('boreLoop', { p, res: 16 }, () => G.boreLoop(p, 16));
}

// ---- tooth geometry, only for numbers the JS accepts
const good = variants.filter(([, p]) => ok(p) && !['ratchet', 'face'].includes(p.kind));
const every = (n) => good.filter((_, i) => i % n === 0);
for (const [name, p] of every(6)) {
  if (['rack'].includes(p.kind)) continue;
  const d = G.gearDims(p);
  for (const nF of [4]) if (p.kind !== 'bevel' && p.kind !== 'crown' && p.kind !== 'worm' && p.kind !== 'wheel') {
    run('plusSide', { p, nF }, () => G.plusSide(d, nF));
    run('cycFlank', { p, nF }, () => G.cycFlank(d, nF));
  }
  if (!['bevel', 'crown', 'worm', 'wheel'].includes(p.kind)) {
    run('outline', { p, n: 4 }, () => sum(G.outline(d, 4)));
    run('outlineInfo', p, () => G.outlineInfo(d));
    run('areaClosed', p, () => G.areaClosed(d));
    if (p.kind !== 'ring') run('outline', { p, n: 16 }, () => sum(G.outline(d, 16)));
    for (const mt of [0, 17]) run('gearReadout', { p, mt }, () => G.gearReadout(p, mt));
  }
}
for (const [name, p] of Object.entries(BASE)) if (ok(p)) {
  const d = G.gearDims(p);
  if (p.kind === 'spur' && p.module === 2 && p.teeth === 20) run('outline', { p, n: 2, full: true }, () => G.outline(d, 2));
  if (p.kind === 'ring') run('ringOutline', { p, n: 8, seg: 30 }, () => { const r = G.ringOutline(p, 8, 30); return { outer: sum(r.outer), hole: sum(r.hole), Ro: r.Ro, d: r.d }; });
  if (p.kind === 'ring') run('ringOutline', { p, n: 16, seg: 64 }, () => { const r = G.ringOutline(p, 16, 64); return { outer: sum(r.outer), hole: sum(r.hole), Ro: r.Ro, d: r.d }; });
}
for (const [name, p] of variants) if ((p.kind === 'rack' || p.form === 'cycloidal') && clean(p)) {
  run('rackCyc', p, () => G.rackCyc(p));
  if (ok(p) && p.kind === 'rack' && p.teeth <= 40) { run('rackOutline', p, () => { const r = G.rackOutline(p); return { ...r, poly: sum(r.poly) }; }); run('rackArea', p, () => G.rackArea(p)); }
}
run('rackOutline', { ...BASE.rack, teeth: 2 }, () => { const r = G.rackOutline({ ...BASE.rack, teeth: 2 }); return { ...r, poly: sum(r.poly) }; });
run('rackArea', BASE.rack, () => G.rackArea({ ...BASE.rack }));
run('ringOutline', { p: { ...BASE.ring, teeth: 40 }, n: 4, seg: 10 }, () => { const r = G.ringOutline(BASE.ring, 4, 10); return { outer: r.outer, hole: sum(r.hole), Ro: r.Ro }; });
// ---- area on tiny polygons
for (const poly of [[], [[0, 0]], [[0, 0], [1, 0], [1, 1], [0, 1]], [[0, 0], [2, 0], [2, 3]], [[1e9, 1e9], [1e9 + 1, 1e9], [1e9, 1e9 + 1]]]) run('area', poly, () => G.area(poly));

// ---- bevel, crown, worm, wheel
for (const [name, p] of every(2)) if (ok(p)) {
  if (p.kind === 'bevel') { run('bevelOutline', { p, nF: 4 }, () => sum(G.bevelOutline(p, 4))); run('bevelOutline', { p, nF: 12 }, () => sum(G.bevelOutline(p, 12))); run('bevelReadout', p, () => G.bevelReadout(p)); run('bevelRootR', p, () => G.bevelRootR(G.bevelDims(p))); run('bevelMap', p, () => { const b = G.bevelDims(p), m = G.bevelMap(b); return [m(b.vd.rp, 0.01), m(b.vd.ra, 0.05), m(b.vd.rf, 0)]; }); }
  if (p.kind === 'crown') { run('crownReadout', p, () => G.crownReadout(p)); run('faceDims', G.crownAsFace(p), () => G.faceDims(G.crownAsFace(p))); }
  if (p.kind === 'worm') { run('wormOutline', { p, nF: 6 }, () => sum(G.wormOutline(p, 6))); run('wormOutline', { p, nF: 12 }, () => sum(G.wormOutline(p, 12))); run('wormReadout', p, () => G.wormReadout(p)); for (const r of [p.wormDia / 2, p.wormDia / 2 + 1]) run('wormEta', { p, r }, () => G.wormEta(G.wormDims(p), r)); }
  if (p.kind === 'wheel') { run('wormReadout', p, () => G.wormReadout(p)); run('wheelDims', p, () => { const w = G.wheelDims(p); return w; }); }
  run('kindReadout', p, () => G.kindReadout(p));
}
for (const p of Object.values(BASE)) if (ok(p) && ['bevel', 'crown', 'worm', 'wheel', 'ratchet'].includes(p.kind)) run('kindReadout', p, () => G.kindReadout(p));
run('kindReadout', BASE.spur, () => G.kindReadout(BASE.spur));
for (const p of [BASE.wheelT, { ...BASE.wheelT, throat: 6 }, { ...BASE.wheelT, throat: 9.1 }, { ...BASE.wheelT, throat: 4 }, { ...BASE.wheelT, throat: 1000 }]) { run('wheelProblem', p, () => G.wheelProblem(p)); run('wheelDims', p, () => G.wheelDims(p)); }
// ---- mats
const mats = [G.matRotZ(30), G.matTransZ(5), G.matMul(G.matRotZ(45), G.matTransZ(-2)), [-1, 0, 0, 0, 0, 0, 1, 0, 0, 1, 0, 0, 3, 4, 5, 1]];
for (const a of mats) { run('matRigidInv', a, () => G.matRigidInv(a)); for (const b of mats) run('matMul', { a, b }, () => G.matMul(a, b)); }
for (const deg of [0, 30, 90, 180, -45, 400]) run('matRotZ', deg, () => G.matRotZ(deg));
for (const z of [0, 1, -7.5]) run('matTransZ', z, () => G.matTransZ(z));
// ---- pair plan
const pairs = [];
for (const [name, p] of Object.entries(BASE)) if (ok(p)) for (const extra of [{ pair: true, mate: 17, at: [1, 2], angle: 10, id: 'g1' }, { pair: true, mate: 30, at: [0, 0], id: 'g2' }, { pair: true, mate: 40, at: [5, 5], angle: 0 }, { pair: true, mate: 2 }, { pair: true, mate: 24, at: [0, 0], angle: 90, id: 7 }, { pair: false, mate: 20 }, {}]) pairs.push({ ...p, ...extra });
for (const p of pairs) run('pairPlan', p, () => G.pairPlan(p));
for (const [name, p] of variants) if (clean(p) && ['worm', 'wheel', 'bevel', 'spur', 'helical'].includes(p.kind) && name.includes('.') && (name.includes('.mate') || name.includes('.teeth') || name.includes('.width'))) run('pairPlan', { ...p, pair: true, at: [0, 0], id: 'x' }, () => G.pairPlan({ ...p, pair: true, at: [0, 0], id: 'x' }));

// ---- ratchet
const ratchets = variants.filter(([n, p]) => p.kind === 'ratchet');
for (const [name, p] of ratchets) {
  run('ratchetProblem', p, () => G.ratchetProblem(p));
}
for (const [name, p] of ratchets.filter((_, i) => i % 4 === 0)) {
  const q = G.ratchetNums(p);
  if (!(q.n <= 200 && q.n >= 3 && Number.isFinite(q.Ro) && q.Ro < 1e4 && q.n === Math.floor(q.n))) continue;
  for (const res of [16, 64]) {
    run('ratchetFillet', { p, res }, () => G.ratchetFillet(q, res));
    run('ratchetTooth', { p, r: q.r, res }, () => { const t = G.ratchetTooth(q, q.r, res); return t && sum(t); });
    run('ratchetTooth', { p, r: 0, res }, () => { const t = G.ratchetTooth(q, 0, res); return t && sum(t); });
  }
  run('ratchetOutline', { p, res: 64 }, () => sum(G.ratchetOutline(p, 64)));
  run('ratchetOutline', { p, res: 16 }, () => sum(G.ratchetOutline(p, 16)));
  if (Math.abs(q.n - 12) < 100 && name.length % 3 === 0) run('ratchetSegs', p, () => sumSegs(G.ratchetSegs(p)));
  run('ratchetReadout', { p, res: 64 }, () => G.ratchetReadout(p, 64));
}
// ---- face
for (const [name, p] of variants.filter(([n, p]) => p.kind === 'face')) run('faceProblem', p, () => G.faceProblem(p));
for (const [name, p] of Object.entries(BASE)) if (p.kind === 'face') {
  for (const m of [false, true]) { const q = { ...p, mating: m }; run('faceDims', q, () => G.faceDims(q)); run('faceReadout', q, () => G.faceReadout(q));
    for (const step of [0.1, 0.5, 1]) run('faceProfile', { p: q, step }, () => { const d = G.faceDims(q); const pr = G.faceProfile(d, step); return { n: pr.length, s: pr.filter((_, i) => i % 5 === 0).map((x) => [x.th, x.a.th, x.a.g, x.b.th, x.b.g, x.bt, x.j, x.k]), last: pr[pr.length - 1] && [pr[pr.length - 1].th, pr[pr.length - 1].bt] }; });
    const d = G.faceDims(q), pr = G.faceProfile(d, 0.3);
    run('faceZ', { p: q }, () => pr.filter((_, i) => i % 7 === 0).flatMap((s) => [0.6, 1].map((f) => G.faceZ(d, d.Ro * f, s.th + 0.0001, s.a, s.b, s.bt))));
    run('faceHeightAt', { p: q }, () => [d.Ri, d.Ro, 0].map((r) => G.faceHeightAt(d, r)));
  }
}
cases.unshift({ fn: 'variants', input: vlist, out: null });
writeFileSync(outArg, JSON.stringify(cases));
console.log(cases.length, 'cases');
