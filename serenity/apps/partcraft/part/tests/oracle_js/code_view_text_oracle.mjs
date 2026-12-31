// Node oracle for code-view-text.js (0.17.0).
//   node tests/oracle_js/code_view_text_oracle.mjs <partcraft-0.17.0>/app > tests/data/code_view_text_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const CV = await import(pathToFileURL(path.join(appDir, 'code-view-text.js')).href);
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const clone = (x) => JSON.parse(JSON.stringify(x));
const run = (fn) => { try { return { ok: J(fn()) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [], extraParts = {};
const K = (op, args, fn, extra = {}) => cases.push({ op, args: J(args), out: run(fn), ...extra });
// statements are saved without the `keys` Map the JS keeps on each one
const stat = (r) => ({ list: r.list.map(({ keys, ...s }) => s), tail: r.tail, raw: r.raw });

const canon = [
  'pcscript 1', 'part "Bracket"', '  resolution 64', 'param width = 100', '  note Overall width', 'sketch Sketch1', '  on top', '  point p1 0, 0', '  point p2 100, 0',
  '  line l1 p1 p2', '  text t1 "FRONT" sans 10 5, 20', '  #@loops t1 1 2 3', '  distance l1 = width', 'extrude Extrude1', '  sketch Sketch1', '  depth = width / 5', '  reverse', 'extrude Extrude2', '  sketch Sketch1', '  depth 3', '',
].join('\n');
const user1 = [
  '# the bracket', 'pcscript 1', '', 'part "Bracket"   # name', '  resolution 64', '', '# width of it', 'param width = 100', '  note Overall width', '', '# the profile', 'sketch Sketch1', '  on top',
  '  # corner', '  point p1 0, 0', '  point p2 100, 0   # right end', '  line l1 p1 p2', '  text t1 "FRONT" sans 10 5, 20', '  distance l1 = width', '', '# boss', 'extrude Extrude1', '  sketch Sketch1', '  depth = width / 5', '  reverse', '# second', 'extrude Extrude2', '  sketch Sketch1', '  depth 3', '# the end', '',
].join('\n');
const texts = [canon, user1, '', '\n', '\ufeffpart "A"\r\n  x 1\r\n', 'a\rb\r\nc\nd', '# only a comment', 'part "A" # c\n  # note\n  x 1 # t\n\n\n', '  indented first\npart "B"', 'part "a # not" # yes\n  s "q\\" # still" # real', 'part "unclosed\n  x', 'part "a\\', 'x "a b" c "d', 'sketch S\n  point p1 1, 2\n  point p1 3, 4\n  line l1 p1 p1\n  coincident p1 O\n  coincident p1 O\nsketch S\n  point p1 5, 6', 'extrude "Quoted \\"Name\\""\n  depth 3', 'extrude "bad \\q"\n  depth 3', 'param w = 1\n# The next steps were changed by hand\n  #@x data\n  # text is not written here\nsketch A', '\t\ttab\npart', 'part\t"T"\t# c', 'a#b c #d', '\u00a0part "nbsp"', 'part\u2028x', 'l\n\n\nx 1\n\n'];
for (const t of texts) { K('statements', [t], () => stat(CV.statements(t))); }
for (const l of ['a # b', '#c', 'a#b', 'a "x # y" # z', 'a "x \\" # y" # z', ' # lead', '\t# t', 'no comment', '', 'a "unclosed # c', 'x\\#y # z', 'é # ü']) K('splitComment', [l], () => CV.splitComment(l));
// parts for the notes
const part0 = () => ({ seq: 4, features: [{ id: 'f1', type: 'sketch', name: 'Sketch1' }, { id: 'f2', type: 'extrude', name: 'Extrude1' }, { id: 'f3', type: 'extrude', name: 'Extrude2' }] });
const userTexts = { u1: user1, canon, empty: '', only: '# x\n', tail: canon + '# a\n\n# b\n', moved: ['extrude Extrude2', '  sketch Sketch1', '# x', 'sketch Sketch1', '  # c', '  point p1 0, 0'].join('\n') + '\n', renamed: user1.replace('Extrude1', 'Boss') };
for (const [un, ut] of Object.entries(userTexts)) {
  const p = part0();
  const r = run(() => { const q = clone(p); CV.takeNotes(ut, canon, q); return q; });
  cases.push({ op: 'takeNotes', args: [un], part: 'p0', text: ut, out: r });
  if (r.ok) {
    cases.push({ op: 'compose', args: [un], part: r.ok, canon, out: run(() => CV.compose(canon, r.ok)) });
    cases.push({ op: 'compose', args: [un + '/user'], part: r.ok, canon: ut, out: run(() => CV.compose(ut, r.ok)) });
  }
}
{ const p = part0(); p.features.push({ id: 'f4', type: 'extrude', name: 'Extrude1' }); const dt = user1.replace('# second', '# second\nextrude Extrude1\n  # again\n  depth 1'); K('takeNotes', ['dupes'], () => { const q = clone(p); CV.takeNotes(dt, canon, q); return q; }, { part: 'dup', text: dt }); extraParts.dup = p; }
{ const p = part0(); p.codeNotes = { 'part': { lead: ['# kept'] }, '\nend': { lead: ['# bye', ''] } }; p.features[1].codeNote = { lead: ['', '# boss'], in: [['depth', ['  # d']], ['gone', ['  # lost', '', '  # x']]], trail: [['reverse', '# rev'], ['sketch Sketch1', '# s']] }; p.features[2].codeNote = { lead: [] };
  cases.push({ op: 'compose', args: ['hand'], part: p, canon, out: run(() => CV.compose(canon, p)) });
  const noFeat = { codeNotes: p.codeNotes }; cases.push({ op: 'compose', args: ['nofeat'], part: noFeat, canon, out: run(() => CV.compose(canon, noFeat)) }); }
// loops
const typed = (t) => t.split('\n').filter((l) => !/^\s*#@loops/.test(l)).join('\n');
for (const t of [typed(canon), typed(canon) + '\n', typed(user1), canon, '', 'sketch Sketch1\n  text t1 "X"\n  text t2 "Y"\n', 'sketch Sketch1\n  text t1 "X"\nsketch Sketch1\n  text t1 "Y"\n']) {
  const r = run(() => { const w = CV.withLoops(t, canon); const lines = t.split('\n').length + 8; return { text: w.text, back: Array.from({ length: lines }, (_, i) => w.back(i)) }; });
  cases.push({ op: 'withLoops', args: [t], canon, out: r });
}
{ const c2 = 'sketch A\n  text t1 "q"\n  #@loops t1 a\n  #@loops t1 b\n  text t2 "r"\n  #@loops t2 c\nsketch A\n  text t1 "z"\n  #@loops t1 d\n';
  for (const t of ['sketch A\n  text t1 "q"\n  text t2 "r"\nsketch A\n  text t1 "z"\n', 'sketch A\n  text t2 "r"\n', 'sketch A\n  text  t1 "q"\n']) cases.push({ op: 'withLoops', args: [t], canon: c2, out: run(() => { const w = CV.withLoops(t, c2); return { text: w.text, back: Array.from({ length: 12 }, (_, i) => w.back(i)) }; }) }); }
// idHints
const types = { sketch: 1, extrude: 1, part: 0, param: 0, point: 0 };
const live = [{ id: 'f1', type: 'sketch', name: 'Sketch1' }, { id: 'f2', type: 'extrude', name: 'Extrude1' }, { id: 'f3', type: 'extrude', name: 'Extrude2' }, { id: 'f7', type: 'hole', name: 'Hole1' }, { id: 'g9', type: 'fillet', name: 'F' }];
for (const [pn, pt] of Object.entries({ plain: { seq: 4, features: live }, noseq: { features: live }, seqbig: { seq: 40, features: live }, none: { features: [] }, strseq: { seq: '12', features: live.slice(0, 2) }, weird: { seq: 3, features: [{ id: 'x', type: 'sketch', name: 'q' }, { id: 'f2.5', type: 'extrude', name: 'z' }] } })) {
  for (const t of [canon, user1, canon.replace('Extrude1', 'Boss'), canon.replace('Extrude1', 'Boss').replace('Extrude2', 'Boss2'), 'sketch New\n  point p1 0,0\nsketch New2\nextrude E\n', '', 'hole H\nhole H2\n', 'hole Hole1\n', 'hole Other\nfillet F2\n']) {
    cases.push({ op: 'idHints', args: [pn], text: t, part: pt, out: run(() => [...CV.idHints(t, pt, types)]) });
  }
}
// mergeText
const base = { name: 'P', version: 3, seq: 4, resolution: 64, notes: 'x', params: { vars: [{ name: 'w', value: '100', note: 'a' }, { name: 'h', value: '5' }], units: 'mm' }, features: [{ id: 'f1', type: 'sketch', name: 'S', on: 'top', items: [1, 2] }, { id: 'f2', type: 'extrude', name: 'E', depth: 10, reverse: false }], codeNotes: { a: 1 } };
const mods = {
  same: (p) => p, depth: (p) => { p.features[1].depth = 20; return p; }, rename: (p) => { p.features[1].name = 'Boss'; return p; }, addkey: (p) => { p.features[1].taper = 3; return p; }, delkey: (p) => { delete p.features[1].reverse; return p; },
  newfeat: (p) => { p.features.push({ id: 'f3', type: 'extrude', name: 'E3', depth: 1 }); return p; }, dropfeat: (p) => { p.features.splice(0, 1); return p; }, retype: (p) => { p.features[1].type = 'cut'; return p; }, order: (p) => { p.features.reverse(); return p; },
  topkey: (p) => { p.resolution = 128; p.material = 'steel'; delete p.notes; return p; }, parval: (p) => { p.params.vars[0].value = '200'; return p; }, parnew: (p) => { p.params.vars.push({ name: 'd', value: '3' }); return p; }, pardel: (p) => { p.params.vars.shift(); return p; },
  parunits: (p) => { p.params.units = 'in'; return p; }, noparams: (p) => { delete p.params; return p; }, seq: (p) => { p.seq = 9; return p; }, skipped: (p) => { p.version = 9; p.format = 2; p.codeNotes = { b: 2 }; return p; }, nested: (p) => { p.features[0].items = [1, 2, 3]; return p; },
};
const livemods = { live_same: (p) => p, live_depth: (p) => { p.features[1].depth = 15; return p; }, live_seq: (p) => { p.seq = 12; return p; }, live_extra: (p) => { p.features[1].color = 'red'; p.params.vars[0].note = 'live'; return p; }, live_retype: (p) => { p.features[1].type = 'fillet'; return p; }, live_noseq: (p) => { delete p.seq; return p; } };
for (const [mn, m] of Object.entries(mods)) for (const [ln, lm] of Object.entries(livemods)) {
  const before = clone(base), after = m(clone(base)), live2 = lm(clone(base));
  cases.push({ op: 'mergeText', args: [mn, ln], live: live2, before, after, out: run(() => CV.mergeText(live2, before, after)) });
}
for (const [pn, p] of Object.entries({ base, nofeat: { seq: 3 }, withnotes: { ...clone(base), features: [{ id: 'f1', type: 'a', codeNote: { lead: ['x'] }, z: 1, a: { y: 2, b: 1 } }] } })) cases.push({ op: 'modelOf', args: [pn], part: p, out: run(() => CV.modelOf(p)) });
// diff
const dtexts = ['', 'a', 'a\nb\nc', 'a\nb\nc\n', 'a\nX\nc', 'a\nc', 'a\nb\nb\nc', 'x\ny\nz', 'a\nb\nc\nd\ne\nf', 'a\nB\nc\nD\ne\nF', 'one\ntwo\nthree\nfour', 'two\nthree', 'four\nthree\ntwo\none', '\n\n', 'a\n\nb', 'é\nü', 'a\nb\nc\nd\ne', 'a\nb\nx\ny\nd\ne', 'k\na\nb\nc\nd\ne\nk'];
const long1 = Array.from({ length: 2100 }, (_, i) => 'line ' + i).join('\n'), long2 = Array.from({ length: 2100 }, (_, i) => 'row ' + i).join('\n');
for (const a of dtexts) for (const b of dtexts) { if ((a.length + b.length) % 3 === 0 || a === b) K('diffLines', [a, b], () => CV.diffLines(a, b)); }
K('diffLines', ['L1(' + long1.length + ')', 'L2'], () => CV.diffLines(long1, long2));
cases[cases.length - 1].big = true;
for (const a of dtexts.slice(0, 12)) for (const b of dtexts.slice(2, 14)) {
  if (a === b) continue;
  for (const pos of [0, 1, 2, 3, 5, 8, 100]) K('mapOffset', [a, b, pos], () => CV.mapOffset(a, b, pos));
  K('changedLines', [a, b], () => CV.changedLines(a, b));
}
for (const [a, b, pos] of [['a\u{1F600}b\nline2', 'a\u{1F600}b\nline2\nz', 6], ['\u{1F600}x\nq', 'y\n\u{1F600}x\nq', 4], ['abc\ndef', 'abc\nDEF', 5], ['abc\ndef', 'abc\nde', 7]]) K('mapOffset', [a, b, pos], () => CV.mapOffset(a, b, pos));
process.stdout.write(JSON.stringify({ canon, parts: { p0: part0(), ...extraParts }, cases }));
