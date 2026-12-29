// Oracle for the LISP side of vlax-curve-… (vla.js installCurves), XDROOM and GRREAD (cadfns.js), CadCraft 0.17.0:
//   node curve_grread_oracle.mjs <0.17.0 app dir> > data/curve_grread_oracle.json
// A stand-in drawing side answers from fixed tables and records what the LISP side asked of it; each program's printed result,
// output and the recorded calls are the expected values.
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = process.argv[2];
const R = await import(pathToFileURL(path.join(APP, 'lisp/runtime.js')).href);
const T = await import(pathToFileURL(path.join(APP, 'lisp/types.js')).href);
const calls = [];
const ANSWERS = {
  GETSTARTPOINT: [1, 2, 3], GETENDPOINT: [4.5, 6, 0], GETAREA: 12.5, ISCLOSED: true, ISPLANAR: false, GETPARAMATDIST: 3,
  GETFIRSTDERIV: [1, 0, 0], GETDISTATPOINT: null, GETPOINTATDIST: { error: 'Automation Error. Not applicable' },
  GETCLOSESTPOINTTO: [0.5, 0.25, 0], GETCLOSESTPOINTTOPROJECTION: [7, 8, 9], GETPARAMATPOINT: 0, GETENDPARAM: 10, GETSTARTPARAM: 0,
};
const host = {
  entlast: () => ({ e: 7 }),
  curve(op, ref, args) { calls.push({ what: 'curve', op, ref, args }); if (op === 'GETPOINTATPARAM') { const e = new Error('Cancel'); e.cancel = true; throw e; } return ANSWERS[op] ?? null; },
  xdroom(id) { calls.push({ what: 'xdroom', id }); return id === 7 ? 100 : null; },
  grread(o) { calls.push({ what: 'grread', o }); return o.track ? [{ i: 5 }, [1, 2, 0]] : [{ i: 3 }, [3, 4, 0]]; },
};
const progs = [
  '(vlax-curve-getstartpoint (entlast))', '(vlax-curve-getendpoint (entlast))', '(vlax-curve-getarea (entlast))',
  '(vlax-curve-isclosed (entlast))', '(vlax-curve-isplanar (entlast))', '(vlax-curve-getparamatdist (entlast) 2)',
  '(vlax-curve-getfirstderiv (entlast) 1.5)', '(vlax-curve-getdistatpoint (entlast) (list 1 2 3))',
  '(vl-catch-all-error-message (vl-catch-all-apply (quote vlax-curve-getpointatdist) (list (entlast) 2.5)))',
  '(vlax-curve-getclosestpointto (entlast) (list 1 2))', '(vlax-curve-getclosestpointto (entlast) (list 1 2 3) T)',
  '(vlax-curve-getclosestpointtoprojection (entlast) (list 1 2 3) (list 0 0 1))', '(vlax-curve-getclosestpointtoprojection (entlast) (list 1 2 3) (list 0 0 1) T)',
  '(vlax-curve-getparamatpoint (entlast) (vlax-3d-point 1 2 3))',
  '(vl-catch-all-error-message (vl-catch-all-apply (quote vlax-curve-getarea) (list 5)))',
  '(vl-catch-all-error-message (vl-catch-all-apply (quote vlax-curve-getarea) nil))',
  '(vl-catch-all-error-message (vl-catch-all-apply (quote vlax-curve-getarea) (list (entlast) 1)))',
  '(vl-catch-all-error-message (vl-catch-all-apply (quote vlax-curve-getpointatparam) (list (entlast) "x")))',
  '(vl-catch-all-error-message (vl-catch-all-apply (quote vlax-curve-getparamatpoint) (list (entlast) (list 1))))',
  '(vl-catch-all-error-message (vl-catch-all-apply (quote vlax-curve-getparamatpoint) (list (entlast) (list 1 2 3 4))))',
  '(vl-catch-all-error-message (vl-catch-all-apply (quote vlax-curve-getparamatpoint) (list (entlast) (list 1 "a"))))',
  '(vl-catch-all-error-message (vl-catch-all-apply (quote vlax-curve-getpointatparam) (list (entlast) 1.0)))',
  '(vlax-curve-getpointatparam (entlast) 1.0)',
  '(xdroom (entlast))', '(vl-catch-all-error-message (vl-catch-all-apply (quote xdroom) (list nil)))', '(vl-catch-all-error-message (vl-catch-all-apply (quote xdroom) nil))',
  '(grread)', '(grread T)', '(grread nil 1)', '(grread nil 4)', '(vl-catch-all-error-message (vl-catch-all-apply (quote grread) (list nil "a")))',
  '(vl-catch-all-error-message (vl-catch-all-apply (quote grread) (list nil nil nil nil)))',
];
const out = { cases: [] };
for (const src of progs) {
  const text = [];
  const L = R.createLisp({ host, out: (s) => text.push(s) });
  calls.length = 0;
  const r = await L.evalText(src);
  out.cases.push({ src, ok: r.ok, value: r.ok ? T.show(r.value, true) : null, error: r.ok ? null : r.error, out: text.join(''), calls: JSON.parse(JSON.stringify(calls)) });
}
console.log(JSON.stringify(out));
