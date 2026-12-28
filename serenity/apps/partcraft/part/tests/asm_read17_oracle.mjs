// Node oracle for file-info.js, work-time.js (cleanWorked), pptx-choices.js, export-on-save.js (cleanExportOnSave), asm-order-read.js,
// asm-text-notes.js and addons/addon-data.js (0.17.0).
//   node tests/asm_read17_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/asm_read17_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const FI = await import(url('file-info.js'));
const WT = await import(url('work-time.js'));
const PP = await import(url('pptx-choices.js'));
const EX = await import(url('export-on-save.js'));
const OR = await import(url('asm-order-read.js'));
const NT = await import(url('asm-text-notes.js'));
const AD = await import(url('addons/addon-data.js'));
const cases = [];
const jsonable = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : jsonable(v) }; } catch (e) { return { err: String(e && e.message) }; } };
const C = (op, args, fn) => cases.push({ op, args, out: run(fn) });
const U = '$undefined';
const un = (v) => (v === undefined ? U : v);

for (const v of [1, 2.5, 0, -1, 360000000, 360000001, '5', null, undefined, NaN, 1e9, true, 99999]) { C('cleanWorked', { v: un(v) }, () => WT.cleanWorked(v)); C('cleanPlates', { v: un(v) }, () => FI.cleanPlates(v)); }
const desc = ['hello', '', 'a\r\nb\rc\n', '\n\n  x  \n\n', '\u0001x\u0008y\tz\u000b\u009f', 'x'.repeat(2500), '  ', '\n \n', 'a\u2028', 'a \u00a0', 'é'.repeat(2001), '😀'.repeat(1001), '\r\n\r\nx', 5, null, undefined, ['a'], 'a\u007fb\u0080'];
desc.forEach((v) => C('cleanDescription', { v: un(v) }, () => FI.cleanDescription(v)));
const created = ['2026-12-28T10:20:30Z', '2026-12-28T10:20Z', '2026-12-28T10:20:30.5Z', '2026-12-28T10:20:30.123456Z', '2026-12-28T10:20:30.1234567Z', '2026-12-28T10:20:30+02:00', '2026-12-28T10:20:30-05:30', '2026-12-28T24:00:00Z', '2026-12-28T24:00:01Z', '2026-12-28T24:01Z', '2026-12-28T25:00Z', '2026-02-30T00:00Z', '2026-02-29T00:00Z', '2024-02-29T00:00Z', '2026-13-01T00:00Z', '2026-00-10T00:00Z', '2026-12-00T00:00Z', '2026-12-32T00:00Z', '2026-04-31T00:00Z', '2026-12-28T10:60Z', '2026-12-28T10:20:60Z', '2026-12-28T10:20:30+24:00', '2026-12-28T10:20:30+23:59', '2026-12-28T10:20:30+00:60', '0000-01-01T00:00Z', '0001-01-01T00:00:00Z', '9999-12-31T23:59:59.999Z', '1969-12-31T23:59:59Z', '1900-02-28T12:00Z', '2026-12-28T10:20:30', '2026-12-28 10:20:30Z', '2026-12-28', '', 'x', 5, null, undefined, '2026-12-28T10:20:30.Z', '2026-12-28T10:20:30z', ' 2026-12-28T10:20:30Z', '2026-12-28T10:20:30Z\n', '2100-02-29T00:00Z', '2000-02-29T00:00Z', '1600-03-01T00:00Z', '2026-12-28T10:20:30.001+00:00', '2026-12-28T00:00:00-00:00', '0000-01-01T00:00+01:00', '9999-12-31T23:59:59.999-01:00'];
created.forEach((v) => C('cleanCreated', { v: un(v) }, () => FI.cleanCreated(v)));
const infos = [{ created: '2026-12-28T10:20:30Z', description: ' hi \n', workedSeconds: 12 }, { created: 'bad', description: 5, workedSeconds: 0 }, {}, null, undefined, { workedSeconds: 1.5, description: '\n\n' }, { description: 'x', created: '2026-12-28T10:20:30.5+01:00' }];
infos.forEach((j) => C('readInfo', { j: un(j) }, () => { const d = { name: 'x' }; FI.readInfo(j, d); return d; }));

const deck = [null, undefined, [], 5, 'x', {}, { views: ['iso', 'front', 'bogus', 'current', 'front'] }, { views: 'x' }, { views: [] }, { section: true, plane: 'front', facts: false, parameters: 0, parts: false }, { plane: 'bogus' }, { shape: '4:3' }, { shape: '3:2' }, { size: 199 }, { size: 200 }, { size: 1600 }, { size: 1601 }, { size: 500.5 }, { size: '500' }, { title: 't'.repeat(300), subtitle: 's'.repeat(300), notes: 'n'.repeat(5000) }, { title: 5, subtitle: null, notes: ['x'] }, { views: ['top', 'top'], size: 1000, title: 'T' }, { title: '😀'.repeat(150) }];
deck.forEach((j) => C('cleanDeckChoices', { j: un(j) }, () => PP.cleanDeckChoices(j)));
const eos = [null, undefined, [], 5, {}, { on: true }, { on: true, formats: ['step'] }, { on: true, formats: ['dwg', 'step', 'bogus', 'step', 'pdf'] }, { on: 1, formats: ['stl'] }, { formats: 'step', on: true }, { on: true, formats: ['3mf'], pattern: '{name}-{sheet}' }, { formats: ['stl'], pattern: ' a/b\\c {name} ' }, { formats: ['stl'], pattern: 'nope' }, { formats: ['stl'], pattern: '' }, { formats: ['stl'], pattern: '{sheet}' }, { formats: ['stl'], pattern: 'x'.repeat(200) + '{name}' }, { formats: ['stl'], pattern: '{name}\u0001\u0002' }, { formats: ['stl'], pattern: 5 }, { formats: ['stl'], when: 'status' }, { formats: ['stl'], when: 'released' }, { formats: ['stl'], when: 'save' }, { formats: ['stl'], when: 'bogus' }, { formats: ['stl'], cutThreads: true }, { formats: ['stl'], cutThreads: true, threadClearance: 0.2 }, { formats: ['stl'], cutThreads: true, threadClearance: 5 }, { formats: ['stl'], cutThreads: true, threadClearance: 5.1 }, { formats: ['stl'], cutThreads: true, threadClearance: -0.1 }, { formats: ['stl'], cutThreads: true, threadClearance: '1' }, { formats: ['stl'], cutThreads: 1, threadClearance: 1 }, { on: true, formats: ['step', 'stl', '3mf', 'pdf', 'dxf', 'dwg'], pattern: '{name}', when: 'status', cutThreads: true, threadClearance: 0 }, { formats: ['stl'], pattern: '\u00a0{name}\u00a0' }];
eos.forEach((j) => C('cleanExportOnSave', { v: un(j) }, () => EX.cleanExportOnSave(j)));
const ids = ['i1', 'i2', 'i3', 'i4', 'i123456789'];
const ordIn = [null, undefined, [], 5, {}, { edited: false, steps: [] }, { edited: true }, { edited: true, steps: 'x' }, { edited: true, steps: [] }, { edited: true, steps: [{ adds: ['i1'] }] }, { edited: true, steps: [{ adds: ['i1', 'i1', 'i9', 5, 'x', 'i2'], fasteners: ['i3', 'i2', 'i4'] }] },
  { edited: true, steps: [{ adds: ['i1'] }, { adds: ['i1'], fasteners: [] }, { adds: ['i2'], fasteners: ['i1'] }] }, { edited: true, steps: [{ adds: ['i1'], sub: 'g12', loose: true, how: 'snap', title: '  Step \u0001 one  ', note: 'a\u0001b\nc' }] },
  { edited: true, steps: [{ adds: ['i1'], sub: 'G1' }, { adds: ['i2'], sub: 'g', how: 'bogus', loose: 1, title: '', note: '   ' }, { adds: ['i3'], title: 5, note: 5 }] }, { edited: true, steps: [null, 5, 'x', [], [1], { adds: ['i4'] }] },
  { edited: true, steps: [{ adds: ['i1'], title: 'x'.repeat(200), note: 'n'.repeat(3000) }] }, { edited: true, steps: [{ adds: ['i1'], how: 'screws' }, { adds: ['i2'], how: 'hinge', sub: 'a123456789' }, { adds: ['i3'], sub: 'a1234567890' }] }, { edited: true, steps: [{ adds: 'i1', fasteners: { 0: 'i2' } }] }, { edited: true, steps: [{ adds: ['i123456789', 'i1234567890'] }] },
  { edited: true, steps: Array.from({ length: 600 }, (_, k) => ({ adds: [`i${k + 1}`] })), many: 1 }];
ordIn.forEach((raw) => C('readOrder', { raw: un(raw), ids: [...ids] }, () => OR.readOrder(raw, new Set(ids))));
C('readOrder', { many: 'steps600' }, () => { const all = Array.from({ length: 600 }, (_, k) => `i${k + 1}`); const r = OR.readOrder({ edited: true, steps: all.map((a) => ({ adds: [a] })) }, new Set(all)); return { n: r.steps.length, last: r.steps.at(-1) }; });
C('readOrder', { many: 'adds6000' }, () => { const all = Array.from({ length: 6000 }, (_, k) => `i${k + 1}`); const r = OR.readOrder({ edited: true, steps: [{ adds: all }] }, new Set(all)); return { n: r.steps[0].adds.length }; });
const notes = [null, undefined, [], 5, 'x', {}, { i1: { lead: ['# hi'] } }, { i1: { lead: ['not a comment', '', '  ', '  # x', '#y\u0001'], trail: '# tail' } }, { i1: { trail: 'code' } }, { i1: { trail: '' } }, { i1: { lead: [] } }, { i1: 5, j2: null, a3: [], m4: { lead: ['#'] }, h5: { lead: ['#'] } }, { ms12: { lead: ['#a'] }, g3: { lead: ['#b'] }, 'g3/end': { lead: ['#c'] }, '\nend': { lead: ['#d'] }, 'g3/en': { lead: ['#e'] }, ms: { lead: ['#f'] }, x1: { lead: ['#g'] }, I1: { lead: ['#h'] }, i1234567890: { lead: ['#i'] }, i123456789: { lead: ['#j'] } },
  { i1: { lead: [5, null, '#a', undefined, ['#b']] } }, { i1: { lead: '# x' } }, { i1: { lead: Array.from({ length: 600 }, (_, k) => `# ${k}`) } }, { i1: { lead: ['# ' + 'x'.repeat(2100)], trail: '# ' + 'y'.repeat(2100) } }, { 1: { lead: ['#z'] }, i1: { lead: ['#a'] } }];
notes.forEach((raw) => C('readAsmCodeNotes', { raw: un(raw) }, () => NT.readAsmCodeNotes(raw)));
const addon = [null, undefined, [], 5, {}, { 'safety-file': { a: 1 } }, { Safety: { a: 1 } }, { '-x': { a: 1 } }, { 'a-': { a: 1 } }, { a: [] }, { a: 5 }, { a: null }, { a: 'x' }, { a: { n: { deep: [1, 2, { z: null }] } } }, { ['a'.repeat(41)]: { a: 1 }, ['a'.repeat(42)]: { a: 1 } }, { '9x': { a: 1 }, 'a_b': { a: 1 }, 'a b': { a: 1 } }, Object.fromEntries(Array.from({ length: 25 }, (_, k) => [`a${k}`, { k }])), { 1: { a: 1 }, b: { a: 2 } }, { a: { s: '\u2028é😀' } }];
addon.forEach((raw) => C('readAddonData', { raw: un(raw) }, () => AD.readAddonData(raw)));
C('readAddonData', { big: 3999980 }, () => { const r = AD.readAddonData({ a: { s: 'x'.repeat(3999980) }, b: { s: 'x'.repeat(4000000) }, c: { n: 1 } }); return { keys: Object.keys(r), la: JSON.stringify(r.a).length }; });
C('consts', {}, () => ({ DESCRIPTION_MAX: FI.DESCRIPTION_MAX, PLATES_MAX: FI.PLATES_MAX, WORKED_MAX: WT.WORKED_MAX, FORMATS: EX.FORMATS, WHEN: EX.WHEN, DEFAULT_PATTERN: EX.DEFAULT_PATTERN, MAX_STEPS: OR.MAX_STEPS, HOW_CHOICES: OR.HOW_CHOICES, DATA_LIMITS: AD.DATA_LIMITS }));
console.log(JSON.stringify({ cases }));
