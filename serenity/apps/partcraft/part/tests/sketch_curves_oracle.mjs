// Node oracle for sketch-curves.js, sketch.js ellipseRange / tessCurve and kernel.js freeCurve (0.17.0):
//   node tests/sketch_curves_oracle.mjs <partcraft-0.17.0>/app > tests/data/sketch_curves_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const CV = await import(url('sketch-curves.js'));
const S = await import(url('sketch.js'));
const src = readFileSync(path.join(appDir, 'kernel.js'), 'utf8');
const line = src.match(/^const freeCurve = .*$/m)[0];
const freeCurve = new Function('tessSpline', 'tessCurve', line + '\nreturn freeCurve;')(S.tessSpline, S.tessCurve);

const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const run = (fn) => { try { const v = fn(); return { ok: J(v === undefined ? null : v) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [];
const K = (op, args, fn, name) => cases.push({ op, name, args: J(args), out: run(() => fn(J(args))) });
const pt = (id, x, y) => ({ id, type: 'point', x, y });
const sk = (...e) => ({ seq: 1, entities: e.flat(), constraints: [] });
const ELL = (extra = {}) => sk(pt('c', 1, 2), pt('m', 6, 5), pt('s', 3, 6), pt('e', -2, 3), { id: 'el', type: 'ellipse', c: 'c', m: 'm', r: 2.5, ...extra });
const els = [{ c: [1, 2], a: 5, b: 3, phi: 0.4 }, { c: [0, 0], a: 2, b: 2, phi: 0 }, { c: [-3, 1], a: 0, b: 4, phi: 2 }];
for (const el of els) for (const t of [0, 1, -2.5, 7]) K('point', { el, t }, (a) => CV.ellipsePoint(a.el, a.t), 'point');
for (const el of els) for (const q of [[2, 3], [-4, 0], [1, 2]]) {
  K('local', { el, q }, (a) => CV.ellipseLocal(a.el, a.q), 'local');
  K('angle', { el, q }, (a) => CV.ellipseAngle(a.el, a.q), 'angle');
  K('residual', { el, q }, (a) => CV.ellipseResidual(a.el, a.q), 'residual');
}
for (const [t0, t1] of [[0, 1], [1, 0], [0, 0], [-3, 3], [6, 0.1], [0, 2 * Math.PI], [1e-13, 0]]) K('sweep', { t0, t1 }, (a) => CV.sweepOf(a.t0, a.t1), 'sweep');
for (const rho of [0.1, 0.5, 0.5000000001, 0.9]) { K('w', { rho }, (a) => [CV.rhoToW(a.rho), CV.conicKind(a.rho)], 'rhoToW'); }
K('consts', {}, () => [CV.TAU, CV.RHO_MIN, CV.RHO_MAX], 'consts');
K('range', { sk: ELL() }, (a) => { const r = S.ellipseRange(a.sk, a.sk.entities.find((e) => e.id === 'el')); return [r.el, r.t0, r.sweep, r.full]; }, 'full ellipse');
K('range', { sk: ELL({ s: 's', e: 'e' }) }, (a) => { const r = S.ellipseRange(a.sk, a.sk.entities.find((e) => e.id === 'el')); return [r.el, r.t0, r.sweep, r.full]; }, 'ellipse arc');
const ent = (sk, id) => sk.entities.find((e) => e.id === id);
const tess = (a) => S.tessCurve(a.sk, ent(a.sk, a.id), a.seg);
const free = (a) => freeCurve(a.sk, ent(a.sk, a.id), a.res);
for (const seg of [64, 8, 3, 200]) {
  K('tess', { sk: ELL(), id: 'el', seg }, tess, 'ellipse ' + seg);
  K('tess', { sk: ELL({ s: 's', e: 'e' }), id: 'el', seg }, tess, 'ellipse arc ' + seg);
  K('free', { sk: ELL({ s: 's', e: 'e' }), id: 'el', res: seg }, free, 'free ellipse arc ' + seg);
}
const CON = (rho, extra) => sk(pt('p0', 0, 0), pt('a', 4, 6), pt('p1', 10, 0), { id: 'cn', type: 'conic', p0: 'p0', a: 'a', p1: 'p1', rho, ...extra });
for (const rho of [0.2, 0.5, 0.8]) for (const seg of [64, 10, 2]) { K('tess', { sk: CON(rho), id: 'cn', seg }, tess, `conic ${rho} ${seg}`); K('free', { sk: CON(rho), id: 'cn', res: seg }, free, `free conic ${rho} ${seg}`); }
K('tess', { sk: sk(pt('p0', 1, 1), pt('a', 4, 6), pt('p1', 1, 1), { id: 'cn', type: 'conic', p0: 'p0', a: 'a', p1: 'p1', rho: 0.4 }), id: 'cn', seg: 64 }, tess, 'conic ends together');
const SPL = (closed) => sk(pt('q0', 0, 0), pt('q1', 3, 4), pt('q2', 7, 3), pt('q3', 9, -2), { id: 'sp', type: 'spline', kind: 'fit', pts: ['q0', 'q1', 'q2', 'q3'], closed });
for (const seg of [64, 8, 1]) { K('tess', { sk: SPL(false), id: 'sp', seg }, tess, 'spline ' + seg); K('free', { sk: SPL(true), id: 'sp', res: seg }, free, 'free closed spline ' + seg); }
process.stdout.write(JSON.stringify({ cases }));
