// Oracle for design-features.js (0.17.0) and screw-sizes.js: the "uses…" tests, faceAngle, filletRadiusForWidth, holeForm,
// holeMinor, straightCallout, readThin, readThrough, readRevolveEnd, readHoleScrew and the screw tables.
//   node tests/design_features_oracle.mjs <app dir> tests/data/design_features_oracle.json
import { setup, withExports } from './fp19b/common.mjs';
const S = await setup(process.argv);
const { run, imp, appDir } = S;
const D = await withExports(appDir, 'design-features.js', ['readThrough', 'readHoleScrew', 'straightCallout']);
const SS = await imp('screw-sizes.js');
const P = await imp('part.js');
const ids = new Set(['sk1', 'p1', 'f1', 'f2']);
const types = new Map([['sk1', 'sketch'], ['p1', 'point'], ['f1', 'extrude'], ['f2', 'extrude']]);
const NAME_RE = /^f\d{1,16}\.[a-z]+(:[A-Za-z0-9_:-]{1,40})?([@~]f\d{1,16}(#(\d{1,4}|m))?){0,24}$/;
const goodName = (n) => typeof n === 'string' && n.length <= 400 && NAME_RE.test(n);
const nameFeatures = (name) => { const set = new Set(); const m = /^(f\d+)\./.exec(name || ''); if (m) set.add(m[1]); for (const k of String(name || '').matchAll(/[@~](f\d+)/g)) set.add(k[1]); return [...set]; };
const dc = { ids, types, goodName, nameFeatures, readPlane: P.readPlane, readDir() { throw new Error('no dir'); } };

// the "uses" tests over parts of one feature each
const feats = [
  { type: 'hole', kind: 'nut' }, { type: 'hole', kind: 'insert' }, { type: 'hole', kind: 'simple' }, { type: 'hole', kind: 'rivetnut' }, { type: 'hole', kind: 'selftap' }, { type: 'hole', kind: 'tapped' }, { type: 'extrude', kind: 'nut' },
  { type: 'chamfer', cornerCut: 'flat' }, { type: 'chamfer', cornerCut: 'flat', mode: 'corner' }, { type: 'chamfer', mode: 'corner' }, { type: 'chamfer', cornerCut: undefined }, { type: 'chamfer', cornerCut: null },
  { type: 'fillet', full: [] }, { type: 'fillet', full: null }, { type: 'fillet', by: 'width' }, { type: 'fillet', by: 'r' }, { type: 'fillet' },
  { type: 'extrude', dir: { kind: 'normal' } }, { type: 'extrude', dir: { kind: 'points' } }, { type: 'extrude', dir: { kind: 'line' } }, { type: 'extrude', dir: null }, { type: 'extrude' }, { type: 'extrude', dir: 0 },
  { type: 'extrude', taperEdges: ['a'] }, { type: 'extrude', taperEdges: [] }, { type: 'extrude', taperEdges: 'ab' }, { type: 'revolve', taperEdges: ['a'] },
  { type: 'sweep', path: [{ curve: 'c1' }] }, { type: 'sweep', path: [{ sketch: 's' }] }, { type: 'sweep', path: [{ curve: 5 }] }, { type: 'sweep', path: [] }, { type: 'sweep' }, { type: 'extrude', path: [{ curve: 'x' }] },
  { type: 'sweep', helix: 'h1' }, { type: 'sweep', helix: '' }, { type: 'sweep', twist: 30 }, { type: 'extrude', twist: -5 }, { type: 'extrude', twist: 0 }, { type: 'revolve', twist: 3 },
  { type: 'pipe' }, { type: 'sweep', thin: { t: 1, side: 'in' } }, { type: 'extrude', thin: 0 }, { type: 'extrude', thin: null }, { type: 'revolve', thin: {} },
  { type: 'extrude' }, { type: 'sketch' },
];
const parts = [{ features: [] }, ...feats.map((f) => ({ features: [f] })), { features: [feats[0], feats[8], feats[12]] }];
const fnames = ['usesThin', 'usesScrewKinds', 'usesCornerCut', 'usesCornerChamfer', 'usesFullRound', 'usesFilletWidth', 'usesExtrudeDir', 'usesTaperEdges', 'usesExtrudeDirTaken', 'usesSweepCurve', 'usesSweepHelix', 'usesTwist', 'usesPipe'];
const jsFn = { usesScrewKinds: SS.usesScrewKinds ?? D.usesScrewKinds };
for (const p of parts) for (const n of fnames) run(n, p, () => D[n](p));
// faceAngle / filletRadiusForWidth
const normals = [[[1, 0, 0], [0, 1, 0]], [[0, 0, 1], [0, 0, 1]], [[0, 0, 1], [0, 0, -1]], [[0, 0, 1], [0, 0.0872, 0.9962]], [[0.6, 0.8, 0], [-0.8, 0.6, 0]], [[1, 0, 0], [-0.7071067811865476, 0.7071067811865476, 0]], [[0, 0, 0], [1, 0, 0]], [[NaN, 0, 1], [0, 0, 1]]];
for (const [a, b] of normals) run('faceAngle', [a, b], () => D.faceAngle(a, b));
for (const [w, al, n] of [[4, Math.PI / 2, 1], [4, Math.PI, 2], [3, 170 * Math.PI / 180, 3], [3, 170.0001 * Math.PI / 180, 4], [5, 1, 7], [0, 2, 1], [2, NaN, 1], [2, 0, 1], [-3, Math.PI / 2, 9]]) run('filletRadiusForWidth', [w, al, n], () => D.filletRadiusForWidth(w, al, n));
run('filletRadiusForWidth', [4, 2], () => D.filletRadiusForWidth(4, 2));
// holeForm / holeMinor / straightCallout
const sizes = ['M2', 'M6', 'M8', 'M24', 'M27', '1/4', '#10', '1/2', '7/16', '3/4', '#0', 'M99', 'bogus', '', 'G1/4'];
for (const s of sizes) { run('holeForm', s, () => D.holeForm(s)); run('holeMinor', s, () => D.holeMinor(s)); }
for (const f of [{ size: 'M8', through: true }, { size: 'M8', through: true, threadDepth: 5 }, { size: 'M8', depth: 12 }, { size: 'M8', threadDepth: 6.25, depth: 12 }, { size: 'M3', through: false, depth: 9.5 }, { size: '1/4', through: true }, { size: '1/4', depth: 10 }, { size: '1/4', threadDepth: 7 }, { size: '#10', through: true, threadDepth: 4 }, { size: 'bogus', depth: 3 }, { size: 'M6' }, {}, { size: '1/2' }])
  for (const depth of [null, 8, 0]) run('straightCallout', [f, depth], () => D.straightCallout(f, depth));
// readThin
for (const f of [{}, { thin: null }, { thin: { t: 1.5, side: 'in' } }, { thin: { t: 2, side: 'out' } }, { thin: { t: 0.5, side: 'mid', extra: 1 } }, { thin: { t: 0, side: 'in' } }, { thin: { t: 1e-6, side: 'in' } }, { thin: { t: 1e6, side: 'mid' } }, { thin: { t: 1e6 + 1, side: 'mid' } }, { thin: { t: '2', side: 'in' } }, { thin: { t: 2, side: 'both' } }, { thin: { t: 2 } }, { thin: 5 }, { thin: 'in' }, { thin: [] }, { thin: true }, { thin: { t: NaN, side: 'in' } }, { thin: { t: Infinity, side: 'in' } }])
  run('readThin', f, () => { const g = { name: 'F' }; try { D.readThin(f, g); return { g }; } catch (e) { return { error: e.message, g }; } });
// readThrough
for (const s of [{}, { through: false }, { through: true }, { through: true, throughStrength: 1 }, { through: true, throughStrength: 2.5 }, { through: true, throughStrength: 0.1 }, { through: true, throughStrength: 0.09 }, { through: true, throughStrength: 3 }, { through: true, throughStrength: 3.1 }, { through: 1 }, { through: 'yes' }, { through: null }, { through: true, throughStrength: null }, { through: true, throughStrength: '2' }, { through: true, throughStrength: NaN }, { through: undefined }, { through: true, throughStrength: 0 }])
  run('readThrough', s, () => { try { return { ok: D.readThrough(s) }; } catch (e) { return { error: e.message }; } });
// readRevolveEnd
const plane = { kind: 'base', name: 'top' };
const vertex = { kind: 'fixed', p: [1, 2, 3] };
for (const f of [{}, { reverse: true }, { reverse: 1 }, { end: 'angle' }, { end: null }, { end: 'face', upto: { kind: 'face', face: { name: 'f1.end' } } }, { end: 'face', upto: plane }, { end: 'plane', upto: plane }, { end: 'plane', upto: { kind: 'zz' } }, { end: 'plane' }, { end: 'face', upto: null },
  { end: 'point', vertex }, { end: 'point' }, { end: 'point', vertex: { kind: 'fixed', p: [1, 2] } }, { end: 'point', vertex: { kind: 'sketch', sketch: 'sk1', entity: 'O' } }, { end: 'point', vertex: { kind: 'sketch', sketch: 'nope', entity: 'O' } }, { end: 'bogus' }, { end: 5 }, { reverse: true, end: 'plane', upto: plane }, { end: 'point', vertex: 0 }])
  run('readRevolveEnd', f, () => { const g = { name: 'F' }; try { D.readRevolveEnd(f, g, dc); return { g }; } catch (e) { return { error: e.message, g }; } });
// readHoleScrew
const holes = [
  { kind: 'simple' }, { kind: 'simple', screw: 'M4' }, { kind: 'simple', screw: 'M4', fit: 'loose', typed: ['d'], d: 5 }, { kind: 'cbore', screw: 'M5', fit: 'close' }, { kind: 'csink', screw: 'M6' }, { kind: 'csink', screw: 'M2' },
  { kind: 'nut', screw: 'M4', nutThin: true, nutSink: 2, gap: 0.3, turn: 15 }, { kind: 'nut', screw: 'M4', nutSlot: { kind: 'base', name: 'front' } }, { kind: 'nut', screw: 'M4', nutSlot: { kind: 'zz' } }, { kind: 'nut' }, { kind: 'nut', d: 9 }, { kind: 'nut', nutAF: 12, nutDepth: 6, gap: 1 },
  { kind: 'insert', screw: 'M3' }, { kind: 'insert', screw: 'M10' }, { kind: 'selftap', screw: 'M5' }, { kind: 'selftap', screw: 'M12' }, { kind: 'rivetnut', screw: 'M6', grip: 1 }, { kind: 'rivetnut', screw: 'M12', grip: 0 }, { kind: 'simple', grip: 1, screw: 'M3' },
  { kind: 'simple', screw: '1/4' }, { kind: 'simple', screw: '1/4', clearFrom: 'table' }, { kind: 'simple', screw: '#10', fit: 'close', clearFrom: 'table' }, { kind: 'cbore', screw: '#8' }, { kind: 'cbore', screw: '#12' }, { kind: 'csink', screw: '1/2', clearFrom: 'table' }, { kind: 'csink', screw: '9/16', clearFrom: 'table' }, { kind: 'csink', screw: '3/4' }, { kind: 'nut', screw: '#6' }, { kind: 'insert', screw: '1/4' }, { kind: 'selftap', screw: '#4' },
  { kind: 'simple', screw: 'M4', taper: 5 }, { kind: 'tapped', screw: 'M4', taper: -3 }, { kind: 'cbore', screw: 'M4', taper: 5 }, { kind: 'simple', taper: 46 }, { kind: 'simple', taper: 0 }, { kind: 'simple', taper: 'x' },
  { kind: 'simple', corners: true, cornerU: 3, cornerV: 4 }, { kind: 'simple', corners: true }, { kind: 'simple', corners: 'yes' }, { kind: 'simple', corners: false }, { kind: 'simple', corners: true, cornerU: 0, cornerV: 4 },
  { kind: 'nut', nutThin: 'yes' }, { kind: 'nut', nutSink: -1 }, { kind: 'nut', nutSink: 0 }, { kind: 'nut', nutThin: false }, { kind: 'nut', nutAF: 0 }, { kind: 'nut', nutDepth: 0 }, { kind: 'nut', gap: 6 }, { kind: 'nut', turn: 361 },
  { kind: 'simple', screw: 'M99' }, { kind: 'simple', screw: 7 }, { kind: 'simple', screw: 'M4', fit: 'tight' }, { kind: 'simple', screw: 'M4', typed: ['zzz'] }, { kind: 'simple', screw: 'M4', typed: 'd' }, { kind: 'simple', screw: 'M4', typed: ['d', 'd', 'depth'] },
  { kind: 'simple', screw: 'M4', typed: ['d', 'depth', 'cboreD', 'cboreDepth', 'csinkD', 'csinkAngle', 'nutAF', 'nutDepth', 'd'] }, { kind: 'simple', screw: 'M4', typed: [] },
  { kind: 'rivetnut', grip: 2 }, { kind: 'rivetnut', grip: 0.5 }, { kind: 'rivetnut', screw: 'M4', grip: null },
  { kind: 'simple', screw: null, fit: 'close' }, { kind: 'simple', screw: 'M3', clearFrom: 'table' }, { kind: 'cbore', screw: 'M10', typed: ['cboreD'], cboreD: 20 },
];
for (const f of holes) run('readHoleScrew', f, () => { const g = { name: 'F', kind: f.kind }; try { D.readHoleScrew(f, g, (c, key) => { if (!c) throw new Error(S.I18N.t(key, { name: g.name })); }, dc); return { g }; } catch (e) { return { error: e.message, g }; } });
// the screw tables and their helpers (screw-sizes.js)
for (const s of [...SS.ALL_SIZES, 'M99', 'x', '', '#7', 'm4']) {
  run('isSize', s, () => SS.isSize(s));
  run('nominalOf', s, () => SS.nominalOf(s));
  run('insertHole', s, () => SS.insertHole(s));
  run('selfTapHole', s, () => SS.selfTapHole(s));
  run('inchClearance', s, () => (SS.isInch(s) ? SS.inchClearance(s) : null));
  for (const kind of SS.SCREW_KINDS) {
    for (const fit of [undefined, 'loose']) for (const extra of [{}, { clearFrom: 'table' }]) { const f = { screw: s, kind, ...(fit ? { fit } : {}), ...extra }; run('screwValues', f, () => SS.screwValues(f)); }
    const f2 = { screw: s, kind }; run('applyScrew', f2, () => SS.applyScrew({ ...f2, d: 1, typed: kind === 'simple' ? ['d'] : undefined }));
  }
}
for (const s of ['M3', 'M6', 'M12', 'M52', '1/4']) for (const extra of [{ nutThin: true }, { gap: 0.5 }, { gap: null, nutThin: true }, { fit: 'zzz' }, { fit: 'close', gap: 0 }]) { const f = { screw: s, kind: 'nut', ...extra }; run('screwValues', f, () => SS.screwValues(f)); }
for (const n of [1, 4, 5, 6, 12, NaN]) run('cboreAllowance', n, () => SS.cboreAllowance(n));
run('screwValues', null, () => SS.screwValues(null));
run('screwValues', {}, () => SS.screwValues({}));
run('screwValues', { screw: 'M4', kind: 'tapped' }, () => SS.screwValues({ screw: 'M4', kind: 'tapped' }));
for (const part of [{ features: [{ type: 'hole', clearFrom: 'table' }] }, { features: [{ type: 'hole' }] }, { features: [{ type: 'hole', screw: '1/4' }] }, { features: [{ type: 'hole', kind: 'simple', taper: 3 }] }, { features: [{ type: 'hole', kind: 'cbore', taper: 3 }] }, { features: [{ type: 'extrude', clearFrom: 'table' }] }, { features: [] }]) {
  run('usesClearTable', part, () => SS.usesClearTable(part));
  run('usesInchOrTaper', part, () => SS.usesInchOrTaper(part));
}
for (const [f, arg] of [[{ kind: 'nut', d: 9 }, null], [{ kind: 'nut', gap: 1, d: 30 }, null], [{ kind: 'nut', nutAF: 3 }, null], [{ kind: 'nut', turn: 20, nutDepth: 2 }, null]]) run('nutDefaults', f, () => SS.nutDefaults({ ...f }));
const base = () => ({ type: 'hole', kind: 'simple', d: 6 });
for (const [size, pre] of [['M4', {}], ['1/4', {}], ['1/4', { screw: '1/8' }], ['M4', { screw: '1/4', clearFrom: 'table' }], [null, { screw: 'M4', fit: 'loose', typed: ['d'], clearFrom: 'table' }], ['', { screw: 'M4' }], ['M4', { fit: 'close' }], ['M99', {}]]) run('setScrew', [size, pre], () => SS.setScrew({ ...base(), ...pre }, size));
for (const kind of ['simple', 'cbore', 'csink', 'nut', 'insert', 'selftap', 'rivetnut', 'tapped']) for (const pre of [{}, { screw: 'M5' }, { grip: 1, taper: 3, far: 2, printShape: {}, through: false }]) run('setHoleKind', [kind, pre], () => SS.setHoleKind({ ...base(), ...pre }, kind));
for (const [pre, field] of [[{ screw: 'M4', d: 4.5 }, 'd'], [{ screw: 'M4', typed: ['d'] }, 'd'], [{ d: 3 }, 'd'], [{ screw: 'M4' }, 'zzz'], [{ screw: 'M4', typed: ['d', 'depth'] }, 'depth']]) {
  run('typeOver', [pre, field], () => SS.typeOver({ ...pre }, field));
  run('backToTable', [pre, field], () => SS.backToTable({ ...base(), ...pre }, field));
}
for (const [pre, given] of [[{ type: 'hole', kind: 'simple', screw: 'M4', d: 5 }, ['d']], [{ type: 'hole', kind: 'simple', screw: 'M4', d: 4.5 }, ['d']], [{ type: 'hole', kind: 'simple', screw: 'M4', d: 5 }, ['d', 'typed']], [{ type: 'hole', kind: 'simple', d: 5 }, ['screw']], [{ type: 'hole', kind: 'nut', screw: 'M4' }, []], [{ type: 'extrude', screw: 'M4' }, ['d']], [{ type: 'hole', kind: 'simple', screw: 'M4', d: 5, typed: ['depth'] }, ['d', 'zzz']], [{ type: 'hole', kind: 'cbore', screw: 'M6', d: 9, cboreD: 14 }, ['d', 'cboreD']]])
  run('settleScrew', [pre, given], () => SS.settleScrew({ ...pre }, given));
S.save();
