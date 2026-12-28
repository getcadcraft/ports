// The Node oracle for sketch3d.js and sketch3d-arc.js (PartCraft 0.17.0): runs the modules as shipped on programs of
// calls chosen here (points, lines, splines, arcs and circles with every relation, solves and drags, over- and
// under-constrained sets, mirror and patterns, insert a control point, move and turn, the part-file reader with damaged
// files, rebuild with a model, path segments) and saves what they answered (`tests/data/sketch3d_oracle.json`);
// tests/sketch3d_oracle.rs replays every program against the Rust and compares at 1e-9.
//   node tests/sketch3d_oracle.mjs /path/to/partcraft-0.17.0/app tests/data/sketch3d_oracle.json
import { writeFileSync } from 'node:fs';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node sketch3d_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const S = await import(new URL('sketch3d.js', appDir).href);
const A = await import(new URL('sketch3d-arc.js', appDir).href);
const CRV = await import(new URL('nurbs/curve.js', appDir).href);

const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === 'function' ? undefined : x instanceof Set ? [...x].sort() : x)) ?? 'null');
const curveOut = (c) => ({ deg: c.deg, knots: c.knots, cvs: c.cvs, w: c.w ?? null });
const fin = (x) => (typeof x === 'number' && !Number.isFinite(x) ? null : x);
const sorted = (s) => [...s].sort();
const PI = Math.PI;

// ---- the arc functions on chosen inputs
const arcCases = [];
{
  const normals = [[0, 0, 1], [0, 0, -1], [1, 0, 0], [0, 1, 0], [1, 1, 1], [0.01, 0.01, 1], [0, 0, 0], [3, -2, 5], [0.015, -0.015, 0.99977]];
  for (const n of normals) arcCases.push({ fn: 'frameOfNormal', args: [n] });
  const turns = [[[1, 0, 0], [0, 0, 1], 0.5], [[1, 2, 3], [0, 1, 0], PI], [[1, 2, 3], [0.6, 0, 0.8], -2.2], [[0, 0, 0], [0, 0, 1], 1]];
  for (const t of turns) arcCases.push({ fn: 'turn', args: t });
  const sw = [[[0, 0, 0], [0, 0, 1], [1, 0, 0], [0, 1, 0]], [[0, 0, 0], [0, 0, 1], [1, 0, 0], [1, 0, 0]], [[0, 0, 0], [0, 0, 1], [1, 0, 0], [0, -1, 0]],
    [[1, 1, 1], [1, 1, 1], [2, 1, 1], [1, 2, 1]], [[0, 0, 0], [0, 0, 1], [1, 0, 0], [-1, 0, 0]], [[0, 0, 0], [0, 0, 0], [1, 0, 0], [0, 1, 0]],
    [[0, 0, 0], [0, 0, 1], [1, 1e-14, 0], [1, 0, 0]]];
  for (const a of sw) { arcCases.push({ fn: 'sweepOf', args: a }); arcCases.push({ fn: 'arcCurve', args: a }); }
  for (const [c, n, r] of [[[0, 0, 0], [0, 0, 1], 2], [[1, 2, 3], [1, 1, 0], 0.5], [[0, 0, 0], [0, 1, 0], 1e-3], [[0, 0, 0], [0, 0, 1], 0]]) arcCases.push({ fn: 'circleCurve', args: [c, n, r] });
  const t3 = [[[0, 0, 0], [2, 0, 0], [1, 1, 0]], [[0, 0, 0], [2, 0, 0], [1, -1, 0]], [[0, 0, 0], [1, 0, 0], [2, 0, 0]], [[0, 0, 0], [0, 0, 1], [0, 1, 0]],
    [[1, 2, 3], [4, 6, 3], [2, 5, 7]], [[0, 0, 0], [0, 0, 0], [1, 1, 1]], [[0, 0, 0], [1, 0, 0], [0.5, 1e-12, 0]]];
  for (const a of t3) arcCases.push({ fn: 'through3', args: a });
  for (const [c, n, r, a, b] of [[[0, 0, 0], [0, 0, 1], 1, null, null], [[0, 0, 0], [0, 0, 1], 1, [1, 0, 0], [0, 1, 0]], [[1, 1, 1], [1, 1, 0], 2, [3, 1, 1], [1, 1, -1]],
    [[0, 0, 0], [0, 0, 1], 1, [1, 0, 0], [1, 0, 0]], [[0, 0, 0], [0, 0, 1], 1, [0, 1, 0], [1, 0, 0]]]) arcCases.push({ fn: 'quarters', args: [c, n, r, a, b] });
}
const arcOut = arcCases.map((c) => {
  try {
    let r = A[c.fn](...c.args);
    if (c.fn === 'arcCurve' || c.fn === 'circleCurve') r = curveOut(r);
    return { ...c, out: enc(r) ?? null };
  } catch (e) { return { ...c, error: String(e.message) }; }
});

// ---- programs
// a big sketch is saved as its size and the sums of its coordinates
const snap = (sk) => (sk.points.length <= 60 ? enc(sk) : { n: sk.points.length, lines: sk.lines.length, constraints: sk.constraints.length, sum: [0, 1, 2].map((k) => sk.points.reduce((t, p) => t + p['xyz'[k]], 0)) });
function call(sk, env, name, a) {
  switch (name) {
    case 'addPoint': return S.addPoint(sk, a[0], a[1]);
    case 'addLine': return S.addLine(sk, a[0], a[1], a[2]);
    case 'addArc': return S.addArc(sk, a[0], a[1], a[2], a[3], { construction: !!a[4] });
    case 'addCircle': return S.addCircle(sk, a[0], a[1], a[2], { construction: !!a[3] });
    case 'addSpline': return S.addSpline(sk, a[0], a[1] || {});
    case 'addConstraint': return S.addConstraint(sk, a[0], a[1], a[2] || {});
    case 'setRoundKind': { const c = S.setRoundKind(sk, a[0], a[1]); return c ? enc(c) : null; }
    case 'remove': S.remove(sk, a[0]); return null;
    case 'insertControl': return enc(S.insertControl(sk, a[0]));
    case 'addMirror': return S.addMirror(sk, a[0], a[1], a[2]);
    case 'addPattern': return S.addPattern(sk, a[0], a[1]);
    case 'setPattern': return enc(S.setPattern(sk, a[0], a[1]));
    case 'freeCopy': return S.freeCopy(sk, a[0]);
    case 'unlinkPattern': S.unlinkPattern(sk, a[0]); return null;
    case 'syncCopies': S.syncCopies(sk); return null;
    case 'spacingFromDistance': return S.spacingFromDistance(sk, a[0], a[1]);
    case 'seat': S.seat(sk); return null;
    case 'solve': {
      const pin = a[0] ? new Map(a[0]) : null;
      const r = S.solveSketch3d(sk, pin ? { pin } : {});
      return { ok: r.ok, status: r.status, dof: r.dof, conflicts: r.conflicts, redundant: r.redundant, determined: sorted(r.determined), sk: snap(sk) };
    }
    case 'analyze': { const r = S.analyze(sk); return { dof: r.dof, conflicts: r.conflicts, redundant: r.redundant, determined: sorted(r.determined) }; }
    case 'transform': return enc(S.transform3d(sk, a[0], a[1]));
    case 'measure': return fin(S.measure(sk, a[0], a[1]));
    case 'curveGeometry': return enc(S.curveGeometry(sk, a[0]));
    case 'curveNurbs': return curveOut(S.curveNurbs(sk, a[0]));
    case 'curveLength': return fin(S.curveLength(sk, a[0]));
    case 'splineLength': return fin(S.splineLength(sk, a[0]));
    case 'splineCurve': return curveOut(S.splineCurve(sk, S.byId(sk, a[0])));
    case 'curvePoints': return enc(S.curvePoints(S.splineCurve(sk, S.byId(sk, a[0])), a[1]));
    case 'pathSegments': return enc(S.pathSegments(sk, a[0] ?? null).map((s) => ({ ...s, curve: s.curve ? curveOut(s.curve) : undefined })));
    case 'matchRefs': return enc(S.matchRefs(sk, a[0], a[1]));
    case 'valueOk': return S.valueOk(sk, a[0], a[1], a[2], a[3] ?? null);
    case 'roundKinds': return S.roundKinds(sk, a[0]);
    case 'defaultRoundKind': return S.defaultRoundKind(sk, a[0]);
    case 'holdsRadius': return S.holdsRadius(sk, a[0], a[1] ?? null);
    case 'kindOf': return S.kindOf(sk, a[0]);
    case 'copyIds': return sorted(S.copyIds(sk));
    case 'extent': return S.extent(sk);
    case 'clone': return enc(S.clone3d(sk));
    case 'rebuild': {
      const r = S.rebuild3d(sk, mkEnv(env));
      return { sketch: enc(r.sketch), lost: r.lost, ended: r.ended, solve: enc(r.solve) };
    }
    default: throw new Error('no op ' + name);
  }
}
// the model, for rebuild3d: tables in the case
function mkEnv(e) {
  return {
    point: (r) => { if (r.kind === 'ref') { const v = e.refs[r.feature]; if (!v) throw new Error('gone'); return v; } return [r.p[0] + e.shift, r.p[1], r.p[2]]; },
    edge: (r) => { if (r.at[0] < 0) throw new Error('gone'); if (r.at[0] === 0) return { type: e.edgeCurved ? 'arc' : 'line', a: e.line[0], b: e.line[1], at: [9, 9, 9] }; return { type: 'arc', a: [0, 0, 0], b: [1, 0, 0], at: r.at }; },
    plane: (r) => { if (r.kind === 'base') { const f = e.planes[r.name]; if (!f) throw new Error('gone'); return f; } if (r.kind === 'ref') { const f = e.planes[r.feature]; if (!f) throw new Error('gone'); return f; } throw new Error('gone'); },
    axis: (f) => { const v = e.axes[f]; if (!v) throw new Error('gone'); return v; },
    refPoint: () => [0, 0, 0],
  };
}
const readPlane = (r) => { if (!r || !['base', 'ref', 'face'].includes(r.kind)) throw new Error('plane'); return r; };
const goodName = (n) => typeof n === 'string' && n.length > 0 && n.length < 50;

const cases = [];
function program(name, ops, env = null) {
  const sk = S.newSketch3d(), out = [];
  for (const [op, ...a] of ops) {
    try { out.push(enc(call(sk, env, op, a)) ?? null); } catch (e) { out.push({ error: e.code ?? 'throw:' + e.message, data: e.data ?? null }); }
  }
  cases.push({ name, ops, env, out, sk: snap(sk) });
}
const P = (x, y, z, bind) => ['addPoint', [x, y, z], bind];
const C = (t, refs, extra) => ['addConstraint', t, refs, extra];
const plane = { kind: 'base', name: 'Front' };
const frameZ = { o: [0, 0, 0], n: [0, 0, 1] };
const frameX = { o: [1, 0, 0], n: [1, 0, 0] };

// 1. lines and points
program('box', [
  P(0, 0, 0), P(10, 0.3, 0.2), P(10.2, 8, 0.1), P(-0.2, 7.7, -0.3),
  ['addLine', 'P1', 'P2'], ['addLine', 'P2', 'P3'], ['addLine', 'P3', 'P4'], ['addLine', 'P4', 'P1'],
  C('fixed', ['P1']), C('alongx', ['L1']), C('alongy', ['L2']), C('alongx', ['L3']), C('alongy', ['L4']),
  C('distance', ['L1'], { value: 12 }), C('distance', ['L2'], { value: 9 }), ['analyze'], ['solve'], ['analyze'], ['measure', 'distance', ['L1']],
  ['extent'], ['kindOf', 'L2'], ['kindOf', 'P9'], ['kindOf', 'zz'],
]);
program('over and conflicting', [
  P(0, 0, 0), P(5, 1, 0), P(2, 6, 1), ['addLine', 'P1', 'P2'], ['addLine', 'P2', 'P3'], ['addLine', 'P3', 'P1'],
  C('fixed', ['P1']), C('distance', ['L1'], { value: 5 }), C('distance', ['L1'], { value: 7 }), C('equal', ['L1', 'L2']), C('perpendicular', ['L1', 'L2']),
  ['solve'], ['analyze'],
]);
program('redundant', [
  P(0, 0, 0), P(5, 1, 0), P(2, 6, 1), ['addLine', 'P1', 'P2'], ['addLine', 'P2', 'P3'], C('fixed', ['P1']), C('fixed', ['P2']), C('distance', ['L1'], { value: 5.1 }),
  C('parallel', ['L1', 'L2']), C('perpendicular', ['L1', 'L2']), ['solve'], ['analyze'],
]);
program('relations', [
  P(0, 0, 0), P(4, 1, 0), P(4.5, 5, 1), P(1, 4, 0.5), P(2, 2.5, 0.2), P(6, 0, 0), P(6, 3, 1),
  ['addLine', 'P1', 'P2'], ['addLine', 'P3', 'P4'], ['addLine', 'P6', 'P7'], ['addLine', 'P2', 'P3'],
  C('fixed', ['P1']), C('coincident', ['P5', 'P4']), C('midpoint', ['P5', 'L1']), C('online', ['P4', 'L1']),
  C('angle', ['L1', 'L4'], { value: 60 }), C('parallel', ['L2', 'L3']),
  C('equal', ['L1', 'L3']), C('distance', ['L1'], { value: 4 }), C('alongz', ['P6', 'P7']), C('angle', ['L1', 'L3'], { value: 90 }),
  ['solve'], ['analyze'], ['measure', 'angle', ['L1', 'L4']], ['measure', 'distance', ['P1', 'P5']],
]);
program('relations ok', [
  P(0, 0, 0), P(4, 0.3, 0.1), P(4.2, 3, 0.2), P(1, 2.5, 0.3), P(2.2, 0.4, 0.1), P(0, 2, 0.5), P(3, 5, 1),
  ['addLine', 'P1', 'P2'], ['addLine', 'P2', 'P3'], ['addLine', 'P1', 'P4'], ['addLine', 'P6', 'P7'],
  C('fixed', ['P1']), C('alongx', ['L1']), C('distance', ['L1'], { value: 4 }), C('perpendicular', ['L1', 'L2']), C('alongy', ['L2']), C('distance', ['L2'], { value: 3 }), C('midpoint', ['P5', 'L1']),
  C('angle', ['L3', 'L1'], { value: 60 }), C('distance', ['L3'], { value: 2 }), C('parallel', ['L4', 'L2']), C('equal', ['L4', 'L2']), C('coincident', ['P6', 'P4']),
  ['analyze'], ['solve'], ['analyze'], ['measure', 'angle', ['L3', 'L1']], ['solve', [['P7', [2, 8, 1]]]], ['solve', [['P2', [4, 1, 0]]]]]);
program('drag', [
  P(0, 0, 0), P(4, 0, 0), P(4, 3, 0), ['addLine', 'P1', 'P2'], ['addLine', 'P2', 'P3'], C('fixed', ['P1']), C('distance', ['L1'], { value: 4 }), C('distance', ['L2'], { value: 3 }), C('perpendicular', ['L1', 'L2']),
  ['solve', [['P3', [2, 5, 1]]]], ['solve', [['P2', [0, 4, 0]]]], ['solve', [['P3', [9, 9, 9]], ['P2', [4.5, 0.5, 0]]]], ['solve', [['P1', [1, 1, 1]]]], ['solve'],
]);
program('large held', (() => {
  const ops = [], n = 230;
  for (let i = 0; i < n; i++) ops.push(P(i, i % 4 === 0 ? 0 : 0.1, 0));
  for (let i = 1; i < n; i++) ops.push(['addLine', 'P' + i, 'P' + (i + 1)]);
  ops.push(C('fixed', ['P1']), C('fixed', ['P5'])); ops.push(C('fixed', ['P5']));
  for (let i = 1; i < 60; i++) { ops.push(C('alongx', ['L' + i])); ops.push(C('distance', ['L' + i], { value: 1 })); }
  ops.push(['analyze'], ['solve']);
  return ops;
})());
program('large sparse', (() => {
  const ops = [], n = 215;
  for (let i = 0; i < n; i++) ops.push(P(i, 0.01 * (i % 5), 0));
  for (let i = 1; i < n; i++) ops.push(['addLine', 'P' + i, 'P' + (i + 1)]);
  for (let i = 1; i < n; i++) { ops.push(C('alongx', ['L' + i])); ops.push(C('distance', ['L' + i], { value: 1 })); }
  ops.push(C('fixed', ['P1']));
  ops.push(['analyze']);
  return ops;
})());

// 2. arcs and circles
const arcBase = [P(0, 0, 0), P(3, 0, 0), P(0, 3, 0), P(5, 5, 0), P(8, 5, 1), ['addArc', 'P1', 'P2', 'P3', [0, 0, 1]], ['addCircle', 'P4', 2, [0, 0, 1]], ['addCircle', 'P5', 1, [0, 1, 1]]];
program('round basics', [...arcBase, ['curveGeometry', 'A1'], ['curveGeometry', 'O1'], ['curveGeometry', 'O9'], ['curveNurbs', 'A1'], ['curveNurbs', 'O2'], ['curveLength', 'A1'], ['curveLength', 'O1'],
  ['roundKinds', 'A1'], ['roundKinds', 'O1'], ['defaultRoundKind', 'A1'], ['defaultRoundKind', 'O1'], ['measure', 'radius', ['A1']], ['measure', 'diameter', ['O1']], ['measure', 'arclength', ['A1']],
  ['kindOf', 'A1'], ['kindOf', 'O2'], ['addArc', 'P1', 'P1', 'P2', [0, 0, 1]], ['addArc', 'P1', 'P2', 'P3', [0, 0, 0]], ['addCircle', 'P1', 0, [0, 0, 1]], ['addCircle', 'P9', 1, [0, 0, 1]],
  ['pathSegments'], ['pathSegments', ['A1']], ['valueOk', 'radius', ['A1'], 2], ['valueOk', 'radius', ['A1'], 0], ['valueOk', 'diameter', ['O1'], 3], ['valueOk', 'arclength', ['A1'], 4, null], ['valueOk', 'angle', [], 181], ['valueOk', 'distance', [], -1]]);
program('round dims', [...arcBase,
  C('fixed', ['P1']), C('fixed', ['P2']), C('radius', ['A1'], { value: 3.5 }), C('diameter', ['O1'], { value: 5 }), C('arclength', ['A1'], { value: 6 }), ['holdsRadius', 'A1'], ['holdsRadius', 'A1', 'C3'],
  ['valueOk', 'arclength', ['A1'], 30, null], ['valueOk', 'arclength', ['A1'], 20, 'C5'], C('radius', ['A1'], { value: -1 }), C('arclength', ['O1'], { value: 3 }),
  ['solve'], ['analyze'], ['setRoundKind', 'C3', 'diameter'], ['setRoundKind', 'C4', 'radius'], ['setRoundKind', 'C5', 'radius'], ['setRoundKind', 'C4', 'arclength'], ['setRoundKind', 'C9', 'radius'], ['solve']]);
program('round relations', [
  P(0, 0, 0), P(2, 0.1, 0), P(0.1, 2, 0), P(6, 0, 0), P(8, 0.2, 0.1), P(6, 2.1, 0), P(3, 3, 0), P(4, 2, 1), P(3, -1, 0),
  ['addArc', 'P1', 'P2', 'P3', [0, 0, 1]], ['addArc', 'P4', 'P5', 'P6', [0, 0.1, 1]], ['addCircle', 'P7', 1.2, [0, 0, 1]], ['addCircle', 'P1', 1, [0, 1, 0.2]], ['addLine', 'P8', 'P9'], ['addLine', 'P2', 'P8'],
  C('fixed', ['P1']), C('concentric', ['A1', 'O2']), C('equalradius', ['A1', 'O1']), C('oncurve', ['P8', 'A1']), C('tangent', ['L1', 'A1']), C('normalz', ['A1']), C('normalz', ['A2']), C('normalx', ['O2']),
  C('onplane', ['A2'], { plane, frame: frameZ }), C('onplane', ['P9'], { plane, frame: frameZ }), C('radius', ['A1'], { value: 2.5 }), C('tangent', ['A1', 'A2']),
  ['matchRefs', 'tangent', ['A1', 'A2']], ['matchRefs', 'tangent', ['L1', 'A1']], ['matchRefs', 'tangent', ['L1', 'O1']], ['solve'], ['analyze'], ['curveNurbs', 'A1'], ['pathSegments'],
]);
program('tangent arcs sharing an end', [
  P(0, 0, 0), P(1, 1, 0), P(2, 0, 0.1), P(3, -1, 0), P(2.5, -0.5, 0), ['addArc', 'P1', 'P2', 'P3', [0, 0, 1]], ['addArc', 'P4', 'P3', 'P5', [0, 0, 1]],
  ['matchRefs', 'tangent', ['A1', 'A2']], C('tangent', ['A1', 'A2']), C('fixed', ['P1']), C('fixed', ['P2']), ['solve'], ['analyze'],
]);
program('arclength follow', [
  P(0, 0, 0), P(2, 0, 0), P(0, 2, 0), ['addArc', 'P1', 'P2', 'P3', [0, 0, 1]], C('fixed', ['P1']), C('fixed', ['P2']), C('arclength', ['A1'], { value: 5 }), ['solve'], ['curveGeometry', 'A1'],
]);
program('hostile rounds', [
  P(0, 0, 0), P(1, 0, 0), P(0, 1, 0), ['addArc', 'P1', 'P2', 'P3', [0, 0, 1]], ['addArc', 'P1', 'P2', 'P3', [0, 0, 1]], ['addCircle', 'P1', 1e-12, [0, 0, 1]], ['addCircle', 'P1', 1e-8, [0, 0, 1e-13]],
  C('radius', ['A1'], { value: 0 }), C('radius', ['A1'], { value: 1e-7 }), C('diameter', ['A1'], { value: 1e-6 }), C('arclength', ['A1'], { value: 1e-7 }), C('radius', ['P1'], { value: 3 }), ['matchRefs', 'radius', []], ['matchRefs', 'nonsense', ['P1']],
  ['curveGeometry', 'A1'], ['remove', ['P2']], ['kindOf', 'A1'],
]);

// 3. splines
const splBase = [P(0, 0, 0), P(2, 3, 0.5), P(5, 4, 1), P(8, 1, 0), P(10, -2, 2), P(6, -4, 0)];
program('splines', [...splBase, ['addSpline', ['P1', 'P2', 'P3', 'P4', 'P5']], ['addSpline', ['P1', 'P2', 'P3'], { construction: true }], ['addSpline', ['P1', 'P3', 'P4', 'P5', 'P6'], { closed: true }], ['addSpline', ['P1', 'P1', 'P2']], ['addSpline', ['P1', 'P2']],
  ['splineCurve', 'S1'], ['splineCurve', 'S2'], ['splineCurve', 'S3'], ['splineLength', 'S1'], ['splineLength', 'S3'], ['curvePoints', 'S1', 6], ['curvePoints', 'S3', 4], ['pathSegments'], ['pathSegments', ['S2', 'S3']],
  ['matchRefs', 'distance', ['S1:1']], ['matchRefs', 'distance', [{ spline: 'S1', side: 2 }]], ['kindOf', 'S1:3'], ['kindOf', 'S1:4'], ['kindOf', 'S3:4'], ['kindOf', 'S3:5'],
  C('tangentend', ['S1:0', 'L1']), ['addLine', 'P1', 'P6'], C('tangentend', ['S1:0', 'L1']), C('tangentend', ['L1', 'S1:3']), C('tangentend', ['L1', 'S3:0']),
  ['insertControl', 'S1:1'], ['insertControl', 'S1:3'], ['insertControl', 'S3:2'], ['insertControl', 'S9:0'], ['analyze'], ['solve'], ['remove', ['S1:2']], ['remove', ['P1']],
]);
program('spline relations then insert', [
  ...splBase, ['addLine', 'P1', 'P6'], ['addSpline', ['P1', 'P2', 'P3', 'P4', 'P5']], C('tangentend', ['S1:0', 'L1']), C('distance', ['S1:1'], { value: 4 }), C('parallel', ['S1:2', 'L1']), C('alongx', ['S1:3']), C('angle', ['S1:3', 'L1'], { value: 30 }),
  ['insertControl', 'S1:3'], ['insertControl', 'S1:1'], ['clone'], ['solve'], ['remove', ['P3']], ['analyze'],
]);
program('remove web', [
  ...splBase, ['addLine', 'P1', 'P2'], ['addLine', 'P2', 'P3'], ['addArc', 'P4', 'P5', 'P6', [0, 0, 1]], ['addCircle', 'P4', 1, [0, 0, 1]], ['addSpline', ['P1', 'P2', 'P3', 'P4']],
  C('coincident', ['P1', 'P6']), C('distance', ['L1'], { value: 4 }), C('radius', ['A1'], { value: 2 }), ['remove', ['L2']], ['remove', ['P1']], ['remove', ['A1']], ['remove', ['O9']], ['remove', ['S1']], ['remove', ['C1', 'P5']],
]);

// 4. mirror and patterns
const quad = [P(1, 1, 0), P(3, 1, 0.5), P(3, 3, 0), P(1, 2.5, 1), ['addLine', 'P1', 'P2'], ['addLine', 'P2', 'P3'], ['addLine', 'P3', 'P4'], ['addSpline', ['P1', 'P2', 'P3', 'P4']]];
program('mirror', [...quad, ['addMirror', ['L1', 'L2'], plane, frameX], ['copyIds'], ['analyze'], ['solve'], ['kindOf', 'P5'], ['addMirror', ['P1'], plane, null], ['addMirror', ['P1'], null, frameX], ['addMirror', [], plane, frameX],
  ['addMirror', ['P6'], plane, frameX], ['addMirror', ['S1'], plane, { o: [2, 0, 0], n: [1, 1, 0] }], ['seat'], ['syncCopies'], ['freeCopy', ['L1']], ['unlinkPattern', 'N1'], ['analyze']]);
program('mirror drag', [...quad, ['addMirror', ['L1', 'L2', 'L3'], plane, frameX], C('fixed', ['P1']), ['solve', [['P3', [3.5, 3.5, 1]]]], ['solve'], ['analyze'], ['remove', ['P2']], ['solve']]);
program('mirror on plane', [P(1, 1, 0), P(1, 2, 0), P(1, 3, 0), ['addLine', 'P1', 'P2'], ['addLine', 'P2', 'P3'], ['addMirror', ['L1', 'L2'], plane, frameX], ['solve'], ['copyIds'], ['analyze']]);
program('linear pattern', [...quad,
  ['addPattern', ['L1', 'L2'], { kind: 'linear', dir: { kind: 'axis', axis: 0 }, n: 3, step: 5 }], ['solve'], ['analyze'], ['copyIds'],
  ['setPattern', 'N1', { n: 4 }], ['setPattern', 'N1', { n: 2 }], ['setPattern', 'N1', { step: -4 }], ['spacingFromDistance', ['P1', 'P5'], 6], ['spacingFromDistance', ['P1', 'P1'], 6], ['spacingFromDistance', ['P1', 'P5'], -6], ['solve'],
  ['setPattern', 'N9', { n: 2 }], ['setPattern', 'N1', { n: 1 }], ['setPattern', 'N1', { step: 0 }], ['setPattern', 'N1', { n: 1000 }], ['freeCopy', ['L4']], ['analyze'], ['unlinkPattern', 'N1'], ['analyze']]);
program('linear 2d pattern', [...quad,
  ['addPattern', ['L1', 'S1'], { kind: 'linear', dir: { kind: 'axis', axis: 0 }, n: 2, step: 5, dir2: { kind: 'axis', axis: 1 }, n2: 3, step2: -4 }], ['solve'], ['analyze'], ['setPattern', 'N1', { n2: 2 }], ['setPattern', 'N1', { n2: 4, n: 3 }],
  ['spacingFromDistance', ['P1', 'P9'], 5], ['spacingFromDistance', ['P1', 'P5'], 7], ['insertControl', 'S1:1'], ['solve'], ['remove', ['P1']], ['analyze']]);
program('linear pattern along a line', [...quad, ['addPattern', ['L1'], { kind: 'linear', dir: { kind: 'line', id: 'L3' }, n: 3, step: 2 }], ['addPattern', ['L2'], { kind: 'linear', dir: { kind: 'line', id: 'L1' }, n: 3, step: 2 }], ['solve'], ['analyze'], ['remove', ['L3']], ['analyze']]);
program('circular pattern', [...quad,
  ['addPattern', ['L1', 'L2'], { kind: 'circular', axis: { kind: 'axis', axis: 2 }, n: 4, angle: 360 }], ['solve'], ['analyze'], ['setPattern', 'N1', { n: 6 }], ['setPattern', 'N1', { angle: 90, total: false }], ['setPattern', 'N1', { angle: 90, total: true }], ['setPattern', 'N1', { angle: 400 }],
  ['setPattern', 'N1', { angle: 0 }], ['solve'], ['analyze'], ['copyIds']]);
program('circular pattern about a point and a line', [...quad, P(0, 0, 0), P(0, 0, 5), ['addLine', 'P5', 'P6'],
  ['addPattern', ['L1'], { kind: 'circular', axis: { kind: 'axis', axis: 1, through: 'P5' }, n: 3 }], ['addPattern', ['L2'], { kind: 'circular', axis: { kind: 'line', id: 'L4' }, n: 5, angle: 180, total: false }], ['solve'], ['analyze'],
  ['addPattern', ['L3'], { kind: 'circular', axis: { kind: 'axis', axis: 1, through: 'L1' }, n: 3 }], ['addPattern', ['L3'], { kind: 'circular', axis: { kind: 'axis', axis: 7 }, n: 3 }], ['addPattern', ['L3'], { kind: 'circular', axis: { kind: 'line', id: 'P1' }, n: 3 }],
  ['addPattern', ['L3'], { kind: 'circular', axis: { kind: 'edge', ref: { feature: 'F1' }, o: [0, 0, 0], d: [0, 0, 1] }, n: 3 }], ['addPattern', ['L3'], { kind: 'circular', axis: { kind: 'edge', ref: { feature: 'F1' }, o: [0, 0, 0], d: [0, 0, 2] }, n: 3 }],
  ['addPattern', ['L3'], { kind: 'linear', dir: { kind: 'edge', ref: { feature: 'F1' }, o: [0, 0, 0], d: [0, 0, 1] }, n: 3, step: 2 }], ['addPattern', ['L3'], { kind: 'bogus' }], ['addPattern', ['L3'], { kind: 'linear', dir: { kind: 'axis', axis: 0 }, n: 2.5, step: 1 }],
  ['addPattern', ['L3'], { kind: 'linear', dir: { kind: 'axis', axis: 0 }, n: 2, step: 1e7 }], ['addPattern', ['L3'], { kind: 'linear', dir: { kind: 'axis', axis: 0 }, n: 500, step: 1 }], ['remove', ['P5']], ['analyze'], ['solve']]);
program('circular pattern on an edge', [...quad, ['addPattern', ['L1', 'L2'], { kind: 'circular', axis: { kind: 'edge', ref: { feature: 'F1' }, o: [0, 0, 0], d: [0, 0, 1] }, n: 3 }], ['solve'], ['analyze'],
  ['addPattern', ['P3'], { kind: 'circular', axis: { kind: 'edge', ref: { faces: ['Fa', 'Fb'], at: [1, 2, 3] }, o: [1, 0, 0], d: [1, 0, 0] }, n: 4, angle: 270 }], ['solve'], ['analyze'], ['pathSegments']]);
program('copy of copy', [...quad, ['addMirror', ['L1'], plane, frameX], ['addPattern', ['P5'], { kind: 'linear', dir: { kind: 'axis', axis: 0 }, n: 2, step: 1 }], ['transform', ['P5'], { move: [1, 0, 0] }], ['transform', ['L1'], { move: [1, 0, 0] }], ['insertControl', 'S1:1'],
  ['addMirror', ['S1'], plane, frameX], ['insertControl', 'S1:1'], ['analyze'], ['solve']]);
program('many copies', [P(0, 0, 0), P(1, 0, 0), ['addLine', 'P1', 'P2'], ['addPattern', ['L1'], { kind: 'linear', dir: { kind: 'axis', axis: 1 }, n: 200, step: 1, dir2: { kind: 'axis', axis: 2 }, n2: 20, step2: 1 }], ['addPattern', ['L1'], { kind: 'linear', dir: { kind: 'axis', axis: 1 }, n: 200, step: 1, dir2: { kind: 'axis', axis: 2 }, n2: 6, step2: 1 }],
  ['addPattern', ['L1'], { kind: 'linear', dir: { kind: 'axis', axis: 1 }, n: 40, step: 1 }], ['setPattern', 'N1', { n: 200 }], ['setPattern', 'N1', { n: 5 }], ['analyze']]);

// 5. move and turn
const shape = [P(1, 0, 0), P(3, 0, 0), P(3, 2, 0), P(0, 4, 1), P(2, 5, 1), P(4, 4, 2), ['addLine', 'P1', 'P2'], ['addLine', 'P2', 'P3'], ['addArc', 'P4', 'P5', 'P6', [0, 0, 1]], ['addCircle', 'P3', 1, [0, 0, 1]], ['addSpline', ['P1', 'P3', 'P5']],
  C('fixed', ['P1']), C('alongx', ['L1']), C('distance', ['L1'], { value: 2 }), C('perpendicular', ['L1', 'L2']), C('onplane', ['P4'], { plane, frame: { o: [0, 0, 1], n: [0, 0, 1] } }), C('normalz', ['A1']), C('radius', ['A1'], { value: 3 }), C('coincident', ['P2', 'P5'])];
program('move', [...shape, ['transform', ['L1'], { move: [0, 1, 0] }], ['transform', ['A1'], { move: [1, 1, 1] }], ['transform', ['O1', 'P3'], { move: [0.5, 0, 0] }], ['transform', ['P1', 'P2', 'P3', 'P4', 'P5', 'P6'], { move: [1, 2, 3] }], ['transform', ['S1'], { move: [0, 0, 1] }], ['transform', [], { move: [1, 0, 0] }], ['transform', ['P1'], { move: [NaN, 0, 0] }], ['transform', ['P1'], { move: [1e308, 0, 0] }], ['analyze'], ['solve']]);
program('turn', [...shape, ['transform', ['A1'], { axis: { kind: 'axis', axis: 2 }, angle: 30 }], ['transform', ['L1', 'L2'], { axis: { kind: 'axis', axis: 0 }, through: 'P1', angle: 90 }], ['transform', ['O1'], { axis: { kind: 'axis', axis: 1 }, angle: 450 }],
  ['transform', ['P6'], { axis: { kind: 'axis', axis: 1 }, angle: -270 }], ['transform', ['P4', 'P5', 'P6'], { axis: { kind: 'line', id: 'L1' }, angle: 45 }], ['transform', ['P6'], { axis: { kind: 'line', id: 'L9' }, angle: 45 }], ['transform', ['P6'], { axis: { kind: 'edge', o: [0, 0, 0], d: [1, 1, 0] }, angle: 15.5 }],
  ['transform', ['P6'], { axis: { kind: 'edge', o: [0, 0, 0], d: [0, 0, 0] }, angle: 15.5 }], ['transform', ['P6'], { axis: { kind: 'axis', axis: 2 }, angle: 1e300 }], ['transform', ['P6'], { axis: { kind: 'axis', axis: 2 }, angle: NaN }], ['analyze'], ['solve']]);
program('turn with a bound point and copies', [...shape, P(0, 0, 0, { kind: 'origin' }), ['addMirror', ['L1'], plane, frameX], ['transform', ['P7'], { move: [1, 0, 0] }], ['transform', ['P8'], { move: [1, 0, 0] }], ['transform', ['L1'], { move: [1, 0, 0] }], ['analyze']]);

// 6. readers (a saved sketch, then damaged copies); filled in below
program('for reading', [...shape, ['addMirror', ['L1'], plane, frameX], ['addPattern', ['L2'], { kind: 'circular', axis: { kind: 'axis', axis: 2 }, n: 3 }], ['addPattern', ['P6'], { kind: 'linear', dir: { kind: 'axis', axis: 0 }, n: 2, step: 3, dir2: { kind: 'axis', axis: 1 }, n2: 2, step2: 3 }],
  P(1, 1, 1, { kind: 'corner', faces: ['F1', 'F2'], at: [0, 1, 2], p: [1, 1, 1] }), P(2, 2, 2, { kind: 'mid', faces: ['F1', 'F2'], at: [0, 1, 2] }), P(3, 3, 3, { kind: 'ref', feature: 'R1' }), ['solve']]);
const readCases = [];
{
  const base = cases.find((c) => c.name === 'for reading').sk;
  const mut = (f) => { const j = enc(base); f(j); return j; };
  const add = (name, j) => readCases.push({ name, input: j });
  add('good', base);
  add('empty', { points: [], lines: [], constraints: [] });
  add('null', null); add('array', []); add('no lines', { points: [], constraints: [] }); add('numbers', { points: 3, lines: [], constraints: [] });
  add('too many points', { points: Array.from({ length: 2001 }, (_, i) => ({ id: 'P' + (i + 1), x: 0, y: 0, z: 0 })), lines: [], constraints: [] });
  add('bad point id', mut((j) => { j.points[0].id = 'Q1'; })); add('zero point id', mut((j) => { j.points[0].id = 'P0'; })); add('long id', mut((j) => { j.points[0].id = 'P1234567890'; })); add('dup id', mut((j) => { j.points[1].id = 'P1'; }));
  add('far point', mut((j) => { j.points[0].x = 1e8; })); add('string coord', mut((j) => { j.points[0].y = '3'; }));
  add('bind undefined key', mut((j) => { j.points[0].bind = null; })); add('bad bind kind', mut((j) => { j.points[0].bind = { kind: 'hole' }; }));
  add('bad corner', mut((j) => { j.points[j.points.length - 3].bind.p = [1, 2]; })); add('bad faces', mut((j) => { j.points[j.points.length - 3].bind.faces = ['F1']; })); add('bad mid at', mut((j) => { j.points[j.points.length - 2].bind.at = [0, 1, 1e9]; }));
  add('ref no feature', mut((j) => { j.points[j.points.length - 1].bind = { kind: 'ref' }; }));
  add('same line ends', mut((j) => { j.lines[0].b = j.lines[0].a; })); add('line to a line', mut((j) => { j.lines[1].a = 'L1'; })); add('line missing end', mut((j) => { delete j.lines[0].a; }));
  add('spline degree', mut((j) => { j.splines[0].degree = 2; })); add('spline short', mut((j) => { j.splines[0].pts = ['P1', 'P2']; })); add('spline dup', mut((j) => { j.splines[0].pts = ['P1', 'P1', 'P2']; })); add('spline unknown point', mut((j) => { j.splines[0].pts[0] = 'P99'; }));
  add('splines not array', mut((j) => { j.splines = {}; }));
  add('arc normal', mut((j) => { j.arcs[0].n = [0, 0, 2]; })); add('arc same point', mut((j) => { j.arcs[0].a = j.arcs[0].c; })); add('arc id', mut((j) => { j.arcs[0].id = 'O1'; })); add('circle radius', mut((j) => { j.circles[0].r = 0; })); add('circle radius huge', mut((j) => { j.circles[0].r = 1e8; }));
  add('arcs not array', mut((j) => { j.arcs = 3; }));
  add('unknown relation', mut((j) => { j.constraints[0].type = 'wiggle'; })); add('proto relation', mut((j) => { j.constraints[0].type = 'toString'; })); add('refs not array', mut((j) => { j.constraints[0].refs = 'P1'; })); add('refs wrong kinds', mut((j) => { j.constraints[1].refs = ['P1']; }));
  add('negative value', mut((j) => { const c = j.constraints.find((x) => x.type === 'distance'); c.value = -1; })); add('angle too big', mut((j) => { const c = j.constraints.find((x) => x.type === 'distance'); c.type = 'angle'; c.refs = ['L1', 'L2']; c.value = 181; }));
  add('radius tiny', mut((j) => { const c = j.constraints.find((x) => x.type === 'radius'); c.value = 1e-7; })); add('no value', mut((j) => { const c = j.constraints.find((x) => x.type === 'radius'); delete c.value; }));
  add('fixed no at', mut((j) => { const c = j.constraints.find((x) => x.type === 'fixed'); delete c.at; })); add('fixed bad at', mut((j) => { const c = j.constraints.find((x) => x.type === 'fixed'); c.at = [1, 2, 'x']; }));
  add('tie no pattern', mut((j) => { const c = j.constraints.find((x) => x.type === 'mirror'); delete c.pattern; })); add('tie bad k', mut((j) => { const c = j.constraints.find((x) => x.type === 'offset'); c.k = 201; })); add('tie fractional', mut((j) => { const c = j.constraints.find((x) => x.type === 'offset'); c.k2 = 0.5; }));
  add('tie wrong pattern kind', mut((j) => { const c = j.constraints.find((x) => x.type === 'offset'); c.type = 'turned'; }));
  add('plane bad', mut((j) => { const c = j.constraints.find((x) => x.type === 'onplane'); c.plane = { kind: 'moon' }; })); add('frame bad', mut((j) => { const c = j.constraints.find((x) => x.type === 'onplane'); c.frame = { o: [0, 0, 0] }; }));
  add('patterns not array', mut((j) => { j.patterns = {}; })); add('pattern kind', mut((j) => { j.patterns[0].kind = 'spiral'; })); add('pattern no of', mut((j) => { j.patterns[0].of = []; })); add('pattern of unknown', mut((j) => { j.patterns[0].of[0] = 'P99'; }));
  add('pattern of dup', mut((j) => { j.patterns[1].of[1] = j.patterns[1].of[0]; })); add('pattern id', mut((j) => { j.patterns[0].id = 'M1'; })); add('pattern count', mut((j) => { j.patterns[1].n = 1; })); add('pattern angle', mut((j) => { j.patterns[1].angle = 0; }));
  add('pattern axis', mut((j) => { j.patterns[1].axis = { kind: 'axis', axis: 5 }; })); add('pattern axis missing', mut((j) => { delete j.patterns[1].axis; })); add('pattern dir line', mut((j) => { j.patterns[2].dir = { kind: 'line', id: 'L1' }; }));
  add('pattern dir missing', mut((j) => { delete j.patterns[2].dir; })); add('pattern copy at', mut((j) => { j.patterns[0].copies[0].at = [1]; })); add('pattern copy at big', mut((j) => { j.patterns[1].copies[0].at = [201, 0]; })); add('pattern copy ids', mut((j) => { j.patterns[0].copies[0].ids = []; }));
  add('pattern copy kind', mut((j) => { j.patterns[0].copies[0].ids[0] = 'P1'; })); add('pattern plane', mut((j) => { j.patterns[0].plane = { kind: 'moon' }; })); add('pattern copies not array', mut((j) => { j.patterns[0].copies = 4; }));
  add('edge axis', mut((j) => { j.patterns[1].axis = { kind: 'edge', ref: { feature: 'F1' }, o: [0, 0, 0], d: [0, 0, 1] }; }));
  add('edge axis faces', mut((j) => { j.patterns[1].axis = { kind: 'edge', ref: { faces: ['Fa', 'Fb'], at: [1, 2, 3], lines: [null, 'x'] }, o: [0, 0, 0], d: [0, 0, 1] }; }));
  add('edge axis bad lines', mut((j) => { j.patterns[1].axis = { kind: 'edge', ref: { faces: ['Fa', 'Fb'], at: [1, 2, 3], lines: [1, 'x'] }, o: [0, 0, 0], d: [0, 0, 1] }; }));
  add('edge axis no ref', mut((j) => { j.patterns[1].axis = { kind: 'edge', ref: {}, o: [0, 0, 0], d: [0, 0, 1] }; }));
  add('edge axis not unit', mut((j) => { j.patterns[1].axis = { kind: 'edge', ref: { feature: 'F1' }, o: [0, 0, 0], d: [0, 0, 3] }; }));
  add('extra keys kept out', mut((j) => { j.points[0].extra = 1; j.lines[0].construction = 'yes'; j.lines[1].construction = true; }));
}
const reads = readCases.map((r) => {
  let out;
  try { out = S.readSketch3d(r.input, { readPlane, goodName }); } catch (e) { out = { threw: String(e.message) }; }
  return { ...r, out: enc(out) ?? null };
});

// 7. rebuild with a model
const env = { refs: { R1: [7, 8, 9] }, shift: 0.25, line: [[0, 0, 0], [0, 0, 4]], edgeCurved: false, planes: { Front: { o: [0, 0, 0], n: [0, 0, 1] }, Right: { o: [2, 0, 0], n: [1, 0, 0] }, F9: { o: [0, 0, 5], n: [0, 0, 1] } }, axes: { F1: { o: [1, 1, 0], d: [0, 0, -1] } } };
program('rebuild', [...quad, P(0, 0, 0, { kind: 'origin' }), P(1, 1, 1, { kind: 'corner', faces: ['F1', 'F2'], at: [1, 2, 3], p: [1, 1, 1] }), P(2, 2, 2, { kind: 'mid', faces: ['F1', 'F2'], at: [0, 1, 2] }), P(3, 3, 3, { kind: 'mid', faces: ['F1', 'F2'], at: [5, 1, 2] }), P(3, 3, 3, { kind: 'ref', feature: 'R1' }), P(3, 3, 3, { kind: 'ref', feature: 'R7' }),
  C('onplane', ['P1'], { plane: { kind: 'base', name: 'Right' } }), C('onplane', ['P2'], { plane: { kind: 'ref', feature: 'F9' } }), C('onplane', ['P3'], { plane: { kind: 'face', name: 'F' } }),
  ['addPattern', ['L1'], { kind: 'circular', axis: { kind: 'edge', ref: { feature: 'F1' }, o: [0, 0, 0], d: [0, 0, 1] }, n: 3 }], ['addPattern', ['L2'], { kind: 'circular', axis: { kind: 'edge', ref: { faces: ['Fa', 'Fb'], at: [0, 2, 3] }, o: [0, 0, 0], d: [0, 0, 1] }, n: 3 }],
  ['rebuild']], env);
program('rebuild ends axes', [...quad, ['addPattern', ['L1'], { kind: 'circular', axis: { kind: 'edge', ref: { feature: 'F8' }, o: [0, 0, 0], d: [0, 0, 1] }, n: 3 }], ['addPattern', ['L2'], { kind: 'circular', axis: { kind: 'edge', ref: { faces: ['Fa', 'Fb'], at: [0, 2, 3] }, o: [0, 0, 0], d: [0, 0, 1] }, n: 3 }],
  ['addPattern', ['L3'], { kind: 'circular', axis: { kind: 'edge', ref: { faces: ['Fa', 'Fb'], at: [-1, 2, 3] }, o: [0, 0, 0], d: [0, 0, 1] }, n: 3 }], ['rebuild']], { ...env, edgeCurved: true });
program('rebuild short axis', [...quad, ['addPattern', ['L1'], { kind: 'circular', axis: { kind: 'edge', ref: { faces: ['Fa', 'Fb'], at: [0, 2, 3] }, o: [0, 0, 0], d: [0, 0, 1] }, n: 3 }], ['rebuild']], { ...env, line: [[1, 1, 1], [1, 1, 1]] });

// 8. facingAxis and deps3d
const facing = [];
for (const n of [[0, 0, 1], [1, 0, 0], [0, 1, 0], [1, 1, 1], [0.7, 0.71, 0], [0, 0, 0], [-1, -2, 0.5], [0.5, 0.5, 0.7071]]) for (const had of [null, 0, 1, 2]) for (const margin of [5, 0, 30]) facing.push({ n, had, margin, out: S.facingAxis(n, had, margin) });
const depsIn = [
  { points: [{ bind: { kind: 'ref', feature: 'R1' } }, { bind: { faces: ['A', 'B'] } }, { x: 1 }], constraints: [{ plane: { kind: 'ref', feature: 'F2' } }, { plane: { kind: 'face', feature: 'F3', name: 'N1' } }, { plane: { kind: 'face', name: 'N2' } }, {}] },
  {}, { points: null }, { points: [], constraints: [{ plane: { kind: 'base', name: 'Front' } }] },
];
const names = (n) => (n === 'A' ? ['FA'] : n === 'B' ? ['FB', 'FA'] : n === 'N1' ? ['F3', 'F9'] : n === 'N2' ? ['F7'] : []);
const deps = depsIn.map((d) => ({ input: d, out: S.deps3d(d, names) }));

writeFileSync(outArg, JSON.stringify({ app: 'partcraft-0.17.0', arcOut, cases, reads, facing, deps }));
console.log('ok', cases.length, 'programs', reads.length, 'reads');
