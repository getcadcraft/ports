// Node oracle for asm-sub-read.js readEmptySubs, gdt.js readWeldStandard, bom.js cleanExtra, asm-envelope.js readEnvelope,
// asm-cuts-read.js, asm-mount-read.js, assist-record.js cleanSteps, part-talk.js cleanTalk, drawing-set.js readDrawingSet,
// named-views.js readHome and named-selections.js readSets (0.17.0).
//   node tests/asm_files17_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/asm_files17_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const SUB = await import(url('asm-sub-read.js'));
const GDT = await import(url('gdt.js'));
const BOM = await import(url('bom.js'));
const ENV = await import(url('asm-envelope.js'));
const CUT = await import(url('asm-cuts-read.js'));
const MNT = await import(url('asm-mount-read.js'));
const AR = await import(url('assist-record.js'));
const TK = await import(url('part-talk.js'));
const DS = await import(url('drawing-set.js'));
const NV = await import(url('named-views.js'));
const NS = await import(url('named-selections.js'));
const PART = await import(url('part.js'));
const cases = [];
const jsonable = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : jsonable(v) }; } catch (e) { return { err: String(e && e.message) }; } };
const C = (op, args, fn) => cases.push({ op, args, out: run(fn) });
const U = '$undefined';
const un = (v) => (v === undefined ? U : v);
// a take like readAssembly's: checks the id's shape, refuses one seen before
const mkTake = () => { const ids = new Set(); return (id, re) => { if (typeof id !== 'string' || !re.test(id) || ids.has(id)) throw new Error('bad id'); ids.add(id); return id; }; };

// ---- readEmptySubs
const asmSubs = { subs: [{ id: 'g1' }, { id: 'g2' }] };
const emptyIn = [null, undefined, 'x', {}, [], [{ id: 'g3', name: 'Frame', parent: 'g1' }], [{ id: 'g1', name: 'dup of real' }], [{ id: 'g3' }, { id: 'g3', name: 'again' }], [{ id: 'g4', name: ' \u0001 x ' }, { id: 'g5', name: 5 }, { id: 'g6', name: 'n'.repeat(100), parent: 'zz' }], [null, 5, 'x', { id: 7 }, { id: 'g' }, { id: 'g1234567890' }, { id: 'G3' }, { id: 'g3x' }], [{ id: 'g7', parent: 'g2', name: '' }], [{ id: 'g8', name: null, parent: null }]];
emptyIn.forEach((raw) => C('readEmptySubs', { raw: un(raw), asm: asmSubs }, () => SUB.readEmptySubs(raw, asmSubs, mkTake())));
C('readEmptySubs', { raw: 'take throws' }, () => { const t = mkTake(); t('g9', /^g\d{1,9}$/); return SUB.readEmptySubs([{ id: 'g9' }], {}, t); });

// ---- readWeldStandard
for (const v of ['iso', 'aws', 'ISO', 'din', '', null, undefined, 5, ['iso']]) C('readWeldStandard', { v: un(v) }, () => GDT.readWeldStandard(v));

// ---- cleanExtra
const ex = (o = {}) => ({ id: 'x1', qty: 2, ...o });
const extraIn = [null, undefined, 'x', {}, [], [ex()], [ex({ unit: 'kg', number: 'N-1', name: ' Grease ', description: 'd', supplier: 's', orderNo: 'o' })], [ex({ id: 'x0' })], [ex({ id: 'x01' })], [ex({ id: 'x1234567890' })], [ex({ id: 'x123456789' })], [ex({ id: 5 })], [ex({ id: 'y1' })], [ex(), ex()], [ex({ qty: '3,5' })], [ex({ qty: ' 2.25 ' })], [ex({ qty: '.5' })], [ex({ qty: '5.' })], [ex({ qty: '1e3' })], [ex({ qty: '-1' })], [ex({ qty: -1 })], [ex({ qty: 1e6 })], [ex({ qty: 1000001 })], [ex({ qty: 1.0004 })], [ex({ qty: 0.1 + 0.2 })], [ex({ qty: '' })], [ex({ qty: null })], [ex({ qty: true })], [ex({ qty: '1,2,3' })], [ex({ qty: '1.2.3' })], [ex({ qty: 'x' })], [ex({ qty: undefined })], [ex({ unit: 5 })], [ex({ name: null })], [ex({ name: 'n'.repeat(200), description: 'd'.repeat(300), unit: 'u'.repeat(20) })], [ex({ name: ' \u0001a\u0002b ' })], [null, 5, 'x', ex({ id: 'x2' })], Array.from({ length: 250 }, (_, k) => ex({ id: `x${k + 1}` })), [ex({ qty: '٣' })], [ex({ qty: '1 000' })], [ex({ qty: '0.001' })], [ex({ qty: '0.0005' })]];
extraIn.forEach((raw) => C('cleanExtra', { raw: Array.isArray(raw) && raw.length === 250 ? { many: 250 } : un(raw) }, () => BOM.cleanExtra(raw)));

// ---- readEnvelope
const b64 = (arr) => Buffer.from(new Uint8Array(arr.buffer, arr.byteOffset, arr.byteLength)).toString('base64');
const tri = { pos: b64(Float64Array.from([0, 0, 0, 1, 0, 0, 0, 1, 0])), idx: b64(Uint32Array.from([0, 1, 2])) };
const envIn = [null, undefined, 5, 'x', [], {}, { ...tri }, { ...tri, detail: 2, under: -1, parts: ['i1', 5, 'i2'], show: false, sig: 's', stats: { parts: 3, before: 10, after: 'x', pieces: -2, used: 1, lostx: 0.5, losty: 1, lostz: 2, extra: 5 } }, { ...tri, show: 0 }, { ...tri, parts: 'x' }, { ...tri, stats: 5 }, { ...tri, stats: [] }, { ...tri, sig: 5 },
  { pos: tri.pos, idx: b64(Uint32Array.from([0, 1, 3])) }, { pos: tri.pos, idx: b64(Uint32Array.from([0, 1])) }, { pos: tri.pos, idx: '' }, { pos: '', idx: tri.idx }, { pos: b64(Float64Array.from([0, 0, 0, 1, 0, 0, 0, 1])), idx: tri.idx }, { pos: b64(Float64Array.from([0, 0, 0, 1, 0, 0, 0, 1, NaN])), idx: tri.idx }, { pos: b64(Float64Array.from([0, 0, 0, 1, 0, 0, 0, 1, Infinity])), idx: tri.idx },
  { pos: 'AAAA', idx: tri.idx }, { pos: tri.pos + '=', idx: tri.idx }, { pos: tri.pos.slice(0, -1), idx: tri.idx }, { pos: ' ' + tri.pos + '\n', idx: tri.idx }, { pos: tri.pos.slice(0, 4) + '!' + tri.pos.slice(5), idx: tri.idx }, { pos: tri.pos, idx: tri.idx + '=' }, { pos: tri.pos, idx: 5 }, { pos: 5, idx: tri.idx }, { ...tri, detail: Infinity }, { ...tri, detail: '5' }, { pos: b64(Float64Array.from([0, 0, 0, 1, 0, 0, 0, 1, 0, 5, 5, 5])), idx: b64(Uint32Array.from([0, 1, 2, 3, 0, 1])) }];
envIn.forEach((raw) => C('readEnvelope', { raw: un(raw) }, () => ENV.readEnvelope(raw)));

// ---- cuts and mounts
const ids = ['i1', 'i2', 'i3'];
const instSet = new Set(ids);
const plane = { kind: 'ref', feature: 'f3' };
const cut = (o = {}) => ({ id: 'c1', name: 'Hole', face: { inst: 'i1', plane }, at: [1, 2, 3], shape: 'round', d: 5, depth: null, parts: ['i1', 'i2', 'i1', 'i9'], ...o });
const cutIn = [null, undefined, 'x', {}, [], [cut()], [cut({ shape: 'slot', length: 10, width: 4, angle: 30 })], [cut({ shape: 'slot', length: 3, width: 4 })], [cut({ shape: 'rect', length: 10, width: 4 })], [cut({ shape: 'rect', length: 10, width: 4, angle: 4000 })], [cut({ shape: 'rect', length: 10, width: 4, angle: 'x' })], [cut({ shape: 'round', d: 0 })], [cut({ shape: 'round', d: 2e6 })], [cut({ shape: 'oval' })],
  [cut({ depth: 3 })], [cut({ depth: 0 })], [cut({ depth: -1 })], [cut({ depth: 'x' })], [cut({ depth: undefined })], [cut({ at: [1, 2] })], [cut({ at: [1, 2, 1e8] })], [cut({ at: [1, 2, 'x'] })], [cut({ face: null })], [cut({ face: { inst: 'i9', plane } })], [cut({ face: { inst: 'i1', plane: { kind: 'ref', feature: 'f3' } } })], [cut({ face: { inst: 'i1', plane: { kind: 'bogus' } } })], [cut({ face: { inst: 'i1', plane: null } })],
  [cut({ face: { inst: 'i1', plane: { kind: 'named', name: 'f2Top', at: [0, 0, 0] } } })], [cut({ face: { inst: 'i1', plane: { kind: 'ref', feature: 'zz' } } })],
  [cut({ id: 'c0' }), cut({ id: 'c2' })], [cut(), cut()], [cut({ id: 'x1' })], [cut({ id: 5 })], [cut({ name: '  ' })], [cut({ name: 'n'.repeat(100) })], [cut({ name: 5 })], [cut({ parts: 'x' })], [cut({ parts: [] })], [cut({ parts: undefined })], [cut(), null, 5, cut({ id: 'c2', shape: 'rect', length: 5, width: 2 })], [cut({ shape: undefined })],
  Array.from({ length: 600 }, (_, k) => cut({ id: `c${k + 1}` }))];
cutIn.forEach((raw, i) => C('readCuts', { raw: i === cutIn.length - 1 ? { many: 600 } : un(raw), ids }, () => CUT.readCuts(raw, instSet, PART.readPlane, mkTake())));
for (const c of [null, undefined, {}, cut(), cut({ shape: 'slot', length: 1, width: 2 }), cut({ shape: 'rect', length: 5, width: 5, depth: 2, angle: -45 })]) C('cutSizes', { c: un(c) }, () => CUT.cutSizes(c));
const asmM = { instances: ids.map((id) => ({ id })), cuts: [{ id: 'c1' }, { id: 'c2' }], holeSets: [{ id: 'h1' }] };
const mt = (o = {}) => ({ id: 'm1', inst: 'i1', onto: 'i2', cuts: ['c1', 'c2', 'c1', 'c9'], set: 'h1', depth: 'wall', ...o });
const mntIn = [null, undefined, 'x', {}, [], [mt()], [mt({ depth: 'through', set: 'zz' })], [mt({ set: undefined })], [mt({ set: null })], [mt({ depth: 'x' })], [mt({ inst: 'i9' })], [mt({ onto: 'i9' })], [mt({ cuts: [] })], [mt({ cuts: ['c9'] })], [mt({ cuts: 'x' })], [mt({ id: 'x1' })], [mt({ id: 'm0' })], [mt(), mt()], [mt(), mt({ id: 'm2', cuts: ['c2'] })], [null, 5, mt()], Array.from({ length: 600 }, (_, k) => mt({ id: `m${k + 1}` }))];
mntIn.forEach((raw, i) => C('readMounts', { raw: i === mntIn.length - 1 ? { many: 600 } : un(raw), asm: asmM }, () => MNT.readMounts(raw, asmM, mkTake())));
C('readMounts', { raw: 'no cuts', asm: { instances: asmM.instances } }, () => MNT.readMounts([mt()], { instances: asmM.instances }, mkTake()));

// ---- cleanSteps
const row = (o = {}) => ({ id: 'r1', at: 1000, who: 'me', did: 'did it', tool: 't', s: 'ok', n: 3, b: 'b', h: 'h', z: 'QUJD', ...o });
const stepsIn = [null, undefined, 5, [], {}, { v: 2, rows: [] }, { v: 1 }, { v: 1, rows: 'x' }, { v: 1, rows: [] }, { v: 1, rows: [], dropped: 3 }, { v: 1, rows: [], dropped: -1 }, { v: 1, rows: [], dropped: 1.5 }, { v: 1, rows: [row()] }, { v: 1, rows: [row({ d: 1 })] }, { v: 1, rows: [row(), row({ id: 'r2', d: 1 })] }, { v: 1, rows: [row({ d: true }), row({ id: 'r2' })] },
  { v: 1, rows: [row(), row({ id: 5 }), row({ id: 'r3' })] }, { v: 1, rows: [row(), row({ id: 'x'.repeat(41) }), row({ id: 'r3' })] }, { v: 1, rows: [row(), row({ at: NaN }), row({ id: 'r3' })] }, { v: 1, rows: [row(), row({ at: '5' }), row({ id: 'r3' })] }, { v: 1, rows: [row(), row({ z: 'not base 64!' }), row({ id: 'r3' })] }, { v: 1, rows: [row(), row({ z: '' }), row({ id: 'r3' })] }, { v: 1, rows: [row(), null, row({ id: 'r3' })] }, { v: 1, rows: [null] },
  { v: 1, rows: [row({ who: 'w'.repeat(60), did: 'd\u0001e\u200bf\u2028g'.repeat(60), tool: 5, s: null, b: 'b'.repeat(80), h: 'h'.repeat(80) })] }, { v: 1, rows: [row({ n: -1 })] }, { v: 1, rows: [row({ n: 2.5 })] }, { v: 1, rows: [row({ n: '3' })] },
  { v: 1, rows: [row({ r: ['ab-12', 'bad', 5, 'x-y', 'AB-1', 'a-', '-b'] })] }, { v: 1, rows: [row({ r: [] })] }, { v: 1, rows: [row({ r: 'x' })] }, { v: 1, rows: [row({ k: 'a' })] }, { v: 1, rows: [row({ k: 'd' })] }, { v: 1, rows: [row({ k: 'x' })] }, { v: 1, rows: [row({ in: 'inside\u0001' })] }, { v: 1, rows: [row({ in: '' })] }, { v: 1, rows: [row({ in: 'i'.repeat(100) })] },
  { v: 1, rows: [row()], blobs: { 'ab-12': 'QUJD', bad: 'QUJD', 'cd-3': 'not!', 'ef-4': 5, 1: 'QQ==' } }, { v: 1, rows: [row()], blobs: {} }, { v: 1, rows: [row()], blobs: [] }, { v: 1, rows: [row()], blobs: 'x' }, { v: 1, rows: [], dropped: 2, blobs: { 'ab-1': 'QQ' } },
  { v: 1, rows: Array.from({ length: 2100 }, (_, k) => row({ id: `r${k}` })), many: 1 }, { v: 1, rows: [row({ id: 'bad', z: '!' }), ...Array.from({ length: 3 }, (_, k) => row({ id: `r${k}` }))] }];
stepsIn.forEach((raw, i) => C('cleanSteps', { raw: i === stepsIn.length - 2 ? { many: 2100 } : un(raw) }, () => { const r = AR.cleanSteps(raw); return i === stepsIn.length - 2 ? { n: r.rows.length, first: r.rows[0].id, last: r.rows.at(-1).id } : r; }));

// ---- cleanTalk (the ids it makes are drawn from the clock and a random number: both are fixed here)
const realNow = Date.now, realRandom = Math.random;
let tick = 0;
const fixed = (fn) => { tick = 0; Date.now = () => 1700000000000 + tick++; Math.random = () => 0.5; try { return fn(); } finally { Date.now = realNow; Math.random = realRandom; } };
const turn = (o = {}) => ({ id: 't1', at: '2026-12-23T08:00:00Z', who: 'me', asked: 'q', answered: 'a', steps: [], ...o });
const talkIn = [null, undefined, 5, 'x', [], {}, { keep: true }, { keep: false }, { keep: true, turns: [] }, { turns: [turn()] }, { keep: true, turns: [turn()] }, { turns: [turn({ id: 'bad id' })] }, { turns: [turn({ id: undefined }), turn({ id: undefined })] }, { turns: [turn(), turn()] }, { turns: [turn({ id: 't1' }), turn({ id: 't1' }), turn({ id: 't1' })] },
  { turns: [turn({ at: '2026-12-23T08:00:00.123Z' })] }, { turns: [turn({ at: '2026-12-23T08:00:00.1234Z' })] }, { turns: [turn({ at: 1700000000000 })] }, { turns: [turn({ at: 1.5e12 })] }, { turns: [turn({ at: 8e15 })] }, { turns: [turn({ at: -1 })] }, { turns: [turn({ at: 'bad' })] }, { turns: [turn({ at: null })] }, { turns: [turn({ at: 1700000000123.9 })] },
  { turns: [turn({ asked: '', answered: '', steps: [] })] }, { turns: [turn({ asked: '', answered: 'a' })] }, { turns: [turn({ asked: '', answered: '', steps: [{ label: 'L' }] })] }, { turns: [turn({ asked: 'a\r\nb\rc\u0001d\u200be\tf\u0085g' })] }, { turns: [turn({ asked: 'x'.repeat(9000) })] }, { turns: [turn({ asked: 'é'.repeat(9000) })] }, { turns: [turn({ asked: '😀'.repeat(5000) })] }, { turns: [turn({ asked: 'x'.repeat(7995) + '😀😀' })] }, { turns: [turn({ asked: 5, answered: null })] },
  { turns: [turn({ who: ' a \n b\t c ' })] }, { turns: [turn({ who: 'w'.repeat(100) })] }, { turns: [turn({ who: '😀'.repeat(30) })] }, { turns: [turn({ steps: [{ label: 'Step 1', tool: 'cut', at: '2026-12-23T08:00:01Z', point: 'p1a' }] })] }, { turns: [turn({ steps: [{ label: '  ', tool: 'x' }, { label: 'ok' }, null, 5, 'x', { label: 5 }] })] }, { turns: [turn({ steps: [{ label: 'x', point: 'P1' }, { label: 'y', point: 'p' }, { label: 'z', point: 'p' + 'a'.repeat(41) }, { label: 'w', point: 5 }] })] },
  { turns: [turn({ steps: Array.from({ length: 300 }, (_, k) => ({ label: `s${k}` })) })] }, { turns: [turn({ steps: 'x' })] }, { turns: [turn({ steps: [{ label: 'l'.repeat(300), tool: 't'.repeat(100) }] })] }, { turns: 'x' }, { turns: [null, 5, turn()] }, { dropped: 5, turns: [turn()] }, { dropped: -5, turns: [turn()] }, { dropped: 1.5, turns: [turn()] }, { dropped: '5', turns: [turn()] }, { keep: 1, turns: [turn()] },
  { turns: Array.from({ length: 2100 }, (_, k) => turn({ id: `t${k}x` })), dropped: 4 }];
talkIn.forEach((raw, i) => C('cleanTalk', { raw: i === talkIn.length - 1 ? { many: 2100 } : un(raw) }, () => fixed(() => { const r = TK.cleanTalk(raw); return i === talkIn.length - 1 ? { n: r.turns.length, first: r.turns[0].id, dropped: r.dropped } : r; })));

// ---- readDrawingSet
const rd = (d) => { if (d.bad) throw new Error('drawing bad'); return { ...d, read: true }; };
const setIn = [null, undefined, 5, [], {}, { list: [] }, { list: [{ name: 'A' }], at: 0 }, { list: [{ name: 'A' }, { name: 'B', drawing: { x: 1 } }], at: 0 }, { list: [{ name: 'A', drawing: { x: 0 } }, { name: 'B', drawing: { x: 1 } }], at: 1 }, { list: [{ name: 'A' }], at: 1 }, { list: [{ name: 'A' }], at: -1 }, { list: [{ name: 'A' }], at: 0.5 }, { list: [{ name: 'A' }], at: '0' }, { list: [{ name: ' a  b\t c ' }], at: 0 }, { list: [{ name: '' }], at: 0 }, { list: [{ name: '   ' }], at: 0 }, { list: [{ name: 5 }], at: 0 }, { list: [null], at: 0 }, { list: [{}], at: 0 },
  { list: [{ name: 'A' }, { name: 'B', drawing: { bad: true } }], at: 0 }, { list: [{ name: 'A' }, { name: 'B', drawing: null }], at: 0 }, { list: [{ name: 'A' }, { name: 'B', drawing: 0 }], at: 0 }, { list: [{ name: 'n'.repeat(100) }], at: 0 }, { list: Array.from({ length: 20 }, (_, k) => ({ name: `d${k}` })), at: 19 }, { list: Array.from({ length: 21 }, (_, k) => ({ name: `d${k}` })), at: 0 }, { list: 'x', at: 0 }];
setIn.forEach((j) => C('readDrawingSet', { j: un(j) }, () => DS.readDrawingSet(j, rd, 'set is bad')));
for (const s of ['  a  b ', '', '\u00a0x\u2003y', 'x'.repeat(100), 5, null, undefined, 'a\nb']) C('setCleanName', { s: un(s) }, () => DS.cleanName(s));

// ---- readHome
const docH = { savedViews: [{ id: 'v1', name: 'A', cam: { eye: [0, 0, 5], target: [0, 0, 0], up: [0, 1, 0], half: 10 } }] };
const cam = { eye: [0, 0, 5], target: [0, 0, 0], up: [0, 1, 0], half: 10 };
const homeIn = [undefined, null, 5, 'x', {}, [], { view: 'v1' }, { view: 'v2' }, { view: 'v2', cam }, { view: 5, cam }, { cam }, { cam: { ...cam, half: 0 } }, { cam: { ...cam, lens: 'perspective' } }, { cam: { ...cam, lens: 'x' } }, { cam: { ...cam, eye: [0, 0, 0] } }, { cam: { ...cam, up: [0, 0, 1] } }, { cam: { ...cam, extra: 1 } }, { view: 'v1', cam }, { view: '' }, true];
homeIn.forEach((raw) => C('readHome', { raw: un(raw), doc: docH }, () => NV.readHome(raw, docH)));
C('readHome', { raw: { view: 'v1' }, doc: {} }, () => NV.readHome({ view: 'v1' }, {}));

// ---- readSets
const it = (o) => o;
const setsIn = [undefined, null, 5, 'x', {}, [], [{ id: 's1', name: 'A', items: [] }], [{ id: 's1', name: 'A' }], [{ id: 's0', name: 'A' }], [{ id: 's1', name: '' }], [{ id: 's1', name: '  ' }], [{ id: 's1', name: 5 }], [{ id: 's1', name: 'A' }, { id: 's1', name: 'B' }], [{ id: 's1', name: 'A' }, { id: 's2', name: 'a' }, { id: 's3', name: 'A' }, { id: 's4', name: 'A 2' }], [null, 5, 'x', { id: 's9', name: 'ok' }],
  [{ id: 's1', name: 'x'.repeat(100) }, { id: 's2', name: 'x'.repeat(100) }, { id: 's3', name: 'x'.repeat(100) }], [{ id: 's1', name: ' \u0001A\u0002 ' }], [{ id: 's1234567890', name: 'A' }], [{ id: 'S1', name: 'A' }],
  [{ id: 's1', name: 'A', items: [{ k: 'f', ref: { name: 'f1Top', at: [1, 2, 3], line: 'ab:c@1' } }, { k: 'f', ref: { name: 'f1Top', at: [1, 2, 3] } }, { k: 'f', ref: { name: 'f2', line: 'bad line!' } }, { k: 'f', ref: { name: '' } }, { k: 'f', ref: { name: 'n', at: [1, 2] } }, { k: 'f', ref: { name: 'n', at: null } }, { k: 'f', ref: null }, { k: 'f' }] }],
  [{ id: 's1', name: 'A', items: [{ k: 'e', ref: { faces: ['b', 'a'], at: [0, 0, 0], lines: [null, 'x'] } }, { k: 'e', ref: { faces: ['a', 'b'], at: [0, 0, 0] } }, { k: 'e', ref: { faces: [] } }, { k: 'e', ref: { faces: ['a', 5] } }, { k: 'e', ref: { faces: Array.from({ length: 9 }, () => 'a') } }, { k: 'e', ref: { faces: ['a'], lines: ['x'] } }, { k: 'e', ref: { faces: ['a'], lines: ['x', 'bad!'] } }, { k: 'e', ref: { faces: ['z'], at: 'x' } }, { k: 'e', ref: { faces: ['\u00e9', 'e', 'Z', 'a'] } }] }],
  [{ id: 's1', name: 'A', items: [{ k: 'p', p: [1, 2, 3] }, { k: 'p', p: [1, 2, 3] }, { k: 'p', p: [1, 2] }, { k: 'p', p: [1, 2, NaN] }, { k: 'p', p: [1, 2, '3'] }, { k: 'p', p: [1.5, -0, 3] }] }],
  [{ id: 's1', name: 'A', items: [{ k: 'b', id: 'f1:2' }, { k: 'b', id: 'f1:2' }, { k: 'i', id: 'i1' }, { k: 'b', id: '' }, { k: 'i', id: 5 }, { k: 'i', id: 'x'.repeat(301) }, { k: 'z', id: 'a' }, { k: 'f', id: 'x' }, null, 5, 'x', {}, { id: 'i1' }] }],
  [{ id: 's1', name: 'A', items: 'x' }], [{ id: 's1', name: 'A', items: [{ k: 'b', id: '1' }, { k: 'i', id: '1' }] }]];
setsIn.forEach((raw) => C('readSets', { raw: un(raw) }, () => NS.readSets(raw)));
for (const v of ['ab:c@1', 'x', '', 'a b', 'é', 'a'.repeat(800), 'a'.repeat(801), 5, null, 'a|b?c/d-e~f#g_h.i']) C('goodLine', { v: un(v) }, () => (typeof v === 'string' && /^[A-Za-z0-9_.:@~#|?/-]{1,800}$/.test(v)));
C('consts', {}, () => ({ MAX_SUBS: SUB.MAX_SUBS, WELD_STANDARDS: GDT.WELD_STANDARDS, MAX_EXTRA_ROWS: BOM.MAX_EXTRA_ROWS, EXTRA_TEXT: BOM.EXTRA_TEXT, CUT_SHAPES: CUT.CUT_SHAPES, MAX_CUTS: CUT.MAX_CUTS, MAX_SIZE: CUT.MAX_SIZE, MAX_MOUNTS: MNT.MAX_MOUNTS, DEPTHS: MNT.DEPTHS, LIMITS: TK.LIMITS, MAX_DRAWINGS: DS.MAX_DRAWINGS, MAX_SETS: NS.MAX_SETS, SEL_NAME_MAX: NS.NAME_MAX, MAX_ITEMS: NS.MAX_ITEMS }));
console.log(JSON.stringify({ cases }));
