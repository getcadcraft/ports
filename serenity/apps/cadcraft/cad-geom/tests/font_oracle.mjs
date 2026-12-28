// Oracle for font.rs (font.js, CadCraft 0.17.0, Node: no page, so no measurers):
//   node font_oracle.mjs <0.17.0 app dir> > data/font_oracle.json
import path from 'node:path';
const APP = process.argv[2];
const F = await import(path.join(APP, 'font.js'));
const strs = ['', 'Hello, World!', 'iiiWWW', '0123456789', ' \t', 'Éé àÀ ñ Ç', '€ — “x” ™ © ® ° ± ½', '⌀ − ′ ″', '中文字 日本語 한국어', 'שלום עולם', 'مرحبا بالعالم', 'abc שלום def', 'שלום 123 עולם', 'مَرْحَبًا', 'a\u200cb', '\u200d\u200c', 'سلام  عالم', 'x ש y', 'ש ש', '٠١٢٣٤٥٦٧٨٩ ۰۱۲', 'ﭐﺏﻻ', '😀 emoji', 'Ā ā Ĉ ĉ ǅ', 'Ǻ ǻ Ȁ ȁ Ẩ ẩ Ế'];
const out = { strs };
out.advance = strs.map((s) => [F.advance(s), F.advance(s, true)]);
out.charAdvance = [...'AaZz09 ~!@é€—中ñ\t⌀−′″ש؀'].map((c) => [c, F.charAdvance(c), F.charAdvance(c, true)]);
const names = [undefined, null, '', '  ', 'Arial', 'arial.ttf', 'C:\\Windows\\Fonts\\Calibri.TTF', '/usr/share/Verdana.otf', 'txt', 'TXT.SHX', 'romans', 'Roman', 'simplex.shx', 'isocp', 'ISOCP2', 'isocpx', 'iso3098', 'ISO3098b_x', 'iso3098-x', 'Standard', 'Liberation Sans', 'Courier New', 'courier', 'Consolas', 'Lucida Console', 'monospace', 'DejaVu Sans Mono', 'Times New Roman', 'Georgia', 'Comic Sans MS', 'Impact', 'Segoe UI', 'Century Gothic', 'Arial Narrow', 'Tahoma', '"Quoted";{name}|x', 'a\nb/c', 'a/b\\c.shx', 'x'.repeat(100), 'Ünïcode Fönt', 'Helvetica', '.ttf', 'CALIBRI'];
out.names = names.map((n) => (n === undefined ? { u: 1 } : n));
out.fontName = names.map((n) => F.fontName(n));
out.familyOf = names.map((n) => [F.familyOf(n), F.familyOf(n, 'fb')]);
out.fontInstalled = names.map((n) => F.fontInstalled(n));
out.advanceIn = names.map((n) => [F.advanceIn(n, 'Hello Wörld'), F.advanceIn(n, 'Hello Wörld', true), F.advanceIn(n, 'שלום a')]);
out.avgCharOf = names.map((n) => [F.avgCharOf(n), F.avgCharOf(n, true)]);
out.capOf = names.map((n) => F.capOf(n));
out.bearingsOf = [['Arial', '1', false], [null, 'A', true], ['Calibri', ' ', false]].map(([n, c, b]) => F.bearingsOf(n, c, b));
out.inkRise = [['Arial', 'abc'], [null, 'Á'], [null, 'Ç Ã'], ['Calibri', 'ÀÉÎÕÜ'], [null, 'àéî'], [null, 'Ǻ'], [null, 'Ẩ'], [null, 'Ç'], [null, '中'], [null, 'Ĉ'], [null, 'ǅ'], [null, 'Ω'], [null, 'Ά'], [null, 'Й'], [null, 'Ё'], [null, 'Å'], [null, 'Ł'], [null, '€']].map(([n, s]) => ({ n, s, r: F.inkRise(n, s) }));
out.fontList = F.FONT_LIST;
console.log(JSON.stringify(out));
