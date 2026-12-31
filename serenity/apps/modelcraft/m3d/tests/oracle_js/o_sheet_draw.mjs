// MC_APP=<modelcraft-0.17.0>/app node o_sheet_draw.mjs <out.json>
// sheet-draw.js (0.17.0): arcs (arcOf, arcPoint, arcPath), tables (size, cellRect, cellAt, borderAt, parseCells, pasteCells, insert/remove row and column, sizeTable),
// snapping and picking (endsOf, snapAt, distTo, hitDraw), moving (moveDrawn, moveOnPage) and the SVG of every item, on seeded random items and hand-written spreadsheet texts.
import fs from 'node:fs';
import path from 'node:path';
const A = (process.env.MC_APP || './app').replace(/\/?$/, '/');
const S = await import(path.resolve(A + 'sheet-draw.js'));
let seed = 17;
const rnd = () => { seed = (Math.imul(seed, 1103515245) + 12345) >>> 0; return seed / 4294967296; };
const rn = (lo, hi) => Math.round((lo + rnd() * (hi - lo)) * 1000) / 1000;
const pt = () => [rn(0, 297), rn(0, 210)];
const items = [];
for (let i = 0; i < 40; i++) items.push({ id: 'l' + i, kind: 'line', a: pt(), b: pt(), pen: [0.18, 0.25, 0.5][i % 3], dash: i % 4 === 0 });
for (let i = 0; i < 40; i++) { const a = pt(); items.push({ id: 'a' + i, kind: 'arc', a, m: i % 9 === 0 ? a : pt(), b: pt(), pen: 0.35, dash: i % 5 === 0 }); }
items.push({ id: 'a-straight', kind: 'arc', a: [0, 0], m: [10, 0], b: [20, 0], pen: 0.25, dash: false });
items.push({ id: 'a-tiny', kind: 'arc', a: [0, 0], m: [0.001, 0.001], b: [0.002, 0], pen: 0.25, dash: false });
const words = ['', 'Mark', 'Qty', '12', 'Steel plate 10 mm "A36"', 'WWW MMM @@@', 'i', 'a long description that cannot fit in a narrow column at all', 'x<y & z>"q"', '部材', 'Ä ö', 'f(r)[t]/\\-', '#A&B'];
for (let i = 0; i < 14; i++) {
  const t = S.newTable(rn(0, 100), rn(0, 100), 1 + (i % 5), 1 + ((i * 3) % 4));
  t.id = 't' + i; t.pen = i % 2 ? 0.25 : 0.5; if (i % 3 === 0) t.dash = true;
  t.cols = t.cols.map((w) => rn(4, 50)); t.rows = t.rows.map((h) => rn(3, 14));
  t.cells = t.rows.map(() => t.cols.map(() => words[Math.floor(rnd() * words.length)]));
  items.push(t);
}
const clean = (it) => JSON.parse(JSON.stringify(it));
const out = { items: items.map(clean) };
const run = (fn) => { try { return { v: JSON.parse(JSON.stringify(fn() ?? null, (k, v) => (v === Infinity ? 'inf' : Number.isNaN(v) ? 'nan' : v))) }; } catch (e) { return { err: String(e.message) }; } };
out.svg = items.map((it) => [S.itemSvg(it, 2), S.itemSvg(it, 3.5)]);
out.all = S.drawnSvg(items.slice(0, 6), 2);
out.allEmpty = [S.drawnSvg([]), S.drawnSvg(null)];
out.arcs = items.filter((i) => i.kind === 'arc').map((it) => { const a = S.arcOf(it.a, it.m, it.b); return { a, pts: a ? [0, 0.25, 0.5, 1].map((t) => S.arcPoint(a, t)) : null, path: a ? S.arcPath(a) : null }; });
out.sizes = items.filter((i) => i.kind === 'table').map((t) => ({ size: S.tableSize(t), rects: t.rows.flatMap((_, r) => t.cols.map((__, c) => S.cellRect(t, r, c))) }));
out.cellAt = []; out.borders = [];
for (const t of items.filter((i) => i.kind === 'table')) {
  const [w, h] = S.tableSize(t);
  for (let k = 0; k < 30; k++) {
    const p = [t.x + rn(-5, w + 5), t.y + rn(-5, h + 5)];
    out.cellAt.push([t.id, p, S.cellAt(t, p)]);
    out.borders.push([t.id, p, S.borderAt(t, p), p, 3, S.borderAt(t, p, 3)]);
  }
  // exactly on each border and on the outer edges
  let x = t.x; for (const cw of t.cols) { x += cw; out.borders.push([t.id, [x, t.y + h / 2], S.borderAt(t, [x, t.y + h / 2]), [x + 0.5, t.y + h / 2], 0.6, S.borderAt(t, [x + 0.5, t.y + h / 2], 0.6)]); out.cellAt.push([t.id, [x, t.y], S.cellAt(t, [x, t.y])]); }
}
const texts = ['a\tb\nc\td', 'a\tb\nc\td\n', '"x\ty"\tz\n"q ""quoted"" w"\t3', '"open\tcell', 'one "two" three', 'a\r\nb\r\nc', 'a\rb', '', '\n', '\n\n', 'a\t\tb', '"line\nbreak"\tx', '"a"b\tc', '  padded  \t x ', '\x01ctl\x7f\ttab', 'x'.repeat(250), '"" \t""', '"a"', '"a"\n', 'a\n"b c"\n', 'é\tü\n日本\t語'];
out.parse = texts.map((s) => [s, S.parseCells(s)]);
out.parseOdd = [S.parseCells(undefined), S.parseCells(null), S.parseCells(12)];
const tab = items.find((i) => i.id === 't7') ;
out.paste = [[0, 0, [['p', 'q'], ['r', 's']]], [1, 1, [['x', 'y', 'z']]], [0, 0, [[]]], [tab.rows.length, tab.cols.length, [['n1', 'n2'], ['n3', 'n4']]], [2, 0, [['a', 'b', 'c', 'd', 'e', 'f', 'g']]], [28, 28, [['u', 'v', 'w', 'x']]], [198, 0, [['1'], ['2'], ['3'], ['4']]], [0, 0, []]].map(([r, c, block]) => ({ r, c, block, t: S.pasteCells(tab, r, c, block) }));
const big = S.pasteCells(S.newTable(0, 0, 1, 1), 0, 0, Array.from({ length: 205 }, (_, i) => Array.from({ length: 33 }, (__, j) => i + ',' + j)));
out.pasteBig = { rows: big.rows.length, cols: big.cols.length, last: big.cells[big.rows.length - 1][big.cols.length - 1], t: S.pasteCells(S.newTable(0, 0, 2, 2), 1, 1, [['a', 'b', 'c']]) };
out.edit = [];
const T = items.find((i) => i.id === 't4') ;
for (const at of [-3, 0, 1, 2, 3, 99, 2.5]) out.edit.push(['insertRow', at, S.insertRow(T, at)], ['removeRow', at, S.removeRow(T, at)], ['insertCol', at, S.insertCol(T, at)], ['removeCol', at, S.removeCol(T, at)]);
const one = S.newTable(0, 0, 1, 1);
out.edit.push(['removeRow1', 0, S.removeRow(one, 0)], ['removeCol1', 0, S.removeCol(one, 0)]);
const full = S.newTable(0, 0, 200, 30);
out.edit.push(['fullRow', 5, { rows: S.insertRow(full, 5).rows.length }], ['fullCol', 5, { cols: S.insertCol(full, 5).cols.length }]);
out.size = [[{ col: 1 }, 1], [{ col: 1 }, 5000], [{ col: 0 }, 30.12345], [{ row: 0 }, 0], [{ row: 1 }, 600], [{ row: 2 }, 9.9996], [{ col: 99 }, 10]].map(([w, mm]) => ({ w, mm, t: S.sizeTable(T, w, mm) }));
out.ends = [S.endsOf(items), S.endsOf(items, 'l3'), S.endsOf(items, 't2'), S.endsOf([])];
out.snap = [];
for (let k = 0; k < 120; k++) {
  const e = S.endsOf(items), base = e[Math.floor(rnd() * e.length)], p = k % 3 === 0 ? [base[0] + rn(-2.5, 2.5), base[1] + rn(-2.5, 2.5)] : pt();
  const from = k % 2 ? null : pt();
  out.snap.push({ p, opt: { tol: k % 5 === 0 ? 4 : undefined, from, lock: k % 7 === 0, except: k % 11 === 0 ? 'l' + (k % 40) : null }, r: S.snapAt(items, p, { tol: k % 5 === 0 ? 4 : undefined, from, lock: k % 7 === 0, except: k % 11 === 0 ? 'l' + (k % 40) : null }) });
}
for (const [p, from] of [[[10, 10], [0, 0]], [[10, 0.5], [0, 0]], [[0, 10], [0, 0]], [[7.1, 7], [0, 0]], [[0, 0], [0, 0]], [[10, 5], [0, 0]], [[-10, 10.4], [0, 0]]]) for (const lock of [false, true]) out.snap.push({ p, opt: { tol: 0.1, from, lock, except: null }, r: S.snapAt([], p, { tol: 0.1, from, lock }) });
out.dist = []; out.hit = [];
for (let k = 0; k < 400; k++) { const it = items[k % items.length], p = pt(); out.dist.push([it.id, p, run(() => S.distTo(it, p))]); }
for (let k = 0; k < 150; k++) { const p = pt(), tol = k % 3 === 0 ? 8 : undefined, kinds = k % 4 === 0 ? ['line'] : k % 4 === 1 ? ['table'] : undefined; out.hit.push({ p, tol: tol ?? null, kinds: kinds ?? null, r: (() => { const h = S.hitDraw(items, p, tol, kinds); return h ? h.id : null; })() }); }
out.move = items.filter((_, i) => i % 3 === 0).map((it, i) => ({ id: it.id, d: [rn(-30, 30), rn(-30, 30)], r: null })).map((m) => ({ ...m, r: S.moveDrawn(items.find((i) => i.id === m.id), m.d[0], m.d[1]) }));
out.page = [];
for (let k = 0; k < 160; k++) { const it = items[k % items.length], d = [rn(-300, 300), rn(-300, 300)]; out.page.push({ id: it.id, d, r: S.moveOnPage(it, d[0], d[1], 297, 210) }); }
out.page.push({ id: 'l0-past', d: [-5, 5], r: S.moveOnPage({ id: 'p', kind: 'line', a: [400, 300], b: [420, 320], pen: 0.2, dash: false }, -5, 5, 297, 210), item: { id: 'p', kind: 'line', a: [400, 300], b: [420, 320], pen: 0.2, dash: false } });
fs.writeFileSync(process.argv[2], JSON.stringify(out));
console.log(JSON.stringify(out).length);
