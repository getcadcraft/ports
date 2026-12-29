// Node oracle for shapes/sections.js, slotted.js and weld-corner-words.js (0.17.0), and the pure helpers of weldment.js built on them
// (memberSection, memberFamilies, memberFamilyRows, memberDisplay).
//   node tests/weld_sections_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/weld_sections_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const S = await import(url('shapes/sections.js'));
const SL = await import(url('slotted.js'));
const CW = await import(url('weld-corner-words.js'));
const W = await import(url('weldment.js'));
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const run = (fn) => { try { const v = fn(); return { ok: J(v === undefined ? null : v) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [];
const K = (op, args, fn) => cases.push({ op, args: J(args), out: run(fn) });
const rec = (p) => p && { name: p.name, family: p.family, kind: p.kind, source: p.source, d: p.d, bf: p.bf, tw: p.tw, tf: p.tf, r: p.r, b: p.b, t: p.t, h: p.h, tNom: p.tNom, ro: p.ro, ri: p.ri, D: p.D, areaPub: p.areaPub, massPub: p.massPub, pub: p.pub };
// ---- the table: every row
const FIELDS = ['d', 'bf', 'tw', 'tf', 'r', 'b', 't', 'h', 'tNom', 'ro', 'ri', 'D', 'areaPub', 'massPub'];
K('rows', {}, () => { const rows = S.sectionRows(); const sums = {}; for (const f of FIELDS) sums[f] = [rows.filter((p) => p[f] !== undefined).length, rows.reduce((a, p) => a + (p[f] ?? 0), 0)];
  return { count: rows.length, names: rows.map((p) => p.name), tags: rows.map((p) => [p.family, p.kind, p.source, p.pub?.units, Object.keys(p.pub ?? {}).join(',')].join('|')), sums, pubSum: rows.reduce((a, p) => a + Object.values(p.pub ?? {}).filter((x) => typeof x === 'number').reduce((x, y) => x + y, 0), 0), sample: rows.map((p, i) => [i, rec(p)]).filter(([i]) => i % 13 === 0 || i === rows.length - 1) }; });
K('exactAreas', {}, () => S.sectionRows().map((p) => S.exactArea(p)));
K('families', {}, () => S.FAMILIES);
K('familyCounts', {}, () => S.FAMILIES.map((f) => [f.id, S.familyRows(f.id).length, S.familyRows(f.id).map((p) => p.name).join('|').length]));
// ---- outlines: every row's outline summarised (loops, points, shoelace, bbox, first/last point), seg 4 and 6; a few in full
const sum = (loops) => loops.map((l) => ({ n: l.length, a: S.shoelace(l), len: S.loopLength(l), bb: S.bbox(l), first: l[0] ?? null, last: l[l.length - 1] ?? null }));
K('outlineSummary', { seg: 4 }, () => S.sectionRows().map((p) => { const l = S.outline(p, 4); return [l.length, l.reduce((a, x) => a + x.length, 0), l.reduce((a, x) => a + S.shoelace(x), 0), l.reduce((a, x) => a + S.loopLength(x), 0)]; }));
for (const seg of [1, 6]) K('outlineTotals', { seg }, () => S.sectionRows().reduce((a, p) => { const l = S.outline(p, seg); return [a[0] + l.length, a[1] + l.reduce((x, y) => x + y.length, 0), a[2] + l.reduce((x, y) => x + S.shoelace(y), 0), a[3] + l.reduce((x, y) => x + S.loopLength(y), 0)]; }, [0, 0, 0, 0]));
const pick = ['W12x26', 'HSS2X2X1/4', 'L4x4x1/4', 'C8x11.5', 'IPE200', 'UB305x165x40', 'EA100x100x10', 'SHS100x100x5.0', 'CHS60.3x5.0', 'S12x31.8', 'UPN200', 'PFC200x75x23'];
for (const n of pick) for (const seg of [2, 4]) K('outline', { name: n, seg }, () => { const p = S.findSection(n); return p && S.outline(p, seg); });
K('outlinePlate', {}, () => S.outline({ kind: 'PL', b: 100, t: 10 }, 4));
K('outlineOther', {}, () => S.outline({ kind: 'X' }, 4));
K('exactAreaOther', {}, () => [S.exactArea({ kind: 'PL', b: 100, t: 10 }), S.exactArea({ kind: 'X' })]);
// ---- findSection
const names = ['W12X26', 'w12x26', ' W12x26 ', 'HSS2X2X1/4', 'hss2x2x1/4', 'HSS2x2x1/4', 'IPE200', 'ipe 200', 'UPN200', '', ' ', 'nope', 'W', 'W12X26X', 'Pipe4STD', 'PIPE4STD',
  '305x165x40 UB', '305x165x40UB', 'UB305x165x40', 'UB 305 x 165 x 40', 'UB305X165X40', 'UB305x165x40.0', '203x203x46 UC', 'UC203x203x46', 'PFC200x75x23', '200x75x23 PFC',
  'L100x100x10', 'L 100 x 100 x 10', 'L100x100x10.0', 'L100x75x8', 'L100x75x8.0', 'L150x90x10', 'EA100x100x10', 'UEA150x90x10', '100x100x10 EA', '150x90x10 UEA',
  'SHS100x5', 'SHS100x5.0', 'shs100x5', 'SHS 100 x 5', 'SHS100x100x5', 'SHS100x100x5.0', 'CFSHS100x5', 'CFSHS100x100x5', 'HFSHS100x5', 'HFRHS200x100x8', 'RHS200x100x8', 'RHS200x100x8.0', 'HFRHS200x100x8.0',
  'CHS60.3x5', 'CHS60.3x5.0', 'HFCHS60.3x5', 'CFCHS60.3x3', '60.3x5 CHS', 'CFRHS200x100x8', 'CFRHS200x100x8.0', '100x100x5 SHS', '100\u00d7100\u00d75 SHS', 'SHS100*5', 'SHS100x', 'SHSx5', 'L100x100', 'LXX', 'L1x1x', 'UB', 'UB1', '1UB', 'XUB1', '\ufeffW12X26', '\u00a0W12X26\u00a0', 'W12X26\u2028', 'W12X26\u0085',
  'Ä', 'ß', 'ǆ'];
for (const n of names) K('findSection', { name: n }, () => rec(S.findSection(n)));
K('memberSection', {}, () => names.map((n) => { const p = W.memberSection(n); return p && { name: p.name, family: p.family }; }));
// ---- displayName
for (const n of ['W12X26', 'HSS2X2X1/4', 'L12X12X1-3/8', 'X1X2', '1X', 'X', '2.5X3', 'a/X1', 'IPE200', 'HSS6.625X.5', '3X', '']) K('displayName', { n }, () => S.displayName(n));
// ---- slotted
K('slotSizes', {}, () => SL.SLOT_SIZES);
K('slotText', {}, () => SL.SLOT_SIZES.map((r) => [SL.slotSizeText(r), SL.slotHardware(r), SL.slotCentres(r), SL.slotArea(r), SL.slotArea(r, 8), SL.slotArea(r, 4, true), SL.isSlot(r.name), SL.findSlot(r.name) === r]));
for (const r of SL.SLOT_SIZES) for (const [seg, solid] of [[4, false], [4, true], [2, false], [1, false], [8, false], [0, false], [3.5, false], [6, true]]) K('slotOutline', { name: r.name, seg, solid }, () => SL.slotOutline(r, seg, solid));
K('isSlot', {}, () => ['SL30X30', 'sl30x30', 'SL30X31', '', 'SL20X40', 'SL45X90', 'SLOT'].map((n) => [SL.isSlot(n), SL.findSlot(n)?.name ?? null]));
K('families2', {}, () => [W.memberFamilies(), W.memberFamilies().map((id) => W.memberFamilyRows(id).length)]);
K('familyRows', {}, () => ['SLOT', 'W', 'HSS', 'nope', 'UB', 'CFCHS'].map((id) => W.memberFamilyRows(id).map((r) => r.name)));
K('memberDisplay', {}, () => names.concat(['SL30X60', 'SL20X20']).map((n) => { const p = W.memberSection(n); const nm = p ? p.name : n; return [nm, W.memberDisplay(nm)]; }));
// ---- cw
const keys = Object.keys(CW.WELD_CORNER_EN);
K('cwKeys', {}, () => keys);
for (const k of keys) K('cw', { k }, () => CW.cw(k, { n: 3, a: 'A', b: 'B', len: 12.5, gap: 1.5, v: 2, list: '1, 2, 3', names: 'x, y', sketch: 'S', line: 'L', corner: 'C' }));
for (const n of [0, 1, 2, '1', 1.0]) K('cwPlural', { n }, () => CW.cw('mw1727.applied', { n }));
K('cwUnknown', {}, () => [CW.cw('no.such.key'), CW.cw('mw1727.corner'), CW.cw('mw1727.corner', { n: 1, a: 2 })]);
process.stdout.write(JSON.stringify({ cases }));
