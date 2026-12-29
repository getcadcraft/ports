// Oracle for vla.rs install (lisp/vla.js installVla, CadCraft 0.17.0): variants, safe arrays, constants, vlax-* and vla-* through a stub drawing:
//   node vla_oracle.mjs <0.17.0 app dir> > data/vla_oracle.json
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = process.argv[2];
const R = await import(pathToFileURL(path.join(APP, 'lisp/runtime.js')).href);
const T = await import(pathToFileURL(path.join(APP, 'lisp/types.js')).href);
const L1 = (...s) => s.map((x) => ({ eval: x }));
const scripts = {
  consts: L1('vlax-vbinteger', 'vlax-vbarray', ':vlax-true', ':vlax-false', ':vlax-null', 'acbylayer', 'acmodelspace', 'aclnwtbylwdefault', 'acalignmentmiddle', 'acwhite', 'acpaperspace', '(type :vlax-true)'),
  variants: L1('(setq v (vlax-make-variant 5 5))', '(vlax-variant-type v)', '(vlax-variant-value v)', '(vlax-make-variant)', '(vlax-variant-type (vlax-make-variant))', '(vlax-variant-type (vlax-make-variant 3))',
    '(vlax-variant-type (vlax-make-variant 3.5))', '(vlax-variant-type (vlax-make-variant "s"))', '(vlax-variant-type (vlax-make-variant :vlax-true))', '(vlax-variant-type (vlax-make-variant (list 1 2)))',
    '(vlax-variant-type (vlax-make-variant 3 vlax-vbstring))', '(vlax-variant-type (vlax-make-variant 3 nil))', '(vlax-variant-type 5)', '(vlax-variant-type nil)',
    '(vlax-variant-value (vlax-variant-change-type (vlax-make-variant 3.7) vlax-vbinteger))', '(vlax-variant-value (vlax-variant-change-type (vlax-make-variant 3.7) vlax-vbstring))',
    '(vlax-variant-value (vlax-variant-change-type (vlax-make-variant 3) vlax-vbstring))', '(vlax-variant-value (vlax-variant-change-type (vlax-make-variant "12.5") vlax-vbdouble))',
    '(vlax-variant-change-type (vlax-make-variant "abc") vlax-vbdouble)', '(vlax-variant-value (vlax-variant-change-type (vlax-make-variant 0) vlax-vbboolean))', '(vlax-variant-value (vlax-variant-change-type (vlax-make-variant 2) vlax-vbboolean))',
    '(vlax-variant-value (vlax-variant-change-type (vlax-make-variant nil) vlax-vbboolean))', '(vlax-variant-value (vlax-variant-change-type (vlax-make-variant (list 1 2)) vlax-vbstring))',
    '(vlax-variant-value (vlax-variant-change-type (vlax-make-variant "x") vlax-vbobject))', '(vlax-variant-value (vlax-variant-change-type (vlax-make-variant "2.5e1") vlax-vblong))',
    '(vlax-variant-value 5)', '(vlax-variant-change-type 5 vlax-vbstring)', '(vlax-make-variant 1 2 3)', '(vlax-variant-value (vlax-variant-change-type (vlax-make-variant 7) vlax-vbsingle))',
    '(vlax-variant-value (vlax-variant-change-type (vlax-make-variant -2.5) vlax-vbinteger))', '(vlax-variant-value (vlax-variant-change-type (vlax-make-variant "") vlax-vbdouble))', '(vlax-variant-value (vlax-variant-change-type (vlax-make-variant 5) 99))'),
  safearrays: L1('(setq a (vlax-make-safearray vlax-vbdouble (cons 0 2)))', '(vlax-safearray->list a)', '(vlax-safearray-fill a (list 1 2 3))', '(vlax-safearray->list a)', '(vlax-safearray-get-element a 1)',
    '(vlax-safearray-put-element a 1 9.5)', '(vlax-safearray->list a)', '(vlax-safearray-get-dim a)', '(vlax-safearray-get-l-bound a 1)', '(vlax-safearray-get-u-bound a 1)', '(vlax-safearray-get-u-bound a 2)',
    '(vlax-safearray-get-l-bound a 0)', '(vlax-safearray-type a)', '(vlax-safearray-get-element a 5)', '(vlax-safearray-get-element a -1)', '(vlax-safearray-fill a (list 1 2 3 4))', '(vlax-safearray-fill a (list 1 2))',
    '(vlax-safearray->list a)', '(vlax-safearray-fill a (list 1 2.5 3))', '(vlax-safearray->list a)',
    '(setq s (vlax-make-safearray vlax-vbstring (cons 1 3)))', '(vlax-safearray->list s)', '(vlax-safearray-fill s (list "a" "b" "c"))', '(vlax-safearray-get-element s 3)',
    '(setq o (vlax-make-safearray vlax-vbobject (cons 0 1)))', '(vlax-safearray->list o)', '(setq i (vlax-make-safearray vlax-vbinteger (cons 0 1)))', '(vlax-safearray->list i)', '(vlax-safearray-fill i (list 5 6))', '(vlax-safearray->list i)',
    '(setq m (vlax-make-safearray vlax-vbdouble (cons 0 1) (cons 0 2)))', '(vlax-safearray-get-dim m)', '(vlax-safearray-fill m (list (list 1 2 3) (list 4 5 6)))', '(vlax-safearray->list m)', '(vlax-safearray-get-element m 1 2)',
    '(vlax-safearray-put-element m 0 0 77)', '(vlax-safearray->list m)', '(vlax-safearray-get-u-bound m 2)', '(vlax-safearray-get-element m 1)', '(vlax-safearray-fill m (list 1 2 3 4 5 6 7))',
    '(vlax-make-safearray vlax-vbdouble 5)', '(vlax-make-safearray vlax-vbdouble)', '(vlax-safearray->list 5)', '(vlax-safearray-get-dim nil)', '(vlax-safearray-get-dim (vlax-3d-point 1 2 3))',
    '(vlax-safearray-type (vlax-variant-value (vlax-3d-point 1 2 3)))', '(vlax-safearray->list (vlax-variant-value (vlax-3d-point (list 1 2))))', '(vlax-variant-type (vlax-3d-point 1 2))',
    '(vlax-3d-point 1)', '(vlax-3d-point 1 2 3 4)', '(vlax-3d-point "a")', '(vlax-safearray->list (vlax-variant-value (vlax-3d-point (list 1.5 2.5 3.5 4.5))))',
    '(vlax-make-safearray vlax-vbstring (cons 0 -1))', '(vlax-safearray->list (vlax-make-safearray vlax-vbdouble (cons 5 4)))', '(vlax-safearray-fill (vlax-make-safearray vlax-vbvariant (cons 0 1)) (list 1 "x"))'),
  objects: L1('(setq acad (vlax-get-acad-object))', '(type acad)', 'acad', '(vlax-property-available-p acad "name")', '(vlax-property-available-p acad "zzz")', '(vlax-property-available-p acad (quote name) T)',
    '(vlax-method-applicable-p acad "addline")', '(vlax-method-applicable-p acad "zzz")', '(vla-get-name acad)', '(vla-get-count acad)', '(vla-get-center acad)', '(vlax-get acad (quote center))', '(vlax-get-property acad "visible")',
    '(vlax-get-property acad (quote hidden))', '(vlax-get acad "visible")', '(vla-get-visible acad)', '(vla-get-width acad)', '(vla-get-bad acad)', '(vla-get-nothing acad)', '(vla-get-parent acad)',
    '(vla-get-name 5)', '(vla-get-name)', '(vla-put-name acad "x")', '(vla-put-bad acad 5)', '(vlax-put-property acad "name" 5)', '(vlax-put acad (quote name) :vlax-true)', '(vla-put-width acad 3)', '(vla-put-color acad (list 1 2))',
    '(vla-addline acad (vlax-3d-point 0 0 0) (vlax-3d-point 1 1 0))', '(vla-countargs acad 1 "a" nil T)', '(vlax-invoke acad "countargs" 1 2)', '(vlax-invoke-method acad (quote countargs) 1 2 3)',
    '(vla-echo acad (vlax-3d-point 1 2 3))', '(vlax-invoke acad "echo" (list 1 2 3))', '(vla-echo acad :vlax-true)', '(vla-echo acad nil)', '(vla-echo acad "s")', '(vla-echo acad 7)', '(vla-echo acad 1.5)', '(vlax-invoke acad "echo" (vlax-ename->vla-object (entlast)))',
    '(vla-getboundingbox acad (quote mn) (quote mx))', 'mn', '(vlax-safearray->list mn)', '(vlax-safearray->list mx)', '(vlax-invoke acad "getboundingbox" (quote a) (quote b))', 'a', 'b', '(vla-getboundingbox acad nil nil)',
    '(setq e (vlax-ename->vla-object (entlast)))', '(type e)', 'e', '(vlax-vla-object->ename e)', '(vlax-vla-object->ename acad)', '(vlax-vla-object->ename 5)', '(vlax-ename->vla-object 5)', '(vlax-erased-p e)', '(vlax-erased-p 5)',
    '(equal e (vlax-ename->vla-object (entlast)))', '(eq e e)', '(vlax-release-object e)', '(vlax-object-released-p e)', '(vlax-write-enabled-p e)', '(vlax-read-enabled-p e)', '(vlax-typeinfo-available-p e)',
    '(setq n 0)', '(vlax-for x (vla-get-layers acad) (setq n (1+ n)) (princ (vla-get-name x)))', 'n', 'x', '(vlax-for x 5 (princ 1))', '(vlax-for 5 acad (princ 1))', '(vlax-for)', '(vlax-for x acad)',
    '(vlax-for x acad (princ "a") 42)', '(setq x 1)', '(vlax-for x acad nil)', 'x', '(vlax-for x acad (exit))', '(vlax-for x acad (car 5))', 'x',
    '(vl-catch-all-error-message (vl-catch-all-apply (quote vla-get-bad) (list acad)))', '(vl-catch-all-error-message (vl-catch-all-apply (quote vla-put-name) (list 5 1)))'),
};
const out = { scripts: {} };
for (const [name, steps] of Object.entries(scripts)) {
  const text = [];
  const vla = async (op, h, ...a) => {
    if (op === 'get') {
      const p = a[0];
      if (p === 'BAD') return { error: 'boom' };
      return ({ COUNT: { i: 3 }, NAME: 'Layer1', CENTER: { arr: [1, 2, 3], vt: 5 }, VISIBLE: { bool: true }, HIDDEN: { bool: false }, PARENT: { vla: { kind: 'Doc', key: 'd' } }, HANDLE: { e: 7 }, WIDTH: 2.5, LAYERS: { vla: { kind: 'Layers' } } })[p] ?? null;
    }
    if (op === 'put') return a[0] === 'BAD' ? { error: 'cannot put' } : null;
    if (op === 'call') {
      const [M, args] = a;
      if (M === 'GETBOUNDINGBOX') return { min: [0, 0, 0], max: [1, 2, 3] };
      if (M === 'ADDLINE') return { vla: { kind: 'Ent', key: 9 } };
      if (M === 'COUNTARGS') return { i: args.length };
      if (M === 'ECHO') return args[0] ?? null;
      return null;
    }
    if (op === 'items') return [{ kind: 'Layer', key: '0' }, { kind: 'Layer', key: 'A' }];
    if (op === 'has') return a[0] === 'NAME' || a[0] === 'COUNT';
    if (op === 'can') return a[0] === 'ADDLINE';
    if (op === 'fromEname') return { vla: { kind: 'Ent', key: h } };
    if (op === 'toEname') return h.key;
    if (op === 'erased') return false;
    return null;
  };
  const host = { entlast: () => ({ e: 7 }), vla };
  const L = R.createLisp({ host, out: (s) => text.push(s) });
  const rec = [];
  for (const st of steps) {
    text.length = 0;
    const x = await L.evalText(st.eval);
    rec.push({ step: st.eval, ok: x.ok, value: x.ok ? T.show(x.value, true) : null, error: x.ok ? null : x.error, out: text.join('') });
  }
  out.scripts[name] = rec;
}
console.log(JSON.stringify(out));
