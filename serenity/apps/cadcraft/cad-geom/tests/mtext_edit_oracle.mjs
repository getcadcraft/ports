// Oracle for mtext_edit.rs (the pure half of mtext-edit.js, CadCraft 0.17.0):
//   node mtext_edit_oracle.mjs <0.17.0 app dir> > data/mtext_edit_oracle.json
// mtext-edit.js imports DOM modules (font-picker, color-dialog); they are replaced by empty stubs in a temp copy.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
const APP = process.argv[2];
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'me-'));
let src = fs.readFileSync(path.join(APP, 'mtext-edit.js'), 'utf8');
src = src.replace(/import \{ createFontPicker \}.*\n/, 'const createFontPicker = null;\n').replace(/import \{ colorButton \}.*\n/, 'const colorButton = null;\n').replace(/from '\.\//g, `from '${APP}/`);
fs.writeFileSync(path.join(tmp, 'me.mjs'), src);
const E = await import(path.join(tmp, 'me.mjs'));
const out = {};
const T = (text, st) => ({ text, ...(st ? { st } : {}) });
const P = { para: true };
const lead = ['', '\\pxqc;', '\\pxqr;{\\C7;TOTAL}', '{\\pxqc;\\C7;TOTAL 12}', '\\pxi-3,l3,t4,8,qc;\\W0.8;\\T1.2;abc', '\\Q15;\\A1;x', '\\pql;text', 'plain', '{{\\W2;\\pxqj;a}}', '\\pxqd,ql;', '\\p', '\\pi1;\\pxqc;AB', '{\\Fromans;\\pxqc;A}', '\\A', '\\H2x;\\pxqc;', '\\fArial|b1;\\pxqc;', '\\P\\pxqc;', 'ab\\pxqc;', '\\W'];
out.lead = lead.map((m) => [m, E.leadCodes(m)]);
const aligns = ['', '\\pxqc;', '\\pxqr;', '\\pxql;', '\\pxqj;', '\\pxqd;', '\\pqc;', '\\pxi1,qr;', '\\pxqc;\\pxqr;', '\\pxqc;\\pql;', '\\pa,qc;', '\\pxa-qc;', '\\pxaqc;', '\\pqc', '\\pxqc', '\\p;', '\\pxq;', '\\pxqcc;', '\\pyqc;', '\\pxi-3,l3,t4,8,qc;\\W0.8;', '\\pxqc,qr;', '\\pxqz;', '\\pxxqc;'];
out.align = aligns.map((m) => [m, E.leadAlign(m), E.dropAlign(m)]);
out.align.push(...['\\pxqc;\\pxi1,qr;\\pxql,t5;', '\\pqc;\\pqr;', 'x\\pxqc;y\\pxi2;z', '\\pxqc,qr', '\\\\pxqc;', null, undefined].map((m) => [m ?? null, E.leadAlign(m), E.dropAlign(m)]));
const reds = '#ff0000', blue = '#0000ff';
const base = (o) => o;
const cases = [
  [[T('hello')], {}], [[T('a'), T('b')], {}], [[T('a\nb'), P, T('c')], {}], [[T('x', { b: true })], {}], [[T('x', { i: true }), T('y', { u: true }), T('z', { k: true })], {}],
  [[T('x', { font: 'Arial' })], {}], [[T('x', { font: 'Arial' })], { font: 'Arial' }], [[T('x', { font: 'Courier New' })], { font: 'Arial' }], [[T('x', { font: 'Courier New', b: true, i: true })], { font: 'Arial' }], [[T('x', { font: 'nothing-here' })], {}],
  [[T('x', { b: true })], { font: 'Times New Roman' }], [[T('x', { color: reds })], {}], [[T('x', { color: blue }), T('y', { color: '#123456' })], {}], [[T('x', { color: { aci: 7 } })], {}], [[T('x', { color: { aci: 1 } }), T('y', { color: { aci: 1 } }), T('z', { color: { aci: 2 } })], {}],
  [[T('x', { rel: 1.5 })], {}], [[T('x', { rel: 1.004 })], {}], [[T('x', { rel: 1.006 })], {}], [[T('x', { rel: 0.5 })], {}], [[T('x', { rel: 2.00049 })], {}], [[T('x', { rel: 0.3333333 })], {}], [[T('x', { rel: 1.0051 }), T('y', { rel: 1 }), T('z')], {}], [[T('x', { rel: 0 })], {}],
  [[{ stack: '1/2' }], {}], [[{ stack: '1/2', st: { b: true } }], {}], [[T('a'), { stack: 'x/y' }, T('b')], {}], [[{ stack: 'abc' }], {}], [[{ stack: 'a/b/c' }], {}], [[{ stack: '' }], {}], [[{ stack: '1/2', st: { color: { aci: 3 }, rel: 1.5, u: true } }], {}],
  [[T('a\tb')], {}], [[T('a\tb', { b: true })], {}], [[T('\t')], {}], [[T('back\\slash {braces}')], {}], [[T('back\\slash {braces}', { u: true })], {}], [[T('line1\nline2', { b: true })], {}], [[T('')], {}], [[], {}], [[P, P], {}], [[T('a'), P, T('b', { i: true })], {}],
  [[T('x', { u: true, k: true, b: true, color: reds, rel: 1.2, font: 'Arial' })], {}], [[T('x')], { lead: '\\pxqc;' }], [[T('x', { b: true })], { lead: '\\pxqc;\\W0.8;' }], [[], { lead: '\\pxqc;' }], [[T('x')], { lead: '' }],
  [[T('x', { font: '' }), T('y', { font: null })], {}], [[T('x', { font: 'Arial' }), T('y', { font: 'arial' })], {}], [[T('x', { color: '#ff0000' }), T('y', { color: '#FF0000' })], {}], [[T('x', { color: '#ffffff' })], {}], [[T('x', { color: '#000000' })], {}], [[T('x', { color: '#010203' })], {}], [[T('x', { color: '#80ff7f' })], {}],
  [[T('x', { color: '' })], {}], [[T('x', { color: '#12' })], {}], [[T('a', { rel: 1 }), T('b', { rel: undefined }), T('c', { rel: null })], {}], [[T('x', { b: false, i: 0, u: null })], {}], [[T('a ', { b: true }), T(' b', { b: true }), T('c')], {}],
  [[T('日本語', { font: 'MS Gothic' })], {}], [[T('é', { b: true })], {}],
];
out.runs = cases.map(([runs, b]) => ({ runs, base: b, r: E.runsToMtext(runs, b) }));
console.log(JSON.stringify(out));
