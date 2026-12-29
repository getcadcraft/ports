// Oracle for kicad.js (0.17.0): parseSexp, guessHeight, readModel, modelPoint (and the arc through three points via readBoard is not here).
//   node tests/kicad_oracle.mjs <app dir> tests/data/kicad_oracle.json
import { setup } from './fp19b/common.mjs';
const S = await setup(process.argv);
const { run, imp } = S;
const K = await imp('kicad.js');
const texts = [
  '', '   ', '()', '(a b c)', '(a (b c) "d e" (f))', '(kicad_pcb (version 20221018) (general (thickness 1.6)))', '\uFEFF(a)', '(a "q\\"uote" "n\\nl" "back\\\\slash" "tab\\t")',
  '"alone" atom (x)', '(a))', ')', '(a', '(a "unterminated', '(a "x\\', 'a(b)c"d"e', '(a\tb\nc\r\nd\u00a0e\u2028f\ufeffg)', '(é ü "ñ ✓" 😀 "😀")', '()()()', '((((a))))', '(a ; comment\n b)',
  '"" ()', '(a "")', '(a b\\c)', '"\\' , '"\\\\"', '(x 1.5 -2 .3 1e3 0x10)',
  '(a)(b)', '(a) b', 'x y z', '(footprint "R_0603" (layer "F.Cu") (at 10 20 90) (property "Reference" "R1") (pad "1" smd rect (at -0.8 0) (size 0.8 0.9)))',
];
for (const t of texts) run('parseSexp', t, () => K.parseSexp(t));
// deep nesting: the document's own parser refuses depth over 128, so only the depth reached is saved
const depthOf = (r) => { let d = 0, x = r; while (Array.isArray(x) && Array.isArray(x[0])) { x = x[0]; d++; } return d; };
for (const t of ['('.repeat(199) + ')'.repeat(199), '('.repeat(200) + ')'.repeat(200), '('.repeat(201) + ')'.repeat(201), '('.repeat(250), '('.repeat(200) + 'x', '('.repeat(60) + 'a b' + ')'.repeat(60)])
  run('parseSexpDepth', t.length + ':' + (t.match(/\(/g) || []).length + ':' + (t.includes('x') ? 'x' : t.endsWith(')') ? 'closed' : 'open'), () => depthOf(K.parseSexp(t)));
for (const r of ['R1', 'r12', 'RN3', 'FB1', 'F2', 'D5', 'LED3', 'C4', 'CP1', 'L1', 'Q2', 'TP9', 'Y1', 'X1', 'U1', 'IC', 'IC12', 'IC1A', 'ICX', 'U', 'J3', 'P1', 'CN2', 'USB1', 'JP1', 'SW1', 'S2', 'BT1', 'K1', 'RV1', 'RLY1', 'Z9', '', '1', 'R', 'R_1', 'R\n1', 'R1\n', 'R\n', 'A\nB1', 'A\nB\n1', 'c.1', 'C 5', 'u1', 'Ic3', 'iC', 'R\u00e9', 'R1\u2028', 'ABC'])
  run('guessHeight', r, () => K.guessHeight(r));
// readModel: blocks parsed from text
const models = [
  '(model "a/b.step" (offset (xyz 1 2 3)) (scale (xyz 1 2 1)) (rotate (xyz 90 0 -45)))', '(model "x.wrl" (at (xyz 0.1 0.2 0.3)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))',
  '(model "y.step")', '(model)', '(model "")', '(model path.step (hide))', '(model "p" hide)', '(model "p" (hide no))', '(model "p" (hide yes))', '(model "p" (hide))',
  '(model "p" (offset (xyz a b)) (scale (xyz 2)) (rotate (xyz 1e2 .5 -.5)))', '(model "p" (offset) (at (xyz 1 1 1)))', '(model "p" (offset (xyz 1 2 3)) (at (xyz 9 9 9)))',
  '(model "p" (scale) (rotate))', '(model (a b) (offset (xyz 1 2 3)))', '(model "p" (offset (xyz Infinity 2 3)))', '(model "p" (offset (xyz "4" 5 6)))', '(model "p" (xyz 1 2 3))',
];
for (const m of models) { const node = K.parseSexp(m)[0]; run('readModel', m, () => K.readModel(node)); }
// modelPoint over parts and models
const pm = [{ path: 'm', offset: [0, 0, 0], scale: [1, 1, 1], rotate: [0, 0, 0] }, { path: 'm', offset: [1, -2, 0.5], scale: [1, 2, 3], rotate: [90, 0, 0] }, { path: 'm', offset: [0, 0, 0], scale: [1, 1, 1], rotate: [30, 45, 60] },
  { path: 'm', offset: [0.1, 0.2, 0.3], scale: [25.4, 25.4, 25.4], rotate: [-90, 180, 270] }, { path: 'm', offset: [0, 0, 0], scale: [0, 1, 1], rotate: [360, 0, 0] }];
const parts = [{ at: [0, 0], rot: 0, side: 'F' }, { at: [10, 20], rot: 90, side: 'F' }, { at: [10, 20], rot: 90, side: 'B' }, { at: [-5, 3.5], rot: -33.3, side: 'B' }, { at: [0, 0], side: 'F' }];
const pts = [[0, 0, 0], [1, 2, 3], [-1.5, 0.25, 7], [100, -100, 50]];
for (const p of parts) for (const m of pm) for (const q of pts) for (const th of [1.6, 0]) run('modelPoint', { p, m, th, q }, () => K.modelPoint(p, m, th, q));
S.save();
