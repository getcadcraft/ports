// Oracle for bidi.rs (report/bidi.js, CadCraft 0.17.0): node bidi_oracle.mjs <0.17.0 app dir> > data/bidi_oracle.json
import path from 'node:path';
const APP = process.argv[2];
const B = await import(path.join(APP, 'report/bidi.js'));
const strs = ['', 'abc', 'שלום', 'abc שלום def', 'שלום abc עולם', 'مرحبا', 'مرحبا بالعالم 123', 'abc مرحبا (def) 12', 'שלום (עולם) [x] {y} <z> «q»', '١٢٣ abc', 'abc ١٢٣', '1+2=3 שלום', 'שלום 1,234.5 עולם', 'שלום $50% ok', 'ש\u05b0ל\u05b8ום', 'ﻻ لا لأ لإ لآ', 'بيت كتاب', 'پژوهش چای گل', 'ٹھیک ہے ںوں', 'عبد\u200dالله', 'ـــ', 'a\u200eb\u200fc', 'x\u202ay\u202cz', '\t שלום \t', 'שלום  ', '  שלום', 'abc\nשלום', 'لا', 'ال‌ك', '😀 שלום 😀', '\u0627\u064e\u0644\u0652', '٪٠١', 'אבג־דהו', 'ab ‹שלום› ≤ ≥', 'مَرْحَبًا', '(שלום', 'שלום)', '(((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((((א)))))', 'ܐܒܓ ܕܗ', 'ހށނ', 'ߊߋߌ', '\u202bשלום\u202c', 'abc\u0301 שלום\u0301', '1٢3', 'א1,2ב', 'א-1ב', '\u061cabc'];
const dirs = [undefined, 'rtl', 'ltr'];
const hass = { all: undefined, noPres: (cp) => cp < 0xFB00, mod3: (cp) => !(cp >= 0xFE80 && cp <= 0xFEFC && cp % 3 === 0), noAny: () => false };
const out = { strs, dirs: ['', 'rtl', 'ltr'], has: Object.keys(hass) };
out.firstStrong = strs.map((s) => B.firstStrong(s));
out.bidiLevels = strs.map((s) => dirs.map((d) => B.bidiLevels(s, d)));
out.visual = strs.map((s) => dirs.map((d) => Object.keys(hass).map((h) => B.visualLine(s, { dir: d, has: hass[h] }))));
out.visualNoShape = strs.map((s) => B.visualLine(s, { shape: false }));
out.shape = strs.map((s) => Object.keys(hass).map((h) => B.shapeArabic(s, { has: hass[h] })));
const ba = [['ب', 'ا'], ['ب', ''], ['', 'ب'], ['ا', 'ب'], ['ل', 'ا'], ['ـ', 'ا']];
out.shapeAround = ba.flatMap(([b, a]) => ['بسم', 'ب', 'ا', 'لا', 'م', 'ه'].map((s) => ({ b, a, s, r: B.shapeArabic(s, { before: b, after: a }) })));
out.reorder = [[0, 0, 0], [1, 1, 1], [0, 1, 1, 0], [0, 1, 2, 2, 1, 0], [2, 1, 0], [1, 2, 1], [0, 2, 0], [3, 3, 1, 2], [], [4, 3, 2, 1, 0, 1, 2, 3, 4]].map((lv) => ({ lv, r: B.reorderByLevel(lv.map((level, i) => ({ level, i }))).map((x) => x.i) }));
out.joins = [[0x628, 0x627], [0x627, 0x628], [0x640, 0x628], [0x628, 0x640], [0x621, 0x628], [0x644, 0x627], [0x200d, 0x200d], [0x41, 0x42], [0x67e, 0x6af], [0x6d2, 0x628]].map(([a, b]) => ({ a, b, r: B.joinsAcross(a, b) }));
let h = 0x811c9dc5 | 0; const counts = {};
for (let c = 0; c <= 0x10ffff; c++) { if (c >= 0xd800 && c <= 0xdfff) continue; const k = B.bidiClass(c); counts[k] = (counts[k] || 0) + 1; h = Math.imul(h ^ (k.charCodeAt(0) * 31 + k.length * 7 + (k.charCodeAt(1) || 0)), 16777619); }
out.bidiClassHash = { h: h >>> 0, counts };
out.bidiClassSample = [0x41, 0x30, 0x20, 0x5d0, 0x627, 0x660, 0x2c, 0x300, 0x200b, 0x2029, 0x3042, 0x2603, 0x1f600, 0x10900, 0xe0001].map((c) => [c, B.bidiClass(c)]);
console.log(JSON.stringify(out));
