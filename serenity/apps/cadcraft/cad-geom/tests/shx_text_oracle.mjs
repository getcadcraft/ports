// Oracle for shx_text.rs, shx_lib.rs, mtext_draw.rs (shx-text.js, shx-lib.js, mtext-draw.js runColor; CadCraft 0.17.0):
//   node shx_text_oracle.mjs <0.17.0 app dir> > data/shx_text_oracle.json
// shx-text.js is loaded through a copy that exports its walk hook and helpers (they are module-private).
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
const APP = process.argv[2];
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'st-'));
let src = fs.readFileSync(path.join(APP, 'shx-text.js'), 'utf8').replace(/from '\.\//g, `from '${APP}/`);
src = src.replace('setShxHook((doc, te, color) =>', 'const __hook = (doc, te, color) =>').replace(/\n\}\);\n\n\/\*\* Styles that name/, '\n};\nsetShxHook(__hook);\n\n/** Styles that name');
src += '\nexport { __hook as shxHook };\n';
fs.writeFileSync(path.join(tmp, 'st.mjs'), src);
const T = await import(path.join(tmp, 'st.mjs'));
const G = await import(path.join(APP, 'geom.js'));
const SX = await import(path.join(APP, 'shx.js'));
const L = await import(path.join(APP, 'shx-lib.js'));
const MD = await import(path.join(APP, 'mtext-draw.js'));
const enc = (s) => [...s].map((c) => c.charCodeAt(0));
const u16 = (n) => [n & 255, (n >> 8) & 255];
const u32 = (n) => [n & 255, (n >> 8) & 255, (n >> 16) & 255, (n >>> 24) & 255];
const sh = (name, ops) => [...enc(name), 0, ...ops, 0];
const hdr = (kind) => [...enc(`AutoCAD-86 ${kind} 1.0\r\n`), 0x1a];
const fhead = (name, above, below, modes, extra = []) => [...enc(name), 0, above, below, modes, ...extra];
function shapesFont(map, head) {
  const items = [[0, head], ...Object.entries(map).map(([k, v]) => [Number(k), v])];
  return new Uint8Array([...hdr('shapes'), 0, 0, 0, 0, ...u16(items.length), ...items.flatMap(([c, d]) => [...u16(c), ...u16(d.length)]), ...items.flatMap(([, d]) => d)]);
}
function bigfont(map, ranges, head) {
  const items = [[0, head], ...Object.entries(map).map(([k, v]) => [Number(k), v])];
  const base = hdr('bigfont').length + 6 + ranges.length * 4 + items.length * 8;
  let off = base; const idx = [], data = [];
  for (const [c, d] of items) { idx.push(...u16(c), ...u16(d.length), ...u32(off)); data.push(...d); off += d.length; }
  return new Uint8Array([...hdr('bigfont'), 0, 0, ...u16(items.length), ...u16(ranges.length), ...ranges.flatMap(([a, b]) => [...u16(a), ...u16(b)]), ...idx, ...data]);
}
const V = (len, dir) => (len << 4) | dir;
const base = {
  32: sh('SP', [2, V(8, 0)]), 63: sh('Q', [2, V(3, 4), 1, V(2, 4)]), 65: sh('A', [2, V(2, 0), 1, V(14, 2), V(14, 14), 2, V(7, 9), 1, V(5, 0)]), 66: sh('B', [1, V(10, 4), V(5, 0), V(5, 12), V(4, 0), V(5, 12), V(10, 8)]),
  67: sh('C', [1, 0x0a, 8, 0x1c]), 40: sh('(', [2, V(3, 0), 1, V(14, 3), V(12, 5)]), 49: sh('1', [2, V(2, 0), 1, V(10, 4)]), 0x41a: sh('KA', [1, V(12, 4)]), 0x5d0: sh('ALEF', [1, V(6, 0), V(6, 4)]), 0xfe8d: sh('AL', [1, V(4, 0)]), 0xe9: sh('e', [1, V(5, 0), V(2, 4)]),
  0x31: sh('1b', [1, V(9, 4)]), 0x2c: sh(',', [1, V(2, 11)]),
};
const romans = shapesFont(base, fhead('ROMANS', 21, 7, 0)), simplex = shapesFont({ ...base, 65: sh('A', [1, V(5, 0), V(5, 4)]) }, fhead('SIMPLEX', 10, 3, 0));
const big = bigfont({ 0x8140: sh('B1', [1, V(8, 0)]), 0x4e2d: sh('Z', [1, V(8, 0), V(8, 4)]) }, [[0x81, 0x9f]], fhead('BIGF', 21, 3, 0, [18, 0]));
const out = {};
const fb = (b) => [...b];
out.fonts = { romans: fb(romans), simplex: fb(simplex), big: fb(big), junk: [1, 2, 3] };
const ev = [];
const lib = T.LIB;
const log = (n, v) => ev.push({ n, v });
// --- library
log('fontKey', ['SIMPLEX.SHX', 'simplex', 'C:\\fonts\\Simplex.shx', '/a/b/Romans.Shx', '  Dim  ', '', 'x.SHX.shx', '.shx', 'a.shxx'].map((n) => [n, L.fontKey(n)]));
log('add-noname', lib.add('', romans)); log('add-junk', lib.add('x.shx', new Uint8Array([1, 2, 3])));
log('has0', [lib.has('romans'), lib.items.size]);
log('add-romans', lib.add('C:\\f\\Romans.SHX', romans)); log('add-simplex', lib.add('simplex.shx', simplex)); log('add-big', lib.add('big.shx', big));
log('replace', lib.add('romans.shx', romans)); log('get', [!!lib.get('ROMANS'), lib.get('nope') === null, lib.item('romans').name, lib.item('romans').bytes]);
log('list', lib.list()); log('reverse', [lib.setReverse('simplex', true), lib.setReverse('nope', true), lib.list().map((r) => r.reverse)]);
log('reverseOff', lib.setReverse('simplex', false));
log('session', [lib.addSession('sess.shx', simplex), lib.addSession('', simplex), lib.addSession('romans.shx', romans)]);
log('remove', [lib.remove('sess'), lib.remove('sess'), lib.items.size]);
out.libEvents = ev;
// --- doc
const styles = new Map([['Standard', { font: 'romans.shx' }], ['Big', { font: 'romans.shx', big: 'big.shx' }], ['Missing', { font: 'nofont.shx' }], ['TT', { font: 'Arial' }], ['TT2', { font: 'Calibri' }], ['Plain', { font: '' }], ['Dim', { font: 'dim' }], ['Simp', { font: 'simplex' }], ['TtfFile', { font: 'swiss.ttf' }], ['BigMissing', { font: 'romans.shx', big: 'nobig.shx' }], ['Rev', { font: 'simplex.shx' }]]);
const ents = [['Standard', 3], ['Missing', 2], ['Big', 1], ['Dim', 1], ['BigMissing', 1], ['Simp', 1]].flatMap(([s, n]) => Array.from({ length: n }, () => ({ type: 'text', style: s === 'Standard' ? undefined : s })));
const blockEnts = [{ type: 'text', style: 'Missing' }, { type: 'line' }];
const doc = { textStyles: new Map([...styles, ['Missing2', { font: 'NOFONT.SHX', big: 'other.shx' }], ['Unused', { font: 'unused.shx' }]]), all: () => ents, blocks: new Map([['b', { entities: blockEnts }]]) };
ents.push({ type: 'text', style: 'Missing2' });
T.useDoc(doc);
const sumFace = (f) => (f ? { name: f.name, reverse: f.reverse, big: !!f.big, adv: ['', 'A', 'AB (', 'e', '1,', '?!', 'ÀÉ', '\u05d0', 'A B'].map((s) => f.adv(s)), ends: ['', 'A', 'AB', ' A ', '(', '1', 'B('].map((s) => f.ends(s)), rise: ['', 'A', '(', 'A(', 'e'].map((s) => f.rise(s)) } : null);
out.styleNames = [...doc.textStyles.keys(), 'nostyle'];
const styleOut = {};
for (const alt of ['simplex.shx', 'Arial', '', 'romans', 'nofont.shx']) {
  T.setFontAlt(alt);
  styleOut[alt] = out.styleNames.map((s) => sumFace(T.styleFont(doc, { style: s === 'nostyle' ? undefined : s })));
}
out.styleFont = styleOut;
const names = ['romans.shx', 'ROMANS', 'simplex', 'dim', 'txt.shx', 'nofont.shx', 'Arial', 'Calibri', 'swiss.ttf', 'x.otf', 'big.shx', 'big', '', '  ', 'C:\\x\\romans.shx', 'isocp', 'Unknown Face'];
out.fontFor = {};
for (const alt of ['simplex.shx', 'Arial', 'romans', 'nofont.shx']) {
  T.setFontAlt(alt);
  out.fontFor[alt] = { alt: T.getFontAlt(), rows: ['S', 'F', 'f'].map((how) => names.map((n) => sumFace(T.fontFor(n, how)))) };
}
T.setFontAlt('simplex.shx');
out.fontNames = names;
out.setFontAlt = ['', '  ', ' Arial ', 'simplex.shx', null].map((v) => [v, T.setFontAlt(v)]);
T.setFontAlt('simplex.shx');
out.altIsShx = ['simplex.shx', 'Arial', 'romans', 'txt', 'x.SHX', '', 'dim', 'Calibri'].map((a) => { T.setFontAlt(a); return [a, T.getFontAlt()]; });
T.setFontAlt('simplex.shx');
out.missing = T.missingFonts(doc);
// --- layouts and the hook
const samples = [
  { s: 'AB (A)', style: 'Standard' }, { s: 'AB\nA (\nBBB', style: 'Standard', ha: 'center' }, { s: 'A B A B A B A B A B', style: 'Standard', ww: 12 }, { s: 'AB', style: 'Big' }, { s: 'AÀ', style: 'Missing' }, { s: 'AB', style: 'TT' }, { s: 'AB', style: 'Simp', ha: 'right', wf: 1.5 },
  { s: 'AB', style: 'Rev' }, { s: 'AB', style: 'nonexistent' }, { s: 'AB' }, { s: 'A\u05d0B', style: 'Standard' }, { s: '\u05d0\u05d0 AB', style: 'Standard', ha: 'right' }, { s: 'AB', style: 'Plain' },
  { mt: '\\Fromans.shx;AB \\fArial;AB \\Fsimplex;A', style: 'TT' }, { mt: '\\FNOPE.shx;AB \\fCalibri|b1;AB', style: 'Standard' }, { mt: '\\S1/A;', style: 'Standard' }, { mt: '\\S1^A; AB', style: 'Standard' }, { mt: '\\Fromans;A\\LB\\l \\OA\\o \\KB\\k', style: 'Standard' },
  { mt: '{\\C1;\\Fromans;A}{\\C2;\\Fromans;B}{\\C7;\\Fromans;A}{\\C0;\\Fromans;B}{\\C256;\\Fromans;B}{\\c255;\\Fromans;A}', style: 'Standard' }, { mt: '\\Fromans;\\Q15;AB\\Q0;AB \\W2;AB \\T1.5;AB \\H2x;A', style: 'Standard' }, { mt: '\\Fromans;A\\P\\Fromans;(B\\P\\Fromans;A', style: 'Standard' },
  { mt: '\\Fromans;A\u05d0 \u05d0A\\fArial;\u05d0', style: 'Standard' }, { mt: '\\pxqc;\\Fromans;AB\\Pxqr;\\Fromans;A', style: 'Standard' }, { mt: '\\Fromans;a\tA\tB', style: 'Standard' }, { mt: 'AB \\Fromans;A', style: 'Plain' }, { mt: '\\Fsimplex;AB', style: 'Plain', wf: 2, rot: 0.5, obl: 0.3, x: 5, y: -3 },
  { mt: '\\Fromans;AB', style: 'Big', ww: 9, ha: 'center', va: 'middle' }, { mt: '\\Fromans;A(\\Pxx', style: 'Standard', ls: 1.4 },
];
const toTe = (s, i) => ({ type: 'text', h: 2.5, x: 1, y: 2, rot: 0.25 * (i % 3), obl: i % 4 === 0 ? 0.2 : 0, ...s, s: s.s ?? s.mt?.replace(/\\[A-Za-z][^;]*;|\\[LlOoKk]|\\P|[{}]/g, (m) => (m === '\\P' ? '\n' : '')).replace(/\\S[^;]*;/g, '1/A') });
out.samples = samples.map(toTe);
const M = await import(path.join(APP, 'mtext.js'));
out.samples = samples.map((s, i) => { const t = toTe(s, i); if (t.mt) t.s = M.plainOf(t.mt); return t; });
const sumRun = (r) => [r.text, r.x, r.w, r.hf, r.tab ? 1 : 0, r.shx ? 1 : 0];
const sumLay = (l) => ({ lines: l.lines, widths: l.widths, box: [l.box.x, l.box.y, l.box.w, l.box.h], baselines: l.baselines, rtl: l.rtl ?? null, dx: l.dx ?? null, runs: l.runs ? l.runs.map((rs) => rs.map(sumRun)) : null });
const sumHook = (r) => (r === null ? null : { parts: r.parts.map((p) => ({ color: p.color, prims: p.prims.map((q) => [q.x1, q.y1, q.x2, q.y2]) })), rest: !!r.rest });
out.layouts = {}; out.hooks = {};
for (const alt of ['simplex.shx', 'Arial']) {
  T.setFontAlt(alt);
  out.layouts[alt] = out.samples.map((e) => sumLay(G.textLayout({ ...e })));
  out.hooks[alt] = out.samples.map((e) => ['#112233', 'ink'].map((c) => sumHook(T.shxHook(doc, { ...e }, c))));
}
T.setFontAlt('simplex.shx');
out.measure = out.samples.map((e) => G.textWidth('AB(', e));
out.runColor = [[undefined, 'base'], [{}, 'base'], [{ color: { aci: 1 } }, 'base'], [{ color: { aci: 0 } }, 'base'], [{ color: { aci: 7 } }, 'base'], [{ color: { aci: 256 } }, 'base'], [{ color: { aci: 300 } }, 'base'], [{ color: { rgb: '#aabbcc' } }, 'base'], [{ color: { rgb: '#000000' } }, 'base'], [{ color: { aci: 7 } }, 'base', 'white'], [{ color: { aci: 0 } }, 'base', '#000'], [{ color: { aci: 9 } }, 'b'], [{ color: { aci: 8 } }, 'b'], [{ color: { aci: 255 } }, 'b'], [{ color: { aci: 40 } }, 'b']].map(([st, b, ink]) => ({ st: st ?? null, b, ink: ink ?? null, r: ink === undefined ? MD.runColor(st, b) : MD.runColor(st, b, ink) }));
out.consts = { UNDERLINE_DROP: MD.UNDERLINE_DROP, UNDERLINE_HAIR: MD.UNDERLINE_HAIR, NO_KERNING: MD.NO_KERNING, FONT_ALT: T.FONT_ALT };
// the library emptied: every hook falls back
T.LIB.clear();
out.empty = { layout: out.samples.slice(0, 4).map((e) => sumLay(G.textLayout({ ...e }))), hook: T.shxHook(doc, out.samples[0], 'x'), styleFont: sumFace(T.styleFont(doc, { style: 'Standard' })) };
console.log(JSON.stringify(out, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? String(v) : v)));
