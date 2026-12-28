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
  if (!bad.length) out.push({ name, part });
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
tryPart('form_on_bend', base([fl, { id: 'f5', type: 'sheetform', name: 'BendForm', sketch: null, face: null, ...SH.formDefaults('dimple'), ...SH.bendPlaceDefaults(), bend: 'f3.0' }]));
tryPart('form_louver_bend', base([fl, { id: 'f5', type: 'sheetform', name: 'BendForm', sketch: null, face: null, ...SH.formDefaults('louver'), ...SH.bendPlaceDefaults(), bend: 'f3.0', count: 2 }]));
tryPart('form_on_bent', bent([sketch('s5', { kind: 'fixed', n: [0, 1, 0], o: [0, 0, 0] }, [], [], [[30, 25]]), { id: 'f5', type: 'sheetform', name: 'Form1', sketch: 's5', face: null, ...SH.formDefaults('dimple') }]));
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
const tryAny = (name, part) => { let r; try { r = regen(part); } catch (e) { console.log(name, 'THROW', e.message); return; } const bad = [...r.results].filter(([, v]) => v.status !== 'ok').map(([k, v]) => `${k}:${v.message}`); console.log(name, bad.length ? 'FAIL ' + bad.join(' | ') : 'ok'); out.push({ name, part }); };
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
writeFileSync(new URL('./parts-out.json', import.meta.url), JSON.stringify({ cases: out }));
