// builds the parts of tests/fixtures/sheet_b3_parts.json (the sheetconvert installer of FP19 slice b3): thin solids made by
// extruding and revolving sketches (and by the mesh sheet kernel), each ending in a `sheetconvert` with the picks and radii
// of the case, tried in the JS kernel on the real manifold-3d wasm, failures kept (the refusal is what the Rust is compared on).
//   node tests/asm_sheet_b3_parts.mjs <app dir> <path to manifold-3d/manifold.js> <out json>
import { readFileSync, writeFileSync } from 'node:fs';
const [appArg, manArg, outArg] = process.argv.slice(2);
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const langDir = new URL('../lang/', import.meta.url);
const I18N = await import(new URL('i18n.js', appDir).href);
I18N.init({ locale: 'en', strings: { ...JSON.parse(readFileSync(new URL('0.14.0/en.json', langDir), 'utf8')), ...JSON.parse(readFileSync(new URL('en.json', langDir), 'utf8')) } });
const M = await (await import(new URL('file://' + manArg).href)).default();
M.setup();
const K = await import(new URL('kernel.js', appDir).href);
const S = await import(new URL('sketch.js', appDir).href);
const P = await import(new URL('part.js', appDir).href);
const regen = (part) => K.regenerate(part, M, { batch: false });
const front = { kind: 'base', name: 'front' };
const sketchOn = (part, draw, plane = front) => { const sk = S.newSketch(); draw(sk); return P.addFeature(part, 'sketch', { plane, sketch: sk }); };
const loop = (sk, pts) => { const first = S.addLine(sk, pts[0], pts[1]); let prev = first; for (let i = 2; i < pts.length; i++) prev = S.addLine(sk, prev.p2, pts[i]); S.addLine(sk, prev.p2, first.p1); };
const near = (a, b, t = 1e-9) => Math.abs(a - b) <= t;
const out = [];
const faceOf = (r, n) => { const f = r.faces.filter((x) => x.type === 'plane' && x.n.every((v, i) => Math.abs(v - n[i]) < 1e-6)).sort((a, b) => b.area - a.area)[0]; return { name: f.name, at: f.at }; };
/** the part as JSON (what the Rust reads) with a sheetconvert added; `mk(r0)` gives its fields (picks need the faces of the solid). */
const conv = (name, part, mk, keep = () => true, after = null) => {
  const r0 = regen(part);
  const bad0 = [...r0.results].filter(([, v]) => v.status !== 'ok');
  if (bad0.length) { console.log(name, 'SOLID FAILS', bad0.map(([k, v]) => k + ':' + v.message).join('|')); return; }
  let f;
  try { f = mk(r0); } catch (e) { console.log(name, 'MK THROW', e.message); return; }
  const cf = P.addFeature(part, 'sheetconvert', { r: 2, k: 0.44, ...f });
  if (after) after(part, cf);
  let r;
  try { r = regen(part); } catch (e) { console.log(name, 'THROW', e.message); return; }
  const last = [...r.results].pop();
  console.log(name, last[1].status, last[1].message || JSON.stringify(last[1].info?.sheet));
  if (!keep(last[1])) return;
  out.push({ name, part: JSON.parse(P.toJSON(part)), ...(/^conv_b2_roll/.test(name) ? { loose: 'order' } : {}) });
};
const bracket = (ri) => {
  const part = P.newPart('L');
  if (ri === 0) { const sk = sketchOn(part, (s) => loop(s, [[0, 0], [40, 0], [40, 2], [2, 2], [2, 30], [0, 30]])); P.addFeature(part, 'extrude', { sketch: sk.id, depth: 50 }); return part; }
  const c = ri + 2;
  const sk = sketchOn(part, (s) => {
    const a = S.addLine(s, [0, 30], [0, c]); const o = S.addArc(s, [c, c], a.p2, [c, 0]); const b = S.addLine(s, o.e, [40, 0]); const d0 = S.addLine(s, b.p2, [40, 2]); const d = S.addLine(s, d0.p2, [c, 2]);
    const i = S.addArc(s, [c, c], [2, c], d.p2); const g = S.addLine(s, i.s, [2, 30]); S.addLine(s, g.p2, a.p1);
  });
  P.addFeature(part, 'extrude', { sketch: sk.id, depth: 50 });
  return part;
};
const channel = () => {
  const part = P.newPart('U');
  const sk = sketchOn(part, (s) => {
    const a = S.addLine(s, [0, 20], [0, 3]); const o1 = S.addArc(s, [3, 3], a.p2, [3, 0]); const b = S.addLine(s, o1.e, [37, 0]); const o2 = S.addArc(s, [37, 3], b.p2, [40, 3]);
    const c = S.addLine(s, o2.e, [40, 20]); const d = S.addLine(s, c.p2, [38, 20]); const e = S.addLine(s, d.p2, [38, 3]);
    const i2 = S.addArc(s, [37, 3], [37, 2], e.p2); const f = S.addLine(s, i2.s, [3, 2]); const i1 = S.addArc(s, [3, 3], [2, 3], f.p2); const g = S.addLine(s, i1.s, [2, 20]); S.addLine(s, g.p2, a.p1);
  });
  P.addFeature(part, 'extrude', { sketch: sk.id, depth: 50 });
  return part;
};
const BOT = [0, -1, 0];
const base = (r0) => ({ face: faceOf(r0, BOT) });
// ---- the L with a round, and the radii asked of it
conv('conv_L1', bracket(1), (r) => base(r));
conv('conv_L1_r3', bracket(1), (r) => ({ ...base(r), bendR: 3 }));
conv('conv_L1_r05', bracket(1), (r) => ({ ...base(r), bendR: 0.5 }));
conv('conv_L1_same', bracket(1), (r) => ({ ...base(r), bendR: 1 }));
conv('conv_L1_r28', bracket(1), (r) => ({ ...base(r), bendR: 28 }));
conv('conv_L1_r29', bracket(1), (r) => ({ ...base(r), bendR: 29 }));
conv('conv_L1_tiny', bracket(1), (r) => ({ ...base(r), bendR: 0.001 }));
conv('conv_L1_r0', bracket(1), (r) => ({ ...base(r), bendR: 0 }));
conv('conv_L1_table', bracket(1), (r) => ({ ...base(r), table: { kind: 'allowance', rows: [[2, 1, 90, 3.1]] } }));
conv('conv_L1_top', bracket(1), (r) => ({ face: faceOf(r, [0, 1, 0]) }));
conv('conv_L1_side', bracket(1), (r) => ({ face: faceOf(r, [-1, 0, 0]), bendR: 2 }));
conv('conv_L3', bracket(3), (r) => ({ ...base(r), bendR: 1.5 }));
// ---- the sharp L
conv('conv_sharp', bracket(0), (r) => base(r));
conv('conv_sharp_r2', bracket(0), (r) => ({ ...base(r), bendR: 2 }));
conv('conv_sharp_r5', bracket(0), (r) => ({ ...base(r), bendR: 5 }));
conv('conv_sharp_k', bracket(0), (r) => ({ ...base(r), k: 0.33, r: 1 }));
// ---- sharp bends at other angles: a polyline of the sheet, thickened
const thick = (pts, t) => {
  const n = pts.length, left = [], right = [];
  const nrm = (a, b) => { const d = [b[0] - a[0], b[1] - a[1]], l = Math.hypot(...d); return [-d[1] / l, d[0] / l]; };
  for (let i = 0; i < n; i++) {
    const na = i > 0 ? nrm(pts[i - 1], pts[i]) : null, nb = i < n - 1 ? nrm(pts[i], pts[i + 1]) : null;
    const m = na && nb ? [na[0] + nb[0], na[1] + nb[1]] : (na || nb);
    const k = na && nb ? t / (1 + na[0] * nb[0] + na[1] * nb[1]) : t;
    const off = na && nb ? [m[0] * k, m[1] * k] : [m[0] * t, m[1] * t];
    left.push([pts[i][0] + off[0], pts[i][1] + off[1]]);
    right.push(pts[i]);
  }
  return [...right, ...left.reverse()];
};
const poly = (name, pts, ext = 40, mk = (r) => base(r)) => {
  const part = P.newPart(name);
  const sk = sketchOn(part, (s) => loop(s, pts));
  P.addFeature(part, 'extrude', { sketch: sk.id, depth: ext });
  return part;
};
for (const a of [60, 120, 150]) {
  const rad = a * Math.PI / 180;
  const pts = thick([[0, 30], [0, 0], [30 * Math.cos(Math.PI - rad) * -1 * -1, 0]], 2);
  void pts;
}
const bendPoly = (deg, legs = [30, 20]) => { const a = deg * Math.PI / 180; return thick([[legs[0], 0], [0, 0], [legs[1] * Math.cos(Math.PI - a), legs[1] * Math.sin(Math.PI - a)]], 2); };
for (const a of [60, 120, 150]) {
  const part = poly('A' + a, bendPoly(a));
  conv('conv_sharp_a' + a, part, (r) => ({ face: r.faces.filter((x) => x.type === 'plane' && Math.abs(x.n[2]) < 1e-6).sort((x, y) => y.area - x.area)[0] ? { name: r.faces.filter((x) => x.type === 'plane' && Math.abs(x.n[2]) < 1e-6).sort((x, y) => y.area - x.area)[0].name, at: r.faces.filter((x) => x.type === 'plane' && Math.abs(x.n[2]) < 1e-6).sort((x, y) => y.area - x.area)[0].at } : null }));
  const part2 = poly('A' + a, bendPoly(a));
  conv('conv_sharp_a' + a + '_r3', part2, (r) => { const f = r.faces.filter((x) => x.type === 'plane' && Math.abs(x.n[2]) < 1e-6).sort((x, y) => y.area - x.area)[0]; return { face: { name: f.name, at: f.at }, bendR: 3 }; });
}
// ---- a U channel: bends picked by a round face and by an edge
const chan = () => channel();
const cylsOf = (r) => r.faces.filter((x) => x.type === 'cylinder' && near(x.r, 1, 1e-6));
conv('conv_U', chan(), (r) => base(r));
conv('conv_U_r2', chan(), (r) => ({ ...base(r), bendR: 2 }));
conv('conv_U_pick_left', chan(), (r) => { const l = cylsOf(r).find((x) => x.axis.o[0] < 20); return { ...base(r), bends: [{ at: { name: l.name, at: l.at }, r: 4 }] }; });
conv('conv_U_pick_right', chan(), (r) => { const l = cylsOf(r).find((x) => x.axis.o[0] > 20); return { ...base(r), bends: [{ at: { name: l.name, at: l.at }, r: 3 }] }; });
conv('conv_U_pick_over', chan(), (r) => { const l = cylsOf(r).find((x) => x.axis.o[0] < 20); return { ...base(r), bendR: 2.5, bends: [{ at: { name: l.name, at: l.at }, r: 4 }] }; });
conv('conv_U_pick_cross', chan(), (r) => { const l = cylsOf(r).find((x) => x.axis.o[0] < 20), q = cylsOf(r).find((x) => x.axis.o[0] > 20); return { ...base(r), bends: [{ at: { name: l.name, at: l.at }, r: 18 }, { at: { name: q.name, at: q.at }, r: 18 }] }; });
conv('conv_U_pick_none', chan(), (r) => ({ ...base(r), bends: [{ at: { name: 'f1.start', at: [0, 0, 0] }, r: 3 }] }));
conv('conv_U_pick_edge', chan(), (r) => { const l = cylsOf(r).find((x) => x.axis.o[0] < 20); const e = r.edges.find((x) => x.faces.includes(l.name)); return { ...base(r), bends: [{ at: { faces: e.faces, at: e.at }, r: 3 }] }; });
conv('conv_U_pick_gone', chan(), (r) => ({ ...base(r), bends: [{ at: { faces: ['f9.x', 'f9.y'], at: [0, 0, 0] }, r: 3 }] }));
conv('conv_U_pick_small', chan(), (r) => { const l = cylsOf(r).find((x) => x.axis.o[0] < 20); return { ...base(r), bends: [{ at: { name: l.name, at: l.at }, r: 0.001 }] }; });
conv('conv_U_pick_twice', chan(), (r) => { const l = cylsOf(r).find((x) => x.axis.o[0] < 20); return { ...base(r), bends: [{ at: { name: l.name, at: l.at }, r: 2 }, { at: { name: l.name, at: l.at }, r: 4 }] }; });
conv('conv_U_reach', chan(), (r) => ({ ...base(r), bendR: 17 }));
conv('conv_U_reach2', chan(), (r) => ({ ...base(r), bendR: 16.5 }));
// a second rebuild of a part already rebuilt: pick by the round face this feature made
{
  const part = chan(); const r0 = regen(part);
  P.addFeature(part, 'sheetconvert', { r: 2, k: 0.44, ...base(r0), bendR: 3 });
  const r1 = regen(part);
  const rb = r1.faces.find((x) => x.type === 'cylinder' && /\.rb:/.test(x.name));
  if (rb) conv('conv_U_twice', part, (r) => ({ ...base(r), bends: [{ at: { name: rb.name, at: rb.at }, r: 1.5 }] }));
  else console.log('conv_U_twice: no rb face');
}
// ---- holes and cut-outs near a bend
const holeAt = (part, x, z, rad) => { const hs = sketchOn(part, (s) => S.addCircle(s, [x, z], rad), { kind: 'base', name: 'top' }); P.addFeature(part, 'extrude', { sketch: hs.id, op: 'cut', end: 'mid', depth: 10 }); return part; };
conv('conv_hole_far', holeAt(bracket(1), 20, -25, 3), (r) => ({ ...base(r), bendR: 3 }));
conv('conv_hole_far_plain', holeAt(bracket(1), 20, -25, 3), (r) => base(r));
conv('conv_hole_near', holeAt(bracket(1), 6, -25, 2), (r) => base(r));
conv('conv_hole_near_r6', holeAt(bracket(1), 6, -25, 2), (r) => ({ ...base(r), bendR: 6 }));
// ---- collars (a revolved flat with a raised neck, as the JS test makes it)
const collar = (rad = 4) => {
  const part = P.newPart('Collar');
  const sk = sketchOn(part, (s) => {
    S.addLine(s, [0, -5], [0, 35], { construction: true });
    const l1 = S.addLine(s, [30, 2], [14, 2]), a1 = S.addArc(s, [14, 4], [12, 4], l1.p2), l2 = S.addLine(s, a1.s, [12, 8]), l3 = S.addLine(s, l2.p2, [10, 8]);
    const l4 = S.addLine(s, l3.p2, [10, 4]);
    const a2 = S.addArc(s, [14, 4], l4.p2, [14, 0]), l5 = S.addLine(s, a2.e, [30, 0]); S.addLine(s, l5.p2, l1.p1);
  });
  P.addFeature(part, 'revolve', { sketch: sk.id, angle: 360 });
  return part;
};
const topFace = (r) => r.faces.filter((x) => x.type === 'plane').sort((a, b) => b.area - a.area)[0];
conv('conv_collar', collar(), (r) => { const f = topFace(r); return { face: { name: f.name, at: f.at } }; });
conv('conv_collar_pick', collar(), (r) => { const f = topFace(r), tor = r.faces.find((x) => x.type === 'torus'); return { face: { name: f.name, at: f.at }, bends: [{ at: { name: tor.name, at: tor.at }, r: 3 }] }; });
conv('conv_collar_all', collar(), (r) => { const f = topFace(r); return { face: { name: f.name, at: f.at }, bendR: 3 }; });
// ---- a closed tube of four walls: the walk meets itself
{
  const part = P.newPart('Tube');
  const sk = sketchOn(part, (s) => { loop(s, [[0, 0], [40, 0], [40, 30], [0, 30]]); loop(s, [[2, 2], [38, 2], [38, 28], [2, 28]]); });
  P.addFeature(part, 'extrude', { sketch: sk.id, depth: 50 });
  conv('conv_tube', part, (r) => ({ face: faceOf(r, [0, -1, 0]) }));
}
// ---- thick, plain plates, no pick, a gone face
{
  const part = P.newPart('Box');
  const sk = sketchOn(part, (s) => loop(s, [[0, 0], [10, 0], [10, 10], [0, 10]]));
  P.addFeature(part, 'extrude', { sketch: sk.id, depth: 8 });
  conv('conv_thick', part, (r) => ({ face: faceOf(r, [0, 0, 1]) }));
}
{
  const part = P.newPart('Plate');
  const sk = sketchOn(part, (s) => loop(s, [[0, 0], [50, 0], [50, 30], [0, 30]]));
  P.addFeature(part, 'extrude', { sketch: sk.id, depth: 2 });
  conv('conv_plate', part, (r) => ({ face: faceOf(r, [0, 0, 1]) }));
  const p2 = P.newPart('Plate'); const sk2 = sketchOn(p2, (s) => loop(s, [[0, 0], [50, 0], [50, 30], [0, 30]])); P.addFeature(p2, 'extrude', { sketch: sk2.id, depth: 2 });
  conv('conv_nopick', p2, () => ({ face: null }));
  const p3 = P.newPart('Plate'); const sk3 = sketchOn(p3, (s) => loop(s, [[0, 0], [50, 0], [50, 30], [0, 30]])); P.addFeature(p3, 'extrude', { sketch: sk3.id, depth: 2 });
  conv('conv_gone', p3, () => ({ face: { name: 'f9.nothing', at: [0, 0, 0] } }));
  const p4 = P.newPart('Plate'); const sk4 = sketchOn(p4, (s) => loop(s, [[0, 0], [50, 0], [50, 30], [0, 30]])); P.addFeature(p4, 'extrude', { sketch: sk4.id, depth: 2 });
  conv('conv_nothick', p4, (r) => ({ face: faceOf(r, [1, 0, 0]) }));
}
// ---- a Z (two round bends, one each way) and a hat (rounded, four bends) from the profile of a polyline with arcs
const z = () => poly('Z', [[0, 0], [30, 0], [30, 2], [2, 2], [2, 22], [30, 22], [30, 24], [0, 24]].map((p, i) => p), 40);
void z;
{
  const part = P.newPart('Z');
  const sk = sketchOn(part, (s) => loop(s, [[0, 0], [32, 0], [32, 10], [62, 10], [62, 12], [30, 12], [30, 2], [0, 2]]));
  P.addFeature(part, 'extrude', { sketch: sk.id, depth: 40 });
  conv('conv_Z', part, (r) => ({ face: faceOf(r, [0, -1, 0]) }));
}
// ---- a round shell (a tube or a cone) taken as one rolled piece, with a slot where a closed tube is ripped; cuts drawn on its flat
const shell = (pts, angle = 360) => {
  const part = P.newPart('Shell');
  const sk = sketchOn(part, (sk0) => { S.addLine(sk0, [0, -5], [0, 40], { construction: true }); loop(sk0, pts); });
  P.addFeature(part, 'revolve', { sketch: sk.id, angle });
  return part;
};
const TUBE = [[18, 0], [20, 0], [20, 30], [18, 30]];
const CONE = [[10, 0], [12, 0], [22, 30], [20, 30]];
const kindFace = (r, type, big = true) => { const l = r.faces.filter((x) => x.type === type).sort((a, b) => (big ? b.area - a.area : a.area - b.area)); const f = l[0]; return { name: f.name, at: f.at }; };
const radial = (r, type, outer) => { const l = r.faces.filter((x) => x.type === type); const rr = (x) => x.r ?? x.surf?.r ?? Math.hypot(x.at[0], x.at[2]); l.sort((a, b) => (outer ? Math.hypot(b.at[0], b.at[2]) - Math.hypot(a.at[0], a.at[2]) : Math.hypot(a.at[0], a.at[2]) - Math.hypot(b.at[0], b.at[2]))); const f = l[0]; return { name: f.name, at: f.at }; };
const flatSketch = (draw) => (part, cf) => { const sk = sketchOn(part, draw); P.addFeature(part, 'sheetflatcut', { sketch: sk.id, piece: cf.id + ':0' }); };
conv('conv_round_tube', shell(TUBE), (r) => ({ face: radial(r, 'cylinder', true) }));
conv('conv_round_tube_gap', shell(TUBE), (r) => ({ face: radial(r, 'cylinder', true), gap: 3 }));
conv('conv_round_tube_inner_gap', shell(TUBE), (r) => ({ face: radial(r, 'cylinder', false), gap: 3 }));
conv('conv_round_tube_rip', shell(TUBE), (r) => ({ face: radial(r, 'cylinder', true), gap: 2, rip: [0, 10, 20] }));
conv('conv_round_tube_rip0', shell(TUBE), (r) => ({ face: radial(r, 'cylinder', true), gap: 2, rip: [0, 10, 0] }));
conv('conv_round_tube_biggap', shell(TUBE), (r) => ({ face: radial(r, 'cylinder', true), gap: 200 }));
conv('conv_round_tube_bendR', shell(TUBE), (r) => ({ face: radial(r, 'cylinder', true), gap: 3, bendR: 3 }));
conv('conv_round_half', shell(TUBE, 180), (r) => ({ face: radial(r, 'cylinder', true) }));
conv('conv_round_half_inner', shell(TUBE, 180), (r) => ({ face: radial(r, 'cylinder', false) }));
conv('conv_round_arc270', shell(TUBE, 270), (r) => ({ face: radial(r, 'cylinder', true), gap: 5 }));
conv('conv_round_thick', shell([[10, 0], [20, 0], [20, 30], [10, 30]]), (r) => ({ face: radial(r, 'cylinder', true), gap: 3 }));
conv('conv_round_solid', shell([[0, 0], [20, 0], [20, 30], [0, 30]]), (r) => ({ face: kindFace(r, 'cylinder') }));
conv('conv_round_cone', shell(CONE), (r) => ({ face: kindFace(r, 'cone') }));
conv('conv_round_cone_gap', shell(CONE), (r) => ({ face: kindFace(r, 'cone'), gap: 3 }));
conv('conv_round_cone_open', shell(CONE, 270), (r) => ({ face: kindFace(r, 'cone') }));
conv('conv_round_cone_inner', shell(CONE, 270), (r) => ({ face: kindFace(r, 'cone', false) }));
conv('conv_round_cone_rip', shell(CONE), (r) => ({ face: kindFace(r, 'cone'), gap: 2, rip: [0, 10, 12] }));
conv('conv_round_bend', bracket(1), (r) => ({ face: kindFace(r, 'cylinder') }));
conv('conv_round_cone_tip', shell([[0, 0], [2, 0], [22, 30], [20, 30]]), (r) => ({ face: kindFace(r, 'cone') }));
conv('flat_round_rect', shell(TUBE, 180), (r) => ({ face: radial(r, 'cylinder', true) }), () => true, flatSketch((s0) => loop(s0, [[10, 5], [25, 5], [25, 15], [10, 15]])));
conv('flat_round_circle', shell(TUBE, 180), (r) => ({ face: radial(r, 'cylinder', true) }), () => true, flatSketch((s0) => S.addCircle(s0, [30, 15], 4)));
conv('flat_round_off', shell(TUBE, 180), (r) => ({ face: radial(r, 'cylinder', true) }), () => true, flatSketch((s0) => S.addCircle(s0, [300, 15], 4)));
conv('flat_round_tube', shell(TUBE), (r) => ({ face: radial(r, 'cylinder', true) }), () => true, flatSketch((s0) => loop(s0, [[10, 5], [25, 5], [25, 15], [10, 15]])));
conv('flat_round_tube_gap', shell(TUBE), (r) => ({ face: radial(r, 'cylinder', true), gap: 3 }), () => true, flatSketch((s0) => loop(s0, [[10, 5], [25, 5], [25, 15], [10, 15]])));
conv('flat_round_tube_seam', shell(TUBE), (r) => ({ face: radial(r, 'cylinder', true), gap: 3 }), () => true, flatSketch((s0) => loop(s0, [[-5, 5], [25, 5], [25, 15], [-5, 15]])));
conv('flat_round_edge', shell(TUBE, 180), (r) => ({ face: radial(r, 'cylinder', true) }), () => true, flatSketch((s0) => loop(s0, [[-10, 5], [10, 5], [10, 15], [-10, 15]])));
conv('flat_round_cone', shell(CONE, 270), (r) => ({ face: kindFace(r, 'cone') }), () => true, flatSketch((s0) => S.addCircle(s0, [40, 5], 3)));
conv('flat_round_cone2', shell(CONE, 270), (r) => ({ face: kindFace(r, 'cone') }), () => true, flatSketch((s0) => S.addCircle(s0, [40, -5], 3)));
conv('flat_round_two', shell(TUBE, 180), (r) => ({ face: radial(r, 'cylinder', true) }), () => true, (part, cf) => { flatSketch((s0) => loop(s0, [[10, 5], [20, 5], [20, 15], [10, 15]]))(part, cf); flatSketch((s0) => S.addCircle(s0, [40, 20], 4))(part, cf); });
// ---- the projected cut: the plate and the bent part of the mesh installer fixtures, a sketch plane over them, a cut through all
{
  const fxs = JSON.parse(readFileSync(new URL('./fixtures/sheet_mesh_installers.json', import.meta.url), 'utf8')).cases;
  const get = (n) => JSON.parse(JSON.stringify(fxs.find((c) => c.name === n).part));
  const b2 = JSON.parse(readFileSync(new URL('./fixtures/sheet_b2_parts.json', import.meta.url), 'utf8')).cases;
  const get2 = (n) => JSON.parse(JSON.stringify(b2.find((c) => c.name === n).part));
  const skE = (id, plane, lines, circles = []) => {
    const ents = [];
    lines.forEach(([a, b], i) => { ents.push({ id: `${id}p${i}a`, type: 'point', x: a[0], y: a[1] }, { id: `${id}p${i}b`, type: 'point', x: b[0], y: b[1] }, { id: `${id}l${i}`, type: 'line', p1: `${id}p${i}a`, p2: `${id}p${i}b` }); });
    circles.forEach(([c, r], i) => { ents.push({ id: `${id}c${i}p`, type: 'point', x: c[0], y: c[1] }, { id: `${id}c${i}`, type: 'circle', c: `${id}c${i}p`, r }); });
    return { id, type: 'sketch', name: id, plane, sketch: { seq: 99, entities: ents, constraints: [] } };
  };
  const rc = (id, plane, x0, y0, x1, y1, circles = []) => { const pts = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]; return skE(id, plane, pts.map((q, i) => [q, pts[(i + 1) % 4]]), circles); };
  const UP = { kind: 'fixed', n: [0, 0, 1], o: [0, 0, 10] };
  const SIDE = { kind: 'fixed', n: [0, 1, 0], o: [0, -10, 0] };
  const pj = (name, part, sk, extra = {}) => {
    part.features.push(sk, { id: 'f6', type: 'sheetprojcut', name: 'Proj1', sketch: sk.id, through: 'all', flip: false, tol: 0.005, ...extra });
    let r;
    try { r = regen(part); } catch (e) { console.log(name, 'THROW', e.message); return; }
    const last = [...r.results].pop();
    console.log(name, last[1].status, last[1].message || JSON.stringify(last[1].info).slice(0, 120));
    out.push({ name, part: JSON.parse(P.toJSON(part)) });
  };
  pj('proj_plate', get('plate'), rc('s7', UP, 20, 10, 40, 30));
  pj('proj_plate_flip', get('plate'), rc('s7', UP, 20, 10, 40, 30), { flip: true });
  pj('proj_plate_circle', get('plate'), skE('s7', UP, [], [[[50, 25], 8]]));
  pj('proj_plate_circle_flip', get('plate'), skE('s7', UP, [], [[[50, 25], 8]]), { flip: true });
  pj('proj_plate_first', get('plate'), rc('s7', UP, 20, 10, 40, 30), { through: 'first' });
  pj('proj_plate_tol', get('plate'), rc('s7', UP, 20, 10, 40, 30), { tol: 0.1 });
  pj('proj_plate_ring', get('plate'), (() => { const a = rc('s7', UP, 10, 5, 60, 40); const b = rc('s8', UP, 20, 15, 40, 30); a.sketch.entities.push(...b.sketch.entities.map((e) => ({ ...e, id: 'q' + e.id, ...(e.p1 ? { p1: 'q' + e.p1, p2: 'q' + e.p2 } : {}) }))); return a; })());
  pj('proj_plate_two', get('plate'), rc('s7', UP, 20, 10, 40, 30, [[[70, 25], 6]]));
  pj('proj_plate_off', get('plate'), rc('s7', UP, 200, 100, 240, 130));
  pj('proj_plate_edge', get('plate'), rc('s7', UP, 90, 40, 130, 70));
  pj('proj_plate_tilt', get('plate'), rc('s7', { kind: 'fixed', n: [0.3, 0, 1], o: [0, 0, 10] }, 20, 10, 40, 30));
  pj('proj_plate_nosketch', get('plate'), rc('s7', UP, 20, 10, 40, 30), { sketch: null });
  const XP = { kind: 'fixed', n: [1, 0, 0], o: [100, 0, 0] };
  const YP = { kind: 'fixed', n: [0, 1, 0], o: [0, -10, 0] };
  const YQ = { kind: 'fixed', n: [0, 1, 0], o: [0, 100, 0] };
  let ci = 0;
  for (const [sx, sz] of [[1, 1], [-1, 1], [1, -1], [-1, -1]]) {
    pj('proj_bent_y' + ci, get('bent'), skE('s7', YP, [], [[[60 * (sx > 0 ? 1 : -1), 20 * sz], 6]]));
    pj('proj_bent_x' + ci, get('bent'), skE('s7', XP, [], [[[20 * sx, 20 * sz], 6]]));
    pj('proj_bent_xflip' + ci, get('bent'), skE('s7', XP, [], [[[20 * sx, 20 * sz], 6]]), { flip: true });
    ci++;
  }
  pj('proj_bent_wide', get('bent'), rc('s7', YP, 40, -30, 80, 30));
  pj('proj_bent_wide_first', get('bent'), rc('s7', YP, 40, -30, 80, 30), { through: 'first' });
  pj('proj_bent_wide_flip', get('bent'), rc('s7', YQ, 40, -30, 80, 30), { flip: true });
  pj('proj_bent_wallrect', get('bent'), rc('s7', XP, -30, -30, -10, -10));
  pj('proj_bent_wallrect2', get('bent'), rc('s7', XP, 10, 10, 30, 30));
  pj('proj_bent_wallrect3', get('bent'), rc('s7', XP, 10, -30, 30, -10));
  pj('proj_bent_wallrect4', get('bent'), rc('s7', XP, -30, 10, -10, 30));
  pj('proj_bent_diag', get('bent'), rc('s7', { kind: 'fixed', n: [1, 1, 0], o: [100, 100, 0] }, -30, -30, 30, 30));
  pj('proj_bent_diag2', get('bent'), rc('s7', { kind: 'fixed', n: [1, -1, 0], o: [100, -100, 0] }, -30, -30, 30, 30));
  pj('proj_form', get2('form_dimple'), rc('s7', UP, 20, 10, 60, 40));
  pj('proj_form_off', get2('form_dimple'), rc('s7', UP, 5, 5, 15, 15));
  pj('proj_gusset', get2('gusset'), rc('s7', { kind: 'fixed', n: [0, 1, 0], o: [0, -10, 0] }, 40, 0, 60, 15));
  pj('proj_loft', get2('loft_rects'), rc('s7', UP, -10, -5, 10, 5));
  pj('proj_roll', get2('roll'), rc('s7', { kind: 'fixed', n: [0, 0, 1], o: [0, 0, 100] }, 0, 0, 30, 30));
  pj('proj_roll2_cone', get2('roll2_cone'), rc('s7', { kind: 'fixed', n: [0, 0, 1], o: [0, 0, 100] }, 0, 0, 30, 30));
  pj('proj_flange', get2('onbend_form'), rc('s7', { kind: 'fixed', n: [1, 0, 0], o: [100, 0, 0] }, 0, 0, 30, 30));
  pj('proj_flange_circle', get2('onbend_form'), skE('s7', { kind: 'fixed', n: [1, 0, 0], o: [100, 0, 0] }, [], [[[10, 10], 4]]));
  for (const nm of ['roll2_cone', 'roll2_axis_tilt', 'roll2_arc', 'roll2_chain']) { try { get2(nm); } catch { console.log('missing b2', nm); } }
}
// ---- a rolled tube taken from its solid, then a projected cut across it
conv('conv_proj_tube', shell(TUBE, 270), (r) => ({ face: radial(r, 'cylinder', true) }), () => true, (part) => {
  const sk = sketchOn(part, (s0) => loop(s0, [[-6, 10], [6, 10], [6, 20], [-6, 20]]), { kind: 'base', name: 'top' });
  P.addFeature(part, 'sheetprojcut', { sketch: sk.id, through: 'all', flip: false, tol: 0.005 });
});
conv('conv_proj_cone', shell(CONE, 270), (r) => ({ face: kindFace(r, 'cone') }), () => true, (part) => {
  const sk = sketchOn(part, (s0) => S.addCircle(s0, [14, 10], 3), { kind: 'base', name: 'top' });
  P.addFeature(part, 'sheetprojcut', { sketch: sk.id, through: 'all', flip: true, tol: 0.005 });
});
// ---- a shape pressed across a bend (Place = On a bend, or a sketch point that falls on the bend's flat strip)
{
  const SH = await import(new URL('sheet-form.js', appDir).href);
  const fxs = JSON.parse(readFileSync(new URL('./fixtures/sheet_mesh_installers.json', import.meta.url), 'utf8')).cases;
  const plate = () => JSON.parse(JSON.stringify(fxs.find((c) => c.name === 'plate').part));
  const flangeF = (extra = {}) => ({ id: 'f3', type: 'sheetflange', name: 'EdgeFlange1', edge: { faces: ['f2.end', 'f2.side:l1'], at: [50, 0, 2] }, angle: 90, length: 20, flip: false, offsets: [0, 0], relief: 'rect', reliefWidth: 2, ...extra });
  const onb = (name, shape, form = {}, fl = {}, defs = {}) => {
    const part = plate();
    let d;
    try { d = SH.formDefaults(shape); } catch (e) { console.log(name, 'defaults throw', e.message); return; }
    part.features.push(flangeF(fl), { id: 'f5', type: 'sheetform', name: 'BendForm', sketch: null, face: null, ...d, ...SH.bendPlaceDefaults(), bend: 'f3.0', ...defs, ...form });
    let r;
    try { r = regen(part); } catch (e) { console.log(name, 'THROW', e.message); return; }
    const last = [...r.results].pop();
    console.log(name, last[1].status, last[1].message || '');
    out.push({ name, part: JSON.parse(P.toJSON(part)) });
  };
  for (const sh of ['dimple', 'louver', 'bridge', 'emboss', 'knockout', 'lance', 'flange']) {
    onb('bf_' + sh, sh);
    onb('bf_' + sh + '_in', sh, { flip: true });
    onb('bf_' + sh + '_two', sh, { count: 2, from: 5 });
  }
  onb('bf_dimple_angle', 'dimple', { angle: 30 });
  onb('bf_louver_angle', 'louver', { angle: 90 });
  onb('bf_louver_angle45', 'louver', { angle: 45 }, {}, {});
  onb('bf_lance_angle', 'lance', { angle: 60 });
  onb('bf_dimple_across', 'dimple', { across: 1 });
  onb('bf_dimple_fixed', 'dimple', { spacing: 8, count: 3, from: 6 });
  onb('bf_dimple_deep_in', 'dimple', { flip: true, depth: 6 });
  onb('bf_dimple_wide', 'dimple', { diameter: 70 });
  onb('bf_dimple_edge', 'dimple', { spacing: 8, count: 1, from: 0.5 });
  onb('bf_dimple_walls', 'dimple', { diameter: 18 });
  onb('bf_dimple_two_overlap', 'dimple', { count: 2, spacing: 4, from: 20 });
  onb('bf_dimple_angle45', 'dimple', {}, { angle: 45 });
  onb('bf_dimple_angle120', 'dimple', {}, { angle: 120 });
  onb('bf_dimple_angle20', 'dimple', {}, { angle: 20 });
  onb('bf_dimple_angle160', 'dimple', {}, { angle: 160 });
  onb('bf_dimple_tight', 'dimple', {}, { r: 0.1 });
  onb('bf_dimple_r5', 'dimple', {}, { r: 5 });
  onb('bf_dimple_nopick', 'dimple', { bend: null });
  onb('bf_dimple_gone', 'dimple', { bend: 'f3.5' });
  onb('bf_dimple_badref', 'dimple', { bend: 'f9.0' });
  onb('bf_dimple_size', 'dimple', { diameter: 0 });
  // a sketch point on the bend's flat strip (the point lies on the wall's plane over the strip), and one on the wall
  for (const [nm, at] of [['bf_pt_strip', [49.5, 0]], ['bf_pt_strip2', [50.2, 25]], ['bf_pt_two', [50.2, 15]], ['bf_pt_wall', [30, 25]]]) {
    const part = plate();
    const sk = { id: 's5', type: 'sketch', name: 's5', plane: { kind: 'fixed', n: [0, 0, 1], o: [0, 0, 0] }, sketch: { seq: 99, entities: [{ id: 's5q', type: 'point', x: at[0], y: at[1] }], constraints: [] } };
    part.features.push(flangeF(), sk, { id: 'f5', type: 'sheetform', name: 'Form1', sketch: 's5', face: null, ...SH.formDefaults('dimple') });
    let r;
    try { r = regen(part); } catch (e) { console.log(nm, 'THROW', e.message); continue; }
    const last = [...r.results].pop();
    console.log(nm, last[1].status, last[1].message || '');
    out.push({ name: nm, part: JSON.parse(P.toJSON(part)) });
  }
}
// ---- a gusset on a bend that already has a shape on it (err.bend_other) or over a wall that is not whole (err.wall)
{
  const SH = await import(new URL('sheet-form.js', appDir).href);
  const GU = await import(new URL('sheet-gusset.js', appDir).href);
  const fxs = JSON.parse(readFileSync(new URL('./fixtures/sheet_mesh_installers.json', import.meta.url), 'utf8')).cases;
  const plate = () => JSON.parse(JSON.stringify(fxs.find((c) => c.name === 'plate').part));
  const flangeF = { id: 'f3', type: 'sheetflange', name: 'EdgeFlange1', edge: { faces: ['f2.end', 'f2.side:l1'], at: [50, 0, 2] }, angle: 90, length: 20, flip: false, offsets: [0, 0], relief: 'rect', reliefWidth: 2 };
  const point = (id, at, plane = { kind: 'fixed', n: [0, 0, 1], o: [0, 0, 0] }) => ({ id, type: 'sketch', name: id, plane, sketch: { seq: 99, entities: [{ id: id + 'q', type: 'point', x: at[0], y: at[1] }], constraints: [] } });
  const square = (id, x0, y0, x1, y1) => {
    const pts = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]], ents = [];
    pts.forEach((a, i) => { const b = pts[(i + 1) % 4]; ents.push({ id: `${id}p${i}a`, type: 'point', x: a[0], y: a[1] }, { id: `${id}p${i}b`, type: 'point', x: b[0], y: b[1] }, { id: `${id}l${i}`, type: 'line', p1: `${id}p${i}a`, p2: `${id}p${i}b` }); });
    return { id, type: 'sketch', name: id, plane: { kind: 'fixed', n: [0, 0, 1], o: [0, 0, 10] }, sketch: { seq: 99, entities: ents, constraints: [] } };
  };
  const gus = (name, pre, over = {}) => {
    const part = plate();
    part.features.push(flangeF, ...pre, { id: 'f6', type: 'sheetgusset', name: 'Gusset1', ...GU.gussetDefaults(), bend: 'f3.0', ...over });
    let r;
    try { r = regen(part); } catch (e) { console.log(name, 'THROW', e.message); return; }
    const last = [...r.results].pop();
    console.log(name, last[1].status, last[1].message || '');
    out.push({ name, part: JSON.parse(P.toJSON(part)) });
  };
  const onBend = (shape, extra = {}) => ({ id: 'f5', type: 'sheetform', name: 'BendForm', sketch: null, face: null, ...SH.formDefaults(shape), ...SH.bendPlaceDefaults(), bend: 'f3.0', ...extra });
  const onWall = (shape, at) => [point('s5', at), { id: 'f5', type: 'sheetform', name: 'Form1', sketch: 's5', face: null, ...SH.formDefaults(shape) }];
  const at13 = { spacing: 10, from: 13, reach: 4 };
  gus('gus_bend_other', [onBend('dimple')], at13);
  gus('gus_bend_other_louver', [onBend('louver', { count: 2 })], at13);
  for (const [i, at] of [18.5, 18.9, 8.1, 14].entries()) gus('gus_bend_other_edge' + i, [onBend('dimple')], { spacing: 10, from: at, reach: 4 });
  gus('gus_bend_other_two', [onBend('dimple', { count: 2, from: 5 })], { count: 2, spacing: 10, from: 8, reach: 4 });
  gus('gus_bend_clear', [onBend('dimple')], { reach: 4 });
  gus('gus_bend_clear_edge', [onBend('dimple')], { spacing: 10, from: 19, reach: 4 });
  gus('gus_bend_clear_far', [onBend('dimple')], { spacing: 10, from: 60, reach: 4 });
  gus('gus_wall_form', onWall('dimple', [50, 11]));
  gus('gus_wall_form_edge', onWall('dimple', [55, 11]));
  gus('gus_wall_form_far', onWall('dimple', [20, 25]));
  gus('gus_wall_knockout', onWall('knockout', [50, 11]));
  gus('gus_wall_cut', [square('s5', 46, 1, 54, 6), { id: 'f5', type: 'sheetprojcut', name: 'Proj1', sketch: 's5', through: 'all', flip: false, tol: 0.005 }]);
  gus('gus_wall_cut_edge', [square('s5', 52, 2, 60, 6), { id: 'f5', type: 'sheetprojcut', name: 'Proj1', sketch: 's5', through: 'all', flip: false, tol: 0.005 }]);
  gus('gus_wall_cut_far', [square('s5', 10, 20, 15, 30), { id: 'f5', type: 'sheetprojcut', name: 'Proj1', sketch: 's5', through: 'all', flip: false, tol: 0.005 }]);
  gus('gus_wall_round', onWall('dimple', [50, 11]), { style: 'round' });
}
// ---- b2 parts that stand on the cut features (a flat cut, a projected cut), rebuilt as they are
{
  const cases = JSON.parse(readFileSync(new URL('./fixtures/sheet_b2_parts.json', import.meta.url), 'utf8')).cases;
  for (const c of cases) if (/^(flatcut|projcut|onbend|onbent)/.test(c.name)) {
    const part = JSON.parse(JSON.stringify(c.part));
    let r;
    try { r = regen(part); } catch (e) { console.log(c.name, 'THROW', e.message); continue; }
    const last = [...r.results].pop();
    console.log('b2_' + c.name, last[1].status, last[1].message || '');
    out.push({ name: 'b2_' + c.name, part: JSON.parse(P.toJSON(part)) });
  }
}
// ---- solids made by the mesh sheet kernel (the parts of sheet_b2_parts.json that built), each converted on its largest flat face
{
  const cases = JSON.parse(readFileSync(new URL('./fixtures/sheet_b2_parts.json', import.meta.url), 'utf8')).cases;
  for (const c of cases) {
    if (!/^(bend_line|bend_bump|jog|gusset|gusset_round|corner_miter|corner_trim|form_lance|form_louver|form_dimple|form_bridge|form_flange|roll|loft_rects|rip_line|onbend_form|onbent_form|form2)/.test(c.name)) continue;
    const part = JSON.parse(JSON.stringify(c.part));
    let r0;
    try { r0 = regen(part); } catch { continue; }
    if ([...r0.results].some(([, v]) => v.status !== 'ok')) continue;
    conv('conv_b2_' + c.name, part, (r) => { const f = r.faces.filter((x) => x.type === 'plane').sort((a, b) => b.area - a.area)[0]; return { face: { name: f.name, at: f.at } }; }, (v) => v.status === 'ok' && v.info?.sheet?.bends > 0 || /^(gusset|form_lance|roll|jog)$/.test(c.name));
  }
}
writeFileSync(outArg, JSON.stringify({ cases: out }));
console.log('wrote', out.length);
