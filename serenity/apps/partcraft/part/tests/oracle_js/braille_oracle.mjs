// Node oracle for braille.js (0.17.0), run without a language catalog (a message is its key).
//   node tests/oracle_js/braille_oracle.mjs <partcraft-0.17.0>/app > tests/data/braille_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const B = await import(pathToFileURL(path.join(appDir, 'braille.js')).href);
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const run = (fn) => { try { return { ok: J(fn()) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [];
// a string of 50000 characters or more is saved as { $rep: [its first character, its length] } (the Rust test rebuilds it)
const A = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'string' && v.length >= 50000 ? { $rep: [v[0], v.length] } : v)));
const K = (op, args, fn) => cases.push({ op, args: A(J(args)), out: A(run(fn)) });

const texts = ['abc', 'Hello, World!', 'ABC xyz', 'Room 12.5', '1,000.50', '123abc', '12 a', '1a', '1j', '1k', 'a1b', 'A1', 'x.y', '12.', '.5', '1.a', 'It\'s - a ; test: yes? no!',
  'caf\u00e9', 'e\u0301', '\u2801\u2803', '\u2800a', '\u2840', '\u28ff\u2801', 'tab\there', 'a\r\nb\rc\n\n', '', '\n', 'x\n\ny', '{Room}', 'a\u{1F600}b', 'ABCDEFGHIJKLMNOPQRSTUVWXYZ', '0123456789',
  '9 8,7.6', 'é ñ ü', '\u00a0', 'a\u200db'];
for (const t of texts) K('brailleCells', [t], () => B.brailleCells(t));
for (const t of ['abc', 'ABC xyz', '\u2840', 'x\u2840 \u28ff y', 'é', '1', '2a']) { const r = B.brailleCells(t); K('brailleRefusal', [r.refused], () => B.brailleRefusal(r.refused)); }
K('brailleRefusal', [['\u2840', 'q', '\u28ff']], () => B.brailleRefusal(['\u2840', 'q', '\u28ff']));
K('brailleRefusal', [[]], () => B.brailleRefusal([]));
for (const c of [' ', 'a', 'A', 'z', '`', '~', '\u007f', '\u001f', '0', '9', '_', '^', '\\', '[', ']', '#', '"', '\'', '\u00e9', '\t', '\u{1F600}', '{', '|', '}']) K('brfCell', [c], () => B.brfCell(c));
const brfTexts = ['HELLO', 'hello world', 'A\fB', 'A\f\f', 'A\f\n\f', 'A   \nB  \n\n', '\f', '', 'x\ty', 'a\u00e9b\u00e9\n\u00e9', 'A\nB\f\u00e9', '\u00e9\f', 'one\r\ntwo\rthree', 'q\u{1F600}\f\u{1F600}z', ' \n \n', '#ABC\n,HELLO', 'A\f\f\f'];
for (const t of brfTexts) K('brfPages', [t], () => B.brfPages(t));
for (const [p, n] of [[undefined, 3], [1, 3], [2, 3], [3, 3], [9, 3], [0, 3], [-4, 3], [null, 2], [1, 1], [2.5, 4]]) K('brfPage', [{ page: p }, n], () => B.brfPage({ page: p }, n));
for (const [r, pg] of [[[{ ch: 'a\u00e9', page: 1, line: 2 }].slice(0, 0), 1], [[{ ch: '\u00e9', page: 1, line: 2 }], 1], [[{ ch: '\t', page: 2, line: 1 }], 3], [[{ ch: '\u0301', page: 1, line: 1 }, { ch: '\u200b', page: 1, line: 2 }, { ch: '\u{1F600}', page: 2, line: 3 }, { ch: '\u00a0', page: 2, line: 3 }, { ch: '\u007f', page: 1, line: 1 }, { ch: '\u0001', page: 1, line: 1 }, { ch: '\u00ad', page: 1, line: 1 }], 2]]) K('brfRefusal', [r, pg], () => B.brfRefusal(r, pg));
const cellsList = [[[[1, 2], []], [[3]]], [], [[[1, 1]]], [[[2, 1]]], [[[0]]], [[[7]]], [[[1.5]]], [[[1, 2, 3, 4, 5, 6, 6]]], [[[1, 2, 3, 4, 5, 6]]], 'x', null, [null], [[null]], [[['1']]], Array.from({ length: 20 }, () => []), Array.from({ length: 21 }, () => []), [Array.from({ length: 2000 }, () => [1])], [Array.from({ length: 2001 }, () => [1])], [Array.from({ length: 1000 }, () => [1]), Array.from({ length: 1001 }, () => [1])], [[[1, 3, 5]]], [[[]]]];
for (const c of cellsList) K('goodCells', [c], () => B.goodCells(c));
const base = { type: 'braille', plane: { kind: 'base', name: 'top' }, at: [0, 0], angle: 0, text: 'abc', plate: false, margin: 3, plateHeight: 0.6, ...B.brailleDefaultSizes() };
const F = (o) => ({ ...base, ...o });
K('brailleDefaultSizes', [], () => B.brailleDefaultSizes());
K('consts', [], () => ({ BRAILLE_SIZES: B.BRAILLE_SIZES, BRAILLE_PLATE: B.BRAILLE_PLATE, TEXT: B.BRAILLE_TEXT_MAX, LINES: B.BRAILLE_LINES_MAX, CELLS: B.BRAILLE_CELLS_MAX, BRF: B.BRF_TEXT_MAX, PERLINE: B.BRF_CELLS_PER_LINE, PERPAGE: B.BRF_LINES_PER_PAGE, TABLE: B.BRF_TABLE, NUM: B.NUMBER_SIGN, CAP: B.CAPITAL_SIGN, LET: B.LETTER_SIGN }));
const feats = [
  F({}), F({ text: 'Hello World 12' }), F({ grade: 'brf', text: 'HELLO' }), F({ grade: 'brf', text: 'A\fB\fC', page: 2 }), F({ grade: 'brf', text: 'A\fB', page: 9 }), F({ grade: 'brf', text: 'x'.repeat(100001) }),
  F({ grade: 'brf', text: '\u00e9' }), F({ grade: 'brf', text: 'A'.repeat(41) }), F({ grade: 'brf', text: 'A\n'.repeat(26) }), F({ grade: '2', cells: [[[1, 2], [3]], []], text: 'ab' }), F({ grade: '2', cells: [[[1, 1]]], text: 'ab' }), F({ grade: '2', cells: [[]], text: 'ab' }),
  F({ text: 5 }), F({ text: undefined }), F({ text: '' }), F({ text: ' ' }), F({ text: 'a'.repeat(501) }), F({ text: 'a\n'.repeat(21) }), F({ text: 'a\n'.repeat(19) + 'a' }), F({ text: '\u2840' }), F({ text: '\u2840q' }), F({ text: 'é' }), F({ text: '\u{1F600}'.repeat(251) }),
  F({ dotDia: 0.1 }), F({ dotDia: 21 }), F({ dotHeight: 0.01 }), F({ dotSpacing: 0.2 }), F({ cellSpacing: 101 }), F({ lineSpacing: 0.5 }), F({ margin: -1 }), F({ plateHeight: 0 }), F({ plateHeight: 101 }), F({ dotDia: '1.5' }), F({ dotDia: null }),
  F({ angle: 3601 }), F({ angle: -3600 }), F({ angle: 'x' }), F({ angle: undefined }), F({ dotDia: 2.4 }), F({ dotDia: 2.45 }), F({ dotDia: 2.5, dotSpacing: 2.6, cellSpacing: 6 }), F({ cellSpacing: 4, dotDia: 1.5 }), F({ lineSpacing: 5.5 }), F({ dotDia: 1.4, dotHeight: 0.9, dotSpacing: 2.3, cellSpacing: 7.6, lineSpacing: 11.5 }),
  F({ dotDia: 1.4 - 1e-10 }), F({ dotDia: 1.3 }), F({ dotHeight: 1 }), F({ dotSpacing: 2.7 }), F({ cellSpacing: 5 }), F({ lineSpacing: 12 }), F({ dotDia: 1.6 + 1e-10 }), F({ dotDia: undefined }), F({ dotHeight: 'x' }),
];
for (const f of feats) {
  K('brailleProblem', [f], () => B.brailleProblem(f));
  K('brailleWarnings', [f], () => B.brailleWarnings(f));
  if (!(typeof f.text === 'string' && f.text.length > 5000)) K('brailleLines', [f], () => B.brailleLines(f));
}
for (const f of [F({ text: 'a\u00e9' }), F({ grade: 'brf', text: 'A\u00e9' })]) K('brailleProblem', [f], () => B.brailleProblem(f));
// layout
const sizes = B.brailleDefaultSizes();
for (const lines of [[], [[]], [[[]]], [[[1, 2, 3, 4, 5, 6]]], [[[1], [2, 5], []], [[6]]], B.brailleCells('Hello World').lines, B.brailleCells('a\nbb\n\nccc').lines]) {
  K('brailleLayout', [lines, sizes], () => B.brailleLayout(lines, sizes));
  K('brailleLayout', [lines, { dotDia: 1, dotSpacing: 3, cellSpacing: 7, lineSpacing: 12 }], () => B.brailleLayout(lines, { dotDia: 1, dotSpacing: 3, cellSpacing: 7, lineSpacing: 12 }));
}
for (const [d, h] of [[1.5, 0.5], [0, 0], [2, 1], [1.5, 0], [3, 0.1], [-1, 1]]) K('domeVolume', [d, h], () => B.domeVolume(d, h));
// deps and uses
const nf = (n) => ['f' + n.length, 'g1'];
for (const f of [F({}), F({ plane: { kind: 'face', feature: 'f3', name: 'f3.end' } }), F({ plane: { kind: 'face', feature: 'f3' } }), F({ plane: { kind: 'face', feature: 'f3', name: 'f3.end' }, type: 'text' }), F({ plane: null }), F({ plane: { kind: 'face', feature: 'f1', name: 'f1.x' } })]) K('brailleDeps', [f], () => B.brailleDeps(f, nf));
const parts = [{ features: [] }, { features: [{ type: 'extrude' }] }, { features: [base] }, { features: [F({ grade: 'brf' })] }, { features: [F({ grade: '2' })] }, { features: [F({ text: '{Room}' })] }, { features: [F({ text: '{Room}', grade: 'brf' })] }, { features: [F({ text: '{}' })] }, { features: [F({ text: '{1a}' })] },
  { features: [F({ text: '{_a}' })] }, { features: [F({ text: '{\u00e9a}' })] }, { features: [F({ text: '{' + 'a'.repeat(40) + '}' })] }, { features: [F({ text: '{' + 'a'.repeat(41) + '}' })] }, { features: [F({ text: '{a{b}' })] }, { features: [F({ text: '{a b}' })] }, { features: [F({ text: '{\u4e2d}' })] }, { features: [F({ text: '{\u0301a}' })] }, { features: [F({ text: '{a}', grade: '2' })] }, { features: [F({ text: 7 })] }, { features: [F({ text: undefined })] }];
for (const p of parts) { K('usesBraille', [p], () => B.usesBraille(p)); K('usesBrfBraille', [p], () => B.usesBrfBraille(p)); K('usesContractedBraille', [p], () => B.usesContractedBraille(p)); K('brailleNamesUsed', [p], () => B.brailleNamesUsed(p)); }
// reader
const fakePlane = (p) => { if (!p || p.kind === 'bad') throw new Error('The plane is bad.'); if (p.kind === 'nodot') throw new Error('No dot'); return { ...p, read: true }; };
const readOf = (f, name = 'Br1') => { const g = { name }; const c = { readPlane: (p) => fakePlane(p), ids: new Set(), types: new Map() }; B.readBraille(f, g, c); return g; };
const goodF = { plane: { kind: 'base', name: 'top' }, at: [1, 2], angle: 10, text: 'abc', plate: true, margin: 3, plateHeight: 0.6, ...B.brailleDefaultSizes() };
const rf = [goodF, { ...goodF, grade: '1' }, { ...goodF, grade: '2', cells: [[[1], [2, 3]]] }, { ...goodF, grade: '2', cells: [[[2, 1]]] }, { ...goodF, grade: '2' }, { ...goodF, grade: 'brf', text: 'AB' }, { ...goodF, grade: 'brf', text: 'AB', page: 3 }, { ...goodF, grade: 'brf', text: 'AB', page: 1 }, { ...goodF, grade: 'brf', page: 0 }, { ...goodF, grade: 'brf', page: 1.5 }, { ...goodF, grade: 'brf', page: 100001 }, { ...goodF, grade: 'brf', page: 100000 }, { ...goodF, grade: 'brf', page: null }, { ...goodF, page: 4 },
  { ...goodF, grade: 'x' }, { ...goodF, grade: null }, { ...goodF, text: 5 }, { ...goodF, text: 'a'.repeat(501) }, { ...goodF, text: 'a\n'.repeat(20) }, { ...goodF, grade: 'brf', text: 'A'.repeat(100000) }, { ...goodF, grade: 'brf', text: 'A'.repeat(100001) }, { ...goodF, at: [1] }, { ...goodF, at: [1, 'x'] }, { ...goodF, at: [1, 2e9] }, { ...goodF, at: 'ab' }, { ...goodF, angle: 4000 }, { ...goodF, angle: NaN }, { ...goodF, plate: 1 }, { ...goodF, plate: undefined },
  { ...goodF, dotDia: 0.1 }, { ...goodF, margin: -0.5 }, { ...goodF, plateHeight: 'a' }, { ...goodF, lineSpacing: 201 }, { ...goodF, plane: { kind: 'bad' } }, { ...goodF, plane: { kind: 'nodot' } }, { ...goodF, plane: null }, { ...goodF, extra: 1 }];
for (const f of rf) K('readBraille', [f], () => readOf(f));
K('readBraille', ['n'], () => readOf(goodF, 'Name'));
// translator
let nowTranslator = null;
K('brailleTranslator', [], () => B.brailleTranslator() === null);
const contractCases = [['abc', null], ['abc', { ok: true, cells: [[[1, 2], [3]]] }], ['{Room}', { ok: true, cells: [[[1]]] }], ['a'.repeat(501), { ok: true, cells: [[[1]]] }], ['a\n'.repeat(20) + 'a', { ok: true, cells: [[[1]]] }], ['abc', { ok: false, why: 'Nope.' }], ['abc', { ok: false }], ['abc', { ok: true, cells: [[[2, 1]]] }], ['abc', { ok: true, cells: [[[], []]] }], ['abc', { ok: true, cells: 'x' }], ['abc\n\n', { ok: true, cells: [[[1]], []] }], ['abc', 'throw'], ['abc', undefined], ['abc', { ok: false, why: 0 }], ['abc', { ok: true, cells: [[[1, 2, 3]], [[4]]] }]];
const cc = [];
for (const [text, r] of contractCases) {
  let seen = null;
  const fn = r === null ? null : (s) => { seen = s; if (r === 'throw') throw new Error('x'); return r; };
  const off = fn ? B.setBrailleTranslator(fn) : null;
  const orig = console.warn; console.warn = () => {};
  let out; try { out = J(await B.brailleContract(text)); } catch (e) { out = { err: String(e.message) }; }
  console.warn = orig;
  const has = B.brailleTranslator() !== null;
  if (off) off();
  cc.push({ text, r: J(r), set: fn !== null, out, seen, has, after: B.brailleTranslator() === null });
}
cases.push({ op: 'brailleContract', cases: cc });
// translator: off from an older registration does not remove a newer one
{
  const a = () => ({ ok: true, cells: [[[1]]] }), b = () => ({ ok: true, cells: [[[2]]] });
  const offA = B.setBrailleTranslator(a); const offB = B.setBrailleTranslator(b);
  offA(); const stillB = B.brailleTranslator() === b; offB();
  cases.push({ op: 'offOrder', out: { stillB, none: B.brailleTranslator() === null } });
}
process.stdout.write(JSON.stringify({ cases }));
