// Oracle for mtext.rs (mtext.js, CadCraft 0.17.0):
//   SBX_CWD=... sbx -- node mtext_oracle.mjs <0.17.0 app dir> > data/mtext_oracle.json
import path from 'node:path';
const APP = process.argv[2];
const M = await import(path.join(APP, 'mtext.js'));
const raws = ['', '{', '}}', '\\', 'a\\', '\\Pab', 'x\\Py\\Pz', '\\S1/2;', '\\S1^2;', '\\S1#2;', '\\S;', '\\S1/2', '\\Sa/b;c', '\\S/;', '\\U+00e9x', '\\U+00E', 
  '\\fArial|b1|i1;text', '\\Farial.shx;x{\\fCourier New|b0|i0;y}z', '\\fArial|b1;a\\f;b', '{\\Cx;a}b', '\\C1;a\\C256;b\\C0;c\\C-3;d', '\\c255;x\\c16777216;y\\c65280;z\\cabc;w',
  '\\H2x;a\\H0.5x;b\\H3;c\\H2x;d\\H0;e\\H-2x;f', '\\H2x;a{\\H3x;b}c', '\\pxi-1.5,l3,t3,6,9;ab', '\\pi4.7,l1,qc;a', '\\pt3,5,tx7,4;a', '\\pt3,5,i2,7;a', '\\pxqr;a\\pql;b\\pqj;c\\pqd;d\\pt1,2;e\\pi1;f', '\\p;a', '\\pi.;b',
  '\\W2;\\Q15;\\T1.3;x', '\\W0;a\\Q;b\\T-1;c\\Tabc;d', '\\L a \\l b \\O c \\o \\K d \\k e', 'a\tb^Ic\t\t', 'a\\~b', '\\{x\\}', '\\\\', '\\Q15;abc', '\\Q-1.5e;abc', '\\Qabc', '\\z', '\\A1;x\\N;y\\X;z',
  '😀\\P中', 'a{b{c}d}e}f{', '{\\L under\\l }tail', '\\L{\\o}a', '\\Fdim|c0;t', '\\f|b1;x', 'one\\Ptwo{\\C2;three}\\Pfour'];
const out = { raws };
const stJson = (st) => JSON.parse(JSON.stringify(st, (k, v) => (v === undefined ? null : v)));
out.tokenize = raws.map((r) => M.tokenize(r).map((t) => ({ kind: t.kind, src: t.src, plain: t.plain, num: t.num ?? null, den: t.den ?? null, sep: t.sep ?? null })));
out.plainOf = raws.map((r) => M.plainOf(r));
out.hasFormatting = raws.map((r) => M.hasFormatting(r));
out.parse = raws.map((r) => {
  const p = M.parse(r), ids = new Map();
  return { plain: p.plain, segs: p.segs.map((g) => { if (!ids.has(g.st)) ids.set(g.st, ids.size); return { text: g.text, para: !!g.para, tab: !!g.tab, stack: g.stack ?? null, sid: ids.get(g.st), st: stJson(g.st) }; }) };
});
const edits = [['abc', 'abc', 'abXc'], ['abc', 'abc', 'abc'], ['{\\C1;abc}def', 'abcdef', 'abcXdef'], ['{\\C1;abc}def', 'abcdef', 'Xabcdef'], ['{\\C1;abc}def', 'abcdef', 'ab'], ['{\\C1;abc}def', 'abcdef', ''], ['{\\C1;abc}def', 'abcdef', 'adef'],
  ['a\\Pb', 'a\nb', 'ab'], ['a\\Pb', 'a\nb', 'a\nXb'], ['a\\Pb', 'a\nb', 'a\n\nb'], ['\\S1/2;x', '1/2x', '1/3x'], ['\\S1/2;x', '1/2x', 'x'], ['\\S1/2;x', '1/2x', '1/2xy'], ['a{b}c', 'abc', 'a{b}c'], ['a{b}c', 'abc', 'a\\b'],
  ['\\fArial|b1;text here', 'text here', 'text there!'], ['abc', 'xyz', 'abd'], ['a\tb', 'a b', 'a  b'], ['hello world', 'hello world', 'help me, world'], ['😀ab', '😀ab', '😀aXb'], ['😀ab', '😀ab', 'ab'], ['\\Lx\\l', 'x', 'xy'], ['\\Lx\\l', 'x', 'y'], ['abc{d}', 'abcd', 'a{b}cd'], ['a', 'a', 'a\\{b'], ['A\\Pb', 'A\nb', 'A\nb\nc'], ['abc', 'abc', 'a\nb']];
out.edits = edits.map(([raw, o, n]) => ({ raw, o, n, r: M.editPlain(raw, o, n) }));
out.hunks = [['', ''], ['', 'a'], ['abc', ''], ['abc', 'abc'], ['abcdef', 'abXdeYf'], ['😀ab', 'ab😀'], ['aaaa', 'aa'], ['kitten', 'sitting'], ['abXcd', 'abYYcd'], ['the quick brown fox', 'a quick red fox jumps']].map(([a, b]) => ({ a, b, r: M.hunks(a, b) }));
const sts = [null, undefined, {}, { h: { rel: 2 } }, { h: { abs: 5 } }, { h: { rel: 0.5 } }];
out.heightFactor = [];
for (const st of sts) for (const h of [0, -1, 2.5, 10]) out.heightFactor.push({ st: st === undefined ? 'undef' : st, h, r: M.heightFactor(st, h) });
const wp = [[{ s: 'abc', mt: '{\\C1;abc}' }, { s: 'abXc' }], [{ s: 'abc', mt: '{\\C1;abc}' }, { s: 'abc', mt: 'zzz' }], [{ s: 'abc', mt: '{\\C1;ab}c' }, { s: 'abc' }], [{ s: 'abc' }, { s: 'x' }], [{ s: 'abc', mt: 'mismatch' }, { s: 'x' }], [{ s: 'ab', mt: '\\fArial|b1;ab' }, { s: 'ab!' }], [{ s: 'ab', mt: '\\Lab' }, { s: 'b' }]];
out.withPlain = wp.map(([o, n]) => { const r = M.withPlain(o, n); return { o, n, r: r === n ? 'same' : r }; });
out.richOf = [{ s: 'abc', mt: '{\\C1;abc}' }, { s: 'abd', mt: '{\\C1;abc}' }, { s: 'abc', mt: '' }, { s: 'abc' }, { s: 'ab', mt: '\\S1/2;' }, { s: '1/2', mt: '\\S1/2;' }].map((e) => { const r = M.richOf(e); return { e, r: r ? { plain: r.plain, n: r.segs.length } : null }; });
console.log(JSON.stringify(out));
