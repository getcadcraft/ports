// Node oracle for weldment.js (0.17.0): readMember, corner names, the uses checks, memberDeps, plateHoles, sectionArcs, profileLoops
// and memberFrame (the last two are not exported: their source is cut out of the file and run).
//   node tests/weldment_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/weldment_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const W = await import(url('weldment.js'));
const V = await import(url('vec.js'));
const SEC = await import(url('shapes/sections.js'));
const OWN = await import(url('own-section.js'));
const src = readFileSync(path.join(appDir, 'weldment.js'), 'utf8');
const cut = (name) => { const m = src.match(new RegExp('^function ' + name + '\\([^]*?^}', 'm')); return m[0]; };
const profileLoops = new Function('SLOT_FAMILY', 'OWN_FAMILY', 'slotOutline', 'outline', cut('profileLoops') + '; return profileLoops;')('SLOT', 'OWN', () => { throw new Error('slot'); }, (p) => p.loops);
const memberFrame = new Function('V', cut('memberFrame') + '; return memberFrame;')(V);

const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const run = (fn) => { try { const v = fn(); return { ok: J(v === undefined ? null : v) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [];
const K = (op, args, fn) => cases.push({ op, args: J(args), out: run(fn) });
const clone = (x) => JSON.parse(JSON.stringify(x));

// ---- readMember
const ids = ['s1', 's2', 'f1'], types = { s1: 'sketch', s2: 'sketch', f1: 'extrude' };
const segs = [{ sketch: 's1', line: 'l1' }, { sketch: 's2', line: 'l2' }];
const ownP = { name: 'My tube', loops: [[[-5, -5], [5, -5], [5, 5], [-5, 5]], [[-3, -3], [-3, 3], [3, 3], [3, -3]]] };
const base = () => ({ type: 'member', segs: clone(segs), section: 'HSS2X2X1/4' });
const variants = [
  ['minimal', base()],
  ['not a member', { ...base(), type: 'extrude' }],
  ['full', { ...base(), rotate: 30, anchor: 'tl', corner: 'cope', caps: { t: 3, extra: 1 }, gussets: { size: 40, t: 4 }, solid: true, gap: 1.5, clear: 0.5,
    plates: { t: 6, over: 10, where: 'tees', ends: [{ seg: 0, end: 1 }, { seg: 1, end: 0 }], holes: { rows: 2, cols: 3, d: 8, edge: 12 } },
    corners: { 's1:l1|s2:l2': { type: 'butt', through: 's1:l1', gap: 2, clear: 1, junk: 5 }, 's1:l9|s2:l9': {} },
    jointPlates: { t: 5, reach: 80, side: 'plus', all: false, over: { k1: { on: true, t: 4, reach: 50, margin: 2 }, k2: { on: false } } },
    conn: { all: 'bracket', show: true, over: { a: 'hidden' } }, runs: { n1: 1, n2: 0 },
    panels: [{ members: [{ sketch: 's1', line: 'a' }, { sketch: 's1', line: 'b' }, { sketch: 's2', line: 'c' }, { sketch: 's2', line: 'd' }], t: 3 }],
    segs: [{ sketch: 's1', line: 'l1', f0: { kind: 'face', feature: 'f1', face: 'f1.end', entity: 'e' }, f1: { kind: 'fixed', o: [0, 1, 2], n: [0, 0, 1] } }, { sketch: 's2', line: 'l2' }] }],
  ['plate over box', { ...base(), plates: { t: 2, over: { w: 20, h: 30 } } }],
  ['conn none', { ...base(), conn: { all: 'none' }, runs: {}, panels: [], corners: {}, gap: 0, clear: 0 }],
  ['own', { ...base(), section: 'My tube', own: ownP }],
  ['own wrong name', { ...base(), section: 'Other', own: ownP }],
  ['own bad', { ...base(), section: 'x', own: { name: 'x', loops: [[[0, 0]]] } }],
  ['own named like a library section', { ...base(), own: { ...ownP, name: 'HSS2X2X1/4' } }],
  ['no segs', { ...base(), segs: 'x' }],
  ['too long a line', { ...base(), segs: [{ sketch: 's1', line: 'x'.repeat(41) }] }],
  ['sketch not a sketch', { ...base(), segs: [{ sketch: 'f1', line: 'a' }] }],
  ['sketch unknown', { ...base(), segs: [{ sketch: 'zz', line: 'a' }] }],
  ['seg null', { ...base(), segs: [null] }],
  ['unknown section', { ...base(), section: 'NOPE' }],
  ['section number', { ...base(), section: 5 }],
  ['bad face ref', { ...base(), segs: [{ sketch: 's1', line: 'a', f0: { kind: 'face', feature: 'zz', face: 'x' } }] }],
  ['bad fixed ref', { ...base(), segs: [{ sketch: 's1', line: 'a', f1: { kind: 'fixed', o: [0, 0], n: [0, 0, 1] } }] }],
  ['ref a number', { ...base(), segs: [{ sketch: 's1', line: 'a', f1: 5 }] }],
  ['bad conn', { ...base(), conn: { all: 'weird' } }],
  ['conn array', { ...base(), conn: [] }],
  ['bad conn over', { ...base(), conn: { over: { a: 'x' } } }],
  ['bad runs', { ...base(), runs: { a: 5 } }],
  ['runs fraction', { ...base(), runs: { a: 0.5 } }],
  ['bad panels', { ...base(), panels: [{ members: [], t: 1 }] }],
  ['bad panel t', { ...base(), panels: [{ members: [{ sketch: 's1', line: 'a' }, { sketch: 's1', line: 'a' }, { sketch: 's1', line: 'a' }, { sketch: 's1', line: 'a' }], t: 0 }] }],
  ['rotate range', { ...base(), rotate: 400 }],
  ['rotate string', { ...base(), rotate: '5' }],
  ['bad anchor', { ...base(), anchor: 'zz' }],
  ['bad corner', { ...base(), corner: 'x' }],
  ['bad corner key', { ...base(), corners: { 'a|b': {} } }],
  ['corner through not in key', { ...base(), corners: { 'a:b|c:d': { through: 'x:y' } } }],
  ['corner type', { ...base(), corners: { 'a:b|c:d': { type: 'nope' } } }],
  ['corner gap', { ...base(), corners: { 'a:b|c:d': { gap: 2e5 } } }],
  ['corners array', { ...base(), corners: [] }],
  ['gap range', { ...base(), gap: -1 }],
  ['clear range', { ...base(), clear: 5000 }],
  ['caps t', { ...base(), caps: { t: 0 } }],
  ['gussets', { ...base(), gussets: { size: 0, t: 1 } }],
  ['plates bad where', { ...base(), plates: { t: 2, over: 1, where: 'x' } }],
  ['plates bad ends', { ...base(), plates: { t: 2, over: 1, ends: [{ seg: 5, end: 0 }] } }],
  ['plates bad holes', { ...base(), plates: { t: 2, over: 1, holes: { rows: 0, cols: 1, d: 1, edge: 1 } } }],
  ['plates empty ends', { ...base(), plates: { t: 2, over: 0, ends: [] } }],
  ['joint plates', { ...base(), jointPlates: { t: 3, reach: 10 } }],
  ['joint bad side', { ...base(), jointPlates: { t: 3, reach: 10, side: 'x' } }],
  ['joint bad over', { ...base(), jointPlates: { t: 3, reach: 10, over: { a: { on: 'yes' } } } }],
  ['joint over array', { ...base(), jointPlates: { t: 3, reach: 10, over: [{ on: true }] } }],
];
for (const [name, f] of variants) {
  const sec = (typeof f.section === 'string') ? (W.memberSection(f.section)?.name ?? null) : null;
  const own = f.own == null ? null : OWN.cleanOwn(f.own);
  const g0 = { name: 'Frame', type: 'member', id: 'm1', section: 'old', plates: { old: 1 }, solid: true, corners: { x: 1 }, conn: 5, runs: 1, panels: 1, own: 1, gap: 9, clear: 9, jointPlates: 1 };
  K('readMember', { name, f, ids, types, sec, own, g0 }, () => {
    const g = clone(g0);
    const r = W.readMember(f, g, { ids: new Set(ids), types: new Map(Object.entries(types)) });
    return { r, g, keys: Object.keys(g) };
  });
}
// ---- small functions
const A = [{ sketch: 's1', line: 'a' }, { sketch: 's2', line: 'b' }, { sketch: 's1', line: 'c' }, { line: 'z' }, { sketch: 5, line: null }];
for (const a of A) for (const b of A) K('cornerKey', { a, b }, () => W.cornerKey(a, b));
for (const a of A) K('segName', { a }, () => W.segName(a));
for (const k of ['a:b|c:d', 'a:b', 'a:b|c', '|:|', 'x'.repeat(40) + ':y|z:w', 'x'.repeat(41) + ':y|z:w', 'a:b|c:d|e:f', 'a::b|c:d', '\u{1F600}:b|c:d']) K('cornerKeyOk', { k }, () => /^[^|:]{1,40}:[^|:]{1,40}\|[^|:]{1,40}:[^|:]{1,40}$/.test(k));
const parts = [{ features: [] }, { features: [{ type: 'extrude' }] }, { features: [{ type: 'member' }] }, { features: [{ type: 'member', plates: { t: 1 } }] }, { features: [{ type: 'member', corners: { a: 1 } }] }, { features: [{ type: 'member', gap: 0.5 }] },
  { features: [{ type: 'member', clear: 1 }] }, { features: [{ type: 'member', corners: {}, gap: 0, clear: 0 }] }, { features: [{ type: 'member', jointPlates: { t: 1 } }] }, { features: [{ type: 'x' }, { type: 'member', jointPlates: null }] }, { features: [{ type: 'member', corners: [], gap: '3' }] }];
for (const part of parts) for (const fn of ['usesMember', 'usesMemberPlates', 'usesMemberCorners', 'usesMemberJointPlates']) K(fn, { part }, () => W[fn](part));
for (const f of [{ type: 'member', segs: [{ sketch: 'a' }, { sketch: 'b' }, { sketch: 'a' }, {}, {}, { sketch: null }, { sketch: null }] }, { type: 'extrude', segs: [] }, { type: 'member', segs: 'x' }, { type: 'member' }]) K('memberDeps', { f }, () => W.memberDeps(f));
for (const h of [{ rows: 2, cols: 3, d: 8 }, { rows: 1, cols: 1, d: 6.5 }, { rows: 20, cols: 20, d: 0.1 }, { rows: 2, cols: 2, d: 1e21 }]) K('plateHoles', { h }, () => W.plateHoles(h));
// ---- sections
const names = ['HSS2X2X1/4', 'HSS4X2X1/4', 'W8X31', 'C6X8.2', 'L3X3X1/4', 'PIPE2STD', 'IPE200', 'HEA200', 'UPN100', 'HSS5.000X0.250'];
const sections = [];
for (const n of names) { const p = SEC.findSection(n); if (p) sections.push({ name: n, loops: SEC.outline(p, 4) }); }
for (const s of sections) {
  K('sectionArcs', { name: s.name, loops: s.loops }, () => W.sectionArcs(s.loops));
  for (const anchor of ['c', 'tl', 'tc', 'tr', 'ml', 'mr', 'bl', 'bc', 'br', 'zz', '']) K('profileLoops', { name: s.name, anchor, loops: anchor === 'c' || anchor === 'br' ? s.loops : null, ref: anchor === 'c' || anchor === 'br' ? null : s.name }, () => profileLoops({ family: 'X', loops: s.loops }, anchor));
}
const sq = [[[0, 0], [10, 0], [10, 10], [0, 10]]], tiny = [[[0, 0], [1, 0], [1, 1]]];
for (const [name, loops] of [['square', sq], ['tiny', tiny], ['two circles', [Array.from({ length: 24 }, (_, i) => [5 * Math.cos(i * Math.PI / 12), 5 * Math.sin(i * Math.PI / 12)]), Array.from({ length: 20 }, (_, i) => [3 * Math.cos(i * Math.PI / 10), 3 * Math.sin(i * Math.PI / 10)])]], ['collinear', [[[0, 0], [1, 0], [2, 0], [3, 0], [4, 0]]]], ['empty', []], ['rounded rect', [(() => { const p = []; for (const [cx, cy, a0] of [[8, 4, 0], [-8, 4, 90], [-8, -4, 180], [8, -4, 270]]) for (let i = 0; i <= 4; i++) { const a = (a0 + 22.5 * i) * Math.PI / 180; p.push([cx + 2 * Math.cos(a), cy + 2 * Math.sin(a)]); } return p; })()]]]) {
  K('sectionArcs', { name, loops }, () => W.sectionArcs(loops));
  if (loops.length) K('profileLoops', { name, anchor: 'c', loops, ref: null }, () => profileLoops({ family: 'X', loops }, 'c'));
}
// ---- member frame
for (const d of [[1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0.6, 0.8, 0], [0, 0.9995, 0.03], [0, 0.9985, 0.054], [1, 1, 1].map((x) => x / Math.sqrt(3))]) for (const rotate of [0, 30, -90, 400, 180]) K('memberFrame', { d, rotate }, () => memberFrame(d, rotate));
process.stdout.write(JSON.stringify({ cases }));
