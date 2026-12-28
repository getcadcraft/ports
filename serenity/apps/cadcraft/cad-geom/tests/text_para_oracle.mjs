// Oracle for text_para.rs (geom.js, CadCraft 0.17.0): node text_para_oracle.mjs <0.17.0 app dir> > data/text_para_oracle.json
// geom.js is loaded through a copy with an `export {...}` line added (its inner functions are not exported).
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
const APP = process.argv[2];
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'tp-'));
let src = fs.readFileSync(path.join(APP, 'geom.js'), 'utf8').replace(/from '\.\//g, `from '${APP}/`);
src += '\nexport { tabStop, paraUnit, indentAt, paraAligns, trackOf, avgCharOf };\n';
fs.writeFileSync(path.join(tmp, 'g.mjs'), src);
const G = await import(path.join(tmp, 'g.mjs'));
const out = {};
const sts = {
  none: null, plain: {}, px: { px: 1 }, pt: { pt: [3, 6, 12] }, ptpx: { px: 1, pt: [1, 2.5] }, ind: { pi: 5, pl: 2 }, indpx: { px: 1, pi: -3, pl: 1 }, neg: { pi: -9, pl: 1 },
  left: { pq: 'left' }, center: { pq: 'center' }, right: { pq: 'right' }, tr: { tr: 1.3 }, trLow: { tr: 0.8 }, tr1: { tr: 1 }, trNeg: { tr: -2 },
};
out.sts = sts;
out.tabStop = [];
for (const [n, st] of Object.entries(sts)) for (const x of [0, 0.5, 2.9999999999, 3, 3.0000000001, 6.5, 11.99, 12, 40, 100]) for (const h of [2.5, 1, 0]) out.tabStop.push({ st: n, x, h, r: G.tabStop(x, h, st) });
out.tabStopNoSt = [0, 3, 9.99, 10, 10.0000000001].map((x) => ({ x, r: G.tabStop(x, 2.5) }));
out.paraUnit = Object.entries(sts).map(([n, st]) => ({ st: n, r: G.paraUnit(st, 3.5) }));
const mk = (...parts) => ({ segs: parts.map(([text, st]) => ({ text, st })) });
const texts = {
  one: { s: 'abc\ndef\nghi', rich: mk(['abc\ndef\nghi', sts.ind]) },
  two: { s: 'abc\n  def\nghi', rich: mk(['abc\n', sts.ind], ['  def\nghi', sts.indpx]) },
  blankLead: { s: '   x\nyy', rich: mk(['   x\nyy', sts.ind]) },
  aligns: { s: 'one\ntwo\nthree\nfour', rich: mk(['one\n', sts.left], ['two\n', sts.center], ['three\n', sts.right], ['four', sts.plain]) },
  noAlign: { s: 'one\ntwo', rich: mk(['one\ntwo', sts.ind]) },
  emoji: { s: '😀a\n😀b', rich: mk(['😀a\n', sts.center], ['😀b', sts.right]) },
  nostyle: { s: 'a\nb', rich: mk(['a\nb', null]) },
};
out.texts = texts;
out.indentAt = [];
for (const [n, t] of Object.entries(texts)) {
  const own = []; t.rich.segs.forEach((g, gi) => { for (let k = 0; k < g.text.length; k++) own.push(gi); });
  for (let i = 0; i <= t.s.length; i++) out.indentAt.push({ t: n, i, h: 2.5, r: G.indentAt(t.s, own, t.rich, i, 2.5) });
}
out.paraAligns = Object.entries(texts).map(([n, t]) => ({ t: n, lines: t.s.split('\n'), r: G.paraAligns(t.s.split('\n'), { s: t.s }, t.rich) }));
out.paraAligns.push({ t: 'aligns', lines: ['one', '', 'three', 'three', 'four'], r: G.paraAligns(['one', '', 'three', 'three', 'four'], { s: texts.aligns.s }, texts.aligns.rich) });
out.avg = G.avgCharOf(undefined, false);
out.trackOf = Object.entries(sts).map(([n, st]) => ({ st: n, r: G.trackOf(st, undefined) }));
out.shxTrack = Object.entries(sts).map(([n, st]) => ({ st: n, r: G.shxTrack(st) }));
const lays = [{ widths: [10, 5, 7], dx: [0, 1.5, -2] }, { widths: [10, 5] }, { widths: [], dx: [NaN, 0] }];
out.lineLeft = [];
for (const [li, lay] of lays.entries()) for (const ha of ['left', 'center', 'right', undefined]) for (let i = 0; i < 3; i++) for (const W of [undefined, 4]) out.lineLeft.push({ lay: li, ha: ha ?? null, i, W: W ?? null, r: G.lineLeft(lay, i, { ha }, W) });
out.lays = lays;
console.log(JSON.stringify(out));
