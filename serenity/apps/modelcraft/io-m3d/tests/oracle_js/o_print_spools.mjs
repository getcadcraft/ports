// node o_print_spools.mjs > ../data/print_spools_oracle.json   (MC_APP = the ModelCraft 0.17.0 app folder; default ./app)
// print-spools.js: spoolColor, cleanSpools (hostile lists), spoolsCsv, readSpoolsCsv (heads, separators, quotes, formulas, r,g,b cells),
// labOf, deltaE2000 / colorGap on a colour grid and random pairs, nearest and snapColors (limits, picks, all: false).
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const A = (process.env.MC_APP || './app').replace(/\/?$/, '/');
const S = await import(pathToFileURL(path.resolve(A + 'print-spools.js')).href);
const plain = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? null : typeof x === 'number' && !Number.isFinite(x) ? String(x) : x)));
const out = {};
const colors = ['#ff0000', 'FF0000', ' #aBcDeF ', '12abcd', '#12abc', '#12abcdef', '#gggggg', '255,0,0', '255 , 128 ; 0', '256,0,0', '1,2', '1,2,3,4', '0;0;0', '999,0,0', '', null, undefined, 12, 123456, 1e21, true, [], ['#ff0000'], {}, '##ff0000', '#ff00 00', '\u00a0#ff0000\u00a0', '1234,1,1', '  7,8,9  ', '1\n,2,\t3', '#ABCDEF\n'];
out.color = colors.map((c) => plain(S.spoolColor(c)));
const lists = [
  null, 5, 'x', {}, [], [null, 1, 'a', []], [{ color: '#ff0000' }], [{ color: '#ff0000', id: 'a' }, { color: '#00ff00', id: 'a' }, { color: '#0000ff', id: 's1' }, { color: '#ffffff' }],
  [{ color: '255,0,0', name: '  Red\u0000 \t PLA  ', maker: 'M'.repeat(60), material: 'PETG', id: 'bad id!' }],
  [{ color: '#111111', name: 123, maker: 4.5, material: true, id: 'ok-id_1' }, { color: '#222222', name: null, id: 'x'.repeat(41) }, { color: '#333333', id: '' }],
  [{ color: '#111111', name: 'N'.repeat(100) }], Array.from({ length: 1005 }, (_, i) => ({ color: '#' + (i % 4096).toString(16).padStart(6, '0'), name: 'n' + i })),
  [{ color: '#abcdef', name: '\u2003wide\u2003space\u2003' }, { color: '#fedcba', name: 'a\u007fb\u001fc' }],
];
out.clean = lists.map((l) => plain(S.cleanSpools(l)).slice(0, 40));
out.cleanN = lists.map((l) => S.cleanSpools(l).length);
const head = ['Name', 'Color', 'Maker', 'Material'];
out.csv = [lists[7], lists[8], lists[9], lists[1], [{ color: '#111111', name: '=SUM(A1)', maker: 'a,b', material: 'say "hi"' }, { color: '#222222', name: '+1', maker: '@x', material: '-2' }, { color: '#333333', name: 'two\nlines', maker: ';', material: '\tTab' }]].map((l) => S.spoolsCsv(l, head));
out.csvHead = S.spoolsCsv(lists[7], ['Nom', 'Couleur', 'Marque', 'Matière']);
const texts = [
  '', '\n', 'Name,Color,Maker,Material\r\nRed,#ff0000,Acme,PLA\r\nBlue,#0000ff,,PETG\r\n', 'name;colour;brand;type\nRed;#ff0000;Acme;PLA\nGreen;00ff00;;ABS',
  '\ufeffName,Color\n"Red, dark",#aa0000\n"Say ""hi""",#00aa00', 'Red,#ff0000,Acme,PLA\nBlue,#0000ff', 'Red,255,0,0,Acme,PLA\nBlue,0,0,255', 'Red,"255,0,0",Acme\nBlue,"0, 0, 255",X',
  'name,hex\nA,\'=1+1\nB,#abcdef\nC,not a colour\nD,12abcd', 'color,name\n#ff0000,Red\n#00ff00,Green', 'rgb,brand,type,name\n1 2 3,x,y,z\n10,20,30,w', 'Name,Color\n"unterminated,#ff0000\nnext,#00ff00',
  'a;b,c;d\n1;2', 'Name,Color,Maker,Material\n\n\n,,,\nOne,#010101,,\n', 'Name,Color\rRed,#ff0000\rBlue,#0000ff', 'Name,Color\n"multi\nline",#123456', 'x'.repeat(50) + ',#ffffff', 'Name,Colour,Maker,Material\n\'+cmd,#ffffff,\'@m,\'-t',
  Array.from({ length: 1200 }, (_, i) => 'n' + i + ',#' + (i + 1).toString(16).padStart(6, '0')).join('\n'), '"a""b",#ffffff,"x",y', 'Nom,Couleur\nA,#ff0000', ' Name , Color \nA,#ff0000',
];
out.read = texts.map((t) => plain(S.readSpoolsCsv(t)).slice(0, 30));
out.readN = texts.map((t) => S.readSpoolsCsv(t).length);
out.readHead = plain(S.readSpoolsCsv(texts[texts.length - 2], ['Nom', 'Couleur', 'Marque', 'Matière']));
out.readHead2 = plain(S.readSpoolsCsv('Nom;Couleur\nA;#ff0000', ['nom', 'couleur']));
out.lab = ['#000000', '#ffffff', '#ff0000', '#00ff00', '#0000ff', '#808080', '#123456', '#abcdef', 'zz', '#12', '#1z2y3x'].map((c) => plain(S.labOf(c)));
const grid = ['#000000', '#ffffff', '#ff0000', '#00ff00', '#0000ff', '#ffff00', '#00ffff', '#ff00ff', '#808080', '#c0c0c0', '#804000', '#123456', '#654321', '#0a0b0c', '#f0e1d2', '#7f7f7f'];
out.gap = []; for (const a of grid) for (const b of grid) out.gap.push(S.colorGap(a, b));
let seed = 99; const rnd = () => { seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0; return seed / 4294967296; };
const rc = () => '#' + [0, 0, 0].map(() => Math.floor(rnd() * 256).toString(16).padStart(2, '0')).join('');
out.rand = Array.from({ length: 300 }, () => { const a = rc(), b = rc(); return [a, b, S.colorGap(a, b)]; });
const spools = S.cleanSpools([{ color: '#ff0000', name: 'Red', id: 'r' }, { color: '#00ff00', name: 'Green', id: 'g' }, { color: '#0000ff', name: 'Blue', id: 'b' }, { color: '#ffffff', name: 'White', id: 'w' }, { color: '#202020', name: 'Black', id: 'k' }]);
out.spools = plain(spools);
out.near = [['#fe0101', 6], ['#ff0000', 6], ['#800000', 6], ['#808080', 2], ['#808080', 100], ['#fefefe', 1], ['nothex', 6], ['#12', 6], ['#101010', 0.5]].map(([c, l]) => plain(S.nearest(c, spools, { limit: l })));
out.nearNone = [plain(S.nearest('#ff0000', [])), plain(S.nearest('#ff0000', null)), plain(S.nearest('#ff0000', spools))];
const list = ['#fe0101', '#fd0202', '#808080', '#fefefe', '#303030', '#112233', '#ff0000'].map((c, i) => ({ color: c, n: i + 1 }));
out.snap = [S.snapColors(list, spools), S.snapColors(list, spools, { limit: 100 }), S.snapColors(list, spools, { limit: 0.1 }), S.snapColors(list, spools, { picks: { '#112233': 'k', '#808080': 'nope' } }),
  S.snapColors(list, spools, { all: false }), S.snapColors(list, spools, { all: false, picks: { '#112233': 'k', '#fe0101': 'g' } }), S.snapColors([], spools), S.snapColors(list, [])].map((r) => ({ map: plain(r.map), mapKeys: Object.keys(r.map), names: plain(r.names), nameKeys: Object.keys(r.names), left: r.left, joined: r.joined }));
out.consts = [S.SNAP_LIMIT, S.SAME_LIMIT, S.SPOOL_MAX];
console.log(JSON.stringify(out));
