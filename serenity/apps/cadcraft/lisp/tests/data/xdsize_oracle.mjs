// node xdsize_oracle.mjs > xdsize_oracle.json
// Runs (XDSIZE …) in app/lisp (CadCraft 0.17.0, runtime.js createLisp, no drawing) on lists of every shape and prints what it gives.
const A = process.env.CC_APP || 'cadcraft-0.17.0/app';
const { createLisp } = await import(A + '/lisp/runtime.js');
const { show } = await import(A + '/lisp/types.js');
const cases = [
  '(xdsize \'("APP"))', '(xdsize \'("APP" (1000 . "hello")))', '(xdsize \'("APP" (1000 . "hello") (1010 1.0 2.0 3.0)))', '(xdsize \'("APP" (1040 . 2.5) (1070 . 12) (1071 . 70000)))',
  '(xdsize \'((1000 . "no name")))', '(xdsize \'())', '(xdsize nil)', '(xdsize \'("APP" (1002 . "{") (1000 . "a") (1002 . "}")))', '(xdsize \'("APP" (1003 . "LAYER") (1005 . "ab12") (1011 1 2 3)))',
  '(xdsize \'("APP" 5))', '(xdsize \'("APP" ("x" . 1)))', '(xdsize \'("APP" (1000 . 5)))', '(xdsize \'("APP" (1010 1 2)))', '(xdsize \'("APP" (1010 "a" 2 3)))', '(xdsize \'("APP" (1999 . "unknown") (2000 . 1)))',
  '(xdsize 5)', '(xdsize "APP")', '(xdsize \'("APP" (1000 . "ü€")))', '(xdsize \'("APP" (1000 . "' + 'x'.repeat(300) + '")))', '(xdsize \'("APP" (1040 . 1) (1040 . 2) (1040 . 3)))', '(xdsize)', '(xdsize 1 2)',
  '(xdsize \'("A" (1000 . "x")) )', '(xdsize \'(1 2))', '(xdsize (list "APP" (cons 1000 "built") (list 1010 1 2 3)))', '(xdsize \'("APP" (1070 . 3.7)))',
];
const out = [];
for (const src of cases) {
  let printed = '';
  const L = createLisp({ out: (s) => { printed += s; } });
  const r = await L.evalText(src);
  out.push({ src, ok: !!r.ok, value: r.ok ? show(r.value, true) : null, error: r.ok ? null : (r.error ?? null), printed });
}
process.stdout.write(JSON.stringify(out));
