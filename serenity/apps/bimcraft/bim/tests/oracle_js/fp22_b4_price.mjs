// Node oracle for price-list.js (BimCraft 0.17.0). Writes data/fp22_b4_price_oracle.json:
//   node tests/oracle_js/fp22_b4_price.mjs tests/data <bimcraft-0.17.0 release folder>
import { imp, run, save } from '../fp22_b2_lib.mjs';
import { impPatched } from './fp22_b4_lib.mjs';
const P = await impPatched('price-list.js', ['headScore', 'looksLikeHeader', 'isNumeric']);
const W = await imp('price-list-words.js');
// delimiters and parsing
const csvs = {
  comma: 'article,description,unit,price\nA1,Brick,m2,"12,50"\nA2,"Cement, bag",item,8.20\n',
  semi: 'Artikel;Bezeichnung;Einheit;Preis\n001;Ziegel;m2;12,50\n002;Zement;Stk;8,20\n',
  tab: 'code\tname\tunit\tprice\n1\tx\tm\t3.5\n2\ty\tm\t4.5\n',
  bom: '\ufeffa;b\n1;2\n', crlf: 'a;b;c\r\n1;2;3\r\n4;5;6\r\n', cr: 'a;b\r1;2\r3;4', quotes: 'a,b\n"x ""q"" y","line\nbreak"\n"z",\n', empty: '', blank: '\n\n  \n', one: 'abc', single: 'a\nb\nc', quoteMid: 'a,b\nx"y",z\n', quoteStart: 'a,b\n"x",z"\n',
  mixed: 'a;b,c\n1;2,3\n4;5,6\n', ties: 'a,b;c\n1,2;3\n', unterminated: 'a,b\n"x,y\n1,2', trailing: 'a;b;\n1;2;\n', wide: Array.from({ length: 250 }, (_, i) => i).join(',') + '\n' + Array.from({ length: 250 }, (_, i) => i).join(','),
  quotedDelims: '"a;b";c\n"d;e";f\n', first0: 'abc\n1;2;3\n', spacesOnly: 'a;b\n ; \n1;2\n',
};
for (const [n, t] of Object.entries(csvs)) { run('sniffDelimiter', [n], (k) => P.sniffDelimiter(csvs[k])); run('parseDelimited', [n, null], (k) => P.parseDelimited(csvs[k])); for (const d of [',', ';', '\t']) run('parseDelimited', [n, d], (k, dd) => P.parseDelimited(csvs[k], dd)); }
run('parseDelimitedMany', ['rows'], () => { const t = Array.from({ length: 6000 }, (_, i) => i + ',x').join('\n'); const r = P.parseDelimited(t, ','); return { n: r.length, first: r[0], last: r[r.length - 1] }; });
// numbers
const cellsets = { comma: ['1,25', '3,50', '12,00'], point: ['1.25', '3.50', '12.00'], eu: ['1.250,00', '3.500,50'], us: ['1,250.00', '3,500.50'], thousand: ['1,250', '2,500'], thousandPoint: ['1.250', '2.500'], mixed: ['1,5', '1.250,00', '2.5'], empty: [], words: ['abc', '', 'n/a'], currency: ['€ 1,25', '$3.50', 'R 12,00'], lone: ['1,250'], two: ['1,250,000', '1.250.000'], neg: ['-1,5', '+2,5'], spaces: ['1 250,00', '3 500,50'], few: ['5'], onecomma: ['1,2'], threeAfter: ['1,234', '5,678', '9,012'], mixThree: ['1,234', '1,5'] };
for (const [n, c] of Object.entries(cellsets)) run('decimalOf', [n], (k) => P.decimalOf(cellsets[k]));
const nums = ['1', '1.5', '1,5', '1.250,00', '1,250.00', '€ 1,25', '12 %', '', 'abc', '1.2.3', '1,2,3', '-3', '+4.5', '--3', '3-', '1e5', '.5', ',5', '5.', '5,', '$ 1 234,56', '١٢', '0', '000', '1.000', '1,000', 'Fr. 12.50', '12.50 CHF', '1 2 3'];
for (const t of nums) for (const d of ['.', ',', undefined]) run('parseNumber', [t, d === undefined ? null : d], (a, b) => P.parseNumber(a, b === null ? undefined : b));
for (const t of nums.concat(['€ 1,25', ' 12,5 % ', '12 %%', '(5)', '5 5', '$', '-', '€', '5€', '\u00a05\u00a0', '12.5.3', 'a1'])) run('isNumeric', [t], P.isNumeric);
// headings
const words = { ...W.HEADINGS };
for (const role of Object.keys(words)) { for (const w of words[role]) { run('headScore', [w, role], P.headScore); run('headScore', [w.toUpperCase() + ' (x)', role], P.headScore); run('headScore', ['the ' + w + ' column', role], P.headScore); } }
for (const cell of ['', null, undefined, 'Unit price', 'Preis (EUR)', 'Désignation', 'Código', 'x', 'no', 'No.', 'n°', 'Item No.', 'ART-NR', 'abc def', 'Price per unit', '日本語']) for (const role of Object.keys(words)) run('headScore', [cell === undefined ? null : cell, role], (c, r) => P.headScore(c === null ? undefined : c, r));
for (const [u, ws] of Object.entries(W.UNIT_WORDS)) { for (const w of ws) { run('unitOf', [w], P.unitOf); run('unitOf', [w.toUpperCase()], P.unitOf); } run('unitOf', [u], P.unitOf); }
for (const t of ['m³', 'm²', 'M2', 'Cubic Metre', 'sq m', 'Sq. Ft.', '', 'xyz', 'kg.', 'ST', 'Stück', 'each ', ' m ', 'ft²', 'ft³', 'm 3', 'Cu Yd', '日本', 'lin ft', 'LF', 'cy', 'CF', 'item', 'ITEM', 'm2 ']) run('unitOf', [t], P.unitOf);
// tables
const T = {
  en: [['Article', 'Description', 'Unit', 'Unit price', 'Waste', 'Chapter'], ['A1', 'Brick', 'm2', '12.50', '5 %', '03.20 Masonry'], ['A2', 'Cement bag', 'item', '8.20', '10%', '03.10 Concrete'], ['A3', 'Sand', 'm3', '30.00', '', '']],
  de: [['Art.-Nr.', 'Bezeichnung', 'Einheit', 'Preis', 'Verschnitt'], ['001', 'Ziegel', 'm2', '12,50', '5'], ['002', 'Zement', 'Stk', '8,20', '10'], ['003', 'Sand', 'm³', '1.030,00', '']],
  noHeader: [['A1', 'Brick wall', 'm2', '12.50'], ['A2', 'Cement bag', 'item', '8.20'], ['A3', 'Sand', 'm3', '30.00'], ['A4', 'Gravel', 'm3', '28.40']],
  noHeaderComma: [['X1', 'Ziegelstein hell', 'm2', '12,50'], ['X2', 'Zement Sack', 'Stk', '8,20'], ['X3', 'Sand', 'm3', '30,00']],
  unitsRepeated: [['Brick wall', 'EA', '12.50'], ['Cement bag', 'EA', '8.20'], ['Sand', 'KG', '3.00'], ['Gravel', 'KG', '2.00'], ['Paint', 'EA', '4.50']],
  textOnly: [['Brick wall', 'Cement bag'], ['Sand', 'Gravel']], numbersOnly: [['1', '2'], ['3', '4']], empty: [], oneRow: [['Description', 'Price']], headerOnly: [['Article', 'Price', 'Unit']],
  ragged: [['Description', 'Unit', 'Price'], ['Brick', 'm2'], ['Sand', 'm3', '30.00', 'extra'], [], ['Gravel', 'm3', '28.00']],
  keywords: [['Code', 'Name', 'Unit', 'Price', 'Keywords'], ['k1', 'Brick', 'm2', '12.5', 'brick|masonry;block'], ['k2', 'Wood', 'm', '3.2', 'timber, wood'], ['k1', 'Dup id', 'm', '1', '']],
  bad: [['Code', 'Name', 'Unit', 'Price', 'Waste'], ['b1', 'Weird unit', 'bushel', '5', ''], ['b2', 'Free', 'm', '0', ''], ['b3', 'Negative', 'm', '-4', ''], ['b4', 'Huge waste', 'm', '5', '900'], ['b5', 'Bad waste', 'm', '5', 'abc'], ['', '', '', '', ''], ['b6', 'No unit', '', '7', ''], ['B7 Upper', 'Bad id', 'm', '7', ''], ['b8', 'x'.repeat(100), 'm', '9', '']],
  chapters: [['Chapter', 'Description', 'Unit', 'Price'], ['03 Concrete', 'Slab', 'm3', '120'], ['03.20 Masonry', 'Wall', 'm2', '45.5'], ['', 'Other', 'm', '3']],
  pricesAmbiguous: [['Name', 'Unit', 'Price'], ['a', 'm', '1,250'], ['b', 'm', '2,500']], currency: [['Name', 'Unit', 'Price'], ['a', 'm', '€ 1,25'], ['b', 'm', '€ 12,50'], ['c', 'm', '€ 8,00']],
  wasteComma: [['Name', 'Unit', 'Price', 'Waste'], ['a', 'm', '1,25', '2,5'], ['b', 'm', '2,50', '10 %']], sameSlug: [['Name', 'Unit', 'Price'], ['Brick', 'm', '1'], ['Brick', 'm', '2'], ['brick!', 'm', '3'], ['BRICK', 'm', '4']],
  longSlug: [['Name', 'Unit', 'Price'], ['x'.repeat(70), 'm', '1'], ['x'.repeat(70), 'm', '2'], ['x'.repeat(70), 'm', '3']],
  allWords: [Object.values(W.HEADINGS).map((w) => w[0]), ['a', 'b', 'c', 'd', 'e', 'f', 'g']],
  pos: [['Pos', 'Text', 'ME', 'EP'], ['1', 'Wand', 'm2', '10,00'], ['2', 'Decke', 'm2', '20,00']],
  twoPrice: [['Name', 'Unit', 'Price', 'Price'], ['a', 'm', '1', '2']], numericHeaderish: [['2024', '2025'], ['1', '2']], blankHeader: [['', '', ''], ['a', 'm', '1']],
  many: Array.from({ length: 80 }, (_, i) => ['A' + i, 'Item number ' + i, i % 3 ? 'm2' : 'm', (i + 1) * 1.5 + '']),
};
for (const [n] of Object.entries(T)) { run('looksLikeHeader', [n], (k) => P.looksLikeHeader(T[k])); run('guessColumns', [n], (k) => P.guessColumns(T[k])); for (const first of [0, 1, 2]) run('headingKey', [n, first], (k, f) => P.headingKey(T[k], f)); }
for (const [n] of Object.entries(T)) { const g = P.guessColumns(T[n]); run('buildRows', [n, null], (k) => { const gg = P.guessColumns(T[k]); return P.buildRows(T[k], { roles: gg.roles, first: gg.first }); }); }
const rolesFor = { en: ['article', 'text', 'unit', 'price', 'waste', 'chapter'], de: ['article', 'text', 'unit', 'price', 'waste'], noHeader: ['article', 'text', 'unit', 'price'], keywords: ['article', 'text', 'unit', 'price', 'keywords'] };
for (const [n, roles] of Object.entries(rolesFor)) for (const first of [0, 1, 2]) run('buildRows', [n, { roles, first }], (k, o) => P.buildRows(T[k], o));
run('buildRows', ['en', { roles: [], first: 0 }], (k, o) => P.buildRows(T[k], o)); run('buildRows', ['en', { roles: ['', '', '', 'price'], first: 1 }], (k, o) => P.buildRows(T[k], o));
run('buildRows', ['en', { roles: ['article', 'text', 'unit', 'price', 'waste', 'chapter'] }], (k, o) => P.buildRows(T[k], o));
run('buildRows', ['bad', { roles: ['article', 'text', 'unit', 'price', 'waste'], first: 1 }], (k, o) => P.buildRows(T[k], o));
run('buildRowsBig', ['x'], () => { const rows = Array.from({ length: 5100 }, (_, i) => ['A' + i, 'Item ' + i, 'm', '1.5']); const r = P.buildRows(rows, { roles: ['article', 'text', 'unit', 'price'], first: 0 }); return { n: r.rows.length, skipped: r.skipped, invalid: r.invalid.length, first: r.rows[0], last: r.rows[r.rows.length - 1] }; });
// mapping store
const scenario = (ops) => { const m = new Map(); const store = { getItem: (k) => (m.has(k) ? m.get(k) : null), setItem: (k, v) => { m.set(k, v); } }; const out = []; for (const o of ops) { if (o[0] === 'remember') P.rememberMapping(o[1] === 'nostore' ? null : store, o[2], o[3]); else if (o[0] === 'recall') out.push(P.recallMapping(o[1] === 'nostore' ? null : store, o[2], o[3])); else if (o[0] === 'raw') m.set('bimcraft.pricelist.maps', o[1]); } out.push(m.get('bimcraft.pricelist.maps') ?? null); return out; };
const map = { roles: ['article', 'text', '', 'price'], first: 1 };
const scenarios = {
  basic: [['remember', 'store', 'a|b', map], ['recall', 'store', 'a|b', 4], ['recall', 'store', 'a|b', 5], ['recall', 'store', 'zz', 4]],
  nostore: [['remember', 'nostore', 'a', map], ['recall', 'nostore', 'a', 4]], nokey: [['remember', 'store', '', map], ['recall', 'store', '', 4]],
  bad: [['raw', 'not json'], ['remember', 'store', 'a', map], ['recall', 'store', 'a', 4]], badRaw: [['raw', 'not json'], ['recall', 'store', 'a', 4]], arr: [['raw', '[1,2]'], ['remember', 'store', 'a', map]], num: [['raw', '5'], ['remember', 'store', 'a', map], ['recall', 'store', 'a', 4]],
  nul: [['raw', 'null'], ['remember', 'store', 'a', map], ['recall', 'store', 'a', 4]], empty: [['raw', ''], ['remember', 'store', 'a', map]],
  stored: [['raw', JSON.stringify({ a: { roles: ['unit', 'bogus'], first: 1 }, b: { roles: ['unit', ''], first: 5000 }, c: { roles: ['unit', ''], first: -3 }, d: { roles: ['unit', ''], first: 'x' }, e: { roles: 'unit' }, f: { roles: ['unit', 5] }, g: { roles: ['unit', ''], first: '7' }, h: 5, i: null })], ['recall', 'store', 'a', 2], ['recall', 'store', 'b', 2], ['recall', 'store', 'c', 2], ['recall', 'store', 'd', 2], ['recall', 'store', 'e', 1], ['recall', 'store', 'f', 2], ['recall', 'store', 'g', 2], ['recall', 'store', 'h', 2], ['recall', 'store', 'i', 2], ['recall', 'store', 'zzz', 2]],
  many: [...Array.from({ length: 55 }, (_, i) => ['remember', 'store', 'k' + i, map]), ['recall', 'store', 'k0', 4], ['recall', 'store', 'k5', 4], ['recall', 'store', 'k54', 4]],
  numKeys: [['remember', 'store', 'z', map], ['remember', 'store', '10', map], ['remember', 'store', '2', map], ['remember', 'store', 'a', map]],
  replace: [['remember', 'store', 'a', map], ['remember', 'store', 'a', { roles: ['unit'], first: 0 }], ['recall', 'store', 'a', 1]],
};
for (const n of Object.keys(scenarios)) run('mappingScenario', [n], (k) => scenario(scenarios[k]));
save('fp22_b4_price_oracle.json', { csvs, T, scenarios: { ...scenarios, many: null }, cellsets });
