// Node oracle for sketch-bend.js (0.17.0): joinsOf, canBend (every refusal), shapeThrough, bend / bendLine / bendArc on a copy of
// each sketch for a spread of pointer places.
//   node tests/oracle_js/sketch_bend.mjs <partcraft-0.17.0>/app > tests/data/sketch_bend_oracle.json
import { pathToFileURL, fileURLToPath } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const here = path.dirname(fileURLToPath(import.meta.url));
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const strings = { ...JSON.parse(readFileSync(path.join(here, '../../lang/en.json'), 'utf8')), ...JSON.parse(readFileSync(path.join(here, '../../lang/0.14.0/en.json'), 'utf8')) };
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings });
const S = await import(url('sketch.js'));
const B = await import(url('sketch-bend.js'));
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? (Number.isNaN(v) ? 'NaN' : v > 0 ? 'Inf' : '-Inf') : v))));
const cases = [];
const K = (op, input, fn) => { let out; try { out = { ok: J(fn()) }; } catch (e) { out = { err: String(e && e.message) }; } cases.push({ op, input: J(input), out }); };

const sketches = [];
const mk = (name, build) => { const sk = S.newSketch(); build(sk); sketches.push({ name, sk }); };
mk('line', (sk) => { S.addLine(sk, [0, 0], [10, 0]); });
mk('arc', (sk) => { S.addArc(sk, [0, 0], [5, 0], [0, 5]); });
mk('horizontal', (sk) => { const l = S.addLine(sk, [0, 0], [10, 0]); S.addConstraint(sk, 'horizontal', [l.id]); });
mk('level ends', (sk) => { const l = S.addLine(sk, [0, 0], [10, 0]); S.addConstraint(sk, 'horizontal', [l.p1, l.p2]); });
mk('distance', (sk) => { const l = S.addLine(sk, [0, 0], [10, 3]); S.addConstraint(sk, 'distance', [l.id], 10.44); });
mk('radius', (sk) => { const a = S.addArc(sk, [0, 0], [5, 0], [0, 5]); S.addConstraint(sk, 'radius', [a.id], 5); });
mk('centre fixed', (sk) => { const a = S.addArc(sk, [0, 0], [5, 0], [0, 5]); S.addConstraint(sk, 'fix', [a.c]); });
mk('centre used', (sk) => { const a = S.addArc(sk, [0, 0], [5, 0], [0, 5]); S.addCircle(sk, a.c, 2); });
mk('circle', (sk) => { S.addCircle(sk, [0, 0], 4); });
mk('construction line', (sk) => { S.addLine(sk, [0, 0], [10, 0], { construction: true }); });
mk('tangent join', (sk) => { const l = S.addLine(sk, [0, 0], [10, 0]); const a = S.addArc(sk, [10, 5], [10, 0], [15, 5]); S.addConstraint(sk, 'coincident', [l.p2, a.s]); S.addConstraint(sk, 'tangent', [l.id, a.id]); });
mk('two arcs', (sk) => { const a = S.addArc(sk, [0, 0], [5, 0], [0, 5]); const b = S.addArc(sk, [0, 10], [0, 5], [5, 10]); S.addConstraint(sk, 'coincident', [a.e, b.s]); S.addConstraint(sk, 'tangent', [a.id, b.id]); });
mk('fit spline', (sk) => { S.addSpline(sk, [[0, 0], [5, 4], [10, 0]]); });
mk('fit spline fixed', (sk) => { const s = S.addSpline(sk, [[0, 0], [5, 4], [10, 0]]); S.addConstraint(sk, 'fix', [s.id]); });
mk('ellipse', (sk) => { S.addEllipse(sk, [0, 0], [6, 0], 3); });
mk('derived line', (sk) => { S.addLine(sk, [0, 0], [10, 0]); sk.entities.find((e) => e.type === 'line').derived = true; });
mk('endless line', (sk) => { S.addLine(sk, [0, 0], [10, 0]); sk.entities.find((e) => e.type === 'line').endless = true; });
mk('named by a pattern', (sk) => { const l = S.addLine(sk, [0, 0], [10, 0]); sk.patterns = [{ id: 'pt1', of: [l.id], count: 3 }]; });
mk('named by a text', (sk) => { const l = S.addLine(sk, [0, 0], [10, 0]); sk.texts = [{ id: 'tx1', on: l.id }]; });
mk('coloured arc', (sk) => { const a = S.addArc(sk, [0, 0], [5, 0], [0, 5]); sk.entities.find((e) => e.id === a.id).color = '#ff0000'; });
mk('square', (sk) => { S.addRect(sk, [0, 0], [10, 6]); });

for (const { name, sk } of sketches) {
  for (const e of sk.entities.concat([{ id: 'zz' }, { id: 'O' }])) {
    K('canBend', { name, id: e.id }, () => B.canBend(sk, e.id));
    K('joinsOf', { name, id: e.id }, () => B.joinsOf(sk, e.id).map((j) => ({ c: j.c.id, other: j.other.id, mine: j.mine, theirs: j.theirs })));
    // bend is for a line or an arc (bendLine and bendArc check that); the spline and ellipse go through bendPlan
    if (e.type !== 'line' && e.type !== 'arc' && e.id !== 'zz') continue;
    for (const through of [[5, 3], [5, -3], [5, 0.0000001], [-2, 4]]) for (const snap of [0, 0.5]) {
      const copy = JSON.parse(JSON.stringify(sk));
      K('bend', { name, id: e.id, through, snap }, () => { B.bend(copy, e.id, through, snap); return copy; });
    }
    for (const fn of ['bendLine', 'bendArc']) for (const [through, snap] of [[[5, 3], 0], [[5, 0.0000001], 0.5]]) {
      const copy = JSON.parse(JSON.stringify(sk));
      K(fn, { name, id: e.id, through, snap }, () => { const r = B[fn](copy, e.id, through, snap); return { returned: r === copy, sk: copy }; });
    }
  }
}
for (const [first, second, through, snap] of [[[0, 0], [10, 0], [5, 3], 0], [[0, 0], [10, 0], [5, -3], 0], [[0, 0], [0, 0], [5, 3], 0], [[0, 0], [10, 0], [5, 0.2], 0.5], [[0, 0], [10, 0], [5, 0.7], 0.5], [[1, 1], [4, 5], [6, 1], 0], [[1, 1], [4, 5], [-3, 2], 0.1], [[0, 0], [1e-9, 0], [0, 1], 0], [[0, 0], [10, 0], [10, 0], 0], [[0, 0], [10, 0], [20, 5], 0], [[0, 0], [10, 0], [5, 'x'], 0]])
  K('shapeThrough', { first, second, through, snap }, () => B.shapeThrough(first, second, through, snap));
process.stdout.write(JSON.stringify({ sketches: Object.fromEntries(sketches.map((x) => [x.name, x.sk])), cases }));
