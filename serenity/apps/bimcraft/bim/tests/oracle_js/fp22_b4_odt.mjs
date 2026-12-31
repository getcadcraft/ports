// Node oracle for doc-odt.js (BimCraft 0.17.0). Writes data/fp22_b4_odt_oracle.json:
//   node tests/oracle_js/fp22_b4_odt.mjs tests/data <bimcraft-0.17.0 release folder>
// A picture's bytes are written { "$u8": [numbers] } in the file (a Uint8Array here).
import { run, save } from '../fp22_b2_lib.mjs';
import { impPatched } from './fp22_b4_lib.mjs';
const O = await impPatched('doc-odt.js', ['inlineXml', 'listXml', 'tableXml', 'pictureInfo', 'listStyle', 'contentStyles', 'paraStyle', 'plain', 'stylesXml']);
const rev = (v) => (Array.isArray(v) ? v.map(rev) : v && typeof v === 'object' ? (Object.keys(v).length === 1 && Array.isArray(v.$u8) ? Uint8Array.from(v.$u8) : Object.fromEntries(Object.entries(v).map(([k, x]) => [k, rev(x)]))) : v);
const u8 = (a) => ({ $u8: a });
// A zip of stored entries, read back: names, text of the xml parts, size and sum of the others.
const unzipStored = (z) => { const dv = new DataView(z.buffer, z.byteOffset, z.byteLength); const out = []; for (let p = 0; dv.getUint32(p, true) === 0x04034b50;) { const n = dv.getUint32(p + 18, true), nl = dv.getUint16(p + 26, true), el = dv.getUint16(p + 28, true); const name = new TextDecoder().decode(z.subarray(p + 30, p + 30 + nl)); const data = z.subarray(p + 30 + nl + el, p + 30 + nl + el + n); out.push({ name, data }); p += 30 + nl + el + n; } return out; };
const sum = (d) => { let s = 0; for (let i = 0; i < d.length; i++) s = (s + (i + 1) * d[i]) % 4294967291; return s; };
const odt = (blocks, o) => { const z = O.docOdt(rev(blocks), { ...o, created: new Date(Date.UTC(2025, 2, 4, 5, 6, 7, 89)) }); return { size: z.length, sum: sum(z), entries: unzipStored(z).map((e) => (e.name === 'styles.xml' || e.name.startsWith('Pictures/') ? { name: e.name, len: e.data.length, sum: sum(e.data) } : { name: e.name, text: new TextDecoder().decode(e.data).replace(O.contentStyles(), '@CS@') })) }; };

const R = (s, extra = {}) => ({ s, ...extra });
const runSets = {
  plain: [R('Hello world')], spaces: [R('a  b   c    d')], lead: [R('  lead and trail  ')], across: [R('end '), R(' start'), R('x')], tabs: [R('a\tb\t\tc')], nl: [R('a\nb\r\nc\rd')], nlEnd: [R('line\n'), R('\nnext')],
  entities: [R('<a href="x">&amp; \'q\'</a>')], ctrl: [R('a\u0000b\u0001c\u000bd\u007fe\u0085f\u2028g\ufffeh\uffffi')], emoji: [R('😀 ok 𝒳 é\u0301')], styles: [R('b', { b: true }), R('i', { i: true }), R('u', { u: true }), R('c', { code: true }), R('all', { b: true, i: true, u: true, code: true }), R('bu', { b: true, u: true }), R('ic', { i: true, code: true })],
  links: [R('web', { href: 'http://x.y/a?b=1&c=2' }), R('sec', { href: 'https://x.y', b: true }), R('mail', { href: 'mailto:a@b.c' }), R('bad', { href: 'javascript:alert(1)' }), R('upper', { href: 'HTTP://X.Y' }), R('rel', { href: '/a/b' }), R('arr', { href: ['http://z.z'] }), R('num', { href: 5 }), R('empty', { href: '' }), R('quote', { href: 'http://x/"q"' })],
  falsy: [R('f', { b: false, i: 0, u: null, code: '' }), R('t', { b: 1, i: 'yes', u: [], code: {} })],
  empties: [R(''), { s: null }, { s: undefined }, {}, null, 5, 'str', ['x'], R('kept')], odds: [{ s: 5 }, { s: true }, { s: ['a', 'b'] }, { s: { a: 1 } }, { s: 0 }, { s: false }, { s: [null, 1] }],
  long: [R('x '.repeat(500))], spacesOnly: [R('   ')], spacesMid: [R('a'), R('   '), R('b')], tabSpace: [R('a \tb \t c')],
};
for (const k of Object.keys(runSets)) for (const base of [{}, { b: true }, { i: true }]) run('inlineXml', [k, base], (n, b) => O.inlineXml(runSets[n], b));
for (const v of [null, undefined, 0, '', false, 5, 'abc', {}, true, [], NaN]) run('inlineXml', ['hostile', v === undefined ? 'undef' : v], (n, x) => O.inlineXml(x === 'undef' ? undefined : x, {}));
const lists = {
  ul: { t: 'ul', items: [[R('one')], [R('two')]] }, ol: { t: 'ol', items: [[R('one')], { runs: [R('two')] }] }, nested: { t: 'ul', items: [{ runs: [R('a')], sub: { t: 'ol', items: [[R('a1')], { runs: [R('a2')], sub: { t: 'ul', items: [[R('deep')]] } }] } }, [R('b')]] },
  empty: { t: 'ul', items: [] }, noItems: { t: 'ul' }, subEmpty: { t: 'ul', items: [{ runs: [R('a')], sub: { t: 'ul', items: [] } }] }, subNo: { t: 'ul', items: [{ runs: [R('a')], sub: 5 }] }, noRuns: { t: 'ul', items: [{}] }, strItem: { t: 'ul', items: ['text'] }, numItem: { t: 'ol', items: [5] },
  nullItem: { t: 'ul', items: [null] }, badItems: { t: 'ul', items: 'abc' }, objItems: { t: 'ul', items: {} }, other: { t: 'x', items: [[R('q')]] },
};
for (const k of Object.keys(lists)) for (const nested of [false, true]) run('listXml', [k, nested], (n, nn) => O.listXml(lists[n], nn));
const cell = (s, x = {}) => [R(s, x)];
const tables = {
  basic: { t: 'table', head: [cell('A'), cell('B'), cell('C')], rows: [[cell('1'), cell('2'), cell('3')], [cell('4'), cell('5')]], align: ['l', 'c', 'r'] },
  wide: { t: 'table', head: [cell('A')], rows: [[cell('1'), cell('2'), cell('3'), cell('4'), cell('5'), cell('6'), cell('7'), cell('8'), cell('9'), cell('10'), cell('11'), cell('12'), cell('13'), cell('14'), cell('15'), cell('16')]] },
  spans: { t: 'table', head: [cell('A'), cell('B'), cell('C'), cell('D')], rows: [[cell('1'), cell('2'), cell('3'), cell('4')], [cell('5'), cell('6'), cell('7'), cell('8')]], spans: [{ r: 0, c: 0, cols: 2 }, { r: 1, c: 1, cols: 3 }, { r: 1, c: 2, cols: 2 }, { r: 2, c: 3, cols: 5 }, { r: 0, c: 3, cols: 1 }, { r: 1, c: 0, cols: 0 }] },
  spanOdd: { t: 'table', head: [cell('A'), cell('B'), cell('C')], rows: [[cell('1'), cell('2'), cell('3')]], spans: [{ r: '1', c: 0, cols: 2 }, { r: 0, c: '1', cols: 2 }, { r: 1.5, c: 0, cols: 2 }, { r: 0, c: 0, cols: 2.5 }, { c: 0, cols: 2 }, { r: 1, c: null, cols: 2 }, 5, { r: 0, c: [1], cols: 2 }, { r: true, c: 0, cols: 2 }] },
  spanNull: { t: 'table', head: [cell('A'), cell('B')], rows: [], spans: [null] }, spanBad: { t: 'table', head: [cell('A'), cell('B')], rows: [], spans: 5 },
  noHead: { t: 'table', rows: [[cell('1'), cell('2')]] }, empty: { t: 'table' }, headOnly: { t: 'table', head: [cell('H')] }, alignStr: { t: 'table', head: [cell('A'), cell('B'), cell('C')], rows: [[cell('1'), cell('2'), cell('3')]], align: 'lcr' }, alignOdd: { t: 'table', head: [cell('A'), cell('B')], rows: [[cell('1'), cell('2')]], align: [null, 5] }, alignNum: { t: 'table', head: [cell('A')], rows: [[cell('1')]], align: 5 },
  styled: { t: 'table', head: [cell('Head', { i: true }), [R('x', { b: false })]], rows: [[[R('bold', { b: true }), R(' and '), R('it', { i: true })], cell('2')]] },
  ragged: { t: 'table', head: [cell('A'), cell('B'), cell('C')], rows: [[], [cell('1')], [cell('1'), cell('2'), cell('3'), cell('4')]] },
  headStr: { t: 'table', head: 'ab', rows: [] }, rowsStr: { t: 'table', head: [], rows: 'ab' }, rowsNum: { t: 'table', head: [], rows: 5 }, rowStr: { t: 'table', head: [cell('A')], rows: ['xy'] }, rowNull: { t: 'table', head: [cell('A')], rows: [null] }, cellStr: { t: 'table', head: [cell('A')], rows: [['plain']] },
};
for (const k of Object.keys(tables)) for (const [n, w] of [[1, 17], [2, 17.59], [3, 5.123456]]) run('tableXml', [k, n, w], (nn, a, b) => O.tableXml(tables[nn], a, b));
run('tableXml', ['t16', 1, 17], () => O.tableXml({ rows: [Array.from({ length: 16 }, () => [])] }, 1, 17));
// pictures
const png = (w, h, len = 40) => { const a = new Array(len).fill(0); [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a].forEach((v, i) => { a[i] = v; }); [w, h].forEach((v, k) => { for (let i = 0; i < 4; i++) a[16 + 4 * k + i] = (v >>> (24 - 8 * i)) & 255; }); return a; };
const jpg = (w, h, pre = [], marker = 0xc0, tail = 20) => [0xff, 0xd8, ...pre, 0xff, marker, 0, 17, 8, (h >> 8) & 255, h & 255, (w >> 8) & 255, w & 255, ...new Array(tail).fill(0)];
const app0 = [0xff, 0xe0, 0, 16, ...new Array(14).fill(0x41)];
const pics = { png: png(640, 480), pngTiny: png(1, 1), pngBig: png(4000000000, 5), pngShort: png(1, 1, 23), png24: png(10, 20, 24), jpg: jpg(800, 600), jpgApp: jpg(800, 600, app0), jpgProg: jpg(321, 123, app0, 0xc2), jpgC4: jpg(10, 10, [], 0xc4), jpgC8: jpg(10, 10, [], 0xc8), jpgCC: jpg(10, 10, [], 0xcc), jpgFF: [0xff, 0xd8, 0xff, 0xff, 0xff, ...jpg(7, 9).slice(2)], jpgBad: [0xff, 0xd8, 0x00, 0x01, ...new Array(30).fill(1)], jpgEnd: [0xff, 0xd8, 0xff, 0xe0, 0xff, 0xff, ...new Array(20).fill(0)], gif: [0x47, 0x49, 0x46, ...new Array(30).fill(1)], zeros: new Array(40).fill(0), empty: [] };
for (const k of Object.keys(pics)) run('pictureInfo', [k], (n) => O.pictureInfo(Uint8Array.from(pics[n])));
for (const v of [null, 0, '', 'short', 'a'.repeat(30), [1, 2, 3], new Array(30).fill(1), 5, {}, true]) run('pictureInfo', ['other', v], (n, x) => O.pictureInfo(x));
run('pictureInfo', ['undefined'], () => O.pictureInfo(undefined));
// styles
for (const [n, nu] of [['LBullet', false], ['LNumber', true], ['x<y', true]]) run('listStyle', [n, nu], O.listStyle);
run('contentStyles', [], () => O.contentStyles());
for (const a of [['A'], ['A', 'fo:margin="1"'], ['A', '', 'fo:x="y"'], ['A', 'p', 't', ' style:z="1"'], ['A', undefined, undefined, undefined]]) run('paraStyle', a.map((v) => (v === undefined ? null : v)), (...x) => O.paraStyle(...x.map((v) => (v === null ? undefined : v))));
for (const p of ['a4', 'letter', 'A4', '', 'legal']) run('stylesXml', [p], (x) => O.stylesXml(x));
for (const v of [null, 'x', 5, true, ['a'], [{ s: 'a' }, { s: 'b' }], [{ s: 'a' }, 'b'], [], { s: 'z' }, { t: 'q', a: 'x', b: [{ s: 'r' }, { s: 's' }], c: { d: 'e' } }, { t: 'q' }, { data: u8([1, 2]), q: 'k' }, { x: null, y: 0 }, [null, 'a', ['b', ['c']]], { s: 5 }]) run('plain', [v], (x) => O.plain(rev(x)));
// whole documents
const png8 = png(100, 50);
const blocks = {
  all: [{ t: 'h', level: 1, runs: [R('Title')] }, { t: 'p', runs: [R('Para '), R('bold', { b: true }), R(' text')] }, { t: 'quote', runs: [R('quoted')] }, { t: 'hr' }, lists.nested, lists.ol, tables.basic, { t: 'pagebreak' }, { t: 'h', level: 4, runs: [R('Deep')] }, { t: 'image', data: u8(png8), width: 3, height: 1.5, alt: 'A "chart"' }, { t: 'pagebreak' }, { t: 'pagebreak' }, { t: 'p', runs: [R('end')] }, { t: 'pagebreak' }],
  heads: [0, 1, 2, 3, 4, 5, 9, -1, 2.5, '3', 'x', null, undefined, true, [2]].map((level) => ({ t: 'h', level, runs: [R('H')] })),
  images: [{ t: 'image', data: u8(png(1000, 500)) }, { t: 'image', data: u8(png(96, 96)), alt: 'small' }, { t: 'image', data: u8(png(10, 10)), width: 100 }, { t: 'image', data: u8(png(10, 20)), width: 5 }, { t: 'image', data: u8(png(10, 20)), height: 7 }, { t: 'image', data: u8(jpg(30, 40)) }, { t: 'image', data: u8(jpg(3000, 4000)), width: 8, height: 9 }, { t: 'image', data: u8(png(0, 0)) }, { t: 'image', data: u8(png(0, 5)) }, { t: 'image', data: u8(png(5, 0)) }, { t: 'image', alt: 'no data' }, { t: 'image', data: u8([1, 2, 3]), alt: 'bad data' }, { t: 'image' }],
  imageWidthStr: [{ t: 'image', data: u8(png(10, 10)), width: '5' }], imageWidthBig: [{ t: 'image', data: u8(png(10, 10)), width: '500', height: '5' }], imageHeightStr: [{ t: 'image', data: u8(png(10, 10)), height: '5' }], imageBadData: [{ t: 'image', data: 'a'.repeat(30) }],
  unknown: [{ t: 'zzz', runs: [R('x')] }, { t: 'zzz', text: 'plain' }, { t: 'code', s: 'str' }, 'bare', 5, [R('r1'), R('r2')], { t: 'mystery', a: { s: 'q' }, b: ['x', 'y'] }, {}, { t: 'p' }, { t: 'ul' }, { t: 'table' }],
  nullBlock: [{ t: 'p', runs: [R('a')] }, null], pageFirst: [{ t: 'pagebreak' }, { t: 'p', runs: [R('x')] }], pageOnly: [{ t: 'pagebreak' }], none: [], doubleTables: [tables.basic, tables.spans, tables.empty],
  cjk: [{ t: 'p', runs: [R('日本語 テキスト — “quotes” ünï')] }], titleCase: [{ t: 'P', runs: [R('upper')] }],
};
for (const k of Object.keys(blocks)) for (const o of (k === 'all' ? [{ title: 'T & <C>', creator: 'Me "x"', paper: 'a4' }, { paper: 'letter' }, { title: null, creator: null, paper: 'foolscap' }] : [{ title: 'T', creator: 'C', paper: k === 'images' ? 'letter' : 'a4' }])) run('docOdt', [k, o], (n, op) => odt(blocks[n], op));
run('docOdt', ['undefinedBlocks', {}], () => odt(undefined, {}));
run('docOdt', ['nullBlocks', {}], () => odt(null, {}));
const bigBlocks = { many: Array.from({ length: 400 }, (_, i) => ({ t: i % 3 ? 'p' : 'h', level: 1 + (i % 4), runs: [R('Line ' + i + ' ' + 'word '.repeat(i % 7))] })) };
run('docOdt', ['many', {}], () => odt(bigBlocks.many, {}));
save('fp22_b4_odt_oracle.json', { blocks: Object.fromEntries(Object.entries(blocks)), runSets, lists, tables, pics, bigBlocks: null });
