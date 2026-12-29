// Oracle for reactors.rs (lisp/reactors.js, CadCraft 0.17.0): the nine VLR-* functions and L.react:
//   node reactors_oracle.mjs <0.17.0 app dir> > data/reactors_oracle.json
// One interpreter per script; each step is a program or a batch of events; recorded: the result, the output, and what the drawing
// side was told (reactorsChanged counts).
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = process.argv[2];
const R = await import(pathToFileURL(path.join(APP, 'lisp/runtime.js')).href);
const T = await import(pathToFileURL(path.join(APP, 'lisp/types.js')).href);
const scripts = {
  basic: [
    { eval: '(setq cb (lambda (r p) (princ (strcat "[" (car p) "]"))))' },
    { eval: '(setq r1 (vlr-command-reactor "tag" (list (cons :vlr-commandWillStart (quote cb)) (cons :vlr-commandEnded (quote cb)))))' },
    { eval: '(type r1)' }, { eval: 'r1' }, { eval: '(vlr-added-p r1)' }, { eval: '(vlr-data r1)' }, { eval: '(vlr-reactors)' },
    { react: [{ kind: 'cmd', event: 'commandWillStart', name: 'LINE' }, { kind: 'cmd', event: 'commandEnded', name: 'LINE' }, { kind: 'cmd', event: 'commandFailed', name: 'LINE' }] },
    { eval: '(vlr-remove r1)' }, { eval: '(vlr-remove r1)' }, { eval: '(vlr-added-p r1)' }, { eval: '(vlr-add r1)' }, { eval: '(vlr-add r1)' },
    { react: [{ kind: 'cmd', event: 'commandEnded', name: 'MOVE' }] },
    { eval: '(vlr-remove-all)' }, { eval: '(vlr-remove-all)' }, { eval: '(vlr-reactors)' },
  ],
  kinds: [
    { eval: '(defun onadd (r p) (princ (strcat "added " (itoa (if (car p) 1 0)))))' },
    { eval: '(defun onmod (r p) (princ "modified"))' },
    { eval: '(setq a (vlr-acdb-reactor nil (list (cons :vlr-objectAppended (quote onadd)) (cons :vlr-objectModified (quote onmod)) (cons :vlr-objectErased (function (lambda (r p) (princ (type (car p)))))))))' },
    { eval: '(setq c (vlr-command-reactor nil (list (cons :vlr-commandCancelled (quote onmod)))))' },
    { eval: '(setq o (vlr-object-reactor (list (entlast)) "obj" (list (cons :vlr-modified (function (lambda (v r x) (princ (list (type v) (vlr-data r) x))))) (cons :vlr-erased (quote onmod)))))' },
    { eval: '(vlr-reactors)' }, { eval: '(vlr-reactors :vlr-acdb-reactor)' }, { eval: '(vlr-reactors :vlr-object-reactor :vlr-command-reactor)' },
    { react: [{ kind: 'db', event: 'appended', id: 7, dwg: 5 }, { kind: 'db', event: 'modified', id: 7, dwg: 5 }, { kind: 'db', event: 'modified', id: 8, dwg: 5 }, { kind: 'db', event: 'modified', id: 7, dwg: 6 }, { kind: 'db', event: 'erased', id: 7, dwg: 5 }, { kind: 'cmd', event: 'commandCancelled', name: 'X' }] },
    { eval: '(vlr-remove-all :vlr-acdb-reactor)' }, { eval: '(vlr-reactors)' },
    { react: [{ kind: 'db', event: 'modified', id: 7, dwg: 5 }] },
    { eval: '(vlr-remove-all :vlr-bogus)' }, { eval: '(vlr-remove-all)' },
  ],
  errors: [
    { eval: '(vl-catch-all-error-message (vl-catch-all-apply (quote vlr-add) (list 5)))' },
    { eval: '(vl-catch-all-error-message (vl-catch-all-apply (quote vlr-add) nil))' },
    { eval: '(vl-catch-all-error-message (vl-catch-all-apply (quote vlr-data) (list "x")))' },
    { eval: '(vl-catch-all-error-message (vl-catch-all-apply (quote vlr-command-reactor) (list nil 5)))' },
    { eval: '(vl-catch-all-error-message (vl-catch-all-apply (quote vlr-command-reactor) (list nil (list 7))))' },
    { eval: '(vl-catch-all-error-message (vl-catch-all-apply (quote vlr-command-reactor) (list nil (list (list "a" 1)))))' },
    { eval: '(vl-catch-all-error-message (vl-catch-all-apply (quote vlr-command-reactor) (list nil (list (list :vlr-commandEnded)))))' },
    { eval: '(vl-catch-all-error-message (vl-catch-all-apply (quote vlr-command-reactor) (list nil)))' },
    { eval: '(vl-catch-all-error-message (vl-catch-all-apply (quote vlr-object-reactor) (list 5 nil nil)))' },
    { eval: '(vl-catch-all-error-message (vl-catch-all-apply (quote vlr-object-reactor) (list (list 5) nil nil)))' },
    { eval: '(vl-catch-all-error-message (vl-catch-all-apply (quote vlr-object-reactor) (list (list "str") nil nil)))' },
    { eval: '(setq r (vlr-command-reactor nil (list (cons :vlr-commandEnded (quote boom)) (cons :vlr-nonsense (quote boom)))))' },
    { eval: '(defun boom (r p) (car 5))' },
    { react: [{ kind: 'cmd', event: 'commandEnded', name: 'A' }, { kind: 'cmd', event: 'commandEnded', name: 'B' }] },
    { eval: '(defun *error* (m) (princ (strcat "E:" m)))' },
    { react: [{ kind: 'cmd', event: 'commandEnded', name: 'A' }] },
    { eval: '(setq r2 (vlr-command-reactor nil (list (cons :vlr-commandEnded (quote nosuchfn)))))' },
    { react: [{ kind: 'cmd', event: 'commandEnded', name: 'A' }] },
  ],
};
const out = { scripts: {} };
for (const [name, steps] of Object.entries(scripts)) {
  const changed = [], text = [];
  const host = { entlast: () => ({ e: 7 }), reactorsChanged: (n) => { changed.push({ ...n }); return true; }, drawingKey: () => 5 };
  const L = R.createLisp({ host, out: (s) => text.push(s) });
  const rec = [];
  for (const st of steps) {
    text.length = 0; changed.length = 0;
    let r;
    if (st.eval) { const x = await L.evalText(st.eval); r = { ok: x.ok, value: x.ok ? T.show(x.value, true) : null, error: x.ok ? null : x.error }; }
    else { const x = await L.react(st.react); r = { ok: x.ok, value: null, error: x.ok ? null : x.error ?? null, cancel: !!x.cancel }; }
    rec.push({ step: st, r, out: text.join(''), changed: JSON.parse(JSON.stringify(changed)) });
  }
  out.scripts[name] = rec;
}
console.log(JSON.stringify(out));
