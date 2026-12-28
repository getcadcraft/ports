// The Node oracle for sheet-loft.js of PartCraft 0.17.0 (profiles, matching, the wall and its development; no kernel).
// Writes tests/data/sheet_loft_oracle.json for tests/sheet_loft_oracle.rs.
//   node tests/asm_sheet_loft_oracle.mjs <0.17.0 app dir> tests/data/sheet_loft_oracle.json
import { setup, withExports } from './fp19b/common.mjs';
const { run, save, appDir } = await setup(process.argv);
const L = await withExports(appDir, 'sheet-loft.js', ['ears', 'shares', 'matchKnots', 'cutOut', 'pointAlong', 'lengthOf']);
const TAU = 2 * Math.PI;
const sk = (items) => { const entities = []; let n = 0; const pt = (p) => { const id = 'p' + n++; entities.push({ id, type: 'point', x: p[0], y: p[1] }); return id; };
  for (const it of items) { if (it[0] === 'l') entities.push({ id: 'e' + n++, type: 'line', p1: pt(it[1]), p2: pt(it[2]) }); else if (it[0] === 'c') entities.push({ id: 'e' + n++, type: 'circle', c: pt(it[1]), r: it[2] }); else if (it[0] === 'a') entities.push({ id: 'e' + n++, type: 'arc', c: pt(it[1]), s: pt(it[2]), e: pt(it[3]) }); else if (it[0] === 'k') entities.push({ id: 'e' + n++, type: 'line', construction: true, p1: pt(it[1]), p2: pt(it[2]) }); else if (it[0] === 'e') entities.push({ id: 'e' + n++, type: 'ellipse' }); }
  return { entities }; };
const rect = (x, y, w, h) => [['l', [x, y], [x + w, y]], ['l', [x + w, y], [x + w, y + h]], ['l', [x + w, y + h], [x, y + h]], ['l', [x, y + h], [x, y]]];
const fr = (z, tilt = 0, dx = 0) => ({ o: [dx, 0, z], x: [1, 0, 0], y: [0, Math.cos(tilt), Math.sin(tilt)], n: [0, -Math.sin(tilt), Math.cos(tilt)] });
const sketches = {
  rect40: sk(rect(-20, -10, 40, 20)), rect24: sk(rect(-12, -6, 24, 12)), rect30: sk(rect(-15, -8, 30, 16)),
  circle: sk([['c', [0, 0], 15]]), circle2: sk([['c', [0, 0], 9]]),
  openL: sk([['l', [0, 0], [30, 0]], ['l', [30, 0], [30, 20]]]), openL2: sk([['l', [0, 0], [26, 0]], ['l', [26, 0], [26, 14]]]),
  line: sk([['l', [0, 0], [30, 0]]]), line2: sk([['l', [0, 0], [24, 0]]]),
  arc: sk([['a', [0, 0], [15, 0], [-15, 0]]]), arcLine: sk([['l', [-15, 0], [-15, -10]], ['a', [0, 0], [15, 0], [-15, 0]]]),
  three: sk([['l', [0, 0], [20, 0]], ['l', [20, 0], [20, 10]], ['l', [20, 10], [40, 10]]]),
  ell: sk([['e']]), empty: sk([]), branch: sk([['l', [0, 0], [10, 0]], ['l', [10, 0], [20, 5]], ['l', [10, 0], [20, -5]]]),
  constr: sk([...rect(0, 0, 10, 10), ['k', [0, 0], [9, 9]]]), shape2: sk([...rect(-20, -10, 40, 20), ['c', [0, 0], 3]]),
};
for (const [k, s] of Object.entries(sketches)) if (k !== 'ell') for (const [z, tilt] of [[0, 0], [20, 0.3]]) run('loftProfile', { k, sk: s, frame: fr(z, tilt), tol: 0.2 }, () => {
  let p = L.loftProfile(s, fr(z, tilt), 0.2);
  return { closed: p.closed, plane: p.plane, segs: p.segs.map((g) => ({ type: g.type, len: g.len, r: g.r ?? null, pts: [0, 0.25, 0.5, 0.8, 1].map((f) => g.at(f)) })) };
});
const prof = (k, z, tilt) => L.loftProfile(sketches[k], fr(z, tilt), 0.2);
for (const k of ['rect40', 'circle', 'openL', 'arcLine']) { const p = prof(k, 0, 0); for (const sh of [0, 0.13, 0.5, 0.77]) { run('loftPointAt', { k, sk: sketches[k], sh }, () => L.loftPointAt(p, sh)); const q = L.loftPointAt(p, sh); run('loftShareOf', { k, sk: sketches[k], q }, () => L.loftShareOf(p, [q[0] + 0.001, q[1] - 0.002, q[2] + 0.5])); } }
const th = 1.5;
const base = { id: 'L1', tol: 0.5, t: th, r: 2, reverse: false, formed: false, relief: 4 };
const allow = (theta) => ({ ba: theta * (2 + 0.4 * th), deduction: 0.1 * theta, from: 'k' });
const segCount = (theta) => Math.max(2, Math.ceil(theta / 0.2));
const summary = (o) => ({ panels: o.panels, bends: o.bends, verts: o.verts, tris: o.tris, faceID: o.faceID, surfs: o.surfs, outline: o.outline, chords: o.chords, fans: o.fans, reliefs: o.reliefs, closed: o.closed });
const build = (a, b, opts, ta = [0, 0], tb = [20, 0.3]) => {
  const input = { a, b, ska: sketches[a], skb: sketches[b], fa: fr(...ta), fb: fr(...tb), opts: { ...opts } };
  run('buildLoft', input, () => summary(L.buildLoft(prof2(a, ta), prof2(b, tb), { ...opts, allow, segCount })));
};
const prof2 = (k, [z, tilt]) => L.loftProfile(sketches[k], fr(z, tilt), 0.2);
const closedOpts = { ...base, seam: { at: 0.1, gap: 1 } };
build('rect40', 'rect24', closedOpts);
build('rect40', 'rect24', { ...closedOpts, tol: 2 }, [0, 0], [20, 0]);
build('rect40', 'rect24', { ...closedOpts, formed: true });
build('rect40', 'rect30', { ...closedOpts, reverse: true, flipB: true, startB: 0.3 });
build('rect40', 'circle2', { ...closedOpts, tol: 1 });
build('circle', 'circle2', { ...closedOpts, tol: 1 });
build('circle', 'rect24', { ...closedOpts, tol: 1.5 });
build('rect40', 'rect24', { ...base, seam: null });
build('rect40', 'rect24', { ...base, seam: { at: 0, gap: 0 } });
build('rect40', 'rect24', { ...base, seam: { at: 0, gap: 90 } });
build('openL', 'openL2', base);
build('openL', 'openL2', { ...base, reverse: true });
build('openL', 'openL2', { ...base, startA: 0.7, startB: 0.2, flipB: false });
build('openL', 'openL2', { ...base, formed: true });
build('openL', 'openL2', { ...base, tol: 0.1, relief: 6, r: 3 });
build('line', 'line2', base);
build('line', 'line2', base, [0, 0], [20, 0]);
build('line', 'line2', base, [0, 0], [0, 0]);
build('line', 'line2', { ...base, t: 30 });
build('arc', 'line', base);
build('arc', 'line2', { ...base, tol: 0.2 });
build('arcLine', 'openL2', base);
build('arcLine', 'three', base);
build('three', 'openL', base);
build('three', 'openL2', { ...base, tol: 1 });
build('openL', 'rect24', base);
build('rect40', 'openL2', closedOpts);
build('openL', 'arc', { ...base, tol: 0.05 }, [0, 0], [25, 0.5]);
build('arc', 'arc', { ...base, tol: 0.05 }, [0, 0], [15, 0.5]);
build('openL', 'openL2', { ...base, r: 0.5, t: 0.5 }, [0, 0], [10, 1.2]);
build('openL', 'openL2', { ...base }, [0, 0], [10, 3.0]);
build('openL', 'openL2', { ...base }, [0, 0], [3, 0.2]);
// a sweep of pairs, heights and sheets, to reach the successful builds of every kind
for (const [a, b] of [['rect40', 'rect24'], ['rect40', 'rect30'], ['circle', 'circle2'], ['circle', 'rect24'], ['rect40', 'circle2'], ['openL', 'openL2'], ['arc', 'line'], ['arcLine', 'three'], ['three', 'openL'], ['arc', 'arc'], ['line', 'arc']])
  for (const z of [40]) for (const [t, r] of [[1, 1]]) for (const tilt of [0.25]) {
    const o = { ...base, t, r, tol: a.startsWith('circle') || b.startsWith('circle') || a === 'arc' || b === 'arc' ? 1.5 : 0.5, relief: 3, seam: { at: 0.15, gap: 1 } };
    build(a, b, o, [0, 0], [z, tilt]);
  }
// the helpers
for (const poly of [[[0, 0], [4, 0], [4, 4], [0, 4]], [[0, 0], [4, 0], [4, 4], [2, 1], [0, 4]], [[0, 0], [0, 4], [4, 4], [4, 0]], [[0, 0], [5, 0], [5, 1], [1, 1], [1, 5], [0, 5]], [[0, 0], [1, 0], [2, 0], [2, 2]], [[0, 0], [2, 2], [0, 2]]]) run('ears', { poly }, () => L.ears(poly));
for (const loop of [[[0, 0], [4, 0], [4, 4], [0, 4]], [[0, 0], [4, 4], [4, 0], [0, 4]], [[0, 0], [6, 0], [6, 6], [3, -2], [0, 6]], [[0, 0], [1, 0], [1, 1]]]) for (const eps of [1e-6, 0.5]) run('crossesItself', { loop, eps }, () => L.crossesItself(loop, eps));
for (const [k, f0, f1, tol] of [['arc', 0, 1, 0.5], ['arc', 0, 1, 0.01], ['arc', 0.2, 0.6, 0.1], ['rect40', 0, 1, 0.5], ['circle', 0, 1, 0.3]]) { const g = prof(k, 0, 0).segs[0]; run('chordCount', { k, sk: sketches[k], f0, f1, tol }, () => L.chordCount(g, f0, f1, tol)); }
const spl = { entities: [{ id: 'a', type: 'point', x: 0, y: 0 }, { id: 'b', type: 'point', x: 10, y: 8 }, { id: 'c', type: 'point', x: 20, y: -4 }, { id: 'd', type: 'point', x: 30, y: 2 }, { id: 's', type: 'spline', pts: ['a', 'b', 'c', 'd'] }] };
run('loftProfileSpline', { sk: spl }, () => { const p = L.loftProfile(spl, fr(0, 0), 0.2); return { closed: p.closed, segs: p.segs.map((g) => ({ type: g.type, len: g.len, pts: [0, 0.3, 1].map((f) => g.at(f)) })) }; });
save();
