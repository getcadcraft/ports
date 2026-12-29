// DC_APP=<0.17.0 app folder> DC_TMP=<scratch folder> node --import ./reg.mjs o_sheet17.mjs <out.json>
// The 0.17.0 sheet builder of drawings.js (sheetBuilder, not exported: the file is copied with its names exported): sequences of calls on one builder,
// the calls written to the output with the display list, dims, labels, welds, taken boxes and tracker groups they gave.
import fs from 'node:fs';
import path from 'node:path';
import { expose } from './expose.mjs';
const A = (process.env.DC_APP || './app').replace(/\/?$/, '/');
const L = (f) => import(path.resolve(A + f));
const D = await expose('drawings.js', ['sheetBuilder', 'usePaper', 'textBox', 'SHEET as SHEET2'], 'sh17');
const { rowH, rowV } = await L('dimrows.js');
const { withDims } = await L('dim-style.js');
const U = await L('sheet-units.js');
let seed = 12345;
const rnd = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };
const ri = (a, b) => Math.round(a + rnd() * (b - a)), rf = (a, b) => Math.round((a + rnd() * (b - a)) * 100) / 100, pick = (l) => l[Math.floor(rnd() * l.length)];
const fix = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v, (k, x) => (typeof x === 'number' && !isFinite(x) ? '@nan' : x)));
const alignOf = () => pick(['', 'center', 'right']);
const oOf = () => { const o = {}; const al = alignOf(); if (al) o.align = al; if (rnd() < 0.2) o.rot = Math.PI / 2; return o; };
const words = ['W310', 'B12', 'PL 12x200', 'C3', 'beam 7', 'col', 'M101', 'GA-1'];
function gen(n, W, H) {
  const ops = [];
  for (let i = 0; i < n; i++) {
    const r = rnd();
    const x = rf(25, W - 30), y = rf(60, H - 40);
    if (r < 0.12) ops.push({ op: 'P', pts: [[x, y], [x + rf(-60, 60), y + rf(-40, 40)]], w: pick([0.18, 0.35, 0.5]) });
    else if (r < 0.18) ops.push({ op: 'rect', a: [x, y, x + rf(5, 50), y + rf(5, 30)] });
    else if (r < 0.22) ops.push({ op: 'C', c: [x, y], r: rf(1, 8) });
    else if (r < 0.34) ops.push({ op: 'dimH', x1: x, x2: x + rf(-90, 90), y: y, from: y + rf(-12, 12), value: ri(5, 4000), view: 'v' + (i % 3), out: pick([0, 0, -1, 1]), avoid: rnd() < 0.5 });
    else if (r < 0.44) ops.push({ op: 'dimV', y1: y, y2: y + rf(-90, 90), x: x, from: x + rf(-12, 12), value: ri(5, 4000), view: 'v' + (i % 3), out: pick([0, 0, -1, 1]), avoid: rnd() < 0.5 });
    else if (r < 0.50) { const vals = [0]; for (let k = ri(1, 5); k > 0; k--) vals.push(vals[vals.length - 1] + ri(20, 900)); ops.push({ op: rnd() < 0.5 ? 'chainH' : 'chainV', vals, k: rf(0.03, 0.2), b: rf(20, 200), y: rf(40, 200), from: rf(40, 200), step: pick([-7, 7, 9]), view: 'c' + (i % 2) }); }
    else if (r < 0.56) { const vals = [0]; for (let k = ri(1, 6); k > 0; k--) vals.push(vals[vals.length - 1] + pick([40, 75, 75, 75, 120, 300, ri(20, 900)])); const h = rnd() < 0.5; ops.push({ op: h ? 'rowH' : 'rowV', vals, k: rf(0.03, 0.2), b: rf(20, 200), line: rf(30, 250), from: rf(30, 250), ord: pick(['always', 'need']), lo: rf(11, 40), hi: rf(200, 400), view: 'r' + (i % 2) }); }
    else if (r < 0.62) ops.push({ op: 'label', s: pick(words), x, y, h: pick([2.2, 2.5]), o: oOf() });
    else if (r < 0.72) {
      // lines through where the candidates stand, so some labels need a leader
      if (rnd() < 0.6) for (let k = 0; k < 6; k++) ops.push({ op: 'P', pts: [[x - 45, y - 25 + k * 9 + 1], [x + 45, y - 25 + k * 9 + 1]], w: 0.35 }, { op: 'P', pts: [[x - 36 + k * 14, y - 30], [x - 36 + k * 14, y + 30]], w: 0.35 });
      const at = [[x, y]]; if (rnd() < 0.4) at.push([x + 5, y + 4]); ops.push({ op: 'labelFree', s: pick(words), cands: [0, 1, 2, 3].map(() => [x + rf(-30, 30), y + rf(-20, 20), oOf()]), h: 2.2, at: rnd() < 0.8 ? at : null }); }
    else if (r < 0.78) ops.push({ op: 'marksAt', marks: ri(1, 3) === 1 ? [pick(words)] : [pick(words), pick(words)], x, top: y, y: rnd() < 0.3 ? y - 4 : null, side: pick([0, 0, -1, 1]), h: 2.2, o: rnd() < 0.2 ? { bold: true } : {} });
    else {
      const o = { dir: pick([1, 1, -1]) };
      const kind = pick(['fillet', 'fillet', 'both', 'cjp', 'cjp', 'pjp', 'pending', 'tail', 'around']);
      if (kind === 'both') o.both = true;
      if (kind === 'around') o.allAround = true;
      if (kind === 'pending') o.pending = true;
      if (kind === 'tail') o.tail = 'TYP';
      if (kind === 'cjp') o.cjp = pick([{}, { angle: 45, root: 3 }, { angle: 30, root: 0, bar: true }, { angle: 60, root: 2.5, double: true }, { angle: 45, root: 6, bar: false }]);
      if (kind === 'pjp') o.pjp = pick([{ angle: 45, root: 0, depth: 8, throat: 6 }, { angle: 30, root: 2, depth: 10, throat: 0, double: true }, { angle: 0, depth: 6, throat: 5 }, { angle: 45, root: 1.5, depth: 0, throat: 0 }]);
      if (rnd() < 0.2) { o.reach = pick([8, 12]); o.lift = pick([0, 6]); }
      if (rnd() < 0.15) o.pending = true;
      ops.push({ op: 'weld', tip: [x, y], size: pick([0, 5, 6, 8, 10, 12.7]), o });
    }
  }
  return ops;
}
function run(sc) {
  U.setSheetUnits(sc.units || 'mm');
  D.usePaper(sc.paper, sc.block);
  const S = D.sheetBuilder(), avoid = [];
  const X = (k, b) => (v) => v * k + b;
  const body = () => {
    for (const q of sc.ops) {
      const o = q.o || {};
      switch (q.op) {
        case 'P': S.P(q.pts, { w: q.w }); break;
        case 'rect': S.rect(...q.a, { w: 0.35 }); break;
        case 'C': S.C(q.c, q.r); break;
        case 'dimH': S.dimH(q.x1, q.x2, q.y, q.from, q.value, q.view, q.out, q.avoid ? avoid : null); break;
        case 'dimV': S.dimV(q.y1, q.y2, q.x, q.from, q.value, q.view, q.out, q.avoid ? avoid : null); break;
        case 'chainH': S.chainH(q.vals, X(q.k, q.b), q.y, q.from, q.step, q.view); break;
        case 'chainV': S.chainV(q.vals, X(q.k, q.b), q.y, q.from, q.step, q.view); break;
        case 'rowH': rowH(S.row('h', q.view), { vals: q.vals, at: X(q.k, q.b), line: q.line, from: q.from, ord: q.ord, lo: q.lo, hi: q.hi }); break;
        case 'rowV': rowV(S.row('v', q.view), { vals: q.vals, at: X(q.k, q.b), line: q.line, from: q.from, ord: q.ord, lo: q.lo, hi: q.hi }); break;
        case 'label': S.label(q.s, q.x, q.y, q.h, q.o); break;
        case 'labelFree': S.labelFree(q.s, q.cands, q.h, q.at); break;
        case 'marksAt': S.marksAt(q.marks, { x: q.x, top: q.top, ...(q.y == null ? {} : { y: q.y }), side: q.side }, q.h, q.o); break;
        case 'weld': S.weldSymbol(q.tip, q.size, q.o); break;
      }
    }
  };
  if (sc.dims) withDims(sc.dims, body); else body();
  return fix({ ...sc, items: S.items, dimsOut: S.dims, labels: S.labels, welds: S.welds, taken: S.taken, groups: S.track.groups, regions: S.regions });
}
const out = [];
const papers = [['A3', 'corner'], ['A4', 'corner'], ['A1', 'side'], ['A2', 'corner'], ['ANSI-B', 'corner']];
for (let i = 0; i < 15; i++) {
  const [paper, block] = papers[i % papers.length];
  const sc = { paper, block, units: i % 7 === 6 ? 'ftin' : 'mm', dims: i % 5 === 4 ? { h: pick([2.5, 3, 3.5]), style: pick(['auto', 'chain', 'running', 'both']) } : null };

  D.usePaper(paper, block);
  sc.ops = gen(ri(18, 36), D.SHEET2.w, D.SHEET2.h);
  out.push(run(sc));
}
U.setSheetUnits('mm');
fs.writeFileSync(process.argv[2], JSON.stringify(out));
console.log(out.length, 'sequences', out.reduce((n, s) => n + s.items.length, 0), 'items', out.reduce((n, s) => n + s.welds.length, 0), 'welds');
