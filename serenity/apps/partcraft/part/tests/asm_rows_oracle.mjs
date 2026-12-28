// The Node oracle for the pure rows of `assembly.js` (0.17.0) listed in tests/asm_rows_oracle.rs: runs them on inputs I chose (good and
// hostile) and saves what they answered in tests/data/asm_rows_oracle.json. The functions assembly.js does not export are reached
// through a copy of the module with one extra export line, in a temporary folder that links every other file of the app.
// Run from the crate directory:
//   node tests/asm_rows_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/asm_rows_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync, writeFileSync, mkdtempSync, symlinkSync, readdirSync, rmSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';

const appDir = path.resolve(process.argv[2] || '.');
const tmp = mkdtempSync(path.join(tmpdir(), 'asmrows-'));
for (const f of readdirSync(appDir)) if (f !== 'assembly.js') symlinkSync(path.join(appDir, f), path.join(tmp, f));
writeFileSync(path.join(tmp, 'assembly.js'), readFileSync(path.join(appDir, 'assembly.js'), 'utf8') + '\nexport const __hook = { tieSig, endsSig, valuesSig, unloadSig, loopPath };\n');
const url = (f) => pathToFileURL(path.join(tmp, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const A = await import(url('assembly.js'));
const MS = await import(url('motion-studies.js'));
const H = A.__hook;

const cases = [];
const run = (fn) => { try { return { ok: fn() }; } catch (e) { return { err: String(e && e.message) }; } };
const C = (op, args, fn) => cases.push({ op, args, out: run(fn) });
const IDENT = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];

// joints by type
const types = ['rigid', 'revolute', 'slider', 'cylindrical', 'planar', 'ball', 'pinslot', 'tangent', 'bogus', undefined, 7];
const joints = [];
for (const type of types) joints.push({ type, a: {}, b: {} });
for (const pair of ['cp', 'sp', 'cc', 'sc', 'ss', 'xx', undefined]) joints.push({ type: 'tangent', pair, a: {}, b: {} });
joints.push({ type: 'planar', a: { center: true }, b: {} }, { type: 'planar', a: {}, b: { center: 1 } }, { type: 'planar', a: { center: 0 }, b: { center: '' } }, { type: 'revolute', a: { center: true }, b: {} },
  { type: 'planar', level: true, a: {}, b: {} }, { type: 'rigid', level: 1, a: {}, b: {} }, { type: 'rigid', level: 0, a: {}, b: {} });
for (const j of joints) {
  C('dofOf', { j }, () => A.dofOf(j));
  C('setupOf', { j }, () => A.setupOf(j));
  C('centeredFaces', { j }, () => A.centeredFaces(j));
  C('flipOf', { j }, () => A.flipOf(j));
}

// the "uses" tests
const J = (o) => ({ id: 'j1', type: 'rigid', a: { inst: 'i1' }, b: { inst: 'i2' }, ...o });
const asms = [
  { joints: [], states: [] },
  { joints: [J({})] },
  { joints: [J({ ox: 5 })] }, { joints: [J({ oy: -1 })] }, { joints: [J({ ox: 0, oy: 0 })] }, { joints: [J({ expr: { ox: '2*a' } })] }, { joints: [J({ expr: { oy: '' } })] }, { joints: [J({ expr: {} })] },
  { joints: [J({})], states: [{ joints: { j1: { ox: 3 } } }] }, { joints: [J({})], states: [{ joints: { j1: { angle: 3 } } }] }, { joints: [J({})], states: [{}] }, { joints: [J({})], states: [{ joints: { j1: { oy: 2 } } }, { joints: {} }] },
  { joints: [J({ level: true })] }, { joints: [J({ a: { inst: 'i1', center: true } })] }, { joints: [J({ b: { inst: 'i2', center: 1 } })] }, { joints: [J({ level: false })] },
  { joints: [J({})], weldStandard: 'iso' }, { joints: [J({})], weldStandard: '' },
  { joints: [], drawing: { notes: [{ kind: 'weld', dash: true }] } }, { joints: [], drawing: { notes: [{ kind: 'weld', arrow: { sizeKind: 'leg' } }] } },
  { joints: [], drawing: { notes: [{ kind: 'weld', other: { count: 3 } }] } }, { joints: [], drawing: { notes: [{ kind: 'weld', other: { pitch: 0 } }] } }, { joints: [], drawing: { notes: [{ kind: 'weld' }] } },
  { joints: [], drawing: { notes: [{ kind: 'text', dash: 1 }] } }, { joints: [], drawingSet: { list: [{ drawing: { notes: [{ kind: 'weld', dash: false }] } }] } }, { joints: [], drawingSet: { list: [{ drawing: {} }, { drawing: null }] } },
  { joints: [], drawing: { dimEnd: 'tick' } }, { joints: [], drawing: { leaderEnd: 'dot' } }, { joints: [], drawing: { s1DimEnd: 'x' } }, { joints: [], drawing: { sheets: [{ dimEnd: 'a' }] } }, { joints: [], drawing: { sheets: [{}] } },
  { joints: [], drawing: { dims: [{ end2: 'open' }] } }, { joints: [], drawing: { dims: [{ ext1: true }] } }, { joints: [], drawing: { dims: [{ ext2: 0 }] } }, { joints: [], drawing: { dims: [{}] } },
  { joints: [], drawing: { items: [{ kind: 'leader', head: 'open' }] } }, { joints: [], drawing: { items: [{ kind: 'leader', head: 'arrow' }] } }, { joints: [], drawing: { items: [{ kind: 'leader' }] } }, { joints: [], drawing: { items: [{ kind: 'leader', head: 'none' }, { kind: 'line', head: 'x' }] } },
  { joints: [], drawing: { notes: [{ head: 'slash' }] } }, { joints: [], drawing: { notes: [{ dim: { tol: 1 } }] } }, { joints: [], drawing: { notes: [{}] } },
  { joints: [], drawingSet: { list: [{ drawing: { dimEnd: 'x' } }] } }, { joints: [], drawingSet: { list: [{ drawing: { dims: [{ ext1: 1 }] } }] } },
  { joints: [], drawing: { layout: { front: { lines: [{ id: 1 }] } } } }, { joints: [], drawing: { layout: { front: { lines: [] } } } }, { joints: [], drawing: { layout: {} } }, { joints: [], drawing: { layout: { a: null, b: {} } } },
  { joints: [], drawing: { layout: { a: { lines: 'xy' } } } }, { joints: [], drawingSet: { list: [{ drawing: { layout: { v: { lines: [1] } } } }] } },
  { joints: [], stackups: [{ links: [{ turn: 90 }] }] }, { joints: [], stackups: [{ links: [{ turn: 0 }] }] }, { joints: [], stackups: [{ links: [] }, {}] }, { joints: [], stackups: [] },
];
for (const asm of asms) {
  for (const [op, f] of [['usesJointXY', A.usesJointXY], ['usesFlushFaces', A.usesFlushFaces], ['usesWeldStandard', A.usesWeldStandard], ['usesDrawingLines', A.usesDrawingLines], ['usesStackTurns', A.usesStackTurns]]) C(op, { asm }, () => f(asm));
  // usesLineChoices is not exported: it is seen through the file version (46 when it holds and nothing above it does)
  C('fileVersionIs46', { asm }, () => { const a = { parts: {}, instances: [], joints: [], ...asm }; try { return A.fileVersion(a) === 46; } catch (e) { return 'throws'; } });
}

// readLimitsSafe
const limits = [[{ min: -10, max: 20 }, 'revolute'], [{ min: 5, max: 1 }, 'slider'], [{ angle: { min: 0, max: 90 } }, 'cylindrical'], [{ angle: { min: 0, max: 90 }, offset: { min: 1, max: 2 } }, 'cylindrical'], [{ bogus: { min: 0, max: 1 } }, 'cylindrical'],
  [null, 'revolute'], [5, 'revolute'], [[], 'revolute'], [{}, 'revolute'], [{ min: 'a', max: 1 }, 'revolute'], [{ min: 0, max: 1e12 }, 'slider'], [{ min: 0, max: 1 }, 'rigid'], [{ dx: { min: -1, max: 1 }, dy: { min: 0, max: 1 }, angle: { min: -5, max: 5 } }, 'planar'],
  [{ slide: { min: 0, max: 10 } }, 'pinslot'], [{ tiltX: { min: -20, max: 20 } }, 'ball'], [{ min: 1, max: 1 }, 'revolute'], [{ min: NaN, max: 1 }, 'revolute'], [{ min: 0 }, 'slider'], [{ max: 3 }, 'slider']];
for (const [L, type] of limits) C('readLimitsSafe', { L, type }, () => A.readLimitsSafe(L, type));

// rotVec
const rz = (a) => [Math.cos(a), Math.sin(a), 0, 0, -Math.sin(a), Math.cos(a), 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
const rx = (a) => [1, 0, 0, 0, 0, Math.cos(a), Math.sin(a), 0, 0, -Math.sin(a), Math.cos(a), 0, 0, 0, 0, 1];
const ry = (a) => [Math.cos(a), 0, -Math.sin(a), 0, 0, 1, 0, 0, Math.sin(a), 0, Math.cos(a), 0, 0, 0, 0, 1];
const axisAngle = (ax, a) => { const n = Math.hypot(...ax), [x, y, z] = ax.map((v) => v / n), c = Math.cos(a), s = Math.sin(a), k = 1 - c; return [c + x * x * k, y * x * k + z * s, z * x * k - y * s, 0, x * y * k - z * s, c + y * y * k, z * y * k + x * s, 0, x * z * k + y * s, y * z * k - x * s, c + z * z * k, 0, 0, 0, 0, 1]; };
const ms = [IDENT, rz(0.5), rz(-2), rx(1), ry(2.5), rz(Math.PI), rx(Math.PI), ry(Math.PI), axisAngle([1, 1, 0], Math.PI), axisAngle([1, 2, 3], Math.PI), axisAngle([-1, 2, -3], Math.PI), axisAngle([0, 0, 1], Math.PI - 1e-8), axisAngle([1, 1, 1], 1e-8), axisAngle([1, 1, 1], 1e-3),
  axisAngle([1, 2, 3], 0.7), axisAngle([3, -1, 2], 3.0), axisAngle([3, -1, 2], 3.14), IDENT.map((x) => x * 2), IDENT.map(() => NaN), IDENT.map(() => 0), [-1, 0, 0, 0, 0, -1, 0, 0, 0, 0, -1, 0, 0, 0, 0, 1], [1, 1e-9, 0, 0, -1e-9, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]];
for (const m of ms) C('rotVec', { m }, () => A.rotVec(m));

// loopJoints and tangentOnLoop
const inst = (n) => Array.from({ length: n }, (_, k) => ({ id: 'i' + (k + 1), part: 'p1', name: 'I' + (k + 1), place: IDENT }));
const jt = (id, a, b, type = 'revolute') => ({ id, type, name: id, a: { inst: a }, b: { inst: b } });
const grp = { id: 'k1', name: 'G', parts: ['i2', 'i3'], rel: { i2: IDENT, i3: [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 10, 0, 0, 1] } };
const lasm = {
  chain: { instances: inst(4), joints: [jt('j1', 'i1', 'i2'), jt('j2', 'i2', 'i3'), jt('j3', 'i3', 'i4')] },
  fourbar: { instances: inst(4), joints: [jt('j1', 'i1', 'i2'), jt('j2', 'i2', 'i3'), jt('j3', 'i3', 'i4'), jt('j4', 'i4', 'i1')] },
  twoparallel: { instances: inst(3), joints: [jt('j1', 'i1', 'i2'), jt('j2', 'i1', 'i2'), jt('j3', 'i2', 'i3')] },
  bowtie: { instances: inst(5), joints: [jt('j1', 'i1', 'i2'), jt('j2', 'i2', 'i3'), jt('j3', 'i3', 'i1'), jt('j4', 'i3', 'i4'), jt('j5', 'i4', 'i5'), jt('j6', 'i5', 'i3')] },
  selfloop: { instances: inst(3), joints: [jt('j1', 'i1', 'i1'), jt('j2', 'i1', 'i2'), jt('j3', 'i2', 'i3')] },
  stray: { instances: inst(2), joints: [jt('j1', 'i1', 'i9'), jt('j2', 'i1', 'i2'), jt('j3', 'i7', 'i8')] },
  dupid: { instances: inst(3), joints: [jt('j1', 'i1', 'i2'), jt('j1', 'i2', 'i3'), jt('j1', 'i3', 'i1')] },
  tan: { instances: inst(3), joints: [jt('j1', 'i1', 'i2'), jt('j2', 'i2', 'i3'), jt('j3', 'i3', 'i1', 'tangent')] },
  tanFree: { instances: inst(3), joints: [jt('j1', 'i1', 'i2'), jt('j2', 'i2', 'i3', 'tangent')] },
  grouped: { instances: inst(4), joints: [jt('j1', 'i1', 'i2'), jt('j2', 'i1', 'i3'), jt('j3', 'i3', 'i4')], groups: [grp] },
  groupedEmpty: { instances: inst(3), joints: [jt('j1', 'i1', 'i2'), jt('j2', 'i2', 'i3')], groups: [] },
  empty: { instances: [], joints: [] },
  nojoints: { instances: inst(2), joints: [] },
};
for (const [name, asm] of Object.entries(lasm)) {
  const enc = (r) => ({ onLoop: [...r.onLoop], group: [...r.group] });
  C('loopJoints', { name, asm }, () => enc(A.loopJoints(asm)));
  C('tangentOnLoop', { name, asm }, () => A.tangentOnLoop(asm));
  if (asm.joints.length > 1) {
    const sub = asm.joints.slice(1);
    C('loopJoints', { name, asm, joints: sub }, () => enc(A.loopJoints(asm, sub)));
    C('tangentOnLoop', { name, asm, joints: sub }, () => A.tangentOnLoop(asm, sub));
  }
}

// loopPath: the tree i1 <- i2 <- i3, i1 <- i4 (the up map of a walk); closing joint a-b
const up = { i2: ['j1', 'i1'], i3: ['j2', 'i2'], i4: ['j3', 'i1'], i5: ['j9', 'i4'], i6: ['j8', null] };
const upMap = () => new Map(Object.entries(up).map(([k, [joint, parent]]) => [k, { joint, parent: parent ?? undefined }]));
for (const [a, b] of [['i3', 'i4'], ['i4', 'i3'], ['i2', 'i3'], ['i3', 'i2'], ['i5', 'i3'], ['i1', 'i3'], ['i3', 'i1'], ['i2', 'i2'], ['i7', 'i3'], ['i3', 'i7'], ['i6', 'i3'], ['i1', 'i1']]) {
  C('loopPath', { joint: 'jx', a, b, up }, () => [...H.loopPath({ joint: { id: 'jx', a: { inst: a }, b: { inst: b } } }, upMap())]);
}

// signatures
for (const [name, asm] of Object.entries({ ...lasm, grouped2: { instances: [{ id: 'i1', unloaded: true }, { id: 'i2', out: true }, { id: 'i3', unloaded: 1, out: 1 }, { id: 'i4' }], joints: [], groups: [grp] }, subs: { instances: inst(2), joints: [], subs: [] } })) {
  C('unloadSig', { name, asm }, () => H.unloadSig(asm));
  C('tieSig', { name, asm }, () => H.tieSig(asm));
}
const sj = [J({}), J({ type: 'tangent', pair: 'cp', inside: true }), J({ type: 'tangent', pair: 'ss', level: true }), J({ level: 1 }), J({ level: 0, a: { inst: 'i1', plane: { kind: 'face', name: 'top' }, at: [1, 2, 3] } }), J({ angle: 12.5, offset: -3, dx: 0, dy: 1e-7, tiltX: 1e21, tiltY: -0 }),
  J({ slide: 2, slotDir: 45, ox: 1, oy: 2, flip: true, roll: 0.1, swing: 3, around: 4, along: 5, rise: 6 }), J({ pair: 'sc', inside: false, limits: { min: 0, max: 5 } }), J({ limits: { angle: { min: -1, max: 1 } }, rest: { angle: 0.5 } }), J({ rest: {} }), J({ limits: null, rest: 0 }), J({ type: undefined, angle: null }), J({ offset: 'x', angle: [1, 2], dx: { a: 1 } })];
for (const j of sj) { C('endsSig', { j }, () => H.endsSig(j)); C('valuesSig', { j }, () => H.valuesSig(j)); }

// readMotionStudies
const mj = (joint, extra = {}) => ({ joint, from: 0, to: 45, ...extra });
const raws = [undefined, null, 5, 'x', {}, [], [mj('j1')], [mj('j2', { name: 'Open' }), mj('j10', { name: '  Close \u0001 now  ' })], [mj('j1'), mj('x1'), mj('j'), mj('j1234567890'), mj('j123456789'), mj(5), null, 7, mj('j03', { name: '' })], [mj('j4', { name: 'a'.repeat(100) })],
  [mj('j5', { name: 'x\u007fy\u0085z' })], [mj('j6', { name: 5 })], [mj('j7', { name: '\ufeff\u00a0 pad \u2003' })], Array.from({ length: 40 }, (_, k) => mj('j' + (k + 1), { name: 'S' + k })), [mj('j1', { steps: 1000, duration: -3, tracks: [{ inst: 'i1', at: [1, 2, 3], name: 'n' }, { inst: 'zz' }] })], [mj('j1', { clearance: false, law: 'ease', limit: 3 })],
  [mj('j1', { stop: true })], [mj('j1', { stop: true, stopSets: true, stopIgnore: [['i1', 'i2'], ['i1'], ['i1', 'zz'], 'ab', ['i2', 'i1']] })], [mj('j1', { stop: 1, stopSets: true })], [mj('j1', { key: 'angle' })],
  [mj('j1', { video: { format: 'mp4', width: 1920, fps: 30, text: true } })], [mj('j1', { video: { format: 'avi', width: 'view', fps: 25, text: 1 } })], [mj('j1', { video: {} })], [mj('j1', { video: [] })], [mj('j1', { video: 'x' })], [mj('j1', { video: { width: 640, fps: 12 } })]];
for (const raw of raws) for (const at of [undefined, 0, 1, 2, -1, 1.5, '1', null, 100]) {
  if (at !== undefined && raw !== raws[7] && raw !== raws[13]) continue;
  C('readMotionStudies', { raw: raw === undefined ? null : raw, at: at === undefined ? null : at, instIds: ['i1', 'i2'] }, () => A.readMotionStudies(raw, at, ['i1', 'i2']));
}
for (const v of ['a', '  x  ', '\u0000\u001fab\u007f\u009f', 'é'.repeat(70), 5, null, undefined, '', '   ']) C('cleanStudyName', { v: v === undefined ? null : v }, () => MS.cleanStudyName(v));

process.stdout.write(JSON.stringify({ cases }, (k, v) => (v === undefined ? null : typeof v === 'number' && !Number.isFinite(v) ? null : v)));
rmSync(tmp, { recursive: true, force: true });
