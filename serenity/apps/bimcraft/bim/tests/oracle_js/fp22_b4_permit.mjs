// Node oracle for permit-checklist.js (BimCraft 0.17.0): the pure part (packs, facts, resolving, the outputs). Writes data/fp22_b4_permit_oracle.json:
//   node tests/oracle_js/fp22_b4_permit.mjs tests/data <bimcraft-0.17.0 release folder>
import fs from 'node:fs'; import path from 'node:path';
import { imp, run, save, APP } from '../fp22_b2_lib.mjs';
const C = await imp('permit-checklist.js');
const T = (k, p) => (p === undefined ? k : k + '|' + JSON.stringify(p));
const src = (n) => ({ title: 'Source ' + n, url: 'https://example.org/p' + n, fetched: '2025-03-0' + n, licence: 'Open, v' + n, via: 'v' });
const good = { format: C.FORMAT, version: 1, id: 'za-cape-town', name: 'Cape Town', authority: 'City', submission: 'Hand in at the counter', jurisdiction: { country: 'ZA', region: 'WC', name: 'Cape Town' }, review: 'unchecked', note: 'n', sources: [src(1), src(2)],
  items: [
    { id: 'floor-plans', title: 'Floor plans', detail: 'All levels', clause: 'A.1', when: 'always', source: 0, satisfy: [{ view: ['plan', 'rcp'] }] },
    { id: 'site-plan', title: 'Site plan', clause: 'A.2', source: 1, site: true, satisfy: [{ words: ['Site Plan', 'sitе'] }, { view: ['plan'] }] },
    { id: 'door-schedule', title: 'Door schedule', source: 0, satisfy: [{ schedule: ['doors'] }, { words: ['doors'] }] },
    { id: 'title-deed', title: 'Title deed', supplied: true, source: 1 },
    { id: 'fire-plan', title: 'Fire plan', when: 'if-applicable', source: 0, satisfy: [{ view: ['section'] }, { schedule: ['rooms', 'walls'] }], scale: { text: '1:100', maxDenominator: 100, minDenominator: 'x' } },
    { id: 'elev', title: 'Elevations', source: 0, satisfy: [{ view: ['elevation'] }] },
  ] };
const clone = (o) => JSON.parse(JSON.stringify(o));
const mut = (f) => { const o = clone(good); f(o); return o; };
const packs = {
  good, goodJson: clone(good), notObj: 5, nul: null, arr: [], wrongFormat: { format: 'x' }, v2: mut((o) => { o.version = 2; }), vStr: mut((o) => { o.version = '1'; }), vNone: mut((o) => { delete o.version; }),
  badId: mut((o) => { o.id = 'Bad Id'; }), noName: mut((o) => { o.name = '  '; }), noCountry: mut((o) => { o.jurisdiction = { country: 'za' }; }), noJur: mut((o) => { delete o.jurisdiction; }), noAuth: mut((o) => { o.authority = ''; }),
  generic: mut((o) => { o.review = 'generic'; o.sources = []; o.authority = ''; delete o.jurisdiction; }), practitioner: mut((o) => { o.review = 'practitioner'; o.reviewedBy = 'A. Person'; }), practNoName: mut((o) => { o.review = 'practitioner'; }),
  reviewOdd: mut((o) => { o.review = 'whatever'; o.reviewedBy = 'x'; }),
  noSources: mut((o) => { o.sources = []; }), badSources: mut((o) => { o.sources = [{ title: '', url: 'http://x.org/', fetched: '2025-3-1', licence: '' }, { title: 'T'.repeat(60), url: 'https://nodot/', fetched: '2025-03-01', licence: 'x' }, null, 5, { title: 'ok', url: 'HTTPS://EXAMPLE.ORG', fetched: '2025-03-01', licence: 'l' }, { title: 'ok2', url: 'https://a.b.c.de/path?q=1', fetched: '2025-03-01', licence: 'l' }, { title: 'k', url: 'https://k.org', fetched: '2025-03-01', licence: 'l' }]; }),
  manySources: mut((o) => { o.sources = Array.from({ length: 15 }, (_, i) => src(1)); }), noItems: mut((o) => { o.items = []; }), itemsNotArray: mut((o) => { o.items = 'x'; }),
  noItemsSub: mut((o) => { o.items = []; o.fromPack = true; o.subFormat = { a: 1 }; o.process = { b: 2 }; }), fromPackNoSub: mut((o) => { o.items = []; o.fromPack = true; }), fromPackSubItems: mut((o) => { o.fromPack = true; o.subFormat = [1]; o.process = 'x'; }),
  badItems: mut((o) => { o.items = [{ id: 'Bad' }, { id: 'a', title: '' , satisfy: [{ view: ['plan'] }] }, { id: 'a', title: 'dup' }, null, 5, { id: 'b', title: 'B', source: 9, satisfy: [{ view: ['plan', 'nope'] }] }, { id: 'c', title: 'C', satisfy: [{ schedule: ['doors', 'x'] }, { foo: 1 }, null, { words: [] }, { words: ['', ' '] }, { view: [] }] }, { id: 'd', title: 'D', supplied: true, satisfy: [{ view: ['plan'] }] }, { id: 'e', title: 'E' }, { id: 'f', title: 'F', source: 1.5, supplied: true }, { id: 'g', title: 'G', source: -1, supplied: true }, { id: 'h', title: 'H', source: '0', supplied: true }]; }),
  manyItems: mut((o) => { o.items = Array.from({ length: 250 }, (_, i) => ({ id: 'i' + i, title: 'T' + i, supplied: true })); }),
  words: mut((o) => { o.items = [{ id: 'w', title: 'W', satisfy: [{ words: ['  A.B* ', 'x'.repeat(60), 'ÉTÉ', 'p|q', 'a'.repeat(5), 'z', 'y', 'v', 'u', 'r', 's', 't', 'extra', 'x2'] }] }]; }),
  strange: mut((o) => { o.name = ' A\u0000\u202eB\n  C '; o.items[0].title = 'T\t\u2066x\u2069'; o.items[0].scale = { text: 5, maxDenominator: Infinity, minDenominator: 50 }; o.items[1].scale = 5; o.items[2].when = 'maybe'; o.items[3].site = 'yes'; o.items[3].supplied = 'yes'; o.items[3].satisfy = [{ view: ['plan'] }]; o.items[4].source = 'x'; }),
  scaleArr: mut((o) => { o.items[0].scale = [1, 2]; }), countryArr: mut((o) => { o.jurisdiction = { country: ['AB'] }; }), jurArr: mut((o) => { o.jurisdiction = ['x']; }),
};
for (const n of Object.keys(packs)) run('cleanChecklist', [n], (k) => C.cleanChecklist(packs[k]));
for (const n of ['good', 'practitioner', 'generic', 'reviewOdd']) { const r = C.cleanChecklist(packs[n]); if (r.pack) run('isUnverified', [n], () => C.isUnverified(r.pack)); }
run('isUnverified', ['none'], () => C.isUnverified(undefined));
// facts
const sheetsIn = [
  { id: 'sheet-1', number: 'A-101', title: 'Ground floor plan', paper: 'A1', fields: { a: 1 }, views: [{ kind: 'plan', ref: 'p1', ratio: 100 }, { kind: 'schedule', ref: 'doors', ratio: 0 }] },
  { id: 'sheet-2', number: '', title: 'Site Plan', paper: 'A1', views: [{ kind: 'callout', ref: 'c', ratio: NaN }, { kind: 'plan', ratio: 'x' }] },
  { id: 'sheet-3', number: 'A-301', title: 'Sections and elevations', views: [{ kind: 'section', ref: 's' }, { kind: 'elevation', ref: 'e', ratio: 50 }, { kind: 'schedule', ref: 'rooms' }] },
  { id: 'sheet-4', title: 'Door and window schedules', fields: 5, views: [{ kind: 'schedule', ref: 'windows' }, { kind: 'schedule', ref: 'doors' }] },
  { id: 'sheet-5', number: ' ', title: ' ', views: [] },
  { id: 'sheet-6', title: 'Fire safety (Étés) plan', paper: 'x'.repeat(60) }, { id: 'sheet-7', number: 'N'.repeat(40), title: 'Cover' },
];
const factsIn = {
  full: { sheets: sheetsIn, levels: [{ guid: 'g1', name: 'Ground' }, { guid: 'g2', name: 'First' }], counts: { doors: 12.7, windows: '4', rooms: -2.5, walls: 40 }, site: { outline: [[0, 0]], buildingLines: 2, servitudes: 1.9 } },
  empty: {}, undef: undefined, nosite: { sheets: sheetsIn, counts: { doors: 5, windows: 0 }, site: null }, counts0: { sheets: sheetsIn, counts: {}, site: { outline: true } }, big: { counts: { doors: 4294967297, windows: NaN, rooms: Infinity, walls: null } },
  sheetsOnly: { sheets: sheetsIn.slice(0, 3), counts: { doors: 3, rooms: 7 }, site: { outline: true, buildingLines: 1, servitudes: 0 } },
};
const fx = (n) => { const f = factsIn[n] || {}; const r = C.modelFacts(f); return { ...r, levelName: Object.fromEntries(r.levelName) }; };
for (const n of Object.keys(factsIn)) run('modelFacts', [n], fx);
// resolving
const states = { none: undefined, empty: {}, links: { links: { 'floor-plans': 'sheet-3', 'site-plan': 'sheet-9', 'door-schedule': 'sheet-4', nope: 'sheet-1', 'elev': 'x' } }, supplied: { supplied: { 'title-deed': true, 'floor-plans': true, nope: true, 'elev': 1 } }, na: { na: { 'fire-plan': true, 'floor-plans': true } },
  mix: { links: { 'floor-plans': 'sheet-2' }, supplied: { 'floor-plans': true, 'site-plan': true }, na: { 'fire-plan': true, 'site-plan': true } }, junk: { links: 5, supplied: 'x', na: [true] }, nul: null, arrs: { links: ['sheet-1'], supplied: [true] }, long: { links: { 'floor-plans': 'sheet-1234567' } }, many: { links: { 'floor-plans': 'sheet-1' } } };
const goodPack = C.cleanChecklist(good).pack;
const resolved = (pn, fn, sn) => C.resolveChecklist(pn === 'good' ? goodPack : C.cleanChecklist(packs[pn]).pack, fx0(fn), states[sn]);
const fx0 = (n) => C.modelFacts(factsIn[n] || {});
const usable = ['good', 'generic', 'words', 'strange'].filter((n) => n === 'good' || C.cleanChecklist(packs[n]).pack);
for (const pn of usable) for (const fn of ['full', 'empty', 'nosite', 'sheetsOnly']) for (const sn of ['none', 'links', 'supplied', 'na', 'mix', 'junk']) run('resolveChecklist', [pn, fn, sn], resolved);
for (const [pn, fn, sn] of [['good', 'full', 'none']]) { const rows = resolved(pn, fn, sn); run('summary', [pn, fn, sn], (a, b, c) => C.summary(resolved(a, b, c))); }
for (const sn of ['none', 'links', 'mix']) run('summary', ['good', 'full', sn], (a, b, c) => C.summary(resolved(a, b, c)));
for (const sn of ['links', 'supplied', 'na']) for (const fn of ['full', 'empty']) run('cleanState', ['good', sn], (a, b) => C.cleanState(states[b], goodPack));
run('cleanState', ['nopack', 'links'], () => C.cleanState(states.links, undefined));
for (const [i, w] of ['plan', 'Site Plan', 'a.b', 'c++', 'été', 'x|y', '[z]', 'a b', ''].entries()) for (const title of ['Site Plan', 'my site plan here', 'siteplan', 'Plan A.B c', 'A.B', 'aXb', 'c++ code', 'ÉTÉ', 'Été', 'x|y', '[z]', 'a b', 'ab', '']) { /* wordRe is not exported: tested through sheetWhy */ }
// byText is not exported: its line is taken from the source text
const byText = new Function(fs.readFileSync(path.join(APP, 'permit-checklist.js'), 'utf8').split('\n').find((l) => l.startsWith('const byText')) + '; return byText;')();
// words and rows output
const texts = { en: T };
const rowsOf = (pn, fn, sn) => resolved(pn, fn, sn);
for (const pn of ['good', 'strange', 'generic']) for (const [fn, sn] of [['full', 'none'], ['empty', 'none'], ['sheetsOnly', 'mix'], ['nosite', 'supplied']]) {
  run('checklistMarkdown', [pn, fn, sn], (a, b, c) => C.checklistMarkdown(a === 'good' ? goodPack : C.cleanChecklist(packs[a]).pack, rowsOf(a, b, c), T));
  run('checklistCsv', [pn, fn, sn], (a, b, c) => C.checklistCsv(a === 'good' ? goodPack : C.cleanChecklist(packs[a]).pack, rowsOf(a, b, c), T));
}
for (const h of ['', 'gone', 'schedule:doors:12', 'schedule:x:1', 'schedule', 'site:2:1', 'site', 'other:1:2', 'schedule:rooms:abc', undefined, null, 'site:a:b', 'schedule:doors:']) run('hintText', [h === undefined ? null : h], (x) => C.hintText({ hint: x === null ? undefined : x }, T));
for (const r of [{ status: 'linked', by: [{ label: 'A-1 Plan' }, { label: 'B' }] }, { status: 'supplied' }, { status: 'na' }, { status: 'missing' }, { status: 'linked', by: [] }]) run('byText', [r], (x) => byText(x, T));
save('fp22_b4_permit_oracle.json', { packs: { good, ...Object.fromEntries(Object.entries(packs).filter(([k]) => k !== 'manyItems')), manyItems: null }, factsIn, states });

