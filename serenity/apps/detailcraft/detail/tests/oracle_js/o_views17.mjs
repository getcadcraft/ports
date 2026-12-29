// DC_APP=<0.17.0 app folder> DC_TMP=<scratch folder> node --import ./reg.mjs o_views17.mjs <out.json>
// drawings.js of 0.17.0 beside the sheet builder: titleBlock, sideTitle, sideRow, detailRefs, fieldWeld (not exported: the file is copied with its names
// exported), each on a fresh builder, with the display list, the boxes taken, the welds and the tracker's groups they gave.
import fs from 'node:fs';
import path from 'node:path';
import { expose } from './expose.mjs';
const A = (process.env.DC_APP || './app').replace(/\/?$/, '/');
const L = (f) => import(path.resolve(A + f));
const D = await expose('drawings.js', ['sheetBuilder', 'usePaper', 'titleBlock', 'sideTitle', 'sideRow', 'detailRefs', 'fieldWeld'], 'v17');
const { withDims } = await L('dim-style.js');
const U = await L('sheet-units.js');
let seed = 777;
const rnd = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };
const ri = (a, b) => Math.round(a + rnd() * (b - a)), rf = (a, b) => Math.round((a + rnd() * (b - a)) * 100) / 100, pick = (l) => l[Math.floor(rnd() * l.length)];
const fix = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v, (k, x) => (typeof x === 'number' && !isFinite(x) ? '@nan' : x)));
const offices = [{ name: '', address: [], drawnBy: '' }, { name: 'Acme Steel Detailing', address: [], drawnBy: 'JD' }, { name: 'Acme Steel Detailing Incorporated of Springfield', address: ['12 Main Street', 'Springfield, ST 01234', 'Tel 555 0100', 'detailing@example.invalid'], drawnBy: 'Jane D.' }, { name: '', address: ['One line'], drawnBy: '' }];
const tbs = [
  { title: 'Beam B1', subtitle: 'W310x39', number: 'S-101', scale: '1:10', model: 'Warehouse', ref: 'A1B2C3D4', date: '2026-12-01', sheet: '1 / 4' },
  { title: 'General arrangement', subtitle: '', project: ['Warehouse', 'Client Ltd', 'Drawn by JD'], number: 'GA-2', scale: '1:100', model: 'A very long model name that does not fit in the title block of a small sheet at all', ref: 'DEADBEEF', date: '2026-12-02', sheet: '2 / 4', drawnBy: 'JD' },
  { title: 'Plan', project: [], number: 'GA-1', scale: '1:50', model: 'M', ref: '00000000', date: '2026-01-01', sheet: '1 / 1', drawnBy: 'A long name of a person who drew it' },
];
const logs = [[], [{ rev: 'A', date: '2026-11-01', hash: 'h1', note: '' }], [{ rev: 'A', date: '2026-11-01', hash: 'h0', note: 'Issued for review' }, { rev: 'B', date: '2026-12-01', hash: 'h2', note: '' }], [{ rev: 'A', date: '2026-11-01', hash: 'h1', note: 'For approval' }]];
const out = [];
const snap = (S, extra) => out.push(fix({ ...extra, items: S.items, taken: S.taken, welds: S.welds, groups: S.track.groups, labels: S.labels }));
for (const [paper, block] of [['A3', 'corner'], ['A4', 'corner'], ['A2', 'corner'], ['A1', 'corner']]) for (const [oi, office] of offices.entries()) for (const [ti, tb] of tbs.entries()) {
  const units = (oi + ti) % 4 === 3 ? 'ftin' : 'mm';
  U.setSheetUnits(units); D.usePaper(paper, block);
  const S = D.sheetBuilder(); D.titleBlock(S, tb, office);
  snap(S, { what: 'titleBlock', paper, block, units, tb, office });
}
for (const [paper, block] of [['A1', 'side'], ['A0', 'side'], ['A3', 'side']]) for (const [oi, office] of offices.entries()) for (const [li, log] of logs.entries()) {
  const tb = tbs[(oi + li) % tbs.length], hash = pick(['h1', 'h2', 'hx']), ptb = pick([null, { drawnBy: 'JD' }]);
  const units = (oi + li) % 5 === 4 ? 'ftin' : 'mm';
  U.setSheetUnits(units); D.usePaper(paper, block);
  const S = D.sheetBuilder(); D.sideTitle(S, tb, log, hash, ptb, office);
  snap(S, { what: 'sideTitle', paper, block, units, tb, log, hash, ptb, office });
}
for (let i = 0; i < 24; i++) {
  U.setSheetUnits('mm'); D.usePaper('A3', 'corner');
  const S = D.sheetBuilder();
  const vals = [0]; for (let k = ri(0, 6); k > 0; k--) vals.push(vals[vals.length - 1] + pick([100, 250, 250, 400, ri(30, 900)]));
  const k = rf(0.05, 0.2), b = rf(30, 120), line = rf(250, 330), from = rf(250, 330), using = pick([null, null, ['c1'], ['c1', 'c2'], [[0, 'c1'], [250, 'c2']]]);
  const dims = pick([null, null, { heights: false }, { overall: false }, { h: 3.5 }]);
  if (using) S.track.using(using);
  const run = () => D.sideRow(S, vals, (v) => v * k + b, line, from, 'v1');
  if (dims) withDims(dims, run); else run();
  snap(S, { what: 'sideRow', vals, k, b, line, from, using, dims });
}
for (let i = 0; i < 10; i++) {
  U.setSheetUnits('mm'); D.usePaper('A3', 'corner');
  const S = D.sheetBuilder();
  const pre = []; for (let j = 0; j < 8; j++) { const l = [[rf(20, 300), rf(60, 250)], [rf(20, 300), rf(60, 250)]]; pre.push(l); S.P(l, { w: 0.35 }); }
  const joints = [], nj = ri(1, 3);
  for (let j = 0; j < nj; j++) { const spots = []; for (let q = ri(1, 3); q > 0; q--) spots.push([rf(0, 2000), rf(0, 1500), rf(-300, 900)]); joints.push({ spots }); }
  const lo = rf(-200, 0), hi = rf(300, 600), k = 0.1, b = 60;
  D.detailRefs({ at: { M: (p) => [p[0] * k + b, p[1] * k + b], lo, hi }, S }, joints);
  snap(S, { what: 'detailRefs', pre, joints, lo, hi, k, b });
}
for (let i = 0; i < 8; i++) {
  U.setSheetUnits('mm'); D.usePaper('A3', 'corner');
  const S = D.sheetBuilder(); const tip = [rf(40, 300), rf(60, 200)], size = pick([5, 6, 10, 12.5]), dir = pick([1, -1]), both = pick([true, false, undefined]);
  if (both === undefined) D.fieldWeld(S, tip, size, dir); else D.fieldWeld(S, tip, size, dir, both);
  snap(S, { what: 'fieldWeld', tip, size, dir, both: both === undefined ? null : both });
}
U.setSheetUnits('mm');
fs.writeFileSync(process.argv[2], JSON.stringify(out));
console.log(out.length, 'cases', out.reduce((n, s) => n + s.items.length, 0), 'items');
