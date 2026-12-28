// The Node oracle for sheet-roll.js (the contour roll's chain, section, unrolling, flat maps and matcher) of PartCraft
// 0.17.0. Writes tests/data/sheet_roll_oracle.json, which tests/sheet_roll_oracle.rs replays.
//   node tests/asm_sheet_roll_oracle.mjs <0.17.0 app dir> tests/data/sheet_roll_oracle.json
import { setup, withExports } from './fp19b/common.mjs';
const { run, save, imp, appDir } = await setup(process.argv);
const RX = await withExports(appDir, 'sheet-roll.js', ['acrossSeam']);
const R = await imp('sheet-roll.js'), V = await imp('vec.js');
const TAU = 2 * Math.PI;
// a sketch from a list of pieces: ['l', [x,y], [x,y]] or ['a', centre, start, end]
const sketch = (items, extra = []) => {
  const entities = []; let n = 0;
  const pt = (p) => { const id = 'p' + n++; entities.push({ id, type: 'point', x: p[0], y: p[1] }); return id; };
  for (const it of items) {
    if (it[0] === 'l') entities.push({ id: 'e' + n++, type: 'line', p1: pt(it[1]), p2: pt(it[2]) });
    else if (it[0] === 'a') entities.push({ id: 'e' + n++, type: 'arc', c: pt(it[1]), s: pt(it[2]), e: pt(it[3]) });
    else if (it[0] === 'c') entities.push({ id: 'e' + n++, type: 'circle', c: pt(it[1]), r: it[2] });
    else if (it[0] === 's') entities.push({ id: 'e' + n++, type: 'spline', pts: [] });
    else if (it[0] === 'k') entities.push({ id: 'e' + n++, type: 'line', construction: true, p1: pt(it[1]), p2: pt(it[2]) });
  }
  return { entities: [...entities, ...extra] };
};
const sketches = {
  line: sketch([['l', [10, 0], [10, 30]]]),
  two: sketch([['l', [10, 0], [10, 20]], ['l', [10, 20], [25, 20]]]),
  twoRev: sketch([['l', [25, 20], [10, 20]], ['l', [10, 0], [10, 20]]]),
  three: sketch([['l', [10, 0], [10, 20]], ['l', [10, 20], [25, 20]], ['l', [25, 20], [25, 40]]]),
  lean: sketch([['l', [10, 0], [30, 25]]]),
  arc: sketch([['a', [0, 0], [20, 0], [0, 20]]]),
  arcLine: sketch([['l', [40, 0], [20, 0]], ['a', [0, 0], [20, 0], [0, 20]], ['l', [0, 20], [0, 40]]]),
  arcFar: sketch([['l', [10, 10], [10, 30]], ['a', [20, 30], [10, 30], [20, 40]]]),
  sCurve: sketch([['l', [10, 0], [10, 15]], ['l', [10, 15], [20, 25]], ['l', [20, 25], [20, 45]]]),
  closed: sketch([['l', [10, 0], [20, 0]], ['l', [20, 0], [20, 10]], ['l', [20, 10], [10, 0]]]),
  branch: sketch([['l', [10, 0], [10, 20]], ['l', [10, 20], [25, 20]], ['l', [10, 20], [0, 30]]]),
  split: sketch([['l', [10, 0], [10, 20]], ['l', [30, 0], [30, 20]]]),
  circle: sketch([['c', [10, 10], 5]]),
  spline: sketch([['s']]),
  empty: sketch([]),
  zero: sketch([['l', [3, 3], [3, 3]]]),
  constr: sketch([['k', [0, 0], [0, 50]], ['l', [10, 0], [10, 30]]]),
  fold: sketch([['l', [10, 0], [10, 20]], ['l', [10, 20], [10, 5]]]),
  tight: sketch([['l', [10, 0], [10, 20]], ['l', [10, 20], [10.3, 20.2]]]),
  straight: sketch([['l', [10, 0], [10, 20]], ['l', [10, 20], [10, 40]]]),
  cross: sketch([['l', [-5, 0], [10, 20]]]),
  touch: sketch([['l', [0, 0], [0, 20]]]),
};
const clean = (ps) => ps.map((p) => ({ ...p }));
for (const [k, sk] of Object.entries(sketches)) run('sketchChain', { k, sk }, () => R.sketchChain(sk));
// the rest of the pipeline, on those sketches that make a chain; axes: along y through the origin (the sketch's x is the distance), along x
const axes = [{ o2: [0, 0], d2: [0, 1] }, { o2: [0, -5], d2: [1, 0] }];
const ok = ['line', 'two', 'twoRev', 'three', 'lean', 'arc', 'arcLine', 'arcFar', 'sCurve', 'straight', 'fold', 'tight', 'cross', 'touch', 'constr'];
const allow = (th) => (theta, ri) => ({ ba: theta * (ri + 0.4 * th), deduction: 0.1 * theta, from: 'k' });
const chains = [];
for (const k of ok) for (const ax of axes) {
  const input = { k, sk: sketches[k], ...ax };
  let chain; try { chain = R.sketchChain(sketches[k]); } catch (e) { continue; }
  run('toMeridian', input, () => R.toMeridian(chain, ax.o2, ax.d2));
  let mer; try { mer = R.toMeridian(chain, ax.o2, ax.d2); } catch (e) { continue; }
  run('defaultSide', input, () => R.defaultSide(mer));
  chains.push({ k, ax, mer, sk: sketches[k] });
}
const secs = [];
for (const c of chains) {
  const base = R.defaultSide(c.mer);
  for (const side of [base, -base]) for (const [r, th] of [[2, 1], [1, 2.5]]) {
    const input = { k: c.k, mer: clean(c.mer), side, r, th };
    run('filletChain', input, () => R.filletChain(c.mer, { side, r, th }));
    let drawn; try { drawn = R.filletChain(c.mer, { side, r, th }); } catch (e) { continue; }
    for (const kk of [0.5]) for (const res of [64]) {
      const inp2 = { ...input, kk, res };
      const sec = (() => { try { return R.thickSection(drawn, { side, th, k: kk, allow: allow(th), res }); } catch (e) { return { err: e }; } })();
      run('thickSection', inp2, () => { if (sec.err) throw sec.err; return { total: sec.total, minX: sec.minX, loop: sec.loop, pieces: sec.pieces.map((p) => ({ a: p.a, b: p.b, neutral: p.neutral, len: p.len, s0: p.s0, ri: p.ri, theta: p.theta, nx: p.nx ?? null, corner: p.corner, al: p.al })) }; });
      if (sec.err) continue;
      secs.push({ sec, side, th, k: c.k, kk, res });
      for (const [mode, ur, ul] of [['middle', 0, 0], ['radius', 17, 0], ['length', 0, 90]]) for (const theta of [Math.PI / 2]) {
        run('unrollOf', { k: c.k, mer: clean(c.mer), side, r, th, kk, res, mode, ur, ul, theta }, () => R.unrollOf(sec, { mode, unrollR: ur, unrollL: ul, theta, th, allow: allow(th) }));
      }
    }
  }
}
// the flat maps and the matcher, on rolls built from the sections
const frames = (un) => (un.kind === 'cone' ? [{ fo: [30, 5], turn: 1 }, { fo: [0, 0], turn: -1 }] : [{ fo: [12, -3], across: [1, 0], along: [0, 1], y0: 0, yd: 1 }, { fo: [0, 4], across: [0, 1], along: [-1, 0], y0: 2, yd: -1 }]);
const unrolls = [];
for (const s of secs) {
  if (s.res !== 64 || s.kk !== 0.5) continue;
  for (const phi of [Math.PI / 2, 4.0]) {
    let un; try { un = R.unrollOf(s.sec, { mode: 'middle', unrollR: 0, unrollL: 0, theta: phi, th: s.th, allow: allow(s.th) }); } catch (e) { continue; }
    for (const frame of frames(un)) {
      const pc = { un, frame, total: s.sec.total, phi, cuts: s.sec.pieces.map((p) => ({ a: p.a, b: p.b, s0: p.s0, len: p.len, corner: p.corner })), side: s.side, aDrawn: true, nseg: 24, closed: false, g: { o: [1, 2, 3], a: [0, 0, 1], er: [1, 0, 0], et: [0, 1, 0] } };
      unrolls.push({ pc, s });
    }
  }
}
const seen = new Set();
const pcs = unrolls.filter((u) => { const key = JSON.stringify([u.pc.un.kind, u.pc.frame, u.pc.phi, u.s.k, u.s.side]); if (seen.has(key)) return false; seen.add(key); return true; });
for (const { pc, s } of pcs.slice(0, 18)) {
  const lite = { un: pc.un, frame: pc.frame, total: pc.total, phi: pc.phi, cuts: pc.cuts.map((c) => ({ s0: c.s0 })) };
  const base = { k: s.k, pc: lite };
  for (const [phi, y] of [[0, 0], [pc.phi, pc.total], [pc.phi / 3, pc.total / 4], [0.2, pc.total * 0.9]]) {
    run('rollFlat', { ...base, phi, y }, () => R.rollFlat(pc, phi, y));
    const p = R.rollFlat(pc, phi, y);
    run('rollUnflat', { ...base, p }, () => R.rollUnflat(pc, p));
  }
  run('rollKeyPoints', base, () => R.rollKeyPoints(pc));
  for (const [p, q] of [[[40, 0], [41, 0]], [[5, 0], [5, 0]], [[3, pc.total], [4, pc.total]], [[3, pc.total / 2], [4, pc.total / 2]], [[3, 0], [4, 5]]])
    run('rollCircle', { ...base, p, q }, () => R.rollCircle(pc, p, q));
  run('rollSpot', { pc: { g: pc.g, phi: pc.phi, cuts: pc.cuts } }, () => R.rollSpot(pc));
}
// the matcher: triangles lying on face A, off it, and across the rip of a closed tube
const space = (g, phi, x, y) => { const er = V.add(V.mul(g.er, Math.cos(phi)), V.mul(g.et, Math.sin(phi))); return V.add(V.add(g.o, V.mul(g.a, y)), V.mul(er, x)); };
const cases = [];
for (const { pc, s } of pcs) {
  if (cases.length >= 36) break;
  for (const aDrawn of [true, false]) for (const closed of [false, true]) {
    if (closed && pc.phi < 4) continue;
    const q = { ...pc, aDrawn, closed, phi: closed ? TAU - 0.1 : pc.phi };
    q.un = pc.un;
    const faces = q.cuts.map((c) => (aDrawn ? c.a : c.b));
    const ptsOn = [];
    faces.forEach((f, i) => { for (const fr of [0.2, 0.5, 0.8]) { const pt = f.type === 'line' ? [f.a[0] + (f.b[0] - f.a[0]) * fr, f.a[1] + (f.b[1] - f.a[1]) * fr] : [f.c[0] + f.r * Math.cos(f.a0 + f.sw * fr), f.c[1] + f.r * Math.sin(f.a0 + f.sw * fr)]; ptsOn.push(pt); } });
    const ph = [0.05, q.phi / 2, q.phi - 0.02, q.phi + 0.5, TAU - 0.04];
    for (const [x, y] of ptsOn.slice(0, 4)) for (const p0 of ph) {
      const tri = [0, 0.05, 0.1].map((d, i) => space(q.g, p0 + (i === 1 ? 0.03 : -0.02 * i), x + (i === 2 ? 0.02 : 0), y + d));
      const cen = V.mul(V.add(V.add(tri[0], tri[1]), tri[2]), 1 / 3);
      const nrm = [[0, 0, 1], null, [1, 0, 0]];
      for (const n of nrm) {
        const input = { pc: { g: q.g, phi: q.phi, nseg: q.nseg, aDrawn, closed, side: q.side, cuts: q.cuts }, th: s.th, tol: 0.05, ps: tri, n, cen };
        run('rollMatcher', input, () => { const m = R.rollMatcher(q, s.th, 0.05); const r = m.tri(tri, n, cen); return r; });
        cases.push(1);
      }
    }
  }
}
// the seam
for (const raw of [[[0.2, 0], [0.3, 1], [TAU - 0.2, 0]], [[1, 0], [2, 1], [3, 0]], [[0.1, 0], [3.5, 2], [5.9, 1]]]) run('acrossSeam', { raw }, () => RX.acrossSeam(raw));
// rollEnd: a state with one roll that has ends
const st = { t: 1.5, pieces: [{ k: 'panel' }, { k: 'roll', ends: [{ p0: [0, 0, 0], p1: [10, 0, 0], v: [0, 0, 1], u: [0, 1, 0], panel: { id: 'w0' } }, { p0: [0, 5, 0], p1: [0, 5, 8], v: [1, 0, 0], u: [0, 1, 0], panel: { id: 'w1' } }] }] };
for (const [a, b] of [[[1, 0, 0], [9, 0, 0]], [[9, 0, 1.5], [2, 0, 1.5]], [[1, 0, 0.5], [9, 0, 0.5]], [[0, 5, 1], [0, 5, 7]], [[0, 5, 1.5], [0, 5, 7]], [[0, 0, 0], [20, 0, 0]], [[3, 1, 0], [4, 1, 0]]])
  run('rollEnd', { st, a, b, tol: 1e-4 }, () => R.rollEnd(st, a, b, 1e-4));
run('rollEndNone', { a: 1 }, () => R.rollEnd({ t: 1, pieces: [{ k: 'panel' }] }, [0, 0, 0], [1, 0, 0], 1e-4));
save();
