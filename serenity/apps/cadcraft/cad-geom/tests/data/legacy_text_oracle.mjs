// CC_APP=<path to cadcraft-0.17.0/app> node legacy_text_oracle.mjs > legacy_text_oracle.json
// Runs app/legacy-text.js (CadCraft 0.17.0): byteOf, isByteText, decodeLegacy (tcvn3, vni), profileOf, displayOf, convertText
// (with convertMt inside). A loader hook appends an export line for convertText.
import { register } from 'node:module';
const A = process.env.CC_APP || 'cadcraft-0.17.0/app';
const hooks = `export async function load(url, ctx, next){ const r = await next(url, ctx); if (url.endsWith('/legacy-text.js')) r.source = String(r.source)+'\\nexport { convertText, convertMt, decodeVni, decodeTcvn3, lowerByte };'; return r; }`;
register('data:text/javascript,' + encodeURIComponent(hooks));
const L = await import(A + '/legacy-text.js');
const { richOf } = await import(A + '/mtext.js');
let seed = 12345;
const rnd = () => { seed = (seed * 1103515245 + 12345) & 0x7fffffff; return seed / 0x7fffffff; };
const out = {};
const cps = [0, 65, 127, 128, 0xA1, 0xFF, 0x100, 0x102, 0x20AC, 0x20AB, 0x300, 0x2019, 0x1EA0, 0x1F600, 0x152, 0x17F];
out.byteOf = cps.map((c) => [c, L.byteOf(c)]);
const pick = (a) => a[Math.floor(rnd() * a.length)];
const rstr = (pool, n) => Array.from({ length: n }, () => String.fromCodePoint(pick(pool))).join('');
const tcPool = [...Array(256).keys()].filter((b) => b >= 0x20);
const vniPool = [...'aeouyAEOUYaeouyAEOUY bcdn'].map((c) => c.codePointAt(0)).concat([0xF8, 0xF9, 0xFB, 0xF5, 0xEF, 0xE2, 0xE0, 0xE1, 0xE5, 0xE3, 0xE4, 0xEA, 0xE8, 0xE9, 0xFA, 0xFC, 0xEB, 0xF1, 0xD1, 0xEC, 0xED, 0xE6, 0xF3, 0xF2, 0xCC, 0xCD, 0xC6, 0xD3, 0xD2, 0xEE, 0xCE, 0xF4, 0xD4, 0xF6, 0xD6, 0xC2, 0xC0, 0xCA, 0x0102, 0x01A1, 0x0300, 0x0301, 0x20AB, 0x20AC, 0x1EA0, 0xD7, 0xDE]);
const strs = ['', 'abc', 'ViÖt Nam', 'Vi\u00F8t', 'tr\u00F6\u00F9ng', 'an\u00E2', 'AÙ', 'oâ', 'uâ', 'ay\u00E9', 'a\u00EA', 'ÔÖ', '\u00E0\u00E1\u00E2', 'Việt', '\u{1F600}x'];
for (let i = 0; i < 120; i++) strs.push(rstr(i % 2 ? tcPool : vniPool, 1 + Math.floor(rnd() * 14)));
for (let i = 0; i < 120; i++) strs.push(rstr(vniPool, 2 + Math.floor(rnd() * 10)));
out.decode = [];
for (const s of strs) for (const id of ['tcvn3', 'vni', 'nope']) for (const upper of [false, true]) out.decode.push({ s, id, upper, r: L.decodeLegacy(s, id, { upper }) });
out.lower = [-1, 0, 0xBF, 0xC0, 0xD6, 0xD7, 0xD8, 0xDE, 0xDF, 0xE0].map((b) => [b, L.lowerByte(b)]);
const names = ['.VnTime', '.VnTimeH', '.VnArial', '.VnArialH', 'vntime.ttf', 'C:\\Fonts\\VNTIME.TTF', '/x/y/.VnPresent', '.VnPresentH', 'VnSouthernH', 'VnLinus', '.vnlinusH', 'vn3d', '.Vn', 'Vn', 'VNI-Times', 'VNI Helve', 'vni_x.shx', 'VNI', 'VNIx', 'vni-', 'Arial', '', ' ', '".VnTime"', '.VnTime;', 'a\n.VnTime', 'x\\\n.VnTime', '.VnTimeH.TTF', '.VnTimeH.ttfx', 'VnTimeH .ttc', '\u212AVNI-x', 'ｖｎｉ'];
out.profile = names.map((n) => { const r = L.profileOf(n); return { n, r: r ? { id: r.profile.id, upper: r.upper, uf: r.profile.unicodeFont(n.replace(/^.*[\\/]/, '')) } : null }; });
const unicodeNames = ['Times', 'timesnr', 'Roman', 'Book Antiqua', 'Century', 'Serif', 'Souvenir', 'Palatino', 'Courier', 'Monospace', 'Consolas mono', 'Helvetica', ''];
out.uf = unicodeNames.map((n) => [n, L.profileOf('.VnTime').profile.unicodeFont(n)]);
const styles = new Map([['Standard', { font: 'Arial' }], ['Viet', { font: '.VnTime' }], ['VietH', { font: '.VnTimeH' }], ['Vni', { font: 'VNI-Times' }], ['Empty', {}]]);
const doc = { textStyles: styles };
const sample = (e) => ({ ...e });
const T = [
  { id: 1, type: 'text', s: 'ViÖt Nam', style: 'Viet' }, { id: 2, type: 'text', s: 'Vi\u00F8t', style: 'Vni' }, { id: 3, type: 'text', s: 'abc', style: 'Standard' },
  { id: 4, type: 'text', s: 'ViÖt', font: '.VnArial' }, { id: 5, type: 'text', s: 'abc def', style: 'VietH' }, { id: 6, type: 'text', s: 'Việt', style: 'Viet' },
  { id: 7, type: 'text', s: 'plain', font: '.VnTime.ttf', style: 'Standard' }, { id: 8, type: 'text', s: 'tr\u00F6\u00F9ng', mt: 'tr\u00F6\u00F9ng', style: 'Vni' },
  { id: 9, type: 'text', s: 'abc', mt: '{\\fArial|b1;abc}', style: 'Viet' }, { id: 10, type: 'text', s: 'ViÖt Nam', mt: '{\\f.VnTime|b0|i1;ViÖt}{\\b1;Nam}', style: 'Standard' },
  { id: 11, type: 'text', s: 'ViÖt', mt: '\\f.VnTime;Vi{\\C1;Ö}t', style: 'Standard' }, { id: 12, type: 'text', s: 'a\u00F9', mt: '{\\fVNI-Times;a}{\\C1;\u00F9}', style: 'Standard' },
  { id: 13, type: 'text', s: 'a\u00F9 x', mt: '{\\fVNI-Times;a}{\\fVNI-Times;\u00F9 x}', style: 'Standard' }, { id: 14, type: 'text', s: 'o\u00F4\u00F9', mt: '\\fVNI-X;o{\\fVNI-X;\u00F4\u00F9}', style: 'Standard' },
  { id: 15, type: 'text', s: 'ViÖt\nNam', mt: 'ViÖt\\PNam', style: 'Viet' }, { id: 16, type: 'text', s: 'ViÖt', mt: 'ViÖt', style: 'Viet' }, { id: 17, type: 'text', s: 'x{y}', mt: '\\{x\\{y\\}', style: 'Viet' },
  { id: 18, type: 'text', s: 'ab', mt: '{\\f|b1;a}b', style: 'Viet' }, { id: 19, type: 'text', s: '\u00E0', mt: '\\fVNI-A;\\U+00E0', style: 'Standard' }, { id: 20, type: 'text', s: 'ÀÁ', mt: '{\\f.VnTimeH;Àa}\\L\u00C0', style: 'Standard' },
  { id: 21, type: 'text', s: 'a\u00F8b', mt: '{\\fVNI-X;a}\\fVNI-X;\u00F8b', style: 'Standard' }, { id: 22, type: 'text', s: '', style: 'Viet' }, { id: 23, type: 'text', s: 'ViÖt', style: 'Missing' },
  { id: 24, type: 'text', s: 'ViÖt', font: '', style: 'Viet' }, { id: 25, type: 'text', s: 'ViÖt', mt: '\\f.VnTime;Vi\\fArial;Öt', style: 'Standard' },
];
const fonts = (e) => { const st = doc.textStyles.get(e.style || 'Standard'); return st && st.font ? st.font : ''; };
out.texts = [];
for (const e of T) {
  for (const force of [null, { id: 'tcvn3', upper: false }, { id: 'vni', upper: false }, { id: 'tcvn3', upper: true }]) {
    const f = force ? { id: force.id, upper: force.upper } : undefined;
    let r;
    try { r = L.convertText(doc, sample(e), f); } catch (x) { r = { threw: String(x) }; }
    out.texts.push({ e, sf: fonts(e), force, r: r.threw ? r : { nv: r.nv, id: r.id } });
  }
  const rich = richOf(e);
  let d = L.displayOf(doc, e, null), dr = L.displayOf(doc, e, rich);
  out.texts.push({ e, display: d, displayRich: dr ? { s: dr.s, rich: dr.rich ? dr.rich.segs.map((g) => g.text ?? null) : null } : null, hasRich: !!rich });
}
console.log(JSON.stringify(out, (k, v) => (v === undefined ? null : v)));
