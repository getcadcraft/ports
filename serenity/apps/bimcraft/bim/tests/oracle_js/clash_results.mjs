// The Node oracle for clash-results.js (BimCraft 0.17.0). Writes <out-dir>/clash_results_oracle.json.
//   node tests/oracle_js/clash_results.mjs <out-dir> <bimcraft-0.17.0 release folder>
import { imp, write } from './pure.mjs';
const C = await imp(process.argv[3], 'clash-results.js');
const t = (k, p) => k + (p ? '{' + Object.keys(p).sort().map((x) => x + '=' + p[x]).join(',') + '}' : '');
const G = (n) => 'G'.padEnd(21, '0') + String.fromCharCode(65 + (n % 26)); // 22 chars, valid GlobalId text
const g = (n) => ('Gid' + String(n).padStart(2, '0')).padEnd(22, 'x');
const info = {
  1: { guid: g(1), name: 'Wall A', cls: 'IfcWall', level: 'L1' }, 2: { guid: g(2), name: 'Duct B', cls: 'IfcDuctSegment', level: 'L1' }, 3: { guid: g(3), name: 'Pipe C', cls: 'IfcPipeSegment', level: '' },
  4: { guid: g(4), name: 'Beam D', cls: 'IfcBeam', level: 'L2' }, 5: { guid: g(5), name: '', cls: 'IfcColumn', level: 'L2' }, 6: { guid: g(6), name: 'Slab' + 'x'.repeat(400), cls: 'IfcSlab' + 'y'.repeat(100), level: 'L3' + 'z'.repeat(200) },
  7: { name: 'No guid', cls: 'IfcWall', level: 'L9' }, 8: { guid: '', name: 'Empty guid', cls: 'IfcDoor' },
};
const raw = [
  { a: 1, b: 2, point: [1, 2, 3], depth: 0.05 }, { a: 2, b: 1, point: [1, 2, 3], depth: 0.07 }, { a: 1, b: 3, point: [1.001, 2, 3], depth: 0.02, kind: 'soft' }, { a: 3, b: 4, point: [5, 5, 5], depth: 0.01, touch: true },
  { a: 4, b: 5, point: [5.5, 5, 5], depth: 'x' }, { a: 5, b: 6, point: [9, 9, 9], depth: 0.3, kind: 'touch' }, { a: 7, b: 8, point: [0, 0, 0], depth: 1 }, { a: 9, b: 10, point: [7, 7, 7], depth: 0.1 }, { a: 2, b: 4, point: [NaN, 1, 2], depth: 0.2 },
];
const out = { info, raw, hits: null, runs: [], groups: [], misc: [] };
const infoFn = (k) => info[k];
const hits = C.toHits(raw, infoFn, (p) => [p[0] * 1, p[1], p[2]]);
out.hits = hits;
const mkPrev = (hs, extra = {}) => ({ v: 1, hits: hs, resolved: [], groups: [], ...extra });
// run 1: from nothing
const r1 = C.compareRuns(null, hits, { at: '2026-01-01T00:00:00Z', rules: 'Std', tol: 0.01 });
const ser = (r) => { const { idMap, ...rest } = r; return { ...rest, idMap: [...(idMap || [])] }; };
out.runs.push({ prev: null, hits, opts: { at: '2026-01-01T00:00:00Z', rules: 'Std', tol: 0.01 }, out: ser(r1) });
// approvals + a note, then run 2 with changes: hit 0 moves (new ids), one gone, one new
let approved = C.setApproved(C.carryGroups(null, r1), [hits[0].id], true, { by: 'Ann', note: 'ok'.repeat(2), at: '2026-01-02' });
approved = C.setApproved(approved, [hits[1].id], true, { by: '', note: '' });
out.misc.push({ what: 'approved', out: approved });
const moved = JSON.parse(JSON.stringify(hits));
moved[0].id = 'newA|newB'; moved[0].ga = 'newA'; moved[0].gb = 'newB'; moved[0].pt = [1.004, 2, 3];
const next = [moved[0], ...moved.slice(2, 6), { ...moved[1], id: 'zzz|yyy', ga: 'yyy', gb: 'zzz', pt: [100, 100, 100] }];
const r2 = C.compareRuns(approved, next, { at: '2026-02-01T00:00:00Z', posTol: 0.01 });
out.runs.push({ prev: approved, hits: next, opts: { at: '2026-02-01T00:00:00Z', posTol: 0.01 }, out: ser(r2) });
const r2b = C.compareRuns(approved, next, { posTol: 0.0001 });
out.runs.push({ prev: approved, hits: next, opts: { posTol: 0.0001 }, out: ser(r2b) });
// touch becoming an overlap, notes carried
const tprev = mkPrev([{ ...hits[3], approved: true, by: 'B', note: 'n', at: 'd', since: 's0', state: 'active' }, { ...hits[0], note: 'only a note', since: 's1' }, null, { nope: 1 }]);
const tnext = [{ ...hits[3], kind: 'hard' }, hits[0]];
out.runs.push({ prev: tprev, hits: tnext, opts: {}, out: ser(C.compareRuns(tprev, tnext, {})) });
// groups
const gres = { ...r1, groups: [] }; delete gres.idMap;
const many = [];
for (let i = 0; i < 12; i++) many.push({ id: g(100 + i) + '|' + g(200 + (i % 3)), ga: g(100 + i), gb: g(200 + (i % 3)), na: 'N' + i, nb: i % 3 ? 'M' + (i % 3) : '', ca: 'IfcWall', cb: 'IfcBeam', level: ['L1', 'L2', ''][i % 3], pt: [i * 0.4, 0, (i % 2) * 5], depth: 0.01 * i, kind: 'hard', state: 'new' });
const mres = { v: 1, runAt: null, rules: '', tol: 0, hits: many, resolved: [], groups: [] };
for (const how of ['element', 'level', 'near']) for (const distance of [undefined, 0.5, 1.5, 0]) out.groups.push({ how, distance: distance ?? null, out: C.groupBy(mres, how, { distance }) });
try { C.groupBy(mres, 'zzz'); } catch (e) { out.misc.push({ what: 'groupBy bad', msg: e.message }); }
const grouped = C.groupBy(mres, 'level');
const hand = C.handGroup(grouped, [many[0].id, many[1].id, 'nope', many[0].id], 'By hand');
out.misc.push({ what: 'hand', out: hand }, { what: 'hand none', out: C.handGroup(grouped, ['nope'], 'x') }, { what: 'hand noname', out: C.handGroup(grouped, [many[2].id], '') });
const regroup = C.groupBy(hand, 'element', { distance: 1 });
out.misc.push({ what: 'regroup', out: regroup }, { what: 'regroup again', out: C.groupBy(regroup, 'element') }, { what: 'nameOf', out: C.groupBy(mres, 'element', { nameOf: (gg) => (gg === g(200) ? 'Named ' + gg : null) }) });
const gid0 = regroup.groups[0]?.id;
out.misc.push({ what: 'rename', out: C.renameGroup(regroup, gid0, 'Renamed') }, { what: 'rename empty', out: C.renameGroup(regroup, gid0, '') }, { what: 'remove', out: C.removeGroup(regroup, gid0) }, { what: 'ungroup', out: C.ungroupHit(regroup, many[0].id) });
for (const st of ['review', 'approved', 'resolved', 'bogus']) out.misc.push({ what: 'status ' + st, out: C.setGroupStatus(regroup, gid0, st, { by: 'Zed', note: 'why', at: '2026-03-03' }) });
out.misc.push({ what: 'status nogroup', out: C.setGroupStatus(regroup, 'zz', 'approved') }, { what: 'unapprove', out: C.setApproved(C.setApproved(mres, [many[0].id], true, { by: 'a', at: 'x' }), [many[0].id], false) });
// carry groups across an id change
const carried = C.carryGroups({ ...regroup }, { ...r2, hits: many.slice(0, 5).map((h, i) => ({ ...h, id: i === 0 ? 'moved' : h.id })), idMap: new Map([[many[0].id, 'moved']]) });
out.misc.push({ what: 'carry', prevGroups: regroup.groups, out: (({ idMap, ...r }) => r)(carried) });
out.misc.push({ what: 'counts', out: C.countsOf(approved), none: C.countsOf(null), rows: C.groupRows(regroup) });
out.misc.push({ what: 'found', rows: [raw.slice(0, 2), raw, []].map((r) => C.foundLine(r, t)) });
// topics
let n = 0; const guid = () => 'T' + String(++n).padStart(3, '0');
const withRec = { ...regroup, record: { at: '2026-01-02T03:04:05Z', ruleSet: 'Std' } };
out.misc.push({ what: 'topics', out: C.groupTopics(withRec, { author: 'me', guid, now: '2026-04-04T00:00:00Z' }) });
out.misc.push({ what: 'topics approved', out: C.groupTopics(C.setApproved(withRec, [many[0].id], true, {}), { author: 'me', guid, now: 'N', includeApproved: true }) });
out.misc.push({ what: 'topics hits only', out: C.groupTopics(approved, { author: '', guid, now: 'N2' }) });
out.misc.push({ what: 'topics vp', out: C.groupTopics(mres, { author: 'q', guid, now: 'N3', viewpoint: (sel, hs) => ({ camera: { n: sel.length }, selection: sel, extra: hs.length }) }) });
// cleaning and packing
const raws = [null, 5, {}, { hits: 'x' }, { runAt: 5, rules: 7, tol: '3', hits: [null, 5, { id: '' }, { id: 'a|b', ga: 'a', pt: [1, 2], depth: '4', kind: 'weird', state: 'weird', approved: 'yes', by: 'b'.repeat(200), note: 'n'.repeat(1500), since: 's', was: 5 }, { id: 'c', pt: [1, '2', null], approved: true, kind: 'soft', state: 'new' }], resolved: [{ id: 'r', state: 'resolved', resolvedAt: 'x' }], groups: [null, { id: 5 }, { id: 'g1', name: 'n', status: 'bad', how: 'bad', ids: ['a', 5, 'b'] }, { id: 'g2', status: 'approved', how: 'near' }], record: { at: '2026-01-01T00:00:00Z', ms: 5 } }, { record: { nope: 1 }, runAt: '2026-01-01' }];
out.misc.push({ what: 'clean', rows: raws.map((r) => ({ raw: r, out: C.cleanResult(r) })) });
const packs = [approved, regroup, withRec, { ...mres, idMap: new Map([['a', 'b']]) }];
out.misc.push({ what: 'pack', rows: packs.map((r) => { const text = C.packResult(r); return { in: JSON.parse(JSON.stringify(r)), text, back: C.unpackResult(text) }; }) });
out.misc.push({ what: 'unpack', rows: [null, '', 'not json', '5', '{"hits":[{"id":"x"}]}', '[]'].map((s) => ({ s, out: C.unpackResult(s) })) });
// a result too big for the file: the record id lists are dropped; then too big
const bigIds = Array.from({ length: 500 }, (_, i) => 'id' + i);
const bigHits = Array.from({ length: 5000 }, (_, i) => ({ id: 'h' + i, ga: 'a' + i, gb: 'b' + i, na: 'n'.repeat(250), nb: 'm'.repeat(250), ca: 'IfcWall', cb: 'IfcSlab', level: 'L', pt: [i, i, i], depth: 0.1, kind: 'hard', state: 'new' }));
const big = { v: 1, hits: bigHits, resolved: [], groups: [], record: { at: 'x', out: { neither: { n: 500, ids: bigIds } } } };
let bigText = null, bigErr = null; try { bigText = C.packResult(big); } catch (e) { bigErr = e.key; }
out.misc.push({ what: 'big', len: bigText?.length ?? null, err: bigErr, hasIds: bigText ? JSON.parse(bigText).record.out.neither.ids.length : null });
// the window where only dropping the record's id lists makes it fit: 5000 hits with names k long, `extra` of them one longer
const mkBig = (k, extra) => ({ v: 1, hits: Array.from({ length: 5000 }, (_, i) => ({ id: 'h' + i, ga: 'a' + i, gb: 'b' + i, na: 'n'.repeat(k + (i < extra ? 1 : 0)), nb: 'm', ca: 'IfcWall', cb: 'IfcSlab', level: 'L', pt: [i, i, i], depth: 0.1, kind: 'hard', state: 'new' })), resolved: [], groups: [], record: { at: 'x', out: { neither: { n: 500, ids: bigIds } } } });
const lenOf = (r) => JSON.stringify(C.cleanResult(r)).length;
let k = 1; while (lenOf(mkBig(k + 1, 0)) <= 900000) k++;
let extra = 0; while (lenOf(mkBig(k, extra)) <= 900000) extra++;
const win = mkBig(k, extra); const winText = C.packResult(win);
out.misc.push({ what: 'window', k, extra, plain: lenOf(win), len: winText.length, ids: JSON.parse(winText).record.out.neither.ids.length, text: winText.slice(0, 200) });
write(process.argv[2], 'clash_results_oracle.json', out);
