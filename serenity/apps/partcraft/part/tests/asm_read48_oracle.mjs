// Node oracle for assembly.js readAssembly (0.17.0, file version 48) with the four last*Dropped states and fileVersion.
// The parts are empty histories (readPart of the 0.17 JS is not ported whole: see the slice report), everything else is read for real.
//   for s in 0 1 2 3; do node tests/asm_read48_oracle.mjs /path/to/partcraft-0.17.0/app $s > tests/data/asm_read48_${s}_oracle.json; done
// (the cases are dealt out to four files: case n goes to file n % 4; the first 160 cases keep the whole answer, the others a hash of it)
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const shard = Number(process.argv[3] ?? -1);
const full = process.argv[4] === 'full';
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const A = await import(url('assembly.js'));
const P = await import(url('part.js'));
const PA = await import(url('asm-pattern.js'));
const MI = await import(url('asm-mirror.js'));
const EX = await import(url('explode.js'));
const CO = await import(url('asm-couple.js'));

const realRandom = Math.random, realNow = Date.now;
const seeded = (fn) => { let k = 0; Math.random = () => ((++k) * 0.0137 + 0.003) % 1; Date.now = () => 1700000000000; try { return fn(); } finally { Math.random = realRandom; Date.now = realNow; } };
const jsonable = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const canon = (v) => (v === null || typeof v !== 'object' ? (typeof v === 'number' ? String(v === 0 ? 0 : v) : JSON.stringify(v)) : Array.isArray(v) ? '[' + v.map(canon).join(',') + ']' : '{' + Object.keys(v).sort().map((k) => JSON.stringify(k) + ':' + canon(v[k])).join(',') + '}');
const fnv = (s) => { let h = 0xcbf29ce484222325n; for (const b of Buffer.from(s, 'utf8')) { h ^= BigInt(b); h = (h * 0x100000001b3n) & 0xffffffffffffffffn; } return h.toString(16).padStart(16, '0'); };

// ---------------------------------------------------------------- the fixture, built with the JS API where there is one
function build() {
  const asm = A.newAssembly('Fix');
  const pt = P.newPart('Plate');
  const i1 = A.insertPart(asm, pt);
  const pid = i1.part;
  const i2 = A.insertPart(asm, null, { pid });
  const i3 = A.insertPart(asm, null, { pid });
  const i4 = A.insertPart(asm, null, { pid });
  const top = { kind: 'base', name: 'top' };
  const e = (i, plane = top) => ({ inst: i.id, plane });
  const j1 = A.addJoint(asm, 'revolute', e(i1), e(i2), { angle: 30 });
  const j2 = A.addJoint(asm, 'revolute', e(i2), e(i3), { angle: 10 });
  const j3 = A.addJoint(asm, 'slider', e(i3), e(i4), { offset: 5 });
  j1.limits = { min: -90, max: 90 };
  j2.rest = { angle: 5 }; j2.restReturn = true;
  j2.expr = { angle: 'k * 2' };
  const set = (f) => { try { f(); } catch (err) { build.notes.push(err.message); } };
  set(() => CO.addCoupling(asm, 'gear', { joint: j1.id, key: 'angle' }, { joint: j2.id, key: 'angle' }, { za: 20, zb: 40 }));
  set(() => PA.addPattern(asm, i4.id, { kind: 'linear', count: 3, spacing: 4, dir: [0, 0, 1] }));
  set(() => MI.addMirror(asm, i3.id, { plane: { kind: 'base', axis: 'x', offset: 0 }, mode: 'hand' }));
  set(() => { const v = EX.newView(asm, 'Ex'); EX.addStep(asm, v, [i3.id], [0, 0, 1], 10); });
  const j = JSON.parse(A.toJSON(asm));
  const iid = (k) => 'i' + k;
  const ids = asm.instances.map((x) => x.id);
  Object.assign(j, {
    states: [{ id: 'q50', name: 'Open', parts: { [i1.id]: { place: i1.place, hidden: true }, [i2.id]: { place: i2.place } }, joints: { [j1.id]: { angle: 45 } } }],
    stackups: [{ dir: [0, 0, 1], links: [{ id: 'l1', label: 'A', inst: i1.id, nominal: 10, up: 0.1, lo: -0.1 }, { turn: { axis: [0, 0, 1], angle: 5, up: 1, lo: -1 } }] }],
    contactSets: [{ id: 'c40', name: 'Set', parts: [i1.id, i2.id], on: true }],
    clearance: { gap: 0.5, pairs: [{ a: i1.id, b: i2.id, gap: 0.2 }] },
    clashFilter: { hide: ['touch'], pairs: [[i1.id, i2.id]] },
    measureUnits: { unit: 'in', style: 'fraction', step: 16 },
    sizeUnits: { unit: 'in', places: 2 },
    ownUnit: { name: 'Span', mark: 'sp', mm: 228.6 },
    print: { bed: [200, 210], gap: 3, copies: 'one', plates: 4, parts: { [pid]: { down: [0, 0, 1], turns: 6, skip: true, extra: 2 } } },
    pack: { box: [180, 180, 120], gap: 1.5, turn: 'up', counts: { [pid]: 2 } },
    numbering: { prefix: 'A-', digits: 4, next: 3, suffix: '', auto: true },
    bomExtra: [{ id: 'x1', qty: 2, unit: 'kg', name: 'Grease' }],
    dragMoves: 'only', harnessRows: false, pins: [j1.id, j1.id, 'j999'],
    savedViews: [{ id: 'v1', name: 'Home', cam: { eye: [0, 0, 5], target: [0, 0, 0], up: [0, 1, 0], half: 10 }, hide: { bodies: [i3.id, 'gone'], sketches: [], planes: false } }],
    exportSavedView: 'v1', homeView: { view: 'v1' },
    selSets: [{ id: 's1', name: 'Pick', items: [{ k: 'i', id: i1.id }] }],
    motion: { joint: j1.id, key: 'angle', from: 0, to: 90, steps: 12, tracks: [{ inst: i2.id, at: [0, 0, 0], name: 'tip' }] },
    motions: [{ joint: j1.id, name: 'Swing', from: 0, to: 45 }, { joint: j2.id, name: 'Turn' }], motionAt: 1,
    cuts: [{ id: 'c1', name: 'Hole', face: { inst: i1.id, plane: { kind: 'ref', feature: 'f3' } }, at: [1, 2, 3], shape: 'round', d: 5, parts: [i1.id, i2.id] }],
    notes: [{ id: 'n1', n: 1, text: 'Check', at: [0, 0, 0], on: { kind: 'sketch', ref: { feature: 'f3', item: 'a1' }, inst: i1.id } }], assistSteps: { v: 1, rows: [{ id: 'r1', at: 1000, who: 'me', did: 'did it', tool: 't', s: 'ok', n: 3, b: 'b', h: 'h', z: 'QUJD' }] },
    talk: { keep: true, turns: [] }, codeNotes: { [i1.id]: { lead: ['# note', ''], trail: '# end' } }, addonData: { 'my-addon': { x: 1 } },
    description: 'A fixture', created: '2026-01-02T03:04:05Z', workedSeconds: 90, designKind: 'both',
    exportOnSave: { on: true, formats: ['stl', 'step'], pattern: '{name}-{n}' }, pptx: { template: 'x' }, weldStandard: 'iso',
    attachments: [{ name: 'a.txt', type: 'text/plain', data: 'QUJD' }],
    drawing: null,
  });
  delete j.drawing;
  return { j, ids, pid, j1: j1.id, j2: j2.id, j3: j3.id, i: [i1.id, i2.id, i3.id, i4.id] };
}
build.notes = [];
const base = build();

const cases = [];
const outOf = (raw) => { try { const v = seeded(() => A.readAssembly(raw)); return { ok: jsonable(v), dropped: [A.lastSavedViewsDropped(), A.lastHomeViewDropped(), A.lastAttachDropped(), A.lastLayoutsDropped()] }; } catch (e) { return { err: String(e && e.message) }; } };
const C = (op, raw, spec) => {
  const n = cases.length;
  const arg = raw === '$undefined' ? undefined : typeof raw === 'string' ? raw : JSON.parse(JSON.stringify(raw));
  const out = outOf(arg);
  const keep = full || n < 160;
  const slim = keep ? out : out.err !== undefined ? out : { h: fnv(canon(out.ok)), d: out.dropped };
  const small = typeof arg === 'object' && arg !== null && !Array.isArray(arg) && arg.format === 'partcraft-assembly' && arg.parts === base.j.parts ? false : null;
  const patch = typeof arg === 'object' && arg !== null && !Array.isArray(arg) && small === null && 'instances' in arg && 'joints' in arg && 'seq' in arg ? diff(base.j, arg, []) : undefined;
  cases.push(spec ? { op, spec, out: slim } : patch ? { op, patch, out: slim } : { op, raw: raw === '$undefined' ? raw : arg, out: slim });
};
// the changes that turn the fixture into a case: [path, value] (or [path, "$del"]); arrays of the same length change by index
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const diff = (a, b, p) => {
  const out = [];
  const isO = (x) => x && typeof x === 'object' && !Array.isArray(x);
  if (isO(a) && isO(b)) { for (const k of new Set([...Object.keys(a), ...Object.keys(b)])) { if (!(k in b)) out.push([p.concat(k), '$del']); else if (!(k in a)) out.push([p.concat(k), b[k]]); else out.push(...diff(a[k], b[k], p.concat(k))); } return out; }
  if (Array.isArray(a) && Array.isArray(b) && a.length === b.length) { for (let k = 0; k < a.length; k++) out.push(...diff(a[k], b[k], p.concat(k))); return out; }
  return same(a, b) ? [] : [[p, b]];
};
const clone = () => JSON.parse(JSON.stringify(base.j));
const junk = [undefined, null, 0, 1, -1, 2, 1.5, 1e9, 'x', '', 'p1', 'i1', [], [1, 2, 3], [null], {}, { a: 1 }, true, false, ['i1'], [{}]];

C('base', clone());
C('string', JSON.stringify(clone()));
C('not json', '{');
for (const raw of [null, undefined, 5, 'x', [], {}, { format: 'x' }, { format: 'partcraft-drawing' }, { format: 'partcraft-assembly' }, { format: 'partcraft-assembly', version: 0 }, { format: 'partcraft-assembly', version: 1.5 }, { format: 'partcraft-assembly', version: 49 }, { format: 'partcraft-assembly', version: 48 }, { format: 'partcraft-assembly', version: 48, parts: {} }, { format: 'partcraft-assembly', version: 48, parts: {}, instances: [] }, { format: 'partcraft-assembly', version: 2, parts: {}, instances: [], joints: [] }]) C('header', raw === undefined ? '$undefined' : raw);
// every top-level key: removed, and set to hostile values
for (const k of Object.keys(base.j)) {
  const a = clone(); delete a[k]; C('drop ' + k, a);
  for (const v of junk) { const b = clone(); if (v === undefined) continue; b[k] = v; C('set ' + k, b); }
}
// the second level: every key of every object or array of the fixture, removed and set to a few values
const walk = (v, p, f) => { if (v && typeof v === 'object') { for (const k of Object.keys(v)) { f(p.concat(k)); walk(v[k], p.concat(k), f); } } };
const paths = [];
walk(base.j, [], (p) => { if (p.length >= 2 && p.length <= 4 && !['parts'].includes(p[0]) ) paths.push(p); });
const at = (o, p) => p.slice(0, -1).reduce((x, k) => x[k], o);
for (const p of paths) {
  const a = clone(); delete at(a, p)[p.at(-1)]; C('del ' + p.join('.'), a);
  for (const v of [null, 'x', -1, 1e9, {}, [], true]) { const b = clone(); at(b, p)[p.at(-1)] = v; C('mut ' + p.join('.'), b); }
}
// parts
for (const v of junk) { const a = clone(); a.parts[base.pid] = v === undefined ? undefined : v; C('part entry', a); }
for (const v of junk) { const a = clone(); a.parts[base.pid].part = v; C('part body', a); }
for (const k of ['name', 'number', 'description', 'supplier', 'orderNo', 'bought', 'material', 'bomOut', 'fastener', 'box', 'cfg', 'link', 'handedOf']) for (const v of junk) { const a = clone(); a.parts[base.pid][k] = v; C('part ' + k, a); }
{ const a = clone(); a.parts.p2 = a.parts[base.pid]; a.parts.p2.part = { ...a.parts.p2.part }; C('two parts', a); }
{ const a = clone(); a.parts.q1 = a.parts[base.pid]; C('bad part id', a); }
// instances and joints
const ii = (f) => { const a = clone(); f(a); return a; };
for (const k of ['id', 'part', 'name', 'place', 'sub', 'color', 'hidden', 'nopick', 'unloaded', 'out']) for (const v of [...junk, '#AbCdEf', '#abc', 'constructor', ['p1'], true]) C('inst ' + k, ii((a) => { a.instances[0][k] = v; }));
for (const k of ['id', 'name', 'type', 'a', 'b', 'angle', 'offset', 'dx', 'dy', 'tiltX', 'tiltY', 'slide', 'slotDir', 'roll', 'swing', 'around', 'along', 'rise', 'ox', 'oy', 'from', 'level', 'glued', 'glue', 'glueNote', 'pair', 'inside', 'flip', 'limits', 'rest', 'restReturn', 'sub', 'expr']) for (const v of [...junk, 'rigid', 'planar', 'tangent', 'constructor', { min: -1, max: 1 }, { angle: { min: -1, max: 1 } }, { angle: 3 }, { angle: 'k' }, { angle: 'k', ox: ' 5 ', oy: 'x' }, { offset: 'k', offset2: 1 }]) C('joint ' + k, ii((a) => { a.joints[0][k] = v; }));
const ends = [{ inst: 'i1', plane: { kind: 'base', name: 'top' } }, { inst: 'i1', plane: { kind: 'base', name: 'top' }, center: true }, { inst: 'i1', plane: { kind: 'round', name: 'f3.face', at: [1, 2, 3] } }, { inst: 'i1', plane: { kind: 'round', name: 'f3Cyl', at: [1, 2, 3] } }, { inst: 'i1', plane: { kind: 'round', name: 'f3Cyl', at: [1, 2] } },
  { inst: 'i1', plane: { kind: 'base', name: 'top' }, con: 'c1' }, { inst: 'i1', plane: { kind: 'base', name: 'top' }, con: 'c1', conName: ' Pin ' }, { inst: 'i1', plane: { kind: 'base', name: 'top' }, con: 'x1' }, { inst: 'i1', plane: { kind: 'base', name: 'top' }, con: 5 },
  { inst: 'i1', plane: { kind: 'face', feature: 'f9', face: 'flat', entity: '12' } }, { inst: 'i1', plane: { kind: 'face', feature: 'f9', face: 'flat', entity: 123456 } }, { inst: 'i1', plane: { kind: 'fixed', o: [0, 0, 0], n: [0, 0, 1], x: [1, 0, 0] } }, { inst: 'i1', plane: { kind: 'fixed', o: [0, 0, 0], n: [0, 0, 1], x: [0, 0, 0] } },
  { inst: 'i1', plane: { kind: 'base', name: 'top' }, plane2: { kind: 'base', name: 'front' } }, { inst: 'i1', plane: { kind: 'base', name: 'top' }, plane2: 5 }, { inst: 'i1', plane: { kind: 'base', name: 'top' }, plane2: { kind: 'x' } },
  { inst: 'i1', plane: { kind: 'base', name: 'top' }, origin: { at: 'vertex', on: { face: 'f1.top', at: [0, 0, 0] } } }, { inst: 'i1', plane: { kind: 'base', name: 'top' }, origin: 5 }, { inst: 'i1', plane: { kind: 'base', name: 'top' }, origin: { at: 'x' } },
  { inst: 'i1', plane: { kind: 'base', name: 'top' }, axis: { feature: 'f2', index: 3 } }, { inst: 'i1', plane: { kind: 'base', name: 'top' }, axis: { feature: 'bad' } }, { inst: 'i1', plane: { kind: 'base', name: 'top' }, axis: { feature: 'f2', index: -1 } }, { inst: 'i1', plane: { kind: 'base', name: 'top' }, axis: {} },
  { inst: 'i1', plane: { kind: 'base', name: 'top' }, at: [1, 2, 3] }, { inst: 'i1', plane: { kind: 'base', name: 'top' }, at: [1, 2] }, { inst: 'i1', plane: { kind: 'base', name: 'top' }, at: [1, 2, 3], axis: { feature: 'f2' } }, { inst: 'i1', plane: null }, { inst: 'i1' }, { plane: { kind: 'base', name: 'top' } }, null, 5];
for (const e of ends) { for (const type of ['revolute', 'planar', 'tangent']) for (const side of ['a', 'b']) C('end ' + side + ' ' + type, ii((a) => { const jt = a.joints[2]; jt.type = type; if (type === 'tangent') jt.pair = 'cp'; jt[side] = JSON.parse(JSON.stringify(e).replace(/"i1"/g, '"' + jt[side]?.inst + '"')); })); }
{ const a = clone(); a.joints[0].b.inst = a.joints[0].a.inst; C('self', a); }
{ const a = clone(); a.joints.push({ ...a.joints[0] }); C('dup joint id', a); }
for (const pair of ['cp', 'sp', 'cc', 'sc', 'ss', 'xx', undefined]) for (const k of [{}, { inside: true, flip: true, roll: 5, swing: 1, around: 2, along: 3, rise: 4 }]) C('tangent ' + pair, ii((a) => { Object.assign(a.joints[2], { type: 'tangent', pair, ...k, a: { inst: a.joints[2].a.inst, plane: { kind: 'round', name: 'f3Cyl', at: [0, 0, 0] } }, b: { inst: a.joints[2].b.inst, plane: { kind: 'round', name: 'f4Cyl', at: [0, 0, 0] } }, limits: { roll: { min: -10, max: 10 }, rise: { min: 0, max: 5 } }, rest: { roll: 3 } }); }));
for (const t of Object.keys({ rigid: 1, revolute: 1, slider: 1, cylindrical: 1, planar: 1, ball: 1, pinslot: 1, tangent: 1 })) for (const lim of [{ min: -1, max: 1 }, { angle: { min: -1, max: 1 }, offset: { min: 0, max: 4 } }, { slide: { min: 0, max: 4 }, dx: { min: 0, max: 4 }, tiltX: { min: -3, max: 3 } }, { min: 1, max: 1 }, { angle: { min: -4000, max: 1 } }, { offset: { min: -2e6, max: 1 } }, {}, { bad: { min: 0, max: 1 } }, []]) C('limits ' + t, ii((a) => { a.joints[0].type = t; a.joints[0].limits = lim; if (t === 'tangent') { a.joints[0].pair = 'cp'; a.joints[0].a.plane = { kind: 'round', name: 'f3Cyl', at: [0, 0, 0] }; a.joints[0].b.plane = { kind: 'round', name: 'f3Cyl', at: [0, 0, 0] }; } }));
// the file-version ladder: each feature that makes the file newer, alone
const lad = {
  14: (a) => { a.traces = [{ id: 't1', name: 'T', track: { inst: base.i[1], at: [0, 0, 0] }, study: { joint: base.j1, key: 'angle', from: 0, to: 10, steps: 4 }, relativeTo: null, points: [[0, 0, 0]] }]; },
  18: (a) => { a.instances[0].out = true; },
  22: (a) => { a.attachments = [{ name: 'a.txt', type: 'text/plain', data: 'QUJD' }]; },
  24: (a) => { a.envelope = { pos: Buffer.from(new Uint8Array(Float64Array.from([0, 0, 0, 1, 0, 0, 0, 1, 0]).buffer)).toString('base64'), idx: Buffer.from(new Uint8Array(Uint32Array.from([0, 1, 2]).buffer)).toString('base64') }; },
  29: (a) => { a.cuts = [{ id: 'c1', name: 'Hole', face: { inst: base.i[0], plane: { kind: 'ref', feature: 'f3' } }, at: [1, 2, 3], shape: 'round', d: 5, parts: [base.i[0]] }]; },
  30: (a) => { Object.assign(a.joints[2], { type: 'tangent', pair: 'cp', a: { inst: a.joints[2].a.inst, plane: { kind: 'round', name: 'f3Cyl', at: [0, 0, 0] } }, b: { inst: a.joints[2].b.inst, plane: { kind: 'round', name: 'f4Cyl', at: [0, 0, 0] } } }); },
  37: (a) => { a.joints[0].from = { offset: { from: { at: 'face', on: { name: 'f1.top', at: [0, 0, 0] } }, to: { at: 'face', on: { name: 'f1.top', at: [0, 0, 0] } } } }; },
  38: (a) => { a.exportOnSave = { on: true, pattern: '{name}' }; },
  39: (a) => { a.order = { edited: true, steps: [{ id: 's1', insts: [base.i[0]] }] }; },
  40: (a) => { a.joints[0].type = 'planar'; a.joints[0].level = true; },
  41: (a) => { a.weldStandard = 'aws'; },
  43: (a) => { a.subs = [{ id: 'g1', name: 'Sub', parts: [base.i[0]], gen: { mode: 'x' } }]; },
  45: (a) => { a.joints[0].a.origin = { at: 'torus', on: { face: 'f1.top', at: [0, 0, 0] } }; },
  47: (a) => { a.joints[0].glued = true; a.joints[0].glue = 'epoxy'; },
  48: (a) => { a.stackups = [{ dir: [0, 0, 1], links: [{ turn: { axis: [0, 0, 1], angle: 5, up: 1, lo: -1 } }] }]; },
};
for (const [v, f] of Object.entries(lad)) { C('ladder ' + v, ii((a) => { a.version = 48; f(a); })); }
for (const v of [1, 2, 3, 17, 18, 47, 48]) C('version ' + v, ii((a) => { a.version = v; }));
// limits of the file: counts
C('many instances', { format: 'partcraft-assembly', version: 48, parts: base.j.parts, instances: Array.from({ length: 50001 }, (_, k) => ({ id: 'i' + (k + 1), part: base.pid, place: base.j.instances[0].place })), joints: [] }, { gen: 'instances', n: 50001 });
C('many joints', { format: 'partcraft-assembly', version: 48, parts: base.j.parts, instances: [], joints: Array.from({ length: 100001 }, () => ({})) }, { gen: 'joints', n: 100001 });
C('2001 parts', { format: 'partcraft-assembly', version: 48, parts: Object.fromEntries(Array.from({ length: 2001 }, (_, k) => ['p' + (k + 1), {}])), instances: [], joints: [] }, { gen: 'parts_empty', n: 2001 });
C('2000 parts', { format: 'partcraft-assembly', version: 48, parts: Object.fromEntries(Array.from({ length: 2000 }, (_, k) => ['p' + (k + 1), base.j.parts[base.pid]])), instances: [], joints: [] }, { gen: 'parts_full', n: 2000 });
C('parts array', { format: 'partcraft-assembly', version: 48, parts: [], instances: [], joints: [] });
C('parts array 1', { format: 'partcraft-assembly', version: 48, parts: [1], instances: [], joints: [] });
C('part null', { format: 'partcraft-assembly', version: 48, parts: { p1: null }, instances: [], joints: [] });
C('instance null', { format: 'partcraft-assembly', version: 48, parts: base.j.parts, instances: [null], joints: [] });
C('joint null', { format: 'partcraft-assembly', version: 48, parts: base.j.parts, instances: [], joints: [null] });
console.error(`${cases.length} cases; build notes: ${build.notes.join(' | ')}`);
const mine = shard < 0 ? cases : cases.filter((_, n) => n % 4 === shard);
console.log(JSON.stringify({ base: base.j, cases: mine }));
