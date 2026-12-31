// Node oracle for cs-edit-tools.js (0.17.0): foldBlocks, signatureAt and the fold markers.
//   node tests/oracle_js/cs_edit_tools.mjs <partcraft-0.17.0>/app > tests/data/cs_edit_tools_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const T = await import(pathToFileURL(path.join(appDir, 'cs-edit-tools.js')).href);
const out = { fold: [], sig: [], marker: [], expand: [] };
const progs = [
  'if x\n  y = 1;\n  z = 2;\nend',
  'if x\nend',
  'for i = 1:3\n  if a(end) > 1\n    b = a(end);\n  end\n  c = d{end};\nend',
  'function f(x)\n  % a comment with if and end\n  s = "if end";\n  t = \'for end\';\n  u = x\';\n  v = x\'; w = 1\nend',
  '%{\nif\nend\n%}\nwhile 1\n a\n b\nend',
  'try\n a\ncatch\n b\nend\nswitch q\n case 1\n  a\n case 2\n  b\nend',
  'parfor i = 1:4\n x(i) = 1;\n y(i) = 2;\nend\nend',
  'if a\n if b\n  x\n  y\n end\nend',
  'iffy = 1; endx = 2;\nx_if = 3\nfor_ = 1\n_end = 1\n2if\n',
  's = "unterminated\nif a\n b\n c\nend',
  'x = "esc \\" if"; \nif k\n a\n b\nend',
  'if (a\n  b\nend\nc)\nend',
  'function r = g()\n  if x, y, end\n  while q\n  a\n  b\n end\nend',
  '',
  'end\nend\nif\n',
];
const luas = [
  'function f()\n  local x = 1\n  if x then\n    y()\n  end\nend',
  'for i = 1, 3 do\n  a()\n  b()\nend',
  'repeat\n a()\n b()\nuntil x',
  'while true do\n a()\n b()\nend',
  '--[[ block\nif end\n]] if a then\n x\n y\nend',
  '--[[ one line ]] if a then\n x\n y\nend\n-- if comment\nlocal s = "end"',
  'if a then\n x\nelseif b then\n y\n z\nelse\n w\nend',
  'local t = {\n 1,\n 2\n}\nfor k,v in pairs(t) do\n a\n b\nend',
  'do\n a\n b\nend\n--[[ open\nstill\n',
  "local s = 'x'; if s then\n a\n b\nend",
];
for (const lang of ['craft', 'lua', 'python', 'other']) for (const p of (lang === 'lua' ? luas.concat(progs.slice(0, 3)) : progs.concat(lang === 'craft' ? luas : []))) out.fold.push({ lang, p, r: T.foldBlocks(p.split('\n'), lang) });
for (const p of progs.slice(0, 4)) out.fold.push({ lang: 'default', p, r: T.foldBlocks(p.split('\n')) });
const sigs = ['foo(1, 2', 'foo(', 'a(b(c), d', 'a(b(c)', 'x = [1, 2, ', 'f(g[1], h{2}, ', 'f("(", ', "f('(', ", 'f(`(\n`, ', 'f(x) + g (y, ', 'f(1); g', 'f(1;\n', 'f(1) // g(\n h(', 'f(1, // g(\n 2', 'a_1 (', '1(', '(', 'a.b(', 'f(\n  1,\n  2,', 'f({', 'f([1,2],{a:', 'x = "abc', 'f("a\\"(", ', 'sin(cos(', ')))', 'f((1+2)*(', 'ñ(', 'a(1, "é(" , ', ''];
for (const t of sigs) for (const pos of [t.length, Math.max(0, t.length - 1), 0]) out.sig.push({ t, pos, r: T.signatureAt(t, pos) });
const long = 'f(' + ' '.repeat(2100) + 'x';
out.sig.push({ t: long, pos: long.length, r: T.signatureAt(long, long.length) });
out.sig.push({ t: 'a(' + 'x'.repeat(1990) + 'b(', pos: 1995, r: T.signatureAt('a(' + 'x'.repeat(1990) + 'b(', 1995) });
for (const id of [0, 1, 2, 3, 4, 5, 15, 16, 255, 256, 1000, 123456, 2 ** 31, 2 ** 40]) { const m = T.foldMarker(id); out.marker.push({ id, m: [...m].map((c) => c.codePointAt(0)), back: T.markersIn(m) }); }
const M = (i) => T.foldMarker(i);
const texts = ['plain', 'a' + M(1) + 'b\nc', M(1) + M(2) + 'x\ny', 'é😀' + M(7) + ' z\nq' + M(3), M(5) + '\n' + M(1), '\u2063\u2064', '\u2063\u200b', '\u2063\u200b\u2064\u200b', 'x' + M(1) + M(1) + '\nlast', M(9)];
for (const t of texts) { const hidden = new Map([[1, 'one\nuno'], [2, 'two' + M(3)], [3, 'three'], [7, '😀'], [5, 'five'], [9, '']]); out.marker.push({ t: [...t].map((c) => c.codePointAt(0)), markers: T.markersIn(t), strip: [...T.stripMarkers(t + '\u200bq')].map((c) => c.codePointAt(0)) }); out.expand.push({ t: [...t].map((c) => c.codePointAt(0)), hidden: [...hidden.entries()].map(([k, v]) => [k, [...v].map((c) => c.codePointAt(0))]), r: [...T.expandFolds(t, hidden)].map((c) => c.codePointAt(0)) }); }
console.log(JSON.stringify(out));
