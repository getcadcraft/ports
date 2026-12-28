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
// ---- b2 parts that stand on the cut features (a flat cut, a projected cut), rebuilt as they are
{
  const cases = JSON.parse(readFileSync(new URL('./fixtures/sheet_b2_parts.json', import.meta.url), 'utf8')).cases;
  for (const c of cases) if (/^(flatcut|projcut)/.test(c.name)) {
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
