// The Node oracle for the small sheet metal modules of PartCraft 0.17.0: sheet-rules, sheet-limits (stretchLimit),
// sheet-foldmap, sheet-gusset, sheetmetal (bumpPlan, startsSheet, usesBumpBend), sheet-form-words, sheet-corners-words,
// sheet-rebend, sheet-punch and sheet-profile (outlineRectangle). Writes tests/data/sheet_small_oracle.json, which
// tests/sheet_small_oracle.rs replays. The language catalogs are the Rust crate's own (lang/).
//   node tests/asm_sheet_small_oracle.mjs <0.17.0 app dir> tests/data/sheet_small_oracle.json <manifold-3d/manifold.js>
import { setup, sum } from './fp19b/common.mjs';
const { M, run, save, imp } = await setup(process.argv, { manifold: true });
const R = await imp('sheet-rules.js'), L = await imp('sheet-limits.js'), F = await imp('sheet-foldmap.js'), G = await imp('sheet-gusset.js');
const S = await imp('sheetmetal.js'), W = await imp('sheet-form-words.js'), C = await imp('sheet-corners-words.js');
const RB = await imp('sheet-rebend.js'), P = await imp('sheet-punch.js'), PR = await imp('sheet-profile.js'), SK = await imp('sketch.js');
const T = (x) => x;

// ---- sheet-rules: the store is a plain object with a getItem / setItem pair
const store = (text, fail) => { const o = { text, getItem() { return this.text; }, setItem(k, v) { if (fail) throw new Error('full'); this.text = v; } }; return o; };
const ct = S.cleanTable;
const rule = (name, extra = {}) => ({ name, material: 'Mild steel', t: 1.5, r: 1.5, k: 0.4, relief: 'rect', reliefWidth: 2, ...extra });
const tbl = { kind: 'k', rows: [[0, 90, 0.3], [1, 90, 0.4]] };
for (const o of [null, 5, 'x', {}, { name: '  ' }, { name: ' a  b\u0001<c> ', material: 'm' }, { name: 'n', relief: 'slit', reliefWidth: 3 }, { name: 'n', relief: 'bad', reliefWidth: 3 }, { name: 'n', relief: 'rect', reliefWidth: 0 }, { name: 'x'.repeat(80), material: 7 }])
  run('cleanRuleTag', o, () => R.cleanRuleTag(o));
for (const o of [rule('A'), rule('B', { table: tbl }), rule('C', { t: 0 }), rule('D', { r: -1 }), rule('E', { k: 2 }), rule('F', { table: { kind: 'zz', rows: [] } }), null, { name: 'G' }, rule('H', { t: NaN })])
  run('cleanRule', o, () => R.cleanRule(o, ct));
for (const text of [null, '', '[]', '{}', 'not json', JSON.stringify([rule('b'), rule('a'), { bad: 1 }, rule('B2', { table: tbl }), rule('A')]), JSON.stringify(Array.from({ length: 105 }, (_, i) => rule('r' + String(i).padStart(3, '0'))))])
  run('loadRules', { text }, () => R.loadRules(store(text), ct));
{
  const s = store(null);
  const steps = [['save', rule('zeta')], ['save', rule('alpha', { table: tbl })], ['save', rule('zeta', { t: 3 })], ['save', { name: 'bad' }], ['remove', 'alpha'], ['remove', 'nothing']];
  const log = [];
  for (const [op, a] of steps) log.push(op === 'save' ? R.saveRule(s, a, ct) : R.removeRule(s, a, ct));
  run('ruleSequence', { steps }, () => ({ log, text: s.text }));
  const full = store(JSON.stringify(Array.from({ length: 100 }, (_, i) => rule('r' + String(i).padStart(3, '0')))));
  run('saveRuleFull', {}, () => R.saveRule(full, rule('new'), ct).why);
  run('saveRuleFullSame', {}, () => R.saveRule(full, rule('r007', { t: 9 }), ct).ok);
  run('saveRuleStore', {}, () => { const r = R.saveRule(store(null, true), rule('x'), ct); return { ok: r.ok, why: r.why, n: r.list.length }; });
}
for (const [f, t, o] of [[{ r: 1, k: 0.4 }, 2, { name: 'n', material: 'm', relief: 'rect', reliefWidth: 2 }], [{ r: 1, k: 0.4, table: tbl }, 2, { name: 'n', material: 'm', relief: 'slit', reliefWidth: 1 }]])
  run('ruleFrom', { f, t, o }, () => R.ruleFrom(f, t, o));
for (const [f, rl] of [[{ type: 'sheetbase', t: 1 }, rule('a')], [{ type: 'sheetflange', t: 1 }, rule('a', { table: tbl })], [{ type: 'sheetloft', t: 1, table: tbl }, rule('a')], [{ type: 'sheetroll', t: 1 }, rule('a')], [{ type: 'sheetroll' }, rule('a')], [{ type: 'sheetconvert', table: tbl }, rule('b')]])
  run('applyRule', { f, rl }, () => { const g = JSON.parse(JSON.stringify(f)); R.applyRule(g, rl); return g; });

// ---- sheet-limits
for (const l of [{}, { stretch: 3 }, { stretch: 0 }, { stretch: null }, { stretch: NaN }]) run('stretchLimit', l, () => L.stretchLimit(l));

// ---- sheet-foldmap
const bend = { sec: { o: [1, 2, 3], e: [1, 0, 0], u: [0, 1, 0], v: [0, 0, 1] }, r3: 3, theta: Math.PI / 2, nseg: 8, ba: 5.2 };
const bend2 = { sec: { o: [-4, 0.5, 2], e: [0, 0, 1], u: [1, 0, 0], v: [0, 1, 0] }, r3: 0.8, theta: 2.4, nseg: 5, ba: 3.1 };
for (const b of [bend, bend2]) for (const [y, m] of [[-2, 0.5], [0, 0], [1, 0.4], [b.ba / 2, 1], [b.ba - 1e-9, 0.3], [b.ba, 0.7], [b.ba + 4, 1.2], [2.2, -0.3]])
  run('foldSection', { b, y, m }, () => F.foldSection(b, y, m));
for (const b of [bend, bend2]) for (const inside of [false, true]) for (const p of [[0, -3, 0.2], [2, 1.7, 1], [5, b.ba / 3, 0], [-1, b.ba + 2, 1.4], [0, 0, 1.1], [3, b.ba, 0.5]]) {
  run('foldMap', { b, p, th: 1.2, inside }, () => F.foldMap(b, p, 1.2, inside));
  const q = F.foldMap(b, p, 1.2, inside);
  run('unfoldMap', { b, p: q, th: 1.2, inside }, () => F.unfoldMap(b, q, 1.2, inside));
}
for (const p of [[0, 0, 0], [3, 3, 3], [1, 2.5, 3.1], [1, -2, 3], [1, 8, 9], [-2, 4, 4.4]]) run('unfoldMapRaw', { b: bend, p }, () => F.unfoldMap(bend, p, 1, false));

// ---- sheet-gusset
for (const g of [G.gussetDefaults(), { bend: 'f1.2', style: 'round', width: 5, reach: 9, count: 3, from: 4, spacing: 7, flip: true }, { bend: 'bad', style: 'flat', width: 1, reach: 1, count: 1, from: 0, spacing: 'even' }, { bend: null, style: 'x', width: 1, reach: 1, count: 1, from: 0, spacing: 'even' },
  { bend: null, style: 'flat', width: 0, reach: 1, count: 1, from: 0, spacing: 'even' }, { bend: null, style: 'flat', width: 1, reach: 1, count: 1.5, from: 0, spacing: 'even' }, { bend: null, style: 'flat', width: 1, reach: 1, count: 201, from: 0, spacing: 'even' }, { bend: null, style: 'flat', width: 1, reach: 1, count: 2, from: -1, spacing: 'even' }, { bend: null, style: 'flat', width: 1, reach: 1, count: 2, from: 1, spacing: 0 }, { bend: 'a_b:c-d.1234', style: 'round', width: 1, reach: 1, count: 2, from: 1, spacing: 3 }, { bend: 'a.12345', style: 'round', width: 1, reach: 1, count: 2, from: 1, spacing: 3 }])
  run('gussetNumbersOk', g, () => G.gussetNumbersOk(g));
for (const b of [null, 'f1.2', 'f1.', '.3', 'a.b', 5, 'x'.repeat(61) + '.1', 'x'.repeat(60) + '.1']) run('bendRefOk', { b }, () => G.bendRefOk(b));
const gs = [{ style: 'flat', width: 6, reach: 8, count: 1, from: 10, spacing: 'even', flip: false }, { style: 'round', width: 5, reach: 10, count: 3, from: 4, spacing: 7, flip: false }, { style: 'round', width: 5, reach: 10, count: 3, from: 4, spacing: 7, flip: true }, { style: 'flat', width: 8, reach: 12, count: 4, from: 1, spacing: 'even', flip: false }];
for (const g of gs) run('gussetPlaces', { g, s0: 2, s1: 50 }, () => G.gussetPlaces(g, 2, 50));
for (const [r3, theta] of [[2, Math.PI / 2], [3, 1.2], [0.5, 2.0]]) { run('tangentAt', { r3, theta }, () => G.tangentAt(r3, theta)); run('longestReach', { r3, theta, len: 20, th: 1.5 }, () => G.longestReach(r3, theta, 20, 1.5)); }
const bends = [
  { r3: 2, theta: Math.PI / 2, s0: 0, s1: 60, walls: [{ len: 30, name: 'A' }, { len: 40, name: 'B' }] },
  { r3: 2, theta: Math.PI / 2, s0: 0, s1: 60, walls: null },
  { r3: 2, theta: 0.5, s0: 0, s1: 60, walls: [{ len: 30, name: 'A' }] },
  { r3: 2, theta: Math.PI / 2, s0: 0, s1: 12, walls: [{ len: 30, name: 'A' }] },
  { r3: 2, theta: Math.PI / 2, s0: 0, s1: 60, walls: [{ len: 5, name: 'A' }, { len: 3, name: 'B' }] },
  { r3: 2, theta: 2.0, s0: 10, s1: 40, walls: [{ len: 30, name: 'A' }] },
];
for (const b of bends) for (const g of gs) for (const th of [1.5, 4]) run('gussetProblem', { b, g, th }, () => G.gussetProblem(b, g, th) ?? null);
for (const g of gs) for (const [r3, theta] of [[2, Math.PI / 2], [1.5, 1.8], [3, 1.2]]) for (const th of [1, 2]) {
  run('gussetShape', { r3, theta, g, th }, () => G.gussetShape(r3, theta, g, th));
  run('gussetTools', { r3, theta, nseg: 6, g, th }, () => { const t = G.gussetTools(M, T, { r3, theta, nseg: 6 }, g, th); return { add: sum(t.add), cut: sum(t.cut), shape: t.shape }; });
  const sh = G.gussetShape(r3, theta, g, th);
  const placed = { ...g, H: sh.H, edge: sh.edge, lp: sh.lp, sinHalf: Math.sin(theta / 2), s: 12 };
  run('gussetFlatMarks', { g: placed, ba: 3.3 }, () => G.gussetFlatMarks(placed, 3.3));
}
// ---- sheetmetal.js 0.16 / 0.17
for (const f of [{ type: 'sheetbase' }, { type: 'sheetloft' }, { type: 'sheetconvert' }, { type: 'sheetroll', t: 1 }, { type: 'sheetroll', t: 1, edge: {} }, { type: 'sheetroll' }, { type: 'sheetflange' }, { type: 'sheetroll', t: 1, edge: null }]) run('startsSheet', f, () => S.startsSheet(f));
for (const p of [{ features: [] }, { features: [{ type: 'sheetbend' }] }, { features: [{ type: 'sheetbend', bump: { radius: 5, count: 3 } }] }, { features: [{ type: 'sheetjog', bump: { radius: 5 } }] }]) run('usesBumpBend', p, () => S.usesBumpBend(p));
for (const [angle, radius, th, innerR, bump, o] of [[90, 20, 1.5, 1, { radius: 20, count: 6 }, {}], [90, 20, 1.5, 1, { radius: 20, step: 5 }, {}], [90, 20, 1.5, 1, { radius: 20, step: 0.2 }, {}], [120, 10, 2, 2, { radius: 10, count: 2 }, { k: 0.33, minFlange: 8 }], [45, 30, 1, 0.5, { radius: 30, count: 60 }, { minFlange: 3 }], [90, 5, 2, 2, { radius: 5, count: 20 }, {}], [90, 20, 1.5, 1, { radius: 20, count: 6 }, { allowAdd: 0.1 }], [170, 12, 1, 1, { radius: 12, step: 3 }, { minFlange: 2 }]]) {
  const opts = o.allowAdd !== undefined ? { allow: (th2) => th2 * 1.1 + o.allowAdd } : o;
  run('bumpPlan', { angle, radius, th, innerR, bump, o }, () => S.bumpPlan(angle, radius, th, innerR, bump, opts));
}
// ---- the words
for (const [k, v] of [['sheet.form.err.body_none', {}], ['sheet.form.err.body_big', { max: 4000 }], ['sheet.form.err.body_tall', { have: 3, min: 4, max: 2 }], ['sheet.form.err.bend_angle', { name: 'F1', angle: 20 }], ['sheet.check.form_bend', { name: 'x' }], ['sheet.form.body.of_part', { n: 2, size: '3 × 4' }], ['sheet.nonexistent', {}], ['sheet.form.shape.body', {}]]) run('formWords', { k, v }, () => W.formWords(k, v));
for (const [k, v] of [['app.pick.sheet_corners', {}], ['app.pick.sheet_corners_added', { added: 3, name: 'C', n: 8 }], ['app.pick.sheet_corners_none', {}], ['app.pick.sheet_corners_removed', { removed: 1, name: 'D', n: 2 }]]) run('sheetWords', { k, v }, () => C.sheetWords(k, v));
// ---- sheet-rebend
const DEG = Math.PI / 180;
const bd = (theta, th, aInner) => { const c = Math.cos(theta); return { C: aInner ? [th, th, 0] : [0, 0, 0], nF: [0, 1, 0], nH: [Math.cos(Math.PI - theta), Math.sin(Math.PI - theta) * 0 + 0, 0], dF: [1, 0, 0], dH: [0, 1, 0], e: [0, 0, 1], th, theta, aInner }; };
run('consts', {}, () => ({ min: RB.BEND_MIN, max: RB.BEND_MAX }));
for (const [th, theta, r] of [[2, Math.PI / 2, 3], [1, 2.0, 0], [1.5, 1.0, 4.5]]) { run('reachOf', { th, theta, r }, () => RB.reachOf(th, theta, r)); run('maxRadius', { th, theta, X: 12 }, () => RB.maxRadius(th, theta, 12)); run('wedgeArea', { R: r + th, theta }, () => RB.wedgeArea(r + th, theta)); }
const dd = (aInner) => ({ C: [2, 2, 0], nF: [0, 1, 0], nH: [1, 0, 0], dF: [1, 0, 0], dH: [0, 1, 0], e: [0, 0, 1], th: 2, theta: Math.PI / 2, aInner });
for (const a of [true, false]) { const d = dd(a); run('frameOf', d, () => RB.frameOf(d)); }
{ const fr = RB.frameOf(dd(true)); run('wallReach', { fr, verts: [[10, 2, 0], [3, 30, 1], [0, 0, 0]], dir: [0, 1, 0] }, () => RB.wallReach(fr, [[10, 2, 0], [3, 30, 1], [0, 0, 0]], [0, 1, 0]));
  for (const [r1, XF, XH, th2] of [[2, 20, 20, Math.PI / 2], [30, 20, 20, Math.PI / 2], [2, 100, 5, Math.PI / 2], [2, 20, 20, 0.05], [2, 20, 20, 3.1]]) { const d = { ...dd(true), theta: th2 }; run('refusal', { d, fr, r1, XF, XH }, () => { const r = RB.refusal(d, fr, r1, { F: 'WF', H: 'WH' }, XF, XH); return r ? { r, words: RB.sayRefusal(r) } : null; }); } }
run('roundNames', {}, () => [RB.roundNames('f3', 'b', 'a'), RB.roundNames('f3', 'a', 'b')]);
// a real bend: an L of thickness 2, legs 30 long, a sharp corner, 12 high; give it a radius, then change it
{
  const th = 2, Ln = 30, h = 12, d = dd(true);
  const body0 = T(T(new M.CrossSection([[[0, 0], [Ln, 0], [Ln, th], [th, th], [th, Ln], [0, Ln]]], 'Positive').extrude(h)));
  const ctxOf = (body) => ({ M, T, body, toolSurfs: new Map(), origin: new Map(), part: { resolution: 64 } });
  const fr = RB.frameOf(d);
  const nm = { Fin: 'f1.fin', Fout: 'f1.fout', Hin: 'f1.hin', Hout: 'f1.hout', capLo: 'f1.lo', capHi: 'f1.hi', arcIn: 'f1.rb:a~b.i', arcOut: 'f1.rb:a~b.o' };
  for (const [r0, r1, res] of [[0, 3, 64], [3, 5, 64], [2, 0.5, 32], [0, 1, 8]]) {
    run('rebendTools', { r0, r1, res }, () => {
      const ctx = ctxOf(body0);
      const tools = RB.rebendTools(ctx, d, fr, r0, r1, nm, [0, h], res);
      return tools.map((t) => ({ op: t.op, m: sum(t.m), surfs: t.surfs }));
    });
  }
  run('applyTools', {}, () => {
    const ctx = ctxOf(body0);
    const tools = RB.rebendTools(ctx, d, fr, 0, 3, nm, [0, h], 64);
    const ok = RB.applyTools(ctx, tools, 'f9');
    return { ok, body: sum(ctx.body), surfs: [...ctx.toolSurfs.values()].length, origin: [...ctx.origin.values()] };
  });
  for (const [r0, Xz] of [[0, 8], [0, 28]]) run('zoneIsClean', { r0, Xz }, () => RB.zoneIsClean(ctxOf(body0), d, fr, r0, Xz, [0, h]));
  // a bend with a radius 3 already, a hole through the zone, and a clean zone
  const radiused = (() => { const ctx = ctxOf(body0); const tools = RB.rebendTools(ctx, d, fr, 0, 3, nm, [0, h], 64); RB.applyTools(ctx, tools, 'f9'); return ctx.body; })();
  run('zoneIsClean3', {}, () => RB.zoneIsClean(ctxOf(radiused), d, fr, 3, 12, [0, h]));
  const holed = T(radiused.subtract(T(M.Manifold.cylinder(40, 1.5, 1.5, 24, true).rotate([0, 90, 0]).translate([10, 1, 6]))));
  run('zoneIsCleanHole', {}, () => RB.zoneIsClean(ctxOf(holed), d, fr, 3, 14, [0, h]));
}
// ---- sheet-punch
const meshOf = (m) => { const g = m.getMesh(), np = g.numProp, pos = [], nv = g.vertProperties.length / np; for (let i = 0; i < nv; i++) pos.push(g.vertProperties[i * np], g.vertProperties[i * np + 1], g.vertProperties[i * np + 2]);
  const idx = Array.from(g.triVerts); const triFace = []; const keyOf = new Map();
  for (let t = 0; t < idx.length / 3; t++) { const p = [0, 1, 2].map((k) => [pos[idx[t * 3 + k] * 3], pos[idx[t * 3 + k] * 3 + 1], pos[idx[t * 3 + k] * 3 + 2]]); const u = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]], v = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]]; const n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]; const l = Math.hypot(...n) || 1; const k = n.map((x) => Math.round(x / l * 1e3)).join(',') + '|' + Math.round((p[0][0] * n[0] + p[0][1] * n[1] + p[0][2] * n[2]) / l * 1e3); if (!keyOf.has(k)) keyOf.set(k, keyOf.size); triFace.push(keyOf.get(k)); }
  return { positions: pos.map((x) => x), indices: idx, triFace }; };
const box = (x, y, z, o = [0, 0, 0]) => T(M.Manifold.cube([x, y, z], true).translate(o));
const lshape = T(T(new M.CrossSection([[[-6, -3], [6, -3], [6, 0], [0, 0], [0, 3], [-6, 3]]], 'Positive').extrude(2)));
const bodies = { cube: box(12, 6, 3, [1, 2, 5]), flatbox: box(10, 5, 0.4), tall: box(4, 4, 9), lbody: lshape, two: T(box(8, 6, 3).add(box(4, 4, 3, [30, 0, 0]))), cyl: T(M.Manifold.cylinder(2.5, 3, 3, 24, false).translate([2, 3, 4])) };
for (const [name, m] of Object.entries(bodies)) {
  const mesh = meshOf(m);
  run('meshBodies', { name, mesh }, () => P.meshBodies(mesh));
  run('capturePunch', { name, mesh }, () => { const r = P.capturePunch(mesh, 0); return r.punch ? { punch: r.punch } : r; });
  const cap = P.capturePunch(mesh, 0).punch;
  if (!cap) continue;
  run('punchNumbersOk', { name, p: cap }, () => P.punchNumbersOk(cap));
  run('copyPunch', { name, p: cap }, () => P.copyPunch(cap));
  run('punchFaces', { name, p: cap }, () => P.punchFaces(cap).map((f) => ({ g: f.g, n: f.n, flat: f.flat, area: f.area, verts: [...f.verts], tris: f.tris })));
  run('defaultRest', { name, p: cap }, () => P.defaultRest(cap));
  for (const rest of [cap.rest, 0, 2]) {
    const p = { ...cap, rest, through: rest === cap.rest ? [] : [cap.rest] };
    run('punchLocal', { name, p }, () => { const L = P.punchLocal(p); return L.error ? L : { verts: L.verts, tris: L.tris, size: L.size, height: L.height, rest: L.rest, through: L.through, faces: L.faces.map((f) => ({ g: f.g, n: f.n, flat: f.flat, area: f.area })) }; });
    for (const th of [0.8, 1.5, 3]) run('punchProblem', { name, p, th }, () => P.punchProblem(p, th));
    const L = P.punchLocal(p);
    if (!L.error) {
      run('punchOutline', { name, p }, () => P.punchOutline(L));
      run('punchCuts', { name, p }, () => P.punchCuts(L));
      if (!P.punchProblem(p, 1)) run('punchTools', { name, p, th: 1, res: 64 }, () => { const t = P.punchTools(M, T, L, 1, 64); return { add: sum(t.add), cut: sum(t.cut), loop: t.loop }; });
    }
  }
}
{ const mesh = meshOf(bodies.cube); const cap = P.capturePunch(mesh, 0).punch;
  const p3 = { ...cap, through: [cap.g[4]] };
  run('punchToolsThrough', { p: p3, th: 1 }, () => { const L = P.punchLocal(p3); const t = P.punchTools(M, T, L, 1, 64); return { problem: P.punchProblem(p3, 1), add: sum(t.add), cut: sum(t.cut) }; });
  for (const p of [null, 5, [], {}, { ...cap, v: cap.v.slice(0, 11) }, { ...cap, rest: -1 }, { ...cap, g: cap.g.slice(1) }, { ...cap, from: { min: [0, 0], max: [1, 1, 1] } }, { ...cap, from: null }, { ...cap, through: new Array(65).fill(0) }, { ...cap, i: cap.i.map((x, k) => (k === 0 ? 999 : x)) }, { ...cap, v: cap.v.map((x, k) => (k === 0 ? 1e6 : x)) }]) run('punchNumbersOkEdge', { p }, () => P.punchNumbersOk(p)); }
// ---- sheet-profile outlineRectangle
for (const [o0, run2, length, edgeLen] of [[0, 20, 15, 40], [3, 10, 2, 25], [1, 5, 100, 8]]) run('outlineRectangle', { o0, run: run2, length, edgeLen }, () => { const sk = SK.newSketch(); PR.outlineRectangle(sk, o0, run2, length, edgeLen); return sk; });
save();
