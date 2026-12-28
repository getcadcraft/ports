// Oracle for text_layout.rs (geom.js textLayout and the helpers under it, CadCraft 0.17.0, Node: no page measurers):
//   node text_layout_oracle.mjs <0.17.0 app dir> > data/text_layout_oracle.json
import path from 'node:path';
const APP = process.argv[2];
const G = await import(path.join(APP, 'geom.js'));
const M = await import(path.join(APP, 'mtext.js'));
const FACE = { adv: (s) => 0.6 * [...s].length, ends: (s) => { const c = [...s]; return c.length ? [0.05 * (c[0] === ' ' ? 0 : 1), 0.1] : [0, 0]; }, rise: (s) => (/[(\[]/.test(s) ? 1.19 : 1) };
const faceHook = (e, st) => (st ? (st.font === 'FACE' ? FACE : null) : (e.font === 'FACE' ? FACE : null));
const measureHook = (s, e) => (e.style === 'M' ? [...s].length * 0.5 * e.h * (e.wf || 1) : null);
const decodeHook = (e, rich) => (e.style === 'D' ? { s: e.s.toUpperCase() + '!', rich: null } : null);
const base = (o) => ({ h: 2.5, ...o });
const cases = [];
const add = (name, e) => { if (e.mt && e.s === undefined) e.s = M.plainOf(e.mt); cases.push({ name, e: base(e) }); };
const long = 'a long line of words that should wrap at the width given by the wrap width number';
add('plain', { s: 'Hello' });
add('plain2', { s: 'Hello\nWorld\n\nlast' });
add('empty', { s: '' });
add('emptyLines', { s: '\n\n' });
for (const ww of [0, 5, 10, 30, 60]) add('wrap' + ww, { s: long, ww });
add('wrapNL', { s: long + '\nshort\n' + long, ww: 25 });
add('wrapLongWord', { s: 'supercalifragilisticexpialidocious word', ww: 8 });
add('wrapSpaces', { s: 'a    b    c    d    e    f', ww: 6 });
add('wrapTrail', { s: 'abc def   \nghi', ww: 8 });
for (const ha of ['left', 'center', 'right']) for (const va of ['baseline', 'bottom', 'middle', 'top']) add(`al-${ha}-${va}`, { s: 'one\nlonger line\nx', ha, va });
add('ls', { s: 'a\nb\nc', ls: 1.5 });
add('wf', { s: 'wide text\nx', wf: 2 });
add('wf0', { s: 'x', wf: 0 });
add('accents', { s: 'Ángel Çe\nplain\nÀÉÎ' });
add('accentsLow', { s: 'àéî\nplain' });
add('accent1', { s: 'Á' });
add('cjk', { s: '中文字 日本語\nabc' });
add('emoji', { s: '😀 emoji\nline 😀 two', ww: 9 });
for (const font of ['Courier New', 'Calibri', 'Arial', 'Verdana', 'Unknown Face', 'FACE', 'txt.shx']) { add('font-' + font, { s: 'Hello world\nsecond ÀÉ', font }); add('fontwrap-' + font, { s: long, font, ww: 40 }); }
add('rtl1', { s: 'שלום עולם' });
add('rtl2', { s: 'abc שלום' });
add('rtl3', { s: 'שלום abc\nabc\nمرحبا بالعالم' });
add('rtl4', { s: 'שלום עולם שלום עולם שלום עולם שלום', ww: 12 });
add('rtl5', { s: 'abc ١٢٣ مرحبا (x)', ha: 'right' });
add('rtl6', { s: 'لا ال لأ', ha: 'center' });
const rich = {
  color: '{\\C1;red} normal \\H2x;big\\H1x; small', bold: '\\fArial|b1;bold text\\Pnext', stack: 'a \\S1/2; and \\S1^2; end', stack2: '\\S1#2;', tab: 'tab\tstops\tx', tab2: 'a^Ib^Ic',
  para: '\\pxi-1.5,l3,t3,6;a\tb\tc\\Pnext line', paraq: '\\pxqc;centre\\Pleft\\pxqr;right', paraq2: '\\pxqr;right text\\Pxqc;mid', ind: '\\pi5,l2;indented first line\\Pother',
  track: '\\T1.5;tracked text', trackb: '\\fArial|b1;\\T1.3;bold tr', wide: '\\W2;wide text\\W1;normal', hgt: 'a\\H0.5x;b\\H3;c', mono: '\\fCourier New|b0|i0;mono code and \\fArial;sans',
  face: '\\FFACE;shx run\\Pplain run', face2: '\\fFACE|b1;tf run', accent: '{\\C1;Á} line\\PÇ Ã line\\Pplain', bigline: 'small\\P\\H3x;BIG\\Psmall', blanks: 'a\\H3x; \\H1x;b', blank2: 'x\\H4x; ', ul: '\\Lunder\\l \\Oover\\o \\Kstrike\\k',
  rtl: '{\\C1;שלום} abc', rtl2: 'abc \\fArial|b1;שלום עולם\\f; xyz', rtl3: '{\\C1;مرحبا}{\\C2;بالعالم} test', rtl4: 'لا\\H2x;ل', multi: 'one\\Ptwo {\\C2;three}\\Pfour\\P\\Pfive',
};
for (const [k, mt] of Object.entries(rich)) {
  add('rich-' + k, { mt });
  add('rich-' + k + '-c', { mt, ha: 'center', va: 'middle' });
  add('rich-' + k + '-r', { mt, ha: 'right', va: 'top' });
  add('rich-' + k + '-w', { mt, ww: 10 });
  add('rich-' + k + '-wc', { mt, ww: 6, ha: 'center', wf: 1.2, ls: 1.1 });
}
add('rich-mismatch', { s: 'different', mt: '{\\C1;red}' });
add('rich-font', { mt: 'abc \\H2x;def', font: 'Calibri' });
add('rich-font2', { mt: 'abc \\fCourier New;def', font: 'Verdana', ww: 8 });
add('rich-FACEfont', { mt: 'abc (def) \\H2x;g', font: 'FACE', ww: 8 });
add('rich-FACE-ha', { mt: 'abc (def)\\P[x]', font: 'FACE', ha: 'center' });
add('plain-FACE-ha-c', { s: 'abc (def)\nxyz', font: 'FACE', ha: 'center' });
add('plain-FACE-ha-r', { s: 'abc (def)', font: 'FACE', ha: 'right' });
add('plain-FACE-ha-l', { s: ' abc', font: 'FACE' });
add('plain-FACE-wrap', { s: long, font: 'FACE', ww: 30 });
const modes = { none: () => {}, face: () => G.setRunFace(faceHook), measure: () => G.setTextMeasure(measureHook), decode: () => G.setTextDecode(decodeHook) };
const out = { cases: cases.map((c) => c.e), modes: Object.keys(modes), results: {} };
const fl = (x) => (typeof x === 'number' && !Number.isFinite(x) ? String(x) : x);
const sumRun = (r) => [r.text, r.x, r.w, r.hf, r.tab ? 1 : 0, r.stack ? [r.stack.num, r.stack.den, r.stack.sep] : null, r.sp ?? 0, r.level ?? null, r.draw ?? null, r.bidi ? [r.bidi.before, r.bidi.after] : null, r.shx ? 1 : 0, r.st ? [!!r.st.b, r.st.font ?? null] : null];
const sum = (l) => ({ lines: l.lines, widths: l.widths.map(fl), box: [l.box.x, l.box.y, l.box.w, l.box.h].map(fl), baselines: l.baselines.map(fl), rtl: l.rtl ?? null, dx: l.dx ? l.dx.map(fl) : null, runs: l.runs ? l.runs.map((rs) => rs.map(sumRun)) : null });
for (const [mode, setup] of Object.entries(modes)) {
  G.setRunFace(null); G.setTextMeasure(null); G.setTextDecode(null);
  setup();
  const res = [];
  cases.forEach((c, i) => {
    const e = { ...c.e };
    if (mode === 'measure' || mode === 'decode') { if (i % 3 === 0) e.style = mode === 'measure' ? 'M' : 'D'; else return res.push(null); }
    if (mode === 'face' && !(e.font === 'FACE' || (e.mt && /FACE/.test(e.mt)))) return res.push(null);
    res.push(sum(G.textLayout(e)));
  });
  out.results[mode] = res;
}
G.setRunFace(null); G.setTextMeasure(null); G.setTextDecode(null);
out.styled = cases.map((c, i) => (i % 3 === 0 ? 1 : 0));
console.log(JSON.stringify(out));
