// The Node oracle for pattern-extent.js (0.17.0): the flags and counts of linear and circular patterns, rings, layers, angle steps,
// the copies' offsets and matrices, the extents along a direction, and the file-field readers (words are replaced by `key|name=value;..`).
//   node pe_oracle.mjs <partcraft-0.17.0>/app > tests/data/pattern_extent_oracle.json
import { readFileSync } from 'node:fs';
const appDir = new URL((process.argv[2] || '.').replace(/\/?$/, '/'), 'file://' + process.cwd() + '/');
const I18N = await import(new URL('i18n.js', appDir).href);
const TEMPLATES = {
  'pattern.err.ring_spacing': [], 'pattern.err.ring_many': ['n', 'max'], 'pattern.err.layer_spacing': [], 'pattern.err.layer_many': ['n', 'max'],
  'pattern.angle_step.err.turn': [], 'pattern.angle_step.err.tight': [], 'pattern.err.count': [], 'pattern.err.length': [], 'pattern.err.pick_face': [],
  'pattern.err.parallel': [], 'pattern.err.pick_point': [], 'pattern.err.behind': [], 'pattern.err.gap': ['d', 'gap'], 'pattern.err.second': ['text'],
  'pattern.step.err.extent': [], 'pattern.err.layer_parallel': [], 'pattern.step.err.far': ['n'], 'pattern.gapform.err.size': [], 'pattern.gapform.err.length': ['len', 'size'],
  'pattern.err.file': ['name'], 'pattern.err.file_layers': ['name'], 'pattern.err.file_layer_spacing': ['name'], 'pattern.err.file_rings': ['name'], 'pattern.err.file_ring_spacing': ['name'],
};
export const strings = Object.fromEntries(Object.entries(TEMPLATES).map(([k, v]) => [k, k + '|' + v.map((x) => `${x}={${x}}`).join(';')]));
I18N.init({ locale: 'en', strings });
const PE = await import(new URL('pattern-extent.js', appDir).href);

const L = (o = {}) => ({ id: 'L1', type: 'lpattern', count: 4, spacing: 10, dir: 'x', ...o });
const C = (o = {}) => ({ id: 'C1', type: 'cpattern', count: 6, angle: 360, ...o });
const feats = {
  plain: L(), neg: L({ spacing: -7.5 }), two: L({ count: 3, count2: 3, spacing2: 12 }), count2_one: L({ count2: 1 }), both: L({ both: true }), both_back: L({ both: true, countBack: 2 }),
  both_back_bad: L({ both: true, countBack: -1 }), both_two: L({ count: 3, count2: 2, both: true, both2: true, countBack2: 1, spacing2: 5 }), both_cap: L({ both: true, countBack: 5000 }),
  len: L({ extent: 'length', length: 90 }), face: L({ extent: 'face', upto: { o: [50, 0, 0], n: [1, 0, 0] } }), point: L({ extent: 'point', vertex: { p: [60, 5, 0] }, gap: 3 }),
  bad_extent: L({ extent: 'nope' }), gapform: L({ spacingIs: 'gap', spacing: 2 }), gapform2: L({ spacingIs: 'gap', spacing: 2, count: 3, count2: 2, spacing2: 1.5, sizeStep: 10, sizeStep2: -20 }),
  gaplen: L({ spacingIs: 'gap', extent: 'length', length: 60, count: 3 }), gaplen_tight: L({ spacingIs: 'gap', extent: 'length', length: 2, count: 3 }),
  stepped: L({ spacingStep: 20 }), stepped2: L({ count2: 3, spacing2: 6, spacingStep: -10, spacingStep2: 30 }), step_far: L({ count: 60, spacing: 1000, spacingStep: 50 }),
  step_ext: L({ spacingStep: 10, extent: 'length', length: 50 }),
  layers: L({ layers: 3, layerSpacing: 8 }), layers_neg: L({ layers: 2, layerSpacing: -5, reverse: true }), layers_two: L({ count: 2, count2: 2, spacing2: 9, layers: 2, layerSpacing: 4 }),
  layers_dir: L({ layers: 2, layerSpacing: 4, layerDir: { kind: 'axis', axis: 'y' } }), layers_dir_two: L({ count2: 2, spacing2: 9, layers: 2, layerSpacing: 4, layerDir: { a: 1 }, layerDirOwn: true }),
  layers_nospace: L({ layers: 3 }), layers_many: L({ count: 50, count2: 30, layers: 3, layerSpacing: 1 }), layers_gap: L({ layers: 2, layerSpacing: 3, spacingIs: 'gap', count: 3 }),
  c_plain: C(), c_part: C({ angle: 90, count: 4 }), c_rev: C({ reverse: true, angle: 120, count: 5 }), c_rings: C({ rings: 3, ringSpacing: 10 }), c_rings_more: C({ rings: 3, ringSpacing: 10, ringCount: 'more' }),
  c_rings_nospace: C({ rings: 3 }), c_rings_many: C({ rings: 20, ringSpacing: 5, ringCount: 'more', count: 40 }), c_layers: C({ layers: 3, layerSpacing: 5 }), c_step: C({ angleStep: 10 }), c_step_part: C({ angle: 90, count: 4, angleStep: 20 }),
  c_step_turn: C({ angle: 300, count: 5, angleStep: 60 }), c_step_tight: C({ angleStep: -99.9999999 , count: 40 }), c_one: C({ count: 1, angleStep: 5 }), c_all: C({ rings: 2, ringSpacing: 8, ringCount: 'more', layers: 2, layerSpacing: 3, angleStep: 5, angle: 180, count: 5 }),
};
const part = (f) => ({ features: [f] });
const cases = [];
const keyOf = (f) => Object.keys(feats).find((k) => feats[k] === f);

for (const [name, f] of Object.entries(feats)) {
  PE.ringKnown.clear();
  const k = Math.min(14, Number.isFinite(PE.places(f)) ? Math.max(0, PE.places(f)) : 0);
  const out = {
    extent: [PE.extentOf(f, ''), PE.extentOf(f, '2')], back: [PE.backOf(f, ''), PE.backOf(f, '2')], rings: PE.ringsOf(f), ringMore: PE.ringMore(f), layers: PE.layersOf(f),
    layerDir: PE.layerDirOf(f), basePlaces: PE.basePlaces(f), places: PE.places(f), angleStep: PE.angleStepOf(f), stepDir: [PE.stepOfDir(f, ''), PE.stepOfDir(f, '2')], gap: PE.isGapSpacing(f),
    usesExtent: PE.usesExtent(f), part: [PE.usesPatternExtent(part(f)), PE.usesPatternRings(part(f)), PE.usesPatternLayers(part(f)), PE.usesOwnLayerDir(part(f)), PE.usesSpacingGap(part(f))],
    cells: Array.from({ length: k }, (_, i) => (f.type === 'lpattern' ? PE.cellOf(f, i) : null)), layerCells: Array.from({ length: k }, (_, i) => PE.layerCell(f, i)),
  };
  cases.push({ op: 'flags', name, f, out });
}
for (const s of [[0, 1], [1, 0], [0, 0.3], [0.2, 0.2], [0.5, 0.5], [0.7, -0.7], [-1, 0], [0, -1], [0, 0], [0.57735, 0.57735]]) cases.push({ op: 'squareAxis', d: [s[0], s[1], 0.1], out: PE.squareAxis([s[0], s[1], 0.1]) });
for (const [i, p] of [[0, 0], [3, 0], [-3, 0], [3, 10], [-3, 10], [5, -20], [0, 15], [2.5, 7], [4, 100], [7, -50]]) cases.push({ op: 'stepped', i, p, out: PE.stepped(i, p) });
cases.push({ op: 'boxCenter', boxes: [{ min: [0, 1, 2], max: [4, 5, 6] }, { min: [-3, 0, 0], max: [1, 9, 3] }], out: PE.boxCenter([{ min: [0, 1, 2], max: [4, 5, 6] }, { min: [-3, 0, 0], max: [1, 9, 3] }]) });
for (const name of ['c_plain', 'c_part', 'c_step', 'c_step_part', 'c_step_turn', 'c_step_tight', 'c_one', 'c_all', 'c_rev']) {
  for (const c of [1, 2, 3, 5, 12]) { const f = feats[name]; const o = PE.ringAngles(f, c); cases.push({ op: 'ringAngles', name, f, c, out: o.error ? { error: o.error } : o }); }
}
for (const name of ['c_rings', 'c_rings_more', 'c_rings_nospace', 'c_rings_many', 'c_all', 'c_part']) {
  for (const geom of [{ r0: 0, size: 5 }, { r0: 20, size: 5 }, { r0: 3, size: 100 }, { r0: 1e-9, size: 0 }]) { const f = feats[name]; cases.push({ op: 'ringPlan', name, f, geom, out: PE.ringPlan(f, geom) }); }
}
const boxAt = (x, y, z, s = 2) => [{ min: [x - s, y - s, z - s], max: [x + s, y + s, z + s] }];
for (const name of ['c_plain', 'c_part', 'c_rev', 'c_rings', 'c_rings_more', 'c_rings_nospace', 'c_rings_many', 'c_layers', 'c_step', 'c_step_turn', 'c_step_tight', 'c_all', 'c_one']) {
  for (const [o, d, box] of [[[0, 0, 0], [0, 0, 1], boxAt(15, 0, 2)], [[0, 0, 0], [0, 1, 0], boxAt(0, 4, 0)], [[1, 2, 3], [1, 1, 0], boxAt(9, 2, 3, 1)], [[0, 0, 0], [0, 0, 1], null]]) {
    PE.ringKnown.clear();
    const f = feats[name];
    const r = PE.ringCopies(f, o, d, box ? () => box : undefined);
    const out = r.error ? { error: r.error } : { total: r.total, step: r.step, rings: r.rings ?? null, onAxis: r.onAxis ?? null, ringOf: r.rings ? Array.from({ length: r.rings.reduce((a, b) => a + b, 0) }, (_, j) => r.ringOf(j)) : null,
      at: Array.from({ length: Math.min(r.total, 40) }, (_, k) => r.at(k)), last: r.total > 40 ? r.at(r.total - 1) : null };
    const known = PE.ringKnown.get(f.id);
    cases.push({ op: 'ringCopies', name, f, o, d, box, out, known: known ? { counts: known.counts, onAxis: known.onAxis } : null, placesAfter: PE.places(f) });
  }
}
// extentAlong / sizeAlong
const sq = [0, 0, 0, 10, 0, 0, 10, 4, 0, 0, 4, 0, 0, 0, 3, 10, 4, 3];
for (const [name, h] of Object.entries({
  pts: { points: () => [sq] }, ptsBox: { points: () => [sq], boxes: () => [{ min: [0, 0, 0], max: [10, 4, 3] }] }, ptsBoxFar: { points: () => [sq], boxes: () => [{ min: [0, 0, 0], max: [10.5, 4, 3] }] },
  twoPts: { points: () => [sq, [20, 1, 1, 22, 2, 2]], boxes: () => [{ min: [0, 0, 0], max: [10, 4, 3] }, { min: [20, 1, 1], max: [22, 2, 2] }] }, none: { points: () => [[]] }, ragged: { points: () => [[1, 2, 3, 4, 5]] },
})) for (const dir of [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, 0, -1], [1, 1, 0], [0, 0, 2]]) cases.push({ op: 'extentAlong', name, h: { points: h.points(), boxes: h.boxes ? h.boxes() : null }, dir, out: PE.extentAlong(h, dir), size: PE.sizeAlong(h, dir) });
// the file readers
const plane = (raw) => ({ plane: raw }), point = (raw) => ({ point: raw }), dirf = (raw) => ({ dir: raw });
const read = (fn, f, g, ...rest) => { try { const gg = JSON.parse(JSON.stringify(g)); fn(f, gg, ...rest); return { g: gg }; } catch (e) { return { error: e.message }; } };
const gL = (o = {}) => ({ type: 'lpattern', name: 'P1', count: 3, ...o }), gC = (o = {}) => ({ type: 'cpattern', name: 'P2', count: 3, angle: 360, ...o });
const exts = [
  [{}, gL()], [{ both: true }, gL()], [{ both: 'yes' }, gL()], [{ both: true, countBack: 3 }, gL()], [{ both: true, countBack: 1000 }, gL()], [{ both: true, countBack: 1.5 }, gL()], [{ both: false, countBack: 1.5 }, gL()],
  [{ spacingIs: 'gap' }, gL()], [{ spacingIs: 'other' }, gL()], [{ extent: 'length', length: 50 }, gL()], [{ extent: 'length', length: 0 }, gL()], [{ extent: 'length' }, gL()], [{ extent: 'spacing', length: 5 }, gL()],
  [{ extent: 'face', upto: { a: 1 }, gap: 2 }, gL()], [{ extent: 'face' }, gL()], [{ extent: 'face', upto: null, gap: -1 }, gL()], [{ extent: 'point', vertex: [1, 2, 3], gap: 0 }, gL()], [{ extent: 'point', vertex: [1], gap: '3' }, gL()],
  [{ extent: 'bogus' }, gL()], [{ extent: null }, gL()], [{ extent2: 'length', length2: 20, both2: true, countBack2: 2, extent: 'length', length: 40 }, gL({ count2: 3 })], [{ extent2: 'length', length2: 20 }, gL()],
  [{ both2: 7 }, gL({ count2: 2 })], [{ both: true, countBack: 600 }, gL({ count: 600, count2: 600 })],
];
for (const [f, g] of exts) cases.push({ op: 'readExtent', f, g, out: read(PE.readPatternExtent, f, g, { plane, point }) });
const lays = [
  [{}, gL()], [{ layers: 1 }, gL()], [{ layers: 0 }, gL()], [{ layers: 2.5 }, gL()], [{ layers: 1001 }, gL()], [{ layers: 3 }, gL()], [{ layers: 3, layerSpacing: 5 }, gL()], [{ layers: 3, layerSpacing: 0 }, gL()], [{ layers: 1, layerSpacing: 'x' }, gL()],
  [{ layers: 1, layerSpacing: 2e6 }, gL()], [{ layers: 2, layerSpacing: -4, layerDir: { k: 1 } }, gL()], [{ layers: 2, layerSpacing: -4, layerDir: null }, gL()], [{ layers: 2, layerSpacing: 4, layerDir: { k: 1 } }, gL({ count2: 2 })],
  [{ layers: 2, layerSpacing: 4, layerDir: { k: 1 }, layerDirOwn: true }, gL({ count2: 2 })], [{ layers: 2, layerSpacing: 4, layerDir: { k: 1 } }, gC()], [{ layers: 900, layerSpacing: 1 }, gL({ count: 100 })], [{ layers: 900, layerSpacing: 1 }, gC({ count: 100 })],
];
for (const [f, g] of lays) cases.push({ op: 'readLayers', f, g, out: read(PE.readPatternLayers, f, g, { dir: dirf }) });
const rings = [
  [{}, gC()], [{ rings: 1 }, gC()], [{ rings: 0 }, gC()], [{ rings: 21 }, gC()], [{ rings: 3 }, gC()], [{ rings: 3, ringSpacing: 8 }, gC()], [{ rings: 3, ringSpacing: 0 }, gC()], [{ rings: 1, ringSpacing: 8 }, gC()],
  [{ rings: 1, ringSpacing: -8 }, gC()], [{ rings: 2, ringSpacing: 8, ringCount: 'more' }, gC()], [{ rings: 2, ringSpacing: 8, ringCount: 'same' }, gC()], [{ rings: 2, ringSpacing: 8, ringCount: 'lots' }, gC()], [{ rings: 1, ringCount: 'more' }, gC()],
  [{ rings: 2, ringSpacing: 2e6 }, gC()], [{ rings: 2.2 }, gC()],
];
for (const [f, g] of rings) cases.push({ op: 'readRings', f, g, out: read((a, b) => PE.readPatternRings(a, b), f, g) });
// offsets
const measureOf = (kind) => (kind === 'none' ? () => null : (dir) => ({ lo: -3 - 0.5 * Math.abs(dir[0]), hi: 4 + dir[1] * dir[1] }));
const offs = (f, r, kind = 'a') => { const rr = { ...r, measure: kind ? measureOf(kind) : undefined }; const o = PE.lpatternOffsets(f, rr); return o; };
const R = { dir: [1, 0, 0] }, R2 = { dir: [1, 0, 0], dir2: [0, 1, 0] };
const refs = { center: [2, 1, 0], face: { o: [50, 0, 0], n: [1, 0, 0] }, point: [60, 5, 0], face2: { o: [0, 40, 0], n: [0, 2, 0] }, point2: [0, 33, 0] };
const offCases = [
  ['plain', R], ['neg', R], ['two', R2], ['both', R], ['both_two', R2], ['len', R], ['face', { ...R, ...refs }], ['point', { ...R, ...refs }], ['gapform', R, 'a'], ['gapform', R, 'none'], ['gapform2', R2, 'a'], ['gapform2', R, 'a'],
  ['gaplen', R, 'a'], ['gaplen_tight', R, 'a'], ['stepped', R], ['stepped2', R2], ['step_far', R], ['step_ext', R], ['layers', R], ['layers_neg', { dir: [-1, 0, 0] }], ['layers_two', R2], ['layers_dir', { ...R, layerDir: [0, 2, 0] }],
  ['layers_dir_two', { ...R2, layerDir: [0, 0, 3] }], ['layers_nospace', R], ['layers_many', R2], ['layers_gap', R, 'a'], ['layers_gap', R, 'none'], ['len', { dir: [0, 1, 0] }, 'a'],
];
for (const [name, r, kind] of offCases) cases.push({ op: 'offsets', name, f: feats[name], r, kind: kind ?? null, out: offs(feats[name], r, kind ?? null) });
// face/point cases with bad references; second-direction extents; parallel layers
const extra = [
  ['face', { ...R, center: [0, 0, 0] }], ['face', { dir: [0, 1, 0], center: [0, 0, 0], face: { o: [50, 0, 0], n: [1, 0, 0] } }], ['face', { ...R, center: [60, 0, 0], face: { o: [50, 0, 0], n: [1, 0, 0] } }],
  ['point', { ...R, center: [0, 0, 0] }], ['point', { ...R, center: [59, 5, 0], point: [60, 5, 0] }], ['neg', { dir: [1, 0, 0] }],
];
for (const [name, r] of extra) cases.push({ op: 'offsets', name, f: feats[name], r, kind: null, out: offs(feats[name], r, null) });
const second = [
  [L({ count2: 2, extent2: 'length', length2: 30, spacing2: 5 }), R2], [L({ count2: 2, extent2: 'length', length2: 0, spacing2: 5 }), R2], [L({ count2: 2, spacingStep2: 10, extent2: 'length', length2: 30 }), R2],
  [L({ count2: 2, layers: 2, layerSpacing: 3, spacing2: 5 }), { dir: [1, 0, 0], dir2: [1, 0, 0] }], [L({ spacingStep: 5, count: 3, count2: 2, spacing2: 4 }), R2], [L({ count: 1, extent: 'length', length: 10 }), R],
];
second.forEach(([f, r]) => cases.push({ op: 'offsets', name: 'inline', f, r, kind: null, out: offs(f, r, null) }));
// patternPlaces
const H = (o = {}) => ({ dir: [1, 0, 0], dir2: null, layerDir: undefined, plane: (ref) => ({ o: ref.o, n: ref.n }), point: (ref) => ref.p, boxes: () => [{ min: [-1, -1, 0], max: [3, 3, 2] }], points: () => [[-1, -1, 0, 3, 3, 2, 3, -1, 0, -1, 3, 2]], ...o });
const pp = (name, h = H(), f = feats[name]) => ({ op: 'places', name, f, h: { dir: h.dir, dir2: h.dir2, layerDir: h.layerDir ?? null }, out: PE.patternPlaces(f, h) });
cases.push(pp('plain'), pp('face'), pp('point'), pp('gapform'), pp('gapform2', H({ dir2: [0, 1, 0] })), pp('two', H({ dir2: [0, 1, 0] })), pp('layers', H({ layerDir: [0, 0, 1] })), pp('gaplen'), pp('layers_gap'));
console.log(JSON.stringify({ strings, templates: TEMPLATES, cases }, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v === undefined ? null : v)));
