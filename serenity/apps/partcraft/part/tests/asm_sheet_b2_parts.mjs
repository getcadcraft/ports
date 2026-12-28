// builds the extra parts (sheet_b2_parts.json): each tried in the JS kernel, status printed
import { regen, fx, imp } from './h.mjs';
import { writeFileSync } from 'node:fs';
const SH = await imp('sheet-form.js');
const GU = await imp('sheet-gusset.js');
const SMm = await imp('sheetmetal.js');
let n = 0;
const sketch = (id, plane, lines, circles = [], pointsOnly = []) => {
  const ents = [];
  lines.forEach(([a, b], i) => { ents.push({ id: `${id}p${i}a`, type: 'point', x: a[0], y: a[1] }, { id: `${id}p${i}b`, type: 'point', x: b[0], y: b[1] }, { id: `${id}l${i}`, type: 'line', p1: `${id}p${i}a`, p2: `${id}p${i}b` }); });
  circles.forEach(([c, r], i) => { ents.push({ id: `${id}c${i}p`, type: 'point', x: c[0], y: c[1] }, { id: `${id}c${i}`, type: 'circle', c: `${id}c${i}p`, r }); });
  pointsOnly.forEach((p, i) => ents.push({ id: `${id}q${i}`, type: 'point', x: p[0], y: p[1] }));
  return { id, type: 'sketch', name: id, plane, sketch: { seq: 99, entities: ents, constraints: [] } };
};
const poly = (id, plane, pts) => sketch(id, plane, pts.map((p, i) => [p, pts[(i + 1) % pts.length]]));
const FRONT = { kind: 'base', name: 'front' };
const out = [];
const tryPart = (name, part) => {
  let r;
  try { r = regen(part); } catch (e) { console.log(name, 'THROW', e.message); return; }
  const bad = [...r.results].filter(([, v]) => v.status !== 'ok').map(([k, v]) => `${k}:${v.message}`);
  console.log(name, bad.length ? 'FAIL ' + bad.join(' | ') : 'ok', r.sheetmetal?.size);
  if (!bad.length) out.push(/^(bend|jog)/.test(name) ? { name, part, loose: 'geom' } : { name, part });
};
const base = (extra = []) => { const p = fx('plate'); p.features.push(...extra); return p; };
const bent = (extra = []) => { const p = fx('bent'); p.features.push(...extra); return p; };
// ---- loft
const loftPart = (sk1, sk2, extra = {}) => ({ format: 'partcraft', version: 2, name: 'Loft', units: 'mm', resolution: 32, seq: 100, rollback: null, features: [sk1, sk2, { id: 'f9', type: 'sheetloft', name: 'Loft1', a: sk1.id, b: sk2.id, tol: 0.5, output: 'bends', reverse: false, flipB: false, t: 1, r: 1, k: 0.44, reliefWidth: 2, seam: { at: 0.5, gap: 1 }, ...extra }] });
const rect = (id, plane, x0, y0, x1, y1) => poly(id, plane, [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]);
tryPart('loft_rects', loftPart(rect('s1', FRONT, -20, -10, 20, 10), rect('s2', { kind: 'fixed', n: [0, 0, 1], o: [0, 0, 30] }, -10, -5, 10, 5)));
tryPart('loft_formed', loftPart(rect('s1', FRONT, -20, -10, 20, 10), rect('s2', { kind: 'fixed', n: [0, 0, 1], o: [0, 0, 30] }, -10, -5, 10, 5), { output: 'formed' }));
tryPart('loft_shift', loftPart(rect('s1', FRONT, -20, -10, 20, 10), rect('s2', { kind: 'fixed', n: [0, 0, 1], o: [0, 0, 30] }, -5, -5, 25, 5)));
// ---- forms on the plate
const frmPlate = (sk, f) => base([sk, { id: 'f5', type: 'sheetform', name: 'Form1', sketch: sk.id, face: null, ...f }]);
const pts2 = (id) => sketch(id, FRONT, [], [], [[30, 25], [70, 25]]);
for (const shape of ['dimple', 'louver', 'bridge', 'emboss', 'knockout', 'lance', 'flange']) {
  let d;
  try { d = SH.formDefaults(shape); } catch (e) { console.log(shape, 'defaults throw', e.message); continue; }
  tryPart('form_' + shape, frmPlate(pts2('s5'), shape === 'lance' ? { ...d, height: 3 } : d));
}
// ---- gusset on a bend of a flange
const fl = { id: 'f3', type: 'sheetflange', name: 'EdgeFlange1', edge: { faces: ['f2.end', 'f2.side:l1'], at: [50, 0, 2] }, angle: 90, length: 20, flip: false, offsets: [0, 0], relief: 'rect', reliefWidth: 2 };
tryPart('gusset', base([fl, { id: 'f4', type: 'sheetgusset', name: 'Gusset1', ...GU.gussetDefaults(), bend: 'f3.0' }]));
tryPart('onbend_form', base([fl, { id: 'f5', type: 'sheetform', name: 'BendForm', sketch: null, face: null, ...SH.formDefaults('dimple'), ...SH.bendPlaceDefaults(), bend: 'f3.0' }]));
tryPart('onbend_form_louver', base([fl, { id: 'f5', type: 'sheetform', name: 'BendForm', sketch: null, face: null, ...SH.formDefaults('louver'), ...SH.bendPlaceDefaults(), bend: 'f3.0', count: 2 }]));
tryPart('onbent_form', bent([sketch('s5', { kind: 'fixed', n: [0, 1, 0], o: [0, 0, 0] }, [], [], [[30, 25]]), { id: 'f5', type: 'sheetform', name: 'Form1', sketch: 's5', face: null, ...SH.formDefaults('dimple') }]));
// ---- jog, bend
const lineSk = (id, plane, a, b) => sketch(id, plane, [[a, b]]);
tryPart('jog', base([lineSk('s6', FRONT, [50, 0], [50, 50]), { id: 'f6', type: 'sheetjog', name: 'Jog1', sketch: 's6', offset: 10, angle: 90, r: null, flip: false, swap: false }]));
tryPart('bend_line', base([lineSk('s6', FRONT, [50, 0], [50, 50]), { id: 'f6', type: 'sheetbend', name: 'SBend1', sketch: 's6', angle: 60, r: null, flip: false, swap: false }]));
tryPart('bend_bump', base([lineSk('s6', FRONT, [50, 0], [50, 50]), { id: 'f6', type: 'sheetbend', name: 'SBend1', sketch: 's6', angle: 90, r: null, flip: false, swap: false, bump: { radius: 30, count: 4 } }]));
tryPart('bend_bump_step', base([lineSk('s6', FRONT, [50, 0], [50, 50]), { id: 'f6', type: 'sheetbend', name: 'SBend1', sketch: 's6', angle: 90, r: null, flip: false, swap: false, bump: { radius: 30, step: 5 } }]));
// ---- corner
const fl2 = { id: 'f4', type: 'sheetflange', name: 'EdgeFlange2', edge: { faces: ['f2.end', 'f2.side:l2'], at: [100, 25, 2] }, angle: 90, length: 20, flip: false, offsets: [0, 0], relief: 'rect', reliefWidth: 2 };
for (const c of ['miter', 'overlap', 'underlap', 'trim']) tryPart('corner_' + c, base([fl, fl2, { id: 'f5', type: 'sheetcorner', name: 'Corner1', flanges: ['f3', 'f4'], corner: c, gap: 0.2 }]));
// ---- rip
tryPart('rip_line', base([lineSk('s6', { kind: 'fixed', n: [0, 0, 1], o: [0, 0, 2] }, [50, 0], [50, 50]), { id: 'f6', type: 'sheetrip', name: 'Rip1', edge: null, sketch: 's6', gap: null }]));
// ---- roll with the sheet
tryPart('roll', { format: 'partcraft', version: 2, name: 'Roll', units: 'mm', resolution: 32, seq: 100, rollback: null, features: [lineSk('s1', FRONT, [10, 0], [40, 0]), { id: 'f2', type: 'sheetroll', name: 'Roll1', t: 2, r: 2, k: 0.44, sketch: 's1', axis: { kind: 'world', axis: 'y' }, edge: null, angle: 90, reverse: false, flip: false, gap: 1, radius: 20, offsets: [0, 0], relief: 'rect', reliefWidth: 2, unroll: 'middle', unrollR: 50, unrollL: 100 }] });
// ---- flatcut, projcut
tryPart('roll_unroll_r', { format: 'partcraft', version: 2, name: 'Roll', units: 'mm', resolution: 32, seq: 100, rollback: null, features: [lineSk('s1', FRONT, [10, 0], [40, 0]), { id: 'f2', type: 'sheetroll', name: 'Roll1', t: 2, r: 2, k: 0.44, sketch: 's1', axis: { kind: 'world', axis: 'y' }, edge: null, angle: 270, reverse: false, flip: false, gap: 1, radius: 8, offsets: [0, 0], relief: 'rect', reliefWidth: 2, unroll: 'radius', unrollR: 30, unrollL: 100 }] });
tryPart('flatcut', base([rect('s7', FRONT, 20, 10, 40, 30), { id: 'f6', type: 'sheetflatcut', name: 'FlatCut1', sketch: 's7', piece: 'f2:0' }]));
const UP = { kind: 'fixed', n: [0, 0, 1], o: [0, 0, 10] };
tryPart('projcut_plate', base([rect('s7', UP, 20, 10, 40, 30), { id: 'f6', type: 'sheetprojcut', name: 'Proj1', sketch: 's7', through: 'all', flip: false, tol: 0.005 }]));
tryPart('projcut_circle', base([sketch('s7', UP, [], [[[50, 25], 8]]), { id: 'f6', type: 'sheetprojcut', name: 'Proj1', sketch: 's7', through: 'all', flip: true, tol: 0.005 }]));
tryPart('projcut_flip', base([rect('s7', UP, 20, 10, 40, 30), { id: 'f6', type: 'sheetprojcut', name: 'Proj1', sketch: 's7', through: 'all', flip: true, tol: 0.005 }]));
tryPart('projcut_bent', bent([rect('s7', { kind: 'fixed', n: [0, 1, 0], o: [0, -10, 0] }, 10, 10, 30, 30), { id: 'f6', type: 'sheetprojcut', name: 'Proj1', sketch: 's7', through: 'all', flip: false, tol: 0.005 }]));
tryPart('projcut_bent2', bent([rect('s7', { kind: 'fixed', n: [0, 1, 0], o: [0, 100, 0] }, 10, 10, 30, 30), { id: 'f6', type: 'sheetprojcut', name: 'Proj1', sketch: 's7', through: 'all', flip: true, tol: 0.005 }]));
tryPart('flatcut_circle', base([sketch('s7', FRONT, [], [[[50, 25], 8]]), { id: 'f6', type: 'sheetflatcut', name: 'FlatCut1', sketch: 's7', piece: 'f2:0' }]));
tryPart('projcut', bent([rect('s7', { kind: 'fixed', n: [0, 1, 0], o: [0, -10, 0] }, 10, 10, 30, 30), { id: 'f6', type: 'sheetprojcut', name: 'Proj1', sketch: 's7', through: 'all', flip: false, tol: 0.005 }]));
// ---- gusset variants (failures kept: the refusal is what the Rust port is compared on)
const tryAny = (name, part) => { let r; try { r = regen(part); } catch (e) { console.log(name, 'THROW', e.message); return; } const bad = [...r.results].filter(([, v]) => v.status !== 'ok').map(([k, v]) => `${k}:${v.message}`); console.log(name, bad.length ? 'FAIL ' + bad.join(' | ') : 'ok'); out.push(/^(bend|jog)/.test(name) && !bad.length ? { name, part, loose: 'geom' } : { name, part }); };
const gus = (over, flange = fl) => base([flange, { id: 'f4', type: 'sheetgusset', name: 'Gusset1', ...GU.gussetDefaults(), bend: 'f3.0', ...over }]);
tryAny('gusset_round', gus({ style: 'round', width: 8, reach: 10 }));
tryAny('gusset_three', gus({ count: 3, width: 6, spacing: 12, from: 8 }));
tryAny('gusset_flip', gus({ count: 2, width: 6, spacing: 10, from: 6, flip: true }));
tryAny('gusset_even_two', gus({ count: 2, width: 6 }));
tryAny('gusset_err_no_bend', gus({ bend: null }));
tryAny('gusset_err_gone', gus({ bend: 'f3.7' }));
tryAny('gusset_err_narrow', gus({ width: 0.5 }));
tryAny('gusset_err_wide', gus({ width: 80 }));
tryAny('gusset_err_long', gus({ reach: 60 }));
tryAny('gusset_err_short', gus({ reach: 0.5 }));
tryAny('gusset_err_overlap', gus({ count: 3, width: 15, spacing: 8, from: 8 }));
tryAny('gusset_err_other', base([fl, { id: 'f4', type: 'sheetgusset', name: 'Gusset1', ...GU.gussetDefaults(), bend: 'f3.0' }, { id: 'f5', type: 'sheetgusset', name: 'Gusset2', ...GU.gussetDefaults(), bend: 'f3.0' }]));
tryAny('gusset_on_bent', bent([{ id: 'f4', type: 'sheetgusset', name: 'Gusset1', ...GU.gussetDefaults(), bend: 'f2.0' }]));
tryAny('gusset_angle45', gus({}, { ...fl, angle: 45 }));
tryAny('gusset_angle135', gus({}, { ...fl, angle: 135 }));
tryAny('gusset_short_leg', gus({ reach: 14 }, { ...fl, length: 8 }));
// ---- loft variants
const R1 = () => rect('s1', FRONT, -20, -10, 20, 10), P2 = { kind: 'fixed', n: [0, 0, 1], o: [0, 0, 30] };
const R2 = () => rect('s2', P2, -10, -5, 10, 5);
tryAny('loft_reverse', loftPart(R1(), R2(), { reverse: true }));
tryAny('loft_flipb', loftPart(R1(), R2(), { flipB: true }));
tryAny('loft_seam', loftPart(R1(), R2(), { seam: { at: 0.3, gap: 0.5 } }));
tryAny('loft_start', loftPart(R1(), R2(), { startA: 0.25, startB: 0.5 }));
tryAny('loft_thick', loftPart(R1(), R2(), { t: 3, r: 4, reliefWidth: 3 }));
tryAny('loft_formed_seam', loftPart(R1(), R2(), { output: 'formed', seam: { at: 0.6, gap: 1 } }));
tryAny('loft_tri', loftPart(poly('s1', FRONT, [[-20, -10], [20, -10], [0, 20]]), poly('s2', P2, [[-8, -5], [8, -5], [0, 10]])));
tryAny('loft_hex_rect', loftPart(poly('s1', FRONT, [[-20, 0], [-10, -17], [10, -17], [20, 0], [10, 17], [-10, 17]]), R2()));
tryAny('loft_open', loftPart(sketch('s1', FRONT, [[[-20, 0], [0, 10]], [[0, 10], [20, 0]]]), sketch('s2', P2, [[[-10, 0], [0, 5]], [[0, 5], [10, 0]]])));
tryAny('loft_open_closed', loftPart(sketch('s1', FRONT, [[[-20, 0], [0, 10]], [[0, 10], [20, 0]]]), R2()));
tryAny('loft_circle_rect', loftPart(sketch('s1', FRONT, [], [[[0, 0], 15]]), R2()));
tryAny('loft_circle_circle', loftPart(sketch('s1', FRONT, [], [[[0, 0], 15]]), sketch('s2', P2, [], [[[0, 0], 8]])));
tryAny('loft_err_empty', loftPart(sketch('s1', FRONT, []), R2()));
tryAny('loft_err_tol', loftPart(R1(), R2(), { tol: 0.01 }));
// ---- roll variants (failures kept)
const rollF = (over = {}) => ({ id: 'f2', type: 'sheetroll', name: 'Roll1', t: 2, r: 2, k: 0.44, sketch: 's1', axis: { kind: 'world', axis: 'y' }, edge: null, angle: 90, reverse: false, flip: false, gap: 1, radius: 20, offsets: [0, 0], relief: 'rect', reliefWidth: 2, unroll: 'middle', unrollR: 50, unrollL: 100, ...over });
const rollP = (sk, over = {}, pre = []) => ({ format: 'partcraft', version: 2, name: 'Roll', units: 'mm', resolution: 32, seq: 100, rollback: null, features: [...pre, sk, rollF(over)] });
const L1 = lineSk('s1', FRONT, [10, 0], [40, 0]);
tryAny('roll2_flip', rollP(L1, { flip: true }));
tryAny('roll2_reverse', rollP(L1, { reverse: true }));
tryAny('roll2_full', rollP(L1, { angle: 360, gap: 2 }));
tryAny('roll2_full_nogap', rollP(L1, { angle: 360, gap: 0 }));
tryAny('roll2_full_bigGap', rollP(L1, { angle: 360, gap: 500 }));
tryAny('roll2_length', rollP(L1, { unroll: 'length', unrollL: 80 }));
tryAny('roll2_radius', rollP(L1, { unroll: 'radius', unrollR: 60, angle: 200 }));
tryAny('roll2_cone', rollP(lineSk('s1', FRONT, [10, 0], [30, 25]), { angle: 120 }));
tryAny('roll2_cone_rev', rollP(lineSk('s1', FRONT, [10, 0], [30, 25]), { angle: 120, reverse: true, flip: true }));
tryAny('roll2_axis_x', rollP(lineSk('s1', FRONT, [0, 10], [0, 40]), { axis: { kind: 'world', axis: 'x' }, angle: 150 }));
tryAny('roll2_axis_tilt', rollP(lineSk('s1', FRONT, [10, 0], [40, 0]), { axis: { kind: 'world', axis: 'z' } }));
tryAny('roll2_axis_none', rollP(L1, { axis: null }));
tryAny('roll2_thick', rollP(L1, { t: 5, r: 3, angle: 180 }));
tryAny('roll2_pick', rollP(L1, { sketch: null }));
const Z2 = sketch('s1', FRONT, [[[10, 0], [30, 0]], [[30, 0], [40, 15]], [[40, 15], [40, 30]]]);
tryAny('roll2_chain', rollP(Z2, { angle: 100 }));
tryAny('roll2_chain_full', rollP(Z2, { angle: 360, gap: 2 }));
const ARC = { id: 's1', type: 'sketch', name: 's1', plane: FRONT, sketch: { seq: 99, entities: [
  { id: 'a0', type: 'point', x: 10, y: 0 }, { id: 'a1', type: 'point', x: 30, y: 0 }, { id: 'l0', type: 'line', p1: 'a0', p2: 'a1' },
  { id: 'c0', type: 'point', x: 30, y: 10 }, { id: 'a2', type: 'point', x: 40, y: 10 }, { id: 'r0', type: 'arc', c: 'c0', s: 'a1', e: 'a2' }], constraints: [] } };
tryAny('roll2_arc', rollP(ARC, { angle: 90 }));
const CL = { id: 's1', type: 'sketch', name: 's1', plane: FRONT, sketch: { seq: 99, entities: [
  { id: 'a0', type: 'point', x: 10, y: 0 }, { id: 'a1', type: 'point', x: 40, y: 0 }, { id: 'l0', type: 'line', p1: 'a0', p2: 'a1' },
  { id: 'b0', type: 'point', x: 0, y: -5 }, { id: 'b1', type: 'point', x: 0, y: 50 }, { id: 'l1', type: 'line', p1: 'b0', p2: 'b1', construction: true }], constraints: [] } };
tryAny('roll2_centre_line', rollP(CL, { axis: null, angle: 270 }));
// joined to an edge of the plate
const rollJ = (over = {}, pre = []) => base([...pre, { id: 'f5', type: 'sheetroll', name: 'Roll1', sketch: null, axis: null, edge: { faces: ['f2.end', 'f2.side:l1'], at: [50, 0, 2] }, angle: 90, reverse: false, flip: false, gap: 1, radius: 10, offsets: [0, 0], relief: 'rect', reliefWidth: 2, unroll: 'middle', unrollR: 50, unrollL: 100, ...over }]);
tryAny('roll2_join', rollJ());
tryAny('roll2_join_flip', rollJ({ flip: true }));
tryAny('roll2_join_180', rollJ({ angle: 180, radius: 6 }));
tryAny('roll2_join_full', rollJ({ angle: 360, gap: 2, radius: 6 }));
tryAny('roll2_join_offsets', rollJ({ offsets: [5, 8] }));
tryAny('roll2_join_offsets_norelief', rollJ({ offsets: [5, 8], relief: 'none' }));
tryAny('roll2_join_offsets_big', rollJ({ offsets: [30, 30] }));
tryAny('roll2_join_radius0', rollJ({ radius: 0 }));
tryAny('roll2_join_length', rollJ({ unroll: 'length', unrollL: 30 }));
tryAny('roll2_join_nopick', rollJ({ edge: null }));
tryAny('roll2_join_round', rollJ({ edge: { faces: ['f2.end', 'f2.start'], at: [50, 0, 2] } }));
// ---- form variants on the flat wall (failures kept)
const SP = await imp('sheet-punch.js');
const frmAny = (name, sk, f, pre = [], plate = base) => tryAny(name, plate([...pre, sk, { id: 'f5', type: 'sheetform', name: 'Form1', sketch: sk.id, face: null, ...f }]));
const dflt = (s, o = {}) => ({ ...SH.formDefaults(s), ...o });
frmAny('form2_dimple_many', sketch('s5', FRONT, [], [], [[20, 12], [50, 25], [80, 38]]), dflt('dimple'));
frmAny('form2_dimple_flip', sketch('s5', FRONT, [], [], [[30, 25]]), dflt('dimple', { flip: true }));
frmAny('form2_louver_turn', sketch('s5', FRONT, [], [], [[30, 25], [70, 25]]), dflt('louver', { angle: 35 }));
frmAny('form2_bridge_turn', sketch('s5', FRONT, [], [], [[50, 25]]), dflt('bridge', { angle: 90 }));
frmAny('form2_lance_turn', sketch('s5', FRONT, [], [], [[50, 25]]), dflt('lance', { angle: -20, height: 3 }));
frmAny('form2_flange_flip', sketch('s5', FRONT, [], [], [[40, 25]]), dflt('flange', { flip: true }));
frmAny('form2_knock_flip', sketch('s5', FRONT, [], [], [[40, 25]]), dflt('knockout', { flip: true }));
frmAny('form2_emboss', sketch('s5', FRONT, [], [], [[40, 25], [60, 25]]), dflt('emboss', { depth: 0.8 }));
frmAny('form2_near_edge', sketch('s5', FRONT, [], [], [[2, 25]]), dflt('dimple'));
frmAny('form2_off_wall', sketch('s5', FRONT, [], [], [[150, 25]]), dflt('dimple'));
frmAny('form2_other', sketch('s5', FRONT, [], [], [[50, 25], [53, 25]]), dflt('dimple'));
frmAny('form2_no_points', sketch('s5', FRONT, [[[10, 10], [20, 20]]]), dflt('dimple'));
frmAny('form2_big', sketch('s5', FRONT, [], [], [[50, 25]]), dflt('dimple', { diameter: 300 }));
frmAny('form2_hole', sketch('s5', FRONT, [], [], [[50, 25]]), dflt('dimple'), [], (x) => { const p = fx('plate_hole'); p.features.push(...x); return p; });
frmAny('form2_back_side', sketch('s5', { kind: 'fixed', n: [0, 0, 1], o: [0, 0, 2] }, [], [], [[50, 25]]), dflt('dimple'));
frmAny('form2_near_bend', sketch('s5', FRONT, [], [], [[98, 25]]), dflt('dimple'), [fl2]);
frmAny('form2_on_leg', sketch('s5', { kind: 'fixed', n: [1, 0, 0], o: [100, 0, 0] }, [], [], [[25, 10]]), dflt('dimple'), [fl2]);
frmAny('onbend_form2_strip', sketch('s5', FRONT, [], [], [[101, 25]]), dflt('dimple'), [fl2]);
// a shape of your own: the loop is stored with the feature, or taken from another sketch
const ownLoop = [[-6, -3], [6, -3], [6, 3], [0, 6], [-6, 3]];
frmAny('form2_own_loops', sketch('s5', FRONT, [], [], [[40, 25]]), { ...SH.formDefaults('own'), loops: [ownLoop], depth: 1.2 });
frmAny('form2_own_back', sketch('s5', { kind: 'fixed', n: [0, 0, 1], o: [0, 0, 2] }, [], [], [[40, 25]]), { ...SH.formDefaults('own'), loops: [ownLoop], depth: 1.2, flip: true });
frmAny('form2_own_sketch', sketch('s5', FRONT, [], [], [[40, 25]]), { ...SH.formDefaults('own'), outline: 's8', depth: 1.2 }, [poly('s8', FRONT, [[-5, -4], [5, -4], [5, 4], [-5, 4]])]);
frmAny('form2_own_none', sketch('s5', FRONT, [], [], [[40, 25]]), { ...SH.formDefaults('own'), outline: 's8', depth: 1.2 }, [sketch('s8', FRONT, [])]);
// a form from a body: the punch is captured from a block of the part, which is then left out of the sheet
{
  const blockSk = poly('s9', FRONT, [[150, 0], [162, 0], [162, 6], [150, 6]]);
  const block = { id: 'f9', type: 'extrude', name: 'Block', sketch: 's9', op: 'add', end: 'blind', depth: 3, two: false, reverse: false };
  const probe = base([blockSk, block]);
  const rp = regen(probe);
  const gm = rp.mesh;
  console.log('probe', [...rp.results].map(([k, v]) => k + ':' + v.status).join(' '), rp.stats && JSON.stringify(rp.stats.bbox));
  {
    const { M } = await import('./h.mjs');
    const cubeM = M.Manifold.cube([12, 6, 3], false).translate([150, 0, 0]);
    const meshOf = (m) => { const g = m.getMesh(), np = g.numProp, pos = [], nv = g.vertProperties.length / np; for (let i = 0; i < nv; i++) pos.push(g.vertProperties[i * np], g.vertProperties[i * np + 1], g.vertProperties[i * np + 2]);
  const idx = Array.from(g.triVerts); const triFace = []; const keyOf = new Map();
  for (let t = 0; t < idx.length / 3; t++) { const p = [0, 1, 2].map((k) => [pos[idx[t * 3 + k] * 3], pos[idx[t * 3 + k] * 3 + 1], pos[idx[t * 3 + k] * 3 + 2]]); const u = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]], v = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]]; const n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]; const l = Math.hypot(...n) || 1; const k = n.map((x) => Math.round(x / l * 1e3)).join(',') + '|' + Math.round((p[0][0] * n[0] + p[0][1] * n[1] + p[0][2] * n[2]) / l * 1e3); if (!keyOf.has(k)) keyOf.set(k, keyOf.size); triFace.push(keyOf.get(k)); }
  return { positions: pos.map((x) => x), indices: idx, triFace }; };
    const cap = SP.capturePunch(meshOf(cubeM), 0);
    console.log('capture', cap.error || ('ok tris ' + cap.punch.i.length / 3), cap.punch && JSON.stringify(cap.punch.from), SP.punchProblem(cap.punch, 2));
    if (cap.punch) {
      const f = { ...SH.formDefaults('body'), punch: cap.punch, form: 'Block' };
      frmAny('form2_body', sketch('s5', FRONT, [], [], [[40, 25]]), f, [blockSk, block]);
      frmAny('form2_body_flip', sketch('s5', FRONT, [], [], [[40, 25], [70, 25]]), { ...f, flip: true, angle: 90 }, [blockSk, block]);
      frmAny('form2_body_back', sketch('s5', { kind: 'fixed', n: [0, 0, 1], o: [0, 0, 2] }, [], [], [[40, 25]]), f, [blockSk, block]);
      frmAny('form2_body_small', sketch('s5', FRONT, [], [], [[40, 25]]), { ...f, punch: { ...f.punch, v: f.punch.v.map((x) => x * 0.2) } }, [blockSk, block]);
    }
  }
}
// ---- corner variants and refusals (failures kept)
const cornerP = (extra, over = {}, flanges = ['f3', 'f4']) => base([fl, fl2, ...extra, { id: 'f5', type: 'sheetcorner', name: 'Corner1', flanges, corner: 'miter', gap: 0.2, ...over }]);
for (const c of ['miter', 'overlap', 'underlap', 'trim']) for (const g of [0, 1.5]) tryAny('corner2_' + c + g, cornerP([], { corner: c, gap: g }));
tryAny('corner2_big_gap', cornerP([], { corner: 'miter', gap: 9 }));
tryAny('corner2_trim_short', cornerP([], { corner: 'trim', gap: 40 }));
tryAny('corner2_one', cornerP([], {}, ['f3']));
tryAny('corner2_same', cornerP([], {}, ['f3', 'f3']));
tryAny('corner2_swap', cornerP([], { corner: 'overlap' }, ['f4', 'f3']));
tryAny('corner2_gone', cornerP([], {}, ['f3', 'f9']));
const fl60 = { ...fl, angle: 60 };
tryAny('corner2_angle', base([fl60, fl2, { id: 'f5', type: 'sheetcorner', name: 'Corner1', flanges: ['f3', 'f4'], corner: 'miter', gap: 0.2 }]));
tryAny('corner2_angle_trim', base([fl60, fl2, { id: 'f5', type: 'sheetcorner', name: 'Corner1', flanges: ['f3', 'f4'], corner: 'trim', gap: 0.5 }]));
const fl3 = { id: 'f4', type: 'sheetflange', name: 'EdgeFlange2', edge: { faces: ['f2.end', 'f2.side:l3'], at: [50, 50, 2] }, angle: 90, length: 20, flip: false, offsets: [0, 0], relief: 'rect', reliefWidth: 2 };
tryAny('corner2_apart', base([fl, fl3, { id: 'f5', type: 'sheetcorner', name: 'Corner1', flanges: ['f3', 'f4'], corner: 'miter', gap: 0.2 }]));
const fl4 = { id: 'f4', type: 'sheetflange', name: 'EdgeFlange2', edge: { faces: ['f2.end', 'f2.side:l2'], at: [100, 25, 2] }, angle: 90, length: 12, flip: true, offsets: [0, 0], relief: 'rect', reliefWidth: 2 };
tryAny('corner2_flip', base([fl, fl4, { id: 'f5', type: 'sheetcorner', name: 'Corner1', flanges: ['f3', 'f4'], corner: 'miter', gap: 0.2 }]));
// ---- rip: along a line across one wall, and at the corner of a thin solid
const TOP = { kind: 'base', name: 'top' };
const ripLine = (s, over = {}, plate = base, pre = []) => plate([...pre, s, { id: 'f6', type: 'sheetrip', name: 'Rip1', edge: null, sketch: s.id, gap: null, ...over }]);
const across = lineSk('s6', FRONT, [50, 0], [50, 50]);
const LEGP = { kind: 'fixed', n: [0, 1, 0], o: [0, -4, 0] };
const LEGB = { kind: 'fixed', n: [0, 1, 0], o: [0, -2, 0] };
tryAny('rip_leg', ripLine(lineSk('s6', LEGP, [50, -5], [50, -22]), {}, base, [fl]));
tryAny('rip_leg_gap', ripLine(lineSk('s6', LEGP, [50, -5], [50, -22]), { gap: 1.5 }, base, [fl]));
tryAny('rip_leg_under', ripLine(lineSk('s6', LEGP, [50, -5], [50, -22]), { gap: 0.001 }, base, [fl]));
tryAny('rip_leg_slant', ripLine(lineSk('s6', LEGP, [20, -5], [60, -22]), { gap: 1 }, base, [fl]));
tryAny('rip_leg_faceb', ripLine(lineSk('s6', LEGB, [50, -5], [50, -22]), { gap: 1 }, base, [fl]));
tryAny('rip_leg_two', base([fl, lineSk('s6', LEGP, [30, -5], [30, -22]), { id: 'f6', type: 'sheetrip', name: 'Rip1', edge: null, sketch: 's6', gap: 1 }, lineSk('s7', LEGP, [70, -5], [70, -22]), { id: 'f7', type: 'sheetrip', name: 'Rip2', edge: null, sketch: 's7', gap: 1 }]));
tryAny('rip_leg_err_across', ripLine(lineSk('s6', LEGP, [0, -5], [0, -22]), {}, base, [fl]));
tryAny('rip_line', ripLine(across));
tryAny('rip_err_line_one', ripLine(sketch('s6', FRONT, [[[50, 0], [50, 50]], [[30, 0], [30, 50]]])));
tryAny('rip_err_off', ripLine(lineSk('s6', { kind: 'fixed', n: [0, 0, 1], o: [0, 0, 20] }, [50, 0], [50, 50])));
tryAny('rip_err_across', ripLine(lineSk('s6', FRONT, [0, 0], [0, 50])));
tryAny('rip_err_pick', base([{ id: 'f6', type: 'sheetrip', name: 'Rip1', edge: null, sketch: null, gap: null }]));
tryAny('rip_err_on_sheet', base([{ id: 'f6', type: 'sheetrip', name: 'Rip1', edge: { faces: ['f2.end', 'f2.side:l1'], at: [100, 25, 1] }, sketch: null, gap: null }]));
const Tube = (rip, th = 2) => {
  const ents = [], loops = [[[0, 0], [30, 0], [30, 20], [0, 20]], [[th, th], [30 - th, th], [30 - th, 20 - th], [th, 20 - th]]];
  loops.forEach((pts, li) => { pts.forEach((p, i) => ents.push({ id: `p${li}${i}`, type: 'point', x: p[0], y: p[1] })); pts.forEach((p, i) => ents.push({ id: `l${li}${i}`, type: 'line', p1: `p${li}${i}`, p2: `p${li}${(i + 1) % 4}` })); });
  return { format: 'partcraft', version: 2, name: 'T', units: 'mm', resolution: 32, seq: 100, rollback: null, features: [
    { id: 'f1', type: 'sketch', name: 'Sketch1', plane: FRONT, sketch: { seq: 99, entities: ents, constraints: [] } },
    { id: 'f2', type: 'extrude', name: 'E', sketch: 'f1', op: 'add', end: 'blind', depth: 30, reverse: false },
    { id: 'f3', type: 'sheetrip', name: 'Rip1', sketch: null, gap: null, ...rip }] };
};
tryAny('rip_corner_outer', Tube({ edge: { faces: ['f2.side:l00', 'f2.side:l03'], at: [0, 0, 15] } }));
tryAny('rip_corner_outer_gap', Tube({ edge: { faces: ['f2.side:l02', 'f2.side:l03'], at: [0, 20, 15] }, gap: 1.2 }));
tryAny('rip_corner_inner', Tube({ edge: { faces: ['f2.side:l10', 'f2.side:l13'], at: [2, 2, 15] }, gap: 0.8 }));
tryAny('rip_corner_inner_far', Tube({ edge: { faces: ['f2.side:l11', 'f2.side:l12'], at: [28, 18, 15] } }));
tryAny('rip_corner_under', Tube({ edge: { faces: ['f2.side:l00', 'f2.side:l01'], at: [30, 0, 15] }, gap: 0.001 }));
tryAny('rip_corner_thick', Tube({ edge: { faces: ['f2.side:l01', 'f2.side:l02'], at: [30, 20, 15] }, gap: 2 }, 3));
tryAny('rip_corner_not', Tube({ edge: { faces: ['f2.end', 'f2.side:l00'], at: [15, 0, 30] } }));
tryAny('rip_corner_not_straight', Tube({ edge: { faces: ['f2.end', 'f2.side:l9'], at: [1, 1, 1] } }));
tryAny('rip_corner_pick', Tube({ edge: null }));
// ---- bend and jog variants
const bendF = (sk, over = {}, plate = base, pre = []) => plate([...pre, sk, { id: 'f6', type: 'sheetbend', name: 'SBend1', sketch: sk.id, angle: 60, r: null, flip: false, swap: false, ...over }]);
const jogF = (sk, over = {}, plate = base, pre = []) => plate([...pre, sk, { id: 'f6', type: 'sheetjog', name: 'Jog1', sketch: sk.id, offset: 10, angle: 90, r: null, flip: false, swap: false, ...over }]);
const mid = lineSk('s6', FRONT, [50, 0], [50, 50]);
tryAny('bend_swap', bendF(mid, { swap: true }));
tryAny('bend_flip', bendF(mid, { flip: true }));
tryAny('bend_flip_swap', bendF(mid, { flip: true, swap: true }));
tryAny('bend_r5', bendF(mid, { r: 5, angle: 120 }));
tryAny('bend_r0', bendF(mid, { r: 0, angle: 30 }));
tryAny('bend_165', bendF(mid, { angle: 165 }));
tryAny('bend_slant', bendF(lineSk('s6', FRONT, [20, 0], [80, 50]), { angle: 45 }));
tryAny('bend_edge_short', bendF(lineSk('s6', FRONT, [10, 0], [10, 50]), { angle: 90 }));
tryAny('bend_err_hole', bendF(lineSk('s6', FRONT, [50, 0], [50, 50]), {}, (x) => { const p = fx('plate_hole'); p.features.push(...x); return p; }));
tryAny('bend_err_line_one', bendF(sketch('s6', FRONT, [[[50, 0], [50, 50]], [[30, 0], [30, 50]]])));
tryAny('bend_err_off', bendF(lineSk('s6', { kind: 'fixed', n: [0, 0, 1], o: [0, 0, 20] }, [50, 0], [50, 50])));
tryAny('bend_err_edge', bendF(lineSk('s6', FRONT, [0, 0], [0, 50])));
tryAny('bend_two', base([mid, { id: 'f6', type: 'sheetbend', name: 'SBend1', sketch: 's6', angle: 60, r: null, flip: false, swap: false }, lineSk('s7', FRONT, [20, 0], [20, 50]), { id: 'f7', type: 'sheetbend', name: 'SBend2', sketch: 's7', angle: 45, r: 3, flip: true, swap: false }]));
tryAny('bend_leg', bendF(lineSk('s6', LEGP, [50, -12], [50, -22]).plane ? lineSk('s6', LEGP, [30, -5], [30, -22]) : mid, { angle: 90 }, base, [fl]));
tryAny('bend_bump_step', bendF(mid, { angle: 90, bump: { radius: 20, step: 3 } }));
tryAny('bend_bump_count3', bendF(mid, { angle: 90, bump: { radius: 15, count: 3 } }));
tryAny('bend_bump_count8_swap', bendF(mid, { angle: 120, swap: true, bump: { radius: 30, count: 8 } }));
tryAny('bend_bump_err_few', bendF(mid, { angle: 90, bump: { radius: 2, count: 2 } }));
tryAny('bend_bump_err_step', bendF(mid, { angle: 90, bump: { radius: 50, step: 0.1 } }));
tryAny('bend_bump_err_none', bendF(mid, { angle: 90, bump: { radius: 0.6, count: 60 } }));
tryAny('jog_swap', jogF(mid, { swap: true }));
tryAny('jog_flip', jogF(mid, { flip: true, offset: 15 }));
tryAny('jog_r', jogF(mid, { r: 4, offset: 20, angle: 60 }));
tryAny('jog_45', jogF(mid, { offset: 8, angle: 45 }));
tryAny('jog_err_small', jogF(mid, { offset: 1, angle: 90 }));
tryAny('jog_err_edge', jogF(lineSk('s6', FRONT, [0, 0], [0, 50])));
tryAny('jog_leg', jogF(lineSk('s6', LEGP, [30, -5], [30, -22]), {}, base, [fl]));
const UPL = poly('s2', FRONT, [[0, 0], [100, 0], [100, 50], [70, 50], [70, 20], [30, 20], [30, 50], [0, 50]]);
const uPlate = (extra) => { const p = fx('plate'); p.features[0] = UPL; p.features[0].id = 'f1'; p.features[1].sketch = 'f1'; p.features.push(...extra); return p; };
tryAny('bend_u_prongs', uPlate([lineSk('s6', FRONT, [0, 35], [100, 35]), { id: 'f6', type: 'sheetbend', name: 'SBend1', sketch: 's6', angle: 60, r: null, flip: false, swap: false }]));
tryAny('jog_u_prongs', uPlate([lineSk('s6', FRONT, [0, 35], [100, 35]), { id: 'f6', type: 'sheetjog', name: 'Jog1', sketch: 's6', offset: 10, angle: 90, r: null, flip: false, swap: false }]));
writeFileSync(new URL('./parts-out.json', import.meta.url), JSON.stringify({ cases: out }));
