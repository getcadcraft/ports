// The Node oracle for boxlid.js (0.17.0) with boxlid-closures/-cells/-lids/-screw/-caps and the two word files: refusals, facts, the
// numbers of every lid style, lid spots, and readBoxlid, on some seventy boxes (hostile values included).
//   node boxlid_oracle.mjs <partcraft-0.17.0>/app > tests/data/boxlid_oracle.json
import { readFileSync } from 'node:fs';
const appDir = new URL((process.argv[2] || '.').replace(/\/?$/, '/'), 'file://' + process.cwd() + '/');
const I18N = await import(new URL('i18n.js', appDir).href);
const strings = JSON.parse(readFileSync(new URL('lang/en.json', appDir), 'utf8'));
for (const k of ['size', 'mode', 'style', 'at', 'plane', 'rim', 'screw', 'cap', 'closure', 'cells', 'lids', 'posts']) strings['boxlid.file.bad.' + k] = 'boxlid.file.bad.' + k + '|name={name};problem={problem}';
I18N.init({ locale: 'en', strings });
const B = await import(new URL('boxlid.js', appDir).href);
const CL = await import(new URL('boxlid-closures.js', appDir).href);
const CE = await import(new URL('boxlid-cells.js', appDir).href);
const LI = await import(new URL('boxlid-lids.js', appDir).href);
const SC = await import(new URL('boxlid-screw.js', appDir).href);
const CA = await import(new URL('boxlid-caps.js', appDir).href);
const CW = await import(new URL('boxlid-click-words.js', appDir).href);
const DW = await import(new URL('boxlid-doors-words.js', appDir).href);
const P = await import(new URL('part.js', appDir).href);

const D = B.BOXLID_DEFAULTS.boxlid();
const mk = (o = {}) => ({ ...JSON.parse(JSON.stringify(D)), ...o });
const round = (o = {}) => mk({ length: 50, width: 50, radius: 25, height: 40, ...o });
const V = {
  plain: mk(), flat: mk({ style: 'flat' }), cap: mk({ style: 'cap' }), both: mk({ style: 'both' }), opening: mk({ mode: 'opening', faces: [{ name: 'f3.side:s1' }] }),
  opening_snap: mk({ mode: 'opening', style: 'snap' }), opening_seal: mk({ mode: 'opening', seal: true, style: 'snap' }), opening_latch: mk({ mode: 'opening', latch: true }), opening_stack: mk({ mode: 'opening', stack: true }),
  bad_style: mk({ style: 'zip' }), bad_thick: mk({ thick: 0 }), bad_clear: mk({ clearance: -1 }), bad_gap: mk({ gap: NaN }), no_depth: mk({ depth: 0 }), flat_no_depth: mk({ style: 'flat', depth: 0 }),
  wall_thick: mk({ wall: 25 }), radius_big: mk({ radius: 30 }), floor_tall: mk({ floor: 30 }), depth_big: mk({ depth: 40 }), clear_big: mk({ clearance: 30 }), nan_len: mk({ length: NaN }),
  snap: mk({ style: 'snap' }), snap_bead: mk({ style: 'snap', bead: 0.1 }), snap_wall: mk({ style: 'snap', bead: 1.8, wall: 2 }), snap_short: mk({ style: 'snap', depth: 1 }), snap_allow: mk({ style: 'snap', allow: 1, depth: 3 }),
  slide: mk({ style: 'slide', thick: 2, height: 30 }), slide_click: mk({ style: 'slide', click: true }), slide_each: mk({ style: 'slide', clickEach: true, cellsL: 3 }), slide_each_none: mk({ style: 'slide', clickEach: true }),
  slide_each_along: mk({ style: 'slide', clickEach: true, cellsW: 2 }), slide_low: mk({ style: 'slide', height: 6, floor: 3 }), slide_round: mk({ style: 'slide', radius: 25, length: 50, width: 50 }), slide_posts: mk({ style: 'slide', posts: 4 }),
  slide_groove: mk({ style: 'slide', groove: 1.9 }), slide_fit: mk({ style: 'slide', groove: 0.3 }),
  over: mk({ style: 'slideover', radius: 0, height: 30 }), over_round: mk({ style: 'slideover' }), over_wall: mk({ style: 'slideover', radius: 0, groove: 1.5, wall: 2 }), over_low: mk({ style: 'slideover', radius: 0, height: 8, floor: 2 }),
  seal_plug: mk({ seal: true }), seal_both: mk({ seal: true, style: 'both', depth: 6 }), seal_snap: mk({ seal: true, style: 'snap' }), seal_flat: mk({ seal: true, style: 'flat' }), seal_cord_big: mk({ seal: true, cord: 6 }),
  ring_plug: mk({ seal: true, sealKind: 'ring', style: 'plug' }), ring_snap: mk({ seal: true, sealKind: 'ring', style: 'snap', wall: 4 }), ring_tall: mk({ seal: true, sealKind: 'ring', gasketH: 4 }), ring_flat: mk({ seal: true, sealKind: 'ring', gasketH: 1.5 }),
  ring_thin: mk({ seal: true, sealKind: 'ring', grooveW: 0.5, gasketPlay: 0.1 }), closure_range: mk({ squeeze: 90 }),
  latch: mk({ latch: true, height: 40, wall: 2 }), latch_cap: mk({ latch: true, style: 'cap', height: 40 }), latch_slide: mk({ latch: true, style: 'slide' }), latch_round: round({ latch: true }), latch_strain: mk({ latch: true, latchAllow: 0.01, height: 40 }),
  latch_wall: mk({ latch: true, wall: 0.7, height: 40, latchCatch: 1.5 }), stack: mk({ stack: true }), stack_both: mk({ stack: true, latch: true, height: 40 }), stack_deep: mk({ stack: true, stackDepth: 20 }), stack_small: mk({ stack: true, width: 3, length: 3, radius: 0, wall: 0.5 }),
  posts4: mk({ posts: 4 }), posts6: mk({ posts: 6, postScrew: 'M4' }), posts8_counter: mk({ posts: 8, lidHole: 'countersunk', postScrew: 'M3', thick: 4 }), posts_wide: mk({ posts: 4, postD: 60 }), posts_meet: mk({ posts: 8, postD: 22 }),
  posts_hole: mk({ posts: 4, postD: 5, postScrew: 'M4' }), posts_typed: mk({ posts: 4, postHole: 'typed', postHoleD: 3 }), posts_bad: mk({ posts: 5 }), posts_screw_bad: mk({ posts: 4, postScrew: 'M99' }), posts_deep: mk({ posts: 4, postDepth: 40 }),
  mounts: mk({ mounts: [[10, 10], [30, 20]] }), mounts_one: mk({ mounts: [[10, 10]] }), mounts_out: mk({ mounts: [[1, 10], [30, 20]] }), mounts_meet: mk({ mounts: [[10, 10], [12, 11]] }), mounts_post: mk({ posts: 4, mounts: [[5, 5], [30, 20]] }),
  mounts_high: mk({ mounts: [[10, 10], [30, 20]], mountH: 40 }), mounts_deep: mk({ mounts: [[10, 10], [30, 20]], mountDepth: 6 }), mounts_hole: mk({ mounts: [[10, 10], [30, 20]], mountHole: 'typed', mountHoleD: 7 }), mounts_notarray: mk({ mounts: 'x' }),
  cells: mk({ cellsL: 3, cellsW: 2 }), cells_thin: mk({ cellsL: 2, divider: 0.2 }), cells_narrow: mk({ cellsL: 12 }), cells_count: mk({ cellsL: 13 }), cells_frac: mk({ cellsL: 2.5 }), cells_screw: mk({ cellsL: 2, style: 'screw' }),
  cells_post: mk({ cellsL: 2, posts: 4 }), cells_mount: mk({ cellsL: 2, mounts: [[39, 10], [30, 20]] }), cells_seal: mk({ cellsL: 2, seal: true }),
  lids_each: mk({ cellsL: 2, cellsW: 2, lids: 'each' }), lids_group: mk({ cellsL: 4, lids: 'group', lidGroup: 2 }), lids_group_bad: mk({ cellsL: 2, lids: 'group', lidGroup: 3 }), lids_style: mk({ cellsL: 2, lids: 'each', style: 'both' }),
  lids_posts: mk({ cellsL: 2, lids: 'each', posts: 4 }), lids_extras: mk({ cellsL: 2, lids: 'each', stack: true }), lids_bad: mk({ lids: 'zzz' }),
  magnets: mk({ cellsL: 2, lids: 'each', lidMagnet: true, wall: 3, thick: 3 }), magnets_hex: mk({ cellsL: 2, lids: 'each', lidMagnet: true, magnetShape: 'hex', wall: 4, thick: 3 }), magnets_thin: mk({ cellsL: 2, lids: 'each', lidMagnet: true }),
  magnets_wallless: mk({ cellsW: 2, lids: 'each', lidMagnet: true, wall: 3, thick: 3 }), label: mk({ cellsL: 2, lids: 'each', lidLabel: true, thick: 2 }), label_big: mk({ cellsL: 2, lids: 'each', lidLabel: true, labelL: 90 }),
  label_thin: mk({ cellsL: 2, lids: 'each', lidLabel: true, labelDepth: 1.9 }), label_mag: mk({ cellsL: 2, lids: 'each', lidLabel: true, lidMagnet: true, wall: 3, thick: 3, labelW: 40 }),
  hinge: mk({ cellsL: 2, lids: 'each', lidHinge: true, thick: 2 }), hinge_rows: mk({ cellsW: 3, lids: 'each', lidHinge: true }), hinge_thin: mk({ cellsL: 2, lids: 'each', lidHinge: true, thick: 1 }), hinge_short: mk({ cellsL: 6, lids: 'each', lidHinge: true }),
  needs_lids: mk({ lidMagnet: true }), doors: mk({ lids: 'doors', lidHinge: true, thick: 2, width: 60 }), doors_nohinge: mk({ lids: 'doors' }), doors_latch: mk({ lids: 'doors', lidHinge: true, latch: true }), doors_gap_bad: mk({ lids: 'doors', lidHinge: true, doorGap: 9 }),
  doors_deep: mk({ lids: 'doors', lidHinge: true, depth: 25, doorGap: 0.2, height: 40 }), doors_magnet: mk({ lids: 'doors', lidHinge: true, lidMagnet: true, wall: 3, thick: 3, width: 60, doorGap: 1 }), doors_magnet_narrow: mk({ lids: 'doors', lidHinge: true, lidMagnet: true, wall: 3, thick: 3, width: 20 }),
  doors_label: mk({ lids: 'doors', lidHinge: true, lidLabel: true, lidMagnet: true, wall: 3, thick: 3, width: 60, labelDepth: 1.9, labelL: 20, labelW: 10 }), doors_flat: mk({ lids: 'doors', lidHinge: true, style: 'flat', width: 60 }),
  cap_lid: mk({ cellsL: 2, lids: 'each', style: 'cap' }), cap_lid_wall: mk({ cellsL: 2, lids: 'each', style: 'cap', wall: 1 }), cap_depth: mk({ cellsL: 2, lids: 'each', style: 'cap', depth: 0.5 }), cap_lid_div: mk({ cellsL: 3, lids: 'each', style: 'cap', divider: 1.0 }),
  screw: round({ style: 'screw' }), screw_ring: round({ style: 'screw', ring: true }), screw_grip: round({ style: 'screw', grip: 'notches', notches: 8 }), screw_notch_many: round({ style: 'screw', grip: 'notches', notches: 48, notchW: 20 }), screw_thin: round({ style: 'screw', wall: 0.7 }),
  screw_deep: round({ style: 'screw', threadDepth: 1.5, pitch: 2 }), screw_square: mk({ style: 'screw' }), screw_posts: round({ style: 'screw', posts: 4 }), screw_bad: round({ style: 'screw', turns: -1 }), screw_flats: round({ style: 'screw', grip: 'flats', flats: 2 }), screw_tall: round({ style: 'screw', turns: 20 }),
  screw_seal: round({ style: 'screw', seal: true, wall: 4 }), screw_ring_seal: round({ style: 'screw', seal: true, sealKind: 'ring', wall: 5 }),
  screwcap: round({ style: 'screwcap' }), screwcap_pitch: round({ style: 'screwcap', pitch: 5, threadDepth: 1 }), screwcap_tether: round({ style: 'screwcap', tether: true, tetherLen: 0 }), screwcap_tether_short: round({ style: 'screwcap', tether: true, tetherLen: 10 }),
  bayonet: round({ style: 'bayonet' }), bayonet3: round({ style: 'bayonet', lugs: 3, lugW: 8 }), bayonet_small: round({ style: 'bayonet', lugD: 0.2 }), bayonet_wide: round({ style: 'bayonet', lugW: 30 }), cap_wall: round({ style: 'screwcap', wall: 0.5 }),
  cap_posts: round({ style: 'screwcap', posts: 4 }), cap_square: mk({ style: 'screwcap' }), cap_low: round({ style: 'bayonet', height: 8, floor: 3 }), cap_extras: round({ style: 'screwcap', latch: true }), cap_opening: round({ style: 'screwcap', mode: 'opening' }),
  cap_grip: round({ style: 'screwcap', grip: 'notches' }), cap_thick: round({ style: 'screwcap', tether: true, tetherT: 5, thick: 2 }),
  slide_cells: mk({ style: 'slide', cellsL: 3, cellsW: 2 }), plug_cells_div: mk({ cellsL: 3 }),
};
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'number' && !Number.isFinite(x) ? null : x === undefined ? null : x)));
const HEAVY = new Set(['plain', 'snap', 'slide_each', 'over', 'seal_cord_big', 'latch', 'stack_both', 'cells', 'lids_group', 'doors', 'magnets_hex', 'screw_grip', 'bayonet3', 'screwcap_tether', 'ring_plug', 'hinge', 'label']);
const cases = [];
const tryit = (fn) => { try { return fn(); } catch (e) { return { threw: String(e.message) }; } };
for (const [name, f] of Object.entries(V)) {
  const out = {
    problem: tryit(() => B.boxlidProblem(f)), facts: tryit(() => B.boxlidFacts(f)), post: tryit(() => B.postCentres(f)), mountC: tryit(() => B.mountCentres(f)), postTop: tryit(() => B.postTop(f)), lid: tryit(() => LI.lidFacts(f)), spots: tryit(() => LI.lidSpots(f)),
    cells: tryit(() => CE.cellsOf(f)), cellsFacts: tryit(() => CE.cellsFacts(f)), dividers: HEAVY.has(name) ? tryit(() => CE.dividerRects(f, 0.5)) : null, seal: tryit(() => { const d = CL.sealDims(f, B.sealRoom(f, f.wall)); return d; }),
    flags: tryit(() => [B.usesBoxlid({ features: [{ type: 'boxlid', ...f }] }), CE.hasDividers(f), CE.separateLids(f), CE.isDoors(f), CL.isGasket(f), LI.usesHexLidMagnets(f), LI.usesLidExtras(f), B.fitOf(f.clearance)]),
    snap: f.style === 'snap' ? tryit(() => CL.snapFacts(f)) : null, slide: f.style === 'slide' ? tryit(() => CL.slideFacts(f)) : null, over: f.style === 'slideover' ? tryit(() => CL.slideOverFacts(f)) : null, latch: f.latch ? tryit(() => CL.latchFacts(f)) : null, clicks: f.style === 'slide' && (f.cellsL ?? 1) > 1 ? tryit(() => CL.clickStations(f)) : null, extras: tryit(() => CL.extrasProblem(f)), closure: tryit(() => CL.closureProblem(f)), cap: ['screwcap', 'bayonet'].includes(f.style) ? tryit(() => CA.capDims(f)) : null, capFacts: ['screwcap', 'bayonet'].includes(f.style) ? tryit(() => CA.capFacts(f)) : null,
    sealOf: !HEAVY.has(name) ? null : tryit(() => [CL.snapOf(f), CL.slideOf(f), CL.slideOverOf(f), CL.sealOf(f), CL.ringOf(f), CL.latchOf(f), CL.stackOf(f), LI.lidOf(f), B.screwOf(f)]), dims: tryit(() => (f.style === 'screw' ? SC.screwDims(f, (f.length - 2 * f.wall) / 2, f.wall) : null)),
    fields: tryit(() => [B.screwFieldsOk(f), B.notchFieldsOk(f), CL.closureFieldsOk(f), LI.lidFieldsOk(f)]), doorEnd: tryit(() => LI.doorEnd(f)), doorLeast: tryit(() => LI.doorLeastGap(f)), plateZ: tryit(() => LI.plateZ(f)), capDimsOf: tryit(() => LI.capDimsOf(f)), gland: tryit(() => CL.glandOf(f)), sealDepth: tryit(() => CL.sealDepth(f)),
    ringFacts: tryit(() => B.ringFacts(f)), sealGroove: tryit(() => B.sealGroove(f)),
  };
  cases.push({ op: 'box', name, f: jn(f), out: jn(out) });
}
// plain functions
cases.push({ op: 'misc', out: jn({
  hingeDims: [LI.hingeDims(Infinity), LI.hingeDims(30), LI.hingeDims(10), LI.hingeDims(50, 12)], offsetArea: [CL.offsetArea(80, 50, 4, 1), CL.offsetArea(80, 50, 4, -6), CL.offsetArea(80, 50, 0, -2)], beadVolume: CL.beadVolume(80, 50, 4, 0.2, 0.6),
  roundedArea: B.roundedArea(80, 50, 4), headD: [B.headD('M3'), B.headD('M8')], dist: [B.distToRect?.(0, 0, 1, 2, 1, 2)].filter((v) => v !== undefined), autoPitch: [SC.autoScrewPitch(30), SC.autoScrewPitch(60), SC.autoScrewPitch(100)],
  defaultNotches: [SC.defaultNotches(10), SC.defaultNotches(30), SC.defaultNotches(1)], corners: SC.screwCorners(2, 0.6, 20),
  loopCircle: [SC.loopCircle(Array.from({ length: 12 }, (_, i) => [5 + 3 * Math.cos(i), 2 + 3 * Math.sin(i)])), SC.loopCircle([[0, 0], [1, 0]]), SC.loopCircle(Array.from({ length: 10 }, (_, i) => [(i % 2 + 1) * Math.cos(i), (i % 2 + 1) * Math.sin(i)]))],
  notch: [SC.notchDims({}, 20, 15), SC.notchDims({ notches: 3 }, 20, 15), SC.notchDims({ notches: 50 }, 20, 15), SC.notchDims({ notchW: 100 }, 20, 15), SC.notchDims({ notchD: 9 }, 20, 15), SC.notchDims({ notchD: 6, notchW: 10 }, 20, 15), SC.notchDims({ notches: 4.5 }, 20, 15)],
  screwDims: [SC.screwDims({ clearance: 0.2 }, 20, 3), SC.screwDims({ clearance: 0.2 }, 20, 0.8), SC.screwDims({ clearance: 0.2 }, 20, 0.3), SC.screwDims({ clearance: 0.2, ring: true, ringWall: 30 }, 20, 3), SC.screwDims({ clearance: 0.2 }, 1, 3), SC.screwDims({ clearance: 0.2 }, 20, 3, true), SC.screwDims({ clearance: 0.2, pitch: 0 }, 20, 3), SC.screwDims({ clearance: 0.2, threadDepth: 3, pitch: 4 }, 20, 3)],
  stringsClick: CW.BOXLID_CLICK_EN, stringsDoors: DW.BOXLID_DOORS_EN,
}) });
// part-level tests and deps
const parts = [{ features: [] }, { features: [{ type: 'extrude' }] }, ...Object.entries(V).map(([k, f]) => ({ features: [{ type: 'boxlid', ...f }] }))];
cases.push({ op: 'uses', parts: parts.map(jn), out: parts.map((p) => jn([B.usesBoxlid(p), B.usesBoxCap(p), B.usesBoxScrew(p), B.usesBoxClosure(p), B.usesBoxClickEach(p), B.usesPrintedRing(p), B.usesSlideOver(p), B.usesBoxLatch(p), B.usesHexLidPockets(p), B.usesBoxLidExtras(p), B.usesBoxDoors(p), B.usesBoxCompartments(p)])) });
const deps = [{ type: 'boxlid', plane: { kind: 'face', feature: 'f2', face: 'named', name: 'f3.side:s1@f4#2' } }, { type: 'boxlid', plane: { kind: 'base', name: 'top' } }, { type: 'boxlid' }, { type: 'extrude', plane: { kind: 'face', feature: 'f2' } }, { type: 'boxlid', plane: { kind: 'face', feature: 'f2' } }];
cases.push({ op: 'deps', deps, out: deps.map((f) => B.boxlidDeps(f, P.nameFeatures)) });
// readBoxlid
const ids = new Set(['f1', 'f2', 'f3', 'f4']), types = new Map([['f1', 'sketch'], ['f2', 'plane'], ['f3', 'extrude'], ['f4', 'extrude']]);
const dc = { ids, types, readPlane: P.readPlane };
const goodName = (n) => typeof n === 'string' && n.length <= 400 && /^f\d{1,16}\.[a-z]+(:[A-Za-z0-9_:-]{1,40})?([@~]f\d{1,16}(#(\d{1,4}|m))?){0,24}$/.test(n);
const R = (o) => ({ ...mk({ plane: { kind: 'base', name: 'top' } }), ...o });
const reads = {
  ok: R({}), ok_angle: R({ angle: 45 }), ok_flat: R({ style: 'flat' }), bad_mode: R({ mode: 'x' }), bad_style: R({ style: 'x' }), bad_at: R({ at: [1] }), bad_at2: R({ at: [1, 'a'] }), bad_angle: R({ angle: 9999 }), no_plane: R({ plane: null }), bad_plane: R({ plane: { kind: 'base', name: 'x' } }),
  bad_size: R({ length: 0 }), bad_radius: R({ radius: -1 }), bad_gap: R({ gap: 1e7 }), opening_ok: R({ mode: 'opening', faces: [{ name: 'f3.side:s1', at: [1, 2, 3] }] }), opening_no_face: R({ mode: 'opening', faces: [] }), faces_two: R({ faces: [{ name: 'f3.side' }, { name: 'f3.end' }] }),
  face_bad_name: R({ faces: [{ name: 'zz' }] }), face_unknown: R({ faces: [{ name: 'f9.side' }] }), sizes_face_ok: R({ faces: [{ name: 'f3.side', at: [1, 2] }] }),
  screw_ok: round({ style: 'screw', plane: { kind: 'base', name: 'top' }, ring: true, turns: 3, grip: 'flats', flats: 6 }), screw_bad: round({ style: 'screw', plane: { kind: 'base', name: 'top' }, turns: 0 }), screw_on_plug: R({ pitch: 2 }), screw_grip_bad: round({ style: 'screw', plane: { kind: 'base', name: 'top' }, grip: 'zig' }),
  cap_ok: round({ style: 'bayonet', plane: { kind: 'base', name: 'top' }, lugs: 3, tether: true, tetherLen: 20, grip: 'knurl' }), cap_on_screw: round({ style: 'screwcap', plane: { kind: 'base', name: 'top' }, lugs: 2 }), cap_lugs_bad: round({ style: 'bayonet', plane: { kind: 'base', name: 'top' }, lugs: 4 }), cap_tether_key_alone: round({ style: 'bayonet', plane: { kind: 'base', name: 'top' }, tetherW: 5 }),
  cap_tether_false: round({ style: 'bayonet', plane: { kind: 'base', name: 'top' }, tether: false }), cap_notch: round({ style: 'screwcap', plane: { kind: 'base', name: 'top' }, grip: 'notches', notches: 8, notchW: 5 }), cap_notch_bad: round({ style: 'screwcap', plane: { kind: 'base', name: 'top' }, grip: 'knurl', notches: 8 }),
  snap_ok: R({ style: 'snap', bead: 0.8, skirtWall: 1.4, allow: 3 }), snap_on_plug: R({ bead: 0.8 }), slide_ok: R({ style: 'slide', groove: 1.2, click: true, clickEach: false }), slide_bad: R({ style: 'slide', click: 'yes' }), seal_ok: R({ seal: true, cord: 2, squeeze: 20, fill: 80 }), seal_ring_ok: R({ seal: true, sealKind: 'ring', grooveW: 3, grooveD: 2 }),
  seal_style_bad: R({ seal: true, style: 'flat' }), seal_cord_on_ring: R({ seal: true, sealKind: 'ring', cord: 2 }), seal_false: R({ seal: false }), seal_unticked_keys: R({ cord: 2 }), latch_ok: R({ latch: true, latchSides: 'short', latchCount: 1, latchWidth: 8 }), latch_bad: R({ latch: true, latchCount: 3 }), latch_false: R({ latch: false }), stack_ok: R({ stack: true, stackDepth: 3 }),
  cells_ok: R({ cellsL: 3, cellsW: 2, divider: 1 }), cells_in_opening: R({ mode: 'opening', faces: [{ name: 'f3.side' }], cellsL: 2 }), cells_bad: R({ cellsL: 13 }), cells_group: R({ cellsL: 4, lids: 'group', lidGroup: 2 }), cells_group_alone: R({ lidGroup: 2 }), cells_group_big: R({ cellsL: 2, lids: 'group', lidGroup: 3 }), cells_doors_ok: R({ lids: 'doors', doorGap: 1, lidHinge: true }),
  cells_doors_gap_alone: R({ doorGap: 1 }), cells_doors_gap_big: R({ lids: 'doors', doorGap: 9 }), cells_div_thin: R({ cellsL: 2, divider: 0.1 }),
  lids_ok: R({ lids: 'each', cellsL: 2, lidMagnet: true, magnetD: 5, magnetShape: 'hex', magnetTurn: 30, lidLabel: true, labelL: 10, labelW: 6, labelDepth: 0.5, lidHinge: true }), lids_alone: R({ lidMagnet: true }), lids_magnet_keys: R({ lids: 'each', cellsL: 2, magnetD: 5 }), lids_label_keys: R({ lids: 'each', cellsL: 2, labelL: 5 }), lids_bad_shape: R({ lids: 'each', cellsL: 2, lidMagnet: true, magnetShape: 'tri' }), lids_false: R({ lids: 'each', cellsL: 2, lidMagnet: false }),
  posts_ok: R({ posts: 6, postD: 8, postScrew: 'M4', postHole: 'typed', postHoleD: 3, lidHole: 'countersunk', mounts: [[10, 10], [20, 20]], mountHole: 'typed' }), posts_bad_count: R({ posts: 5 }), posts_bad_screw: R({ postScrew: 'M99' }), posts_bad_screw_type: R({ postScrew: 3 }), posts_bad_size: R({ postD: 0 }), mounts_bad: R({ mounts: [[1, 2, 3]] }), mounts_many: R({ mounts: Array.from({ length: 7 }, (_, i) => [i, i]) }), mounts_notarray: R({ mounts: 4 }), mounts_ok_one: R({ mounts: [[3, 4]] }),
  stale_keys: R({ style: 'plug', turns: 2, lugs: 2 }), defaults_absent: (() => { const o = R({}); for (const k of ['posts', 'postD', 'postScrew', 'postHole', 'postHoleD', 'postDepth', 'lidHole', 'mountH', 'mountD', 'mountHole', 'mountHoleD', 'mountDepth', 'mounts', 'angle']) delete o[k]; return o; })(),
};
for (const [name, f] of Object.entries(reads)) {
  const g = { name: 'Box1', type: 'boxlid', turns: 9 };
  let out;
  try { B.readBoxlid(f, g, dc, goodName, P.nameFeatures); out = { g }; } catch (e) { out = { error: e.message }; }
  cases.push({ op: 'read', name, f: jn(f), g0: { name: 'Box1', type: 'boxlid', turns: 9 }, out: jn(out) });
}
console.log(JSON.stringify({ cases }));
