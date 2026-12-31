// Node oracle for history-folders.js and tree-match.js (0.17.0).
//   node tests/oracle_js/history_folders_oracle.mjs <partcraft-0.17.0>/app > tests/data/history_folders_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const H = await import(pathToFileURL(path.join(appDir, 'history-folders.js')).href);
const TM = await import(pathToFileURL(path.join(appDir, 'tree-match.js')).href);
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const clone = (x) => JSON.parse(JSON.stringify(x));
const cases = [];
const run = (fn) => { try { return { ok: J(fn()) }; } catch (e) { return { err: String(e && e.message) }; } };

const types = ['sketch', 'extrude', 'movebody', 'thread', 'sketch', 'extrude', 'hole', 'fillet', 'sketch', 'extrude', 'thread', 'combine'];
const feats = types.map((type, i) => ({ id: 'f' + (i + 1), type, name: 'Step ' + (i + 1), ...(i === 5 ? { suppressed: true } : {}) }));
const F = (...a) => a.map(([id, name, first, last, open, use]) => ({ id, name, first, last, ...(open === undefined ? {} : { open }), ...(use ? { use } : {}) }));
const configs = {
  none: undefined,
  empty: [],
  flat: F(['d1', 'Alpha', 'f2', 'f4', true], ['d2', 'Beta', 'f6', 'f8', false]),
  nested: F(['d1', 'Outer', 'f1', 'f8', true], ['d2', 'Mid', 'f2', 'f5', true], ['d3', 'In', 'f3', 'f4', false], ['d4', 'Other', 'f10', 'f12', true]),
  shared_end: F(['d1', 'A', 'f2', 'f6', true], ['d2', 'B', 'f2', 'f4', true]),
  comp: F(['d1', 'Comp', 'f3', 'f6', true, { ids: ['f3', 'f4', 'f5', 'f6'] }], ['d2', 'Wrap', 'f2', 'f8', true]),
  deep: F(...Array.from({ length: 8 }, (_, i) => ['d' + (i + 1), 'L' + (i + 1), 'f' + (i + 1), 'f' + (12 - i), true])),
  broken: F(['d1', 'Bad', 'f9', 'f3', true], ['d2', 'Cross1', 'f2', 'f5', true], ['d3', 'Cross2', 'f4', 'f7', true], ['d4', 'Twin', 'f2', 'f5', true], ['d5', 'Gone', 'f77', 'f78', true], ['d6', 'Ok', 'f9', 'f11', true]),
};
const mk = (cfg, feat = feats) => { const p = { features: clone(feat) }; if (cfg !== undefined) p.folders = clone(cfg); return p; };
const parts = {};   // the parts the cases start from, by name; a case names its part in `part`
const nameOf = (part) => { const k = JSON.stringify(part); for (const [n, v] of Object.entries(parts)) if (JSON.stringify(v) === k) return n; const n = 'p' + Object.keys(parts).length; parts[n] = clone(part); return n; };
// `after` is the part's folders and the step names once the call has run
const rec = (op, args, fn, part) => { const p = part ? clone(part) : null; const out = run(() => fn(p)); cases.push({ op, args: J(args), part: part ? nameOf(part) : null, out, after: p && !READONLY.has(op) && JSON.stringify(p) !== JSON.stringify(part) ? J(op === 'rename' ? { folders: p.folders, names: p.features.map((f) => f.name) } : { folders: p.folders }) : null }); };   // `after` null: the part is as it was
const READONLY = new Set(['foldersOf', 'folderOf', 'folderById', 'chainOf', 'parentOf', 'members', 'list', 'canGroup', 'rows']);
const ids = feats.map((f) => f.id);

for (const [cn, cfg] of Object.entries(configs)) {
  const P = mk(cfg);
  for (const f of ids) {
    rec('foldersOf', [f], (p) => H.foldersOf(p, f), P);
    rec('folderOf', [f], (p) => H.folderOf(p, f), P);
  }
  rec('foldersOf', ['nope'], (p) => H.foldersOf(p, 'nope'), P);
  for (const d of ['d1', 'd2', 'd3', 'd5', 'zz']) {
    rec('folderById', [d], (p) => H.folderById(p, d), P);
    rec('chainOf', [d], (p) => H.chainOf(p, d), P);
    rec('parentOf', [d], (p) => H.parentOf(p, d), P);
    rec('members', [d], (p) => { const fo = H.folderById(p, d); return fo ? H.members(p, fo) : null; }, P);
  }
  rec('list', [], (p) => H.list(p), P);
  const sets = [['f1'], ['f3'], ['f2', 'f3', 'f4'], ['f3', 'f4'], ['f2', 'f4'], ['f2', 'f5'], ['f1', 'f2', 'f3', 'f4', 'f5', 'f6', 'f7', 'f8'], ['f9', 'f10'], ['f11', 'f12'], [], ['nope'], ['f5', 'f5'], ['f4', 'f3'], ['f7', 'f8', 'f9'], ['f4', 'f5', 'f6'], ['f12']];
  for (const s of sets) {
    rec('canGroup', [s], (p) => H.canGroup(p, s), P);
    if (!['deep', 'empty'].includes(cn)) rec('group', [s, 'My  folder'], (p) => H.group(p, s, 'My  folder'), P);
  }
  rec('group', [['f9', 'f10'], '  \u0001x\ty  '], (p) => H.group(p, ['f9', 'f10'], '  \u0001x\ty  '), P);
  rec('group', [['f9', 'f10'], ''], (p) => H.group(p, ['f9', 'f10'], ''), P);
  rec('group', [['f9', 'f10'], 'x'.repeat(80)], (p) => H.group(p, ['f9', 'f10'], 'x'.repeat(80)), P);
  rec('group', [['f9', 'f10'], null], (p) => H.group(p, ['f9', 'f10'], null), P);
  for (const d of ['d1', 'd2', 'd3', 'd9']) {
    rec('rename', [d, 'New name'], (p) => H.rename(p, d, 'New name'), P);
    rec('rename', [d, ' '], (p) => H.rename(p, d, ' '), P);
    rec('setOpen', [d, true], (p) => H.setOpen(p, d, true), P);
    rec('setOpen', [d, false], (p) => H.setOpen(p, d, false), P);
    rec('ungroup', [d], (p) => H.ungroup(p, d), P);
    for (const s of ids) if (['f1', 'f2', 'f4', 'f5', 'f9', 'f12'].includes(s) || cn === 'flat') rec('takeIn', [d, s], (p) => H.takeIn(p, d, s), P);
  }
  for (const s of ids) rec('takeOut', [s], (p) => H.takeOut(p, s), P);
  rec('takeOut', ['nope'], (p) => H.takeOut(p, 'nope'), P);
  rec('tidy', [], (p) => H.tidy(p), P);
}
// a component folder's steps carry its name
{ const P = mk(F(['d1', 'Comp', 'f3', 'f6', true, { ids: ['f3', 'f4', 'f5', 'f6'] }])); P.features[2].name = 'Comp.sketch'; P.features[3].name = 'Comp.cut'; P.features[4].name = 'Other.x'; P.features[5].name = 'Comp.' + 'y'.repeat(70);
  rec('rename', ['d1', 'Brand new'], (p) => H.rename(p, 'd1', 'Brand new'), P); rec('rename', ['d1', 'Z'.repeat(70)], (p) => H.rename(p, 'd1', 'Z'.repeat(70)), P); }
// afterChange
const del = (p, id) => { p.features = p.features.filter((f) => f.id !== id); };
const mv = (p, id, to) => { const i = p.features.findIndex((f) => f.id === id); const [f] = p.features.splice(i, 1); p.features.splice(to, 0, f); };
const edits0 = { del_f3: (p) => del(p, 'f3'), del_f2: (p) => del(p, 'f2'), del_f4: (p) => del(p, 'f4'), del_f5_f6: (p) => { del(p, 'f5'); del(p, 'f6'); }, del_f1: (p) => del(p, 'f1'), del_f12: (p) => del(p, 'f12'), del_all_2_4: (p) => { for (const i of ['f2', 'f3', 'f4']) del(p, i); }, move_f3_end: (p) => mv(p, 'f3', 11), move_f3_f9: (p) => mv(p, 'f3', 8), move_f10_2: (p) => mv(p, 'f10', 2), move_f1_3: (p) => mv(p, 'f1', 3), move_f6_1: (p) => mv(p, 'f6', 1) };
for (const [cn, cfg] of Object.entries(configs)) {
  if (!cfg || !cfg.length) continue;
  const before = ids;
  for (const [en, e] of Object.entries(edits0)) {
    for (const mvd of ['none', 'f3', 'set', 'set2']) {
      const P = mk(cfg);
      const moved = mvd === 'none' ? null : mvd === 'set' ? new Set(['f3', 'f4']) : mvd === 'set2' ? new Set(['f2', 'f3', 'f4']) : mvd;
      const q = clone(P); e(q);
      cases.push({ op: 'afterChange', args: J([cn, en, mvd]), part: nameOf(P), edit: en,
        out: (() => { const r = clone(P); r.features = clone(q.features); const o = run(() => H.afterChange(r, before, moved)); o.after = J({ folders: r.folders }); if (JSON.stringify(r.folders) === JSON.stringify(P.folders)) o.after = null; return o; })() });
    }
  }
}
const editTable = {}; for (const [en, e] of Object.entries(edits0)) { const q = mk(undefined); e(q); editTable[en] = q.features.map((f) => f.id); }
// afterChange with a restored (unknown) step and a part with no folders
{ const P = mk(configs.flat); const before = ids.filter((i) => i !== 'f3'); const r = clone(P); const o = run(() => H.afterChange(r, before, 'f3')); o.after = J({ folders: r.folders }); if (JSON.stringify(r.folders) === JSON.stringify(P.folders)) o.after = null;
  cases.push({ op: 'afterChange', args: ['restore'], part: nameOf(P), edit: 'restore', out: o }); }
{ const P = mk(undefined); const r = clone(P); const o = run(() => H.afterChange(r, ids, null)); o.after = J({ folders: r.folders }); if (JSON.stringify(r.folders) === JSON.stringify(P.folders)) o.after = null; cases.push({ op: 'afterChange', args: ['nofolders'], part: nameOf(P), edit: 'none', out: o }); }
// place
for (const [cn, cfg] of Object.entries(configs)) {
  if (!cfg) continue;
  const P = mk(cfg);
  for (const idsx of [['f3'], ['f3', 'f4'], ['f5', 'f6'], ['f9', 'f10'], ['f1'], ['f7', 'f8', 'f9']]) {
    for (const fo of [null, 'd1', 'd2', 'd3']) for (const keep of [false, true]) rec('place', [idsx, fo, keep], (p) => H.place(p, idsx, fo, keep), P);
  }
}
// replaceSteps
for (const cn of ['flat', 'nested', 'comp']) {
  const orig = mk(configs[cn]);
  const P = mk(configs[cn]); P.features.splice(2, 2, { id: 'n1', type: 'extrude', name: 'new 1' }, { id: 'n2', type: 'extrude', name: 'new 2' }, { id: 'n3', type: 'extrude', name: 'new 3' });
  for (const [fid, was, nw] of [['d1', ['f3', 'f4'], ['n1', 'n2', 'n3']], ['d9', ['f3', 'f4'], ['n1', 'n2']], ['d2', ['f3'], ['n1']], ['d1', ['f2'], ['n1']]]) {
    const r = clone(P); const o = run(() => H.replaceSteps(r, orig, fid, was, nw)); o.after = J({ folders: r.folders }); if (JSON.stringify(r.folders) === JSON.stringify(P.folders)) o.after = null;
    cases.push({ op: 'replaceSteps', args: [cn, fid, was, nw], part: nameOf(P), orig: nameOf(orig), out: o });
  }
}
// read
const readUse = (u) => (u && Array.isArray(u.ids) ? { ids: u.ids.slice(0, 5) } : undefined);
const P0 = mk(undefined);
const raws = [undefined, null, 5, 'x', {}, [], [{ id: 'a', name: 'N', first: 'f1', last: 'f3' }], [{ id: 'a', name: 'N', first: 'f1', last: 'f3', open: false }, { id: 'a', name: 'Dup', first: 'f5', last: 'f6' }, { id: 'b', first: 'f5', last: 'f6' }],
  [{ id: 'bad id!', first: 'f1', last: 'f2' }, { id: 5, first: 'f1', last: 'f2' }, null, 7, 'str', [], { first: 'f1', last: 'f2', name: 'noid' }, { id: 'x'.repeat(21), first: 'f1', last: 'f2' }, { id: 'ok_1-2', first: 'f1', last: 'f2', name: '  Pad  ' }],
  [{ id: 'a', first: 'f1', last: 'f8' }, { id: 'b', first: 'f2', last: 'f5' }, { id: 'c', first: 'f3', last: 'f4' }, { id: 'd', first: 'f3', last: 'f4' }, { id: 'e', first: 'f5', last: 'f9' }, { id: 'f', first: 'f4', last: 'f6' }],
  [{ id: 'c', first: 'f3', last: 'f6', use: { ids: ['f3', 'f4'] } }, { id: 'p', first: 'f2', last: 'f8' }, { id: 'q', first: 'f4', last: 'f5' }, { id: 'r', first: 'f4', last: 'f5', use: { ids: [1, 2, 3, 4, 5, 6, 7] } }],
  [{ id: 'p', first: 'f2', last: 'f8', use: { ids: ['f2'] } }, { id: 'q', first: 'f3', last: 'f4' }, { id: 'r', first: 'f9', last: 'f9', use: { ids: [] } }, { id: 's', first: 'f9', last: 'f9', use: 5 }],
  Array.from({ length: 9 }, (_, i) => ({ id: 'n' + i, first: 'f' + (i + 1), last: 'f' + (12 - i) })),
  Array.from({ length: 600 }, (_, i) => ({ id: 'k' + i, first: 'f1', last: 'f' + (1 + (i % 12)) })).map((x, i) => (i > 0 ? { ...x, first: 'f' + (1 + (i % 12)), last: 'f' + (1 + (i % 12)) } : x)),
  [{ id: 'a', first: 'f1', last: 'f2', name: 'x'.repeat(100) }, { id: 'b', first: 'f3', last: 'f3', name: '\u0001\u0002' }, { id: 'c', first: 'nope', last: 'f3', name: 'Q' }, { id: 'd', first: 'f5', last: 'f4' }, { id: 'e', first: 12, last: 'f4', name: '' }],
  [{ first: 'f1', last: 'f2' }, { id: 'a', last: 'f2' }]];
for (const raw of raws) { cases.push({ op: 'read', args: J([raw]), part: nameOf(P0), out: run(() => H.read(raw, P0, readUse)) }); }
cases.push({ op: 'read', args: J([[{ id: 'a', first: 'f1', last: 'f2', use: { ids: ['f1'] } }]]), noUse: true, part: nameOf(P0), out: run(() => H.read([{ id: 'a', first: 'f1', last: 'f2', use: { ids: ['f1'] } }], P0)) });
// rows
for (const [cn, cfg] of Object.entries(configs)) {
  const P = mk(cfg);
  for (const fr of ['none', 'f5', 'f3', 'all']) {
    const force = fr === 'none' ? () => false : fr === 'all' ? () => true : (id) => id === fr;
    rec('rows', [fr], () => H.rows(P, force), P);
  }
}
// passes
const ctxT = {
  results: { f1: { status: 'ok' }, f2: { status: 'error' }, f3: { status: 'skipped' }, f4: { status: 'ok', warning: 'w' }, f5: { status: 'ok', addonState: 'x' }, f6: { status: 'ok' }, f7: null },
  uses: { f1: ['W', 'H'], f2: ['W'], f6: [] }, names: { f1: ['Width', 'dim_a'], f2: ['Tube'], f3: ['é-slot'] },
  inBody: { b1: ['f1', 'f2', 'f6'], b2: ['f3'] }, deeds: { f1: { made: 1 }, f2: { changed: 2, moved: 0 }, f3: { moved: 1 }, f6: { removed: 1 }, f4: {} },
};
const mkCtx = (t, withOpt = true) => ({ result: (id) => t.results[id], usesOf: (id) => t.uses[id], ...(withOpt ? { names: (id) => t.names[id], inBody: (id, b) => (t.inBody[b] || []).includes(id), deedOf: (id) => t.deeds[id] } : {}) });
const qs = [{}, { text: '  ' }, { text: 'step 1' }, { text: 'STEP' }, { text: 'width' }, { text: 'wid* ste' }, { text: 'slot' }, { text: 'e-slot' }, { text: 'tube' }, { text: 'zzz' }, { text: 'step ?' }, { text: 'step *' }, { text: 'step 1?' }, { text: '*1*' }, { text: 'step\\ 1' },
  { filters: ['issues'] }, { filters: ['suppressed'] }, { filters: ['sketch'] }, { filters: ['param'] }, { filters: ['param'], param: 'W' }, { filters: ['param'], param: 'H' }, { filters: ['body'], body: 'b1' }, { filters: ['body'], body: 'b2' }, { filters: ['body'], body: 'b1', deed: 'moves' }, { filters: ['body'], body: 'b1', deed: 'other' }, { filters: ['body'], body: 'b2', deed: 'moves' },
  { filters: ['issues', 'sketch'] }, { text: 'step', filters: ['sketch', 'suppressed'] }, { filters: ['bogus'] }, { deed: 'moves' }];
for (const [qi, q] of qs.entries()) for (const [fi, f] of feats.entries()) for (const withOpt of [true, false]) {
  if (!withOpt && fi > 2) continue;
  if (fi > 6 && qi % 3) continue;
  const qq = { text: q.text, filters: new Set(q.filters || []), param: q.param ?? '', body: q.body, deed: q.deed };
  if (q.text === undefined) delete qq.text;
  cases.push({ op: 'passes', args: J([f, q, withOpt]), out: run(() => H.passes(f, qq, mkCtx(ctxT, withOpt))) });
}
for (const q of qs) { const qq = { text: q.text, filters: new Set(q.filters || []) }; if (q.text === undefined) delete qq.text; cases.push({ op: 'active', args: J([q]), out: run(() => H.active(qq)) }); }
// tree-match
const fieldSets = [['Step 1'], ['Écrou M6', 'nut'], ['Width', 'dim_a'], ['a*b'], ['a?b'], [], [undefined, null, ''], ['x\\y'], ['\u{1F600}smile'], ['AAA'], ['abcabc'], ['Ünïcödé']];
const texts = ['', ' ', 'step', 'ecrou', 'Écrou', 'm6 nut', 'm? *ut', 'e*', '*u', 'a\\*b', 'a\\?b', 'a*b', 'a?b', 'a??b', '\\\\', 'x\\\\y', '*', '?', '**', '*?*', 'a*c*', '*b*c', 'abc*abc', '*abc', 'a*a*a', '\u{1F600}*', '?smile', '??smile', 'unicode', 'UNICODE', 'wid*', 'ste* 1', 'nope nut', 'a\\', '\\*', '  step   1 '];
for (const t of texts) { const m = TM.compile(t); for (const fs of fieldSets) cases.push({ op: 'match', args: J([t, fs]), out: run(() => (m ? m(fs) : null)) }); }
for (const s of ['É', 'Écrou', 'ÅNGSTRÖM', 'a\u0301', 'Ǆ', 'İ', null, 12]) cases.push({ op: 'fold', args: J([s]), out: run(() => TM.fold(s)) });
// bodies
const results = {
  f1: { status: 'ok' }, f2: { status: 'ok', made: [{ id: 'b1', from: [] }] }, f3: { status: 'ok' }, f4: { status: 'ok', made: [{ id: 'b1', from: ['b1'] }], madeGone: [] },
  f5: { status: 'ok', made: [{ id: 'b2', from: [] }] }, f6: { status: 'ok', made: [{ id: 'b3', from: ['b1', 'b2'] }], madeGone: ['b1', 'b2'] }, f7: { status: 'error' }, f8: { status: 'ok', made: [{ id: 'b3', from: ['b3'] }] },
  f9: { status: 'ok' }, f10: { status: 'ok', made: [{ id: 'b4', from: [] }, { id: 'b5', from: [] }] }, f11: { status: 'ok', made: [{ id: 'b4', from: ['b4'] }, { id: 'b6', from: ['b4'] }], madeGone: ['b5'], gone: undefined }, f12: { status: 'ok', made: [], gone: ['b6'] },
};
const results2 = { ...results, f3: { status: 'ok', made: [{ id: 'b1', from: ['b1'] }] }, f7: { status: 'ok', made: [{ id: 'b3', from: ['b3'] }] }, f9: { status: 'ok', made: [], madeGone: ['b4'] }, f10: { status: 'skipped', made: [{ id: 'b4', from: [] }] } };
const mkRes = (r) => new Map(Object.entries(r).map(([k, v]) => { const x = { status: v.status }; if (v.made) { x.made = v.made.map((m) => ({ id: m.id, from: [...m.from] })); if (v.madeGone) x.made.gone = [...v.madeGone]; } if (v.gone) x.gone = [...v.gone]; return [k, x]; }));
const depsT = { f2: ['f1'], f3: ['f2'], f4: ['f3', 'f1'], f5: ['f1'], f6: ['f2', 'f5'], f7: ['f9'], f8: ['f7', 'f9'], f9: [], f10: ['f9'], f11: ['f10', 'f1'], f12: ['f11'], f1: [] };
const PB = mk(undefined);
PB.features[3].type = 'thread'; PB.features[3].id = 'f4'; PB.features[9].type = 'thread';
for (const [rn, r] of [['r1', results], ['r2', results2], ['empty', {}]]) {
  cases.push({ op: 'knowsBodies', args: [rn], results: rn, out: run(() => H.knowsBodies(mkRes(r))) });
  for (const b of [['b1'], ['b2'], ['b3'], ['b4'], ['b5'], ['b6'], ['b1', 'b2'], ['zz'], ['b3', 'b4', 'b6']]) {
    cases.push({ op: 'bodySteps', args: [rn, b], part: nameOf(PB), results: rn, out: run(() => [...H.bodySteps(PB, mkRes(r), b.length === 1 && rn !== 'r2' ? b[0] : b, (f) => depsT[f.id] || []) ].sort()) });
    cases.push({ op: 'stepDeeds', args: [rn, b], part: nameOf(PB), results: rn, out: run(() => Object.fromEntries([...H.stepDeeds(PB, mkRes(r), b.length === 1 ? b[0] : b)])) });
  }
  const mem = new Map();
  for (const round of [1, 2]) {
    const res = round === 1 ? r : results2;
    const o = run(() => { const L = H.bodyLists(PB, mkRes(res), ['b1', 'b2', 'b3', 'b4', 'b5', 'b6'], (f) => depsT[f.id] || [], mem); return { of: Object.fromEntries(['b1', 'b2', 'b3', 'b4', 'b5', 'b6', 'zz'].map((b) => [b, L.of(b)])), rest: L.rest() }; });
    cases.push({ op: 'bodyLists', args: [rn, round], part: nameOf(PB), results: round === 1 ? rn : 'r2', memory_in: round === 1 ? 'fresh' : 'kept', out: o });
  }
  cases.push({ op: 'bodyLists_nores', args: [], part: nameOf(PB), out: run(() => { const L = H.bodyLists(PB, null, ['b1'], (f) => depsT[f.id] || []); return { of: L.of('b1'), rest: L.rest() }; }) });
}
cases.push({ op: 'knowsBodies_null', args: [], out: run(() => H.knowsBodies(null)) });
cases.push({ op: 'consts', args: [], out: run(() => ({ NAME_MAX: H.NAME_MAX, MAX_DEPTH: H.MAX_DEPTH, FILTERS: H.FILTERS, MOVE_TYPES: H.MOVE_TYPES, DEEDS: H.DEEDS })) });
editTable.restore = ids; editTable.none = ids;
process.stdout.write(JSON.stringify({ edits: editTable, parts, ctx: ctxT, results: { r1: results, r2: results2 }, deps: depsT, cases }));
