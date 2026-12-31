// Node oracle for prop-codes.js, part-props.js and qrcode.js (0.17.0): {codes} in words, worked-out properties, a part's own fields
// (read, add, set, rename, kind, choices, move, remove, template files, standard names), and the QR code feature's data (names in the
// text, facts, problems, rectangles, file reader, dependencies). The encoder's answers are saved with the cases (the Rust side takes an
// encoder from its caller).
//   node tests/oracle_js/part_props.mjs <partcraft-0.17.0>/app > tests/data/part_props_oracle.json
import { pathToFileURL, fileURLToPath } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const here = path.dirname(fileURLToPath(import.meta.url));
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const strings = { ...JSON.parse(readFileSync(path.join(here, '../../lang/en.json'), 'utf8')), ...JSON.parse(readFileSync(path.join(here, '../../lang/0.14.0/en.json'), 'utf8')) };
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings });
const PC = await import(url('prop-codes.js'));
const PP = await import(url('part-props.js'));
const QC = await import(url('qrcode.js'));
const QE = await import(url('qr-encode.js'));

const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? (Number.isNaN(v) ? 'NaN' : v > 0 ? 'Inf' : '-Inf') : v))));
const cases = [];
const K = (op, input, fn) => { let out; try { out = { ok: J(fn()) }; } catch (e) { out = { err: String(e && e.message) }; } cases.push({ op, input: J(input), out }); };
const clone = (x) => JSON.parse(JSON.stringify(x));
// parts are saved once, in a table, and a case names its part by place
const PARTS = [], partIds = new Map();
const pid = (part) => { const k = JSON.stringify(part); if (!partIds.has(k)) { partIds.set(k, PARTS.length); PARTS.push(part); } return partIds.get(k); };

// ---------------------------------------------------------------------------------------------- prop-codes
const table = { a: 'A', b: '', n: 5, 'x y': 'XY', dia: 'D!', free: 'F!', 'q{': 'Q', s: 'a\\b{c}' };
const look = (inside) => table[inside];
const texts = ['', 'plain', '{a}', '{a}{b}', '{b}', '{n}', '{zz}', 'x {a} y {x y} z', '{a', 'a}', '{{a}}', '{a{b}}', '{ {a} }', '{dia}x{sdia}', '{free}', '\\{a\\}', '\\{a}', '{a\\}', '{s}', 'ab {q{}', '{}', 'Ø{a}Ø', '{a}\n{b}'];
for (const text of texts) { K('fillCodes', { text }, () => PC.fillCodes(text, look)); K('fillNote', { text }, () => PC.fillNote(text, look)); }

const units = [undefined, { unit: 'mm' }, { unit: 'mm', places: 2 }, { unit: 'mm', dual: true }, { unit: 'in' }, { unit: 'in', places: 3 }, { unit: 'in', style: 'fraction', step: 16 }, { unit: 'in', style: 'fraction', step: 4, places: 2 },
  { unit: 'ftin' }, { unit: 'ftin', style: 'fraction', step: 8 }, { unit: 'ftin', places: 1 }, { unit: 'cm' }, { unit: 'm', places: 2 }, { unit: 'ft' }, { unit: 'ft', places: 3 }, { unit: 'own', name: 'hand', mark: 'hand', mm: 200 }, { unit: 'bad' }];
const mkPart = (extra = {}) => ({
  params: { vars: [{ name: 'W', expr: '25.4*3' }, { name: 'H', expr: 'W/2' }, { name: 'N', expr: '4' }, { name: 'A', expr: '30 deg' }, { name: 'T', expr: '0.123456789' }, { name: 'B', expr: '12' }, { name: 'Z', expr: '1/0' }],
    links: [{ target: 'f1.count', expr: 'N' }, { target: 'f2.twistAngle', expr: 'B' }, { target: 'f3.depth', expr: 'W' }] },
  ...extra,
});
for (const sizeUnits of units) for (const name of ['W', 'H', 'N', 'A', 'T', 'B', 'Z', 'nope']) {
  const part = mkPart(sizeUnits ? { sizeUnits } : {});
  K('paramText', { part: pid(part), name }, () => PC.paramText(part, name));
}
K('paramText', { part: pid({}), name: 'W' }, () => PC.paramText({}, 'W'));
K('paramText', { part: pid({ params: { vars: [] } }), name: 'W' }, () => PC.paramText({ params: { vars: [] } }, 'W'));
for (const u of units) { const part = mkPart(); K('paramText', { part: pid(part), name: 'W', units: u === undefined ? null : u }, () => PC.paramText(part, 'W', u ?? null)); }
{ const part = { params: { vars: [{ name: 'W', expr: '10', measure: { kind: 'angle' } }, { name: 'X', expr: '2 rad' }, { name: 'Y', expr: '7' }], links: [{ target: 'a.taper', expr: ' Y ' }, { target: 'a.Angle', expr: 'W' }] } };
  for (const name of ['W', 'X', 'Y']) K('paramText', { part: pid(part), name }, () => PC.paramText(part, name)); }

const fld = (id, name, kind, value, more = {}) => ({ id, name, kind, value, ...more });
const propParts = [
  { props: { fields: [fld('u1', 'Width', 'formula', '{W} wide'), fld('u2', 'Both', 'formula', '{prop:Width} and {H} and {W*2}'), fld('u3', 'Yes', 'yesno', true), fld('u4', 'Flag', 'formula', '{Yes}/{prop:yes}'), fld('u5', 'Loop', 'formula', '{prop:Loop2}'), fld('u6', 'Loop2', 'formula', 'x{prop:Loop}'), fld('u7', 'Self', 'formula', '{Self}'), fld('u8', 'Num', 'number', 3.5), fld('u9', 'Txt', 'text', 'hello'), fld('u10', 'Mix', 'formula', '{Num}+{Txt}+{N}+{A}+{T}+{nothing}+{1+}'), fld('u11', 'Long', 'formula', '{Txt}'.repeat(80)), fld('u12', 'Case', 'formula', '{ width } {PROP:Width} { prop: Num }')] }, ...mkPart() },
  { props: { fields: [fld('u1', 'A', 'formula', '{B}{B}'), fld('u2', 'B', 'formula', '{C}{C}'), fld('u3', 'C', 'formula', '{D}{D}'), fld('u4', 'D', 'formula', 'z')] }, ...mkPart({ sizeUnits: { unit: 'in', places: 2 } }) },
  { props: { fields: [fld('u1', 'Len', 'formula', '{W} / {H} / {N} / {A}')] }, ...mkPart({ sizeUnits: { unit: 'ftin', style: 'fraction', step: 16 } }) },
  { props: { fields: [fld('u1', 'Len', 'formula', '{W} / {H}')] }, ...mkPart({ sizeUnits: { unit: 'cm' } }) },
  { props: { fields: [fld('u1', 'Len', 'formula', '{W} / {H}')] }, ...mkPart({ sizeUnits: { unit: 'own', name: 'hand', mark: 'hand', mm: 200 } }) },
  { props: { fields: [fld('u1', 'Part number', 'text', 'PN-7'), fld('u2', 'Description', 'formula', 'A {W} thing'), fld('u3', 'revision', 'text', 'C')] }, ...mkPart() },
  { props: { fields: [fld('u1', 'Description', 'yesno', true), fld('u2', 'Pick', 'pick', 'b', { choices: ['a', 'b'] })] } },
];
propParts.forEach((part, pi) => part.props.fields.forEach((f, fi) => K('valueTextOf', { part: pid(part), field: fi }, () => PC.valueTextOf(part, part.props.fields[fi]))));
for (const [pi, part] of propParts.entries()) for (const inside of ['prop:Width', 'prop: width', 'param:W', 'param: H', 'param:nope', 'W', 'prop:nope', 'param:N', '']) for (const u of [null, { unit: 'in' }, { unit: 'mm', places: 1 }])
  K('partLookup', { part: pid(part), inside, units: u }, () => PC.partLookup(part, u)(inside));
for (const key of ['number', 'description', 'revision']) for (const part of propParts) K('standardText', { part: pid(part), key }, () => PP.standardText(part, key));

// ---------------------------------------------------------------------------------------------- part-props
for (const s of ['2024-02-29', '2023-02-29', '2000-02-29', '1900-02-29', '0000-02-29', '2024-13-01', '2024-00-10', '2024-04-31', '2024-04-30', '2024-1-01', '24-01-01', '2024-01-00', '2024-12-31', 'abcd-ef-gh', '2024-01-011', '']) K('isDate', { s }, () => PP.isDate(s));
const raws = [
  null, undefined, 5, [], {}, { fields: 3 }, { fields: [] }, { fields: [5] }, { fields: [null] }, { fields: [{}] }, { fields: [{ name: '' }] }, { fields: [{ name: 'A' }] }, { fields: [{ name: 'A', kind: 'blob' }] },
  { fields: [{ name: 'A', kind: 'text' }, { name: 'a', kind: 'text' }] }, { fields: [{ name: 'x'.repeat(41), kind: 'text' }] }, { fields: [{ name: 'x'.repeat(40), kind: 'text', value: 'v' }] },
  { fields: [{ name: ' Név\u0001 ', kind: 'text', value: ' \u0002abc ' }] }, { fields: [{ name: 'T', kind: 'text', value: 't'.repeat(201) }] }, { fields: [{ name: 'T', kind: 'text', value: 't'.repeat(200) }] }, { fields: [{ name: 'T', kind: 'text', value: 5 }] },
  { fields: [{ name: 'N', kind: 'number', value: '12.5' }, { name: 'N2', kind: 'number', value: ' -1e3 ' }, { name: 'N3', kind: 'number', value: '' }, { name: 'N4', kind: 'number', value: null }, { name: 'N5', kind: 'number' }, { name: 'N6', kind: 'number', value: '.5' }, { name: 'N7', kind: 'number', value: '5.' }, { name: 'N8', kind: 'number', value: 7 }] },
  { fields: [{ name: 'N', kind: 'number', value: '1,5' }] }, { fields: [{ name: 'N', kind: 'number', value: 'abc' }] }, { fields: [{ name: 'N', kind: 'number', value: '1e999' }] }, { fields: [{ name: 'N', kind: 'number', value: '0x10' }] }, { fields: [{ name: 'N', kind: 'number', value: true }] }, { fields: [{ name: 'N', kind: 'number', value: '+.5e-2' }] }, { fields: [{ name: 'N', kind: 'number', value: '.e5' }] },
  { fields: [{ name: 'Y', kind: 'yesno', value: true }, { name: 'Y2', kind: 'yesno' }] }, { fields: [{ name: 'Y', kind: 'yesno', value: 'yes' }] },
  { fields: [{ name: 'D', kind: 'date', value: '2024-02-29' }, { name: 'D2', kind: 'date', value: '' }] }, { fields: [{ name: 'D', kind: 'date', value: '2024-02-30' }] },
  { fields: [{ name: 'P', kind: 'pick', choices: ['a', ' b ', '', 'c'], value: 'b' }] }, { fields: [{ name: 'P', kind: 'pick', choices: ['a'], value: 'zz' }] }, { fields: [{ name: 'P', kind: 'pick', choices: ['a'], value: 'zz', stale: true }] }, { fields: [{ name: 'P', kind: 'pick', choices: ['a'], value: 'a', stale: true }] },
  { fields: [{ name: 'P', kind: 'pick', value: '' }] }, { fields: [{ name: 'P', kind: 'pick', choices: 'a' }] }, { fields: [{ name: 'P', kind: 'pick', choices: [5] }] }, { fields: [{ name: 'P', kind: 'pick', choices: ['a', 'A'] }] }, { fields: [{ name: 'P', kind: 'pick', choices: ['x'.repeat(61)] }] },
  { fields: [{ name: 'P', kind: 'pick', choices: Array.from({ length: 61 }, (_, i) => 'c' + i) }] }, { fields: [{ name: 'P', kind: 'pick', choices: null, value: '' }] },
  { fields: [{ name: 'F', kind: 'formula', value: '{W} mm' }] },
  { fields: [{ id: 'u5', name: 'A', kind: 'text' }, { id: 'u5', name: 'B', kind: 'text' }, { name: 'C', kind: 'text' }, { id: 'u1', name: 'D', kind: 'text' }, { id: 'x1', name: 'E', kind: 'text' }, { id: 'u0', name: 'F', kind: 'text' }, { id: 'u1234567', name: 'G', kind: 'text' }, { id: 'u123456', name: 'H', kind: 'text' }] },
  { fields: Array.from({ length: 100 }, (_, i) => ({ name: 'f' + i, kind: 'text' })) }, { fields: Array.from({ length: 101 }, (_, i) => ({ name: 'f' + i, kind: 'text' })) },
];
for (const raw of raws) K('readProps', { raw }, () => PP.readProps(raw));

// scripted changes on a part: each step answers the field or the refusal, and the part's props after
const runSteps = (name, steps, start = {}) => {
  const part = clone(start), out = [];
  for (const s of steps) {
    let r;
    try {
      if (s.op === 'add') r = { field: clone(PP.addField(part, s.spec)) };
      else if (s.op === 'setValue') r = { field: clone(PP.setValue(part, s.id, s.value)) };
      else if (s.op === 'rename') r = { field: clone(PP.renameField(part, s.id, s.name)) };
      else if (s.op === 'setKind') r = { field: clone(PP.setKind(part, s.id, s.kind)) };
      else if (s.op === 'setChoices') r = { field: clone(PP.setChoices(part, s.id, s.list)) };
      else if (s.op === 'move') r = { moved: PP.moveField(part, s.id, s.delta) };
      else if (s.op === 'remove') r = { removed: PP.removeField(part, s.id) };
      else if (s.op === 'load') r = { loaded: PP.loadTemplate(part, s.fields) };
    } catch (e) { r = { err: e.message }; }
    out.push({ r, props: clone(part.props ?? null) });
  }
  return out;
};
const stepSets = [
  [{ op: 'add', spec: { name: 'Part number' } }, { op: 'add', spec: { name: 'part NUMBER' } }, { op: 'add', spec: { name: 'Qty', kind: 'number' } }, { op: 'add', spec: { name: 'Pick', kind: 'pick', choices: ['a', 'b', ' '] } }, { op: 'add', spec: { name: 'Bad', kind: 'zzz' } },
    { op: 'add', spec: { name: '' } }, { op: 'add', spec: {} }, { op: 'add', spec: { name: 'Pick2', kind: 'pick', choices: 'x' } }, { op: 'add', spec: { name: 'Yes', kind: 'yesno' } }, { op: 'add', spec: { name: 'Day', kind: 'date' } }, { op: 'add', spec: { name: 'Wk', kind: 'formula' } }],
  [{ op: 'add', spec: { name: 'A' } }, { op: 'add', spec: { name: 'B', kind: 'number' } }, { op: 'setValue', id: 'u1', value: 'text' }, { op: 'setValue', id: 'u1', value: 5 }, { op: 'setValue', id: 'u2', value: '3.5' }, { op: 'setValue', id: 'u2', value: 'x' }, { op: 'setValue', id: 'u2', value: '' }, { op: 'setValue', id: 'u9', value: 'x' },
    { op: 'rename', id: 'u1', name: 'B' }, { op: 'rename', id: 'u1', name: 'a' }, { op: 'rename', id: 'u1', name: ' Name ' }, { op: 'rename', id: 'u1', name: '' }, { op: 'rename', id: 'u7', name: 'zz' },
    { op: 'setKind', id: 'u1', kind: 'number' }, { op: 'setKind', id: 'u1', kind: 'pick' }, { op: 'setKind', id: 'u1', kind: 'pick' }, { op: 'setChoices', id: 'u1', list: ['hello', 'x'] }, { op: 'setChoices', id: 'u1', list: ['x'] }, { op: 'setChoices', id: 'u2', list: ['x'] }, { op: 'setChoices', id: 'u1', list: 5 },
    { op: 'setValue', id: 'u1', value: 'x' }, { op: 'setValue', id: 'u1', value: 'q' }, { op: 'setKind', id: 'u1', kind: 'yesno' }, { op: 'setValue', id: 'u1', value: true }, { op: 'setKind', id: 'u1', kind: 'text' }, { op: 'setKind', id: 'u1', kind: 'nope' },
    { op: 'setKind', id: 'u2', kind: 'date' }, { op: 'setKind', id: 'u2', kind: 'text' }, { op: 'setValue', id: 'u2', value: 'abc' }, { op: 'setKind', id: 'u2', kind: 'number' }, { op: 'setKind', id: 'u2', kind: 'formula' }],
  [{ op: 'add', spec: { name: 'A' } }, { op: 'add', spec: { name: 'B' } }, { op: 'add', spec: { name: 'C' } }, { op: 'move', id: 'u1', delta: 1 }, { op: 'move', id: 'u1', delta: -1 }, { op: 'move', id: 'u3', delta: 1 }, { op: 'move', id: 'u3', delta: -2 }, { op: 'move', id: 'zz', delta: 1 },
    { op: 'remove', id: 'u2' }, { op: 'remove', id: 'u2' }, { op: 'add', spec: { name: 'D' } }, { op: 'remove', id: 'u1' }, { op: 'remove', id: 'u3' }, { op: 'remove', id: 'u4' }],
  [{ op: 'add', spec: { name: 'Pick', kind: 'pick', choices: ['a', 'b'] } }, { op: 'setValue', id: 'u1', value: 'b' }, { op: 'setValue', id: 'u1', value: 'c' }, { op: 'setChoices', id: 'u1', list: ['a'] }, { op: 'setValue', id: 'u1', value: 'b' }, { op: 'setValue', id: 'u1', value: 'b' }, { op: 'setChoices', id: 'u1', list: ['a', 'b'] }, { op: 'setValue', id: 'u1', value: 'a' }],
  [{ op: 'load', fields: [{ name: 'A', kind: 'text' }, { name: 'B', kind: 'pick', choices: ['x'] }, { name: 'a', kind: 'number' }] }, { op: 'load', fields: [{ name: 'B', kind: 'pick', choices: ['y', 'z'] }, { name: 'A', kind: 'text' }, { name: 'C', kind: 'number' }] }, { op: 'load', fields: [{ name: 'B', kind: 'pick', choices: ['y', 'z'] }] },
    { op: 'load', fields: [{ name: 'B', kind: 'text' }] }, { op: 'load', fields: [] }, { op: 'load', fields: [{ name: 'B', kind: 'pick', choices: 'bad' }] }],
  [{ op: 'load', fields: Array.from({ length: 101 }, (_, i) => ({ name: 'f' + i, kind: 'text' })) }, { op: 'load', fields: [{ name: 'extra', kind: 'text' }, { name: 'f1', kind: 'text' }] }],
];
stepSets.forEach((steps) => K('steps', { steps }, () => runSteps('x', steps)));
K('steps', { steps: stepSets[1], start: { props: { fields: [fld('u3', 'Old', 'text', 'v')] } } }, () => runSteps('x', stepSets[1], { props: { fields: [fld('u3', 'Old', 'text', 'v')] } }));
// the 100-field limit for add
K('steps', { steps: [{ op: 'add', spec: { name: 'one more' } }], start: { props: { fields: Array.from({ length: 100 }, (_, i) => fld('u' + (i + 1), 'f' + i, 'text', '')) } } }, () => runSteps('x', [{ op: 'add', spec: { name: 'one more' } }], { props: { fields: Array.from({ length: 100 }, (_, i) => fld('u' + (i + 1), 'f' + i, 'text', '')) } }));

const propsSets = [null, {}, { fields: [] }, { fields: [fld('u1', 'A', 'text', 'v'), fld('u2', 'P', 'pick', 'a', { choices: ['a', 'b "q"'] }), fld('u3', 'N', 'number', 2), fld('u4', 'Pé', 'formula', '{W}')] }, { fields: [fld('u1', 'E', 'pick', '', { choices: [] })] }];
for (const props of propsSets) { K('propsTemplate', { props }, () => PP.propsTemplate(props)); }
const tmpl = (o) => JSON.stringify(o);
const texts2 = [PP.propsTemplate(propsSets[3]), PP.propsTemplate(propsSets[4]), PP.propsTemplate(null), '\ufeff' + PP.propsTemplate(propsSets[3]), '', 'not json', '5', 'null', '[]', tmpl({ cadcraft: 'other', v: 1, fields: [] }), tmpl({ cadcraft: 'part-property-fields', v: 2, fields: [] }), tmpl({ cadcraft: 'part-property-fields', v: 1 }), tmpl({ cadcraft: 'part-property-fields', v: 1, fields: [5] }),
  tmpl({ cadcraft: 'part-property-fields', v: 1, fields: [{ name: 'A', kind: 'text', value: 'ignored', id: 'u9' }, { name: 'B', kind: 'pick', choices: ['x', 'y'], value: 'x' }] }), tmpl({ cadcraft: 'part-property-fields', v: 1, fields: [{ name: 'A', kind: 'bad' }] }), tmpl({ cadcraft: 'part-property-fields', v: 1.0, fields: [{ name: 'A', kind: 'number' }] })];
for (const text of texts2) K('readTemplate', { text }, () => PP.readTemplate(text));
for (const f of [fld('u1', 'Y', 'yesno', true), fld('u1', 'Y', 'yesno', false), fld('u1', 'N', 'number', 4), fld('u1', 'T', 'text', 'hi'), fld('u1', 'T', 'text', '')]) K('valueText', { f }, () => PP.valueText(f));

// ---------------------------------------------------------------------------------------------- qrcode
const qrParts = [
  { features: [], params: { vars: [{ name: 'Serial', expr: '1234' }, { name: 'W', expr: '10/3' }, { name: 'Big', expr: '1e21' }], links: [] }, props: { fields: [fld('u1', 'serial', 'text', 'S-9'), fld('u2', 'Empty', 'text', ''), fld('u3', 'Yes', 'yesno', true), fld('u4', 'No', 'yesno', false), fld('u5', 'Calc', 'formula', 'n={Serial}'), fld('u6', 'Num', 'number', 2.5), fld('u7', 'Pé', 'text', 'ü')] } },
  { features: [{ type: 'qrcode', text: 'x {Serial}' }] },
  { features: [{ type: 'box' }, { type: 'qrcode', text: 'plain' }] },
  { features: [{ type: 'box' }] },
];
const qtexts = ['', 'plain', 'a {Serial} b', '{Serial}{W}', '{W}', '{Big}', '{serial}', '{SERIAL}', '{Empty}', '{Yes} {No}', '{Calc}', '{Num}', '{Pé}', '{Missing} {Serial} {Missing2}', '{1abc}', '{_x}', '{é}', '{}', '{a b}', '{' + 'x'.repeat(40) + '}', '{' + 'x'.repeat(41) + '}', '{x{Serial}}', '{Serial', 'Serial}', '{ Serial }', '{中文}'];
for (const text of qtexts) { K('usesNames', { text }, () => QC.usesNames(text)); for (const part of qrParts.slice(0, 1)) K('qrcodeText', { text, part: pid(part) }, () => QC.qrcodeText(text, part)); }
K('qrcodeText', { text: '{Serial}', part: pid({}) }, () => QC.qrcodeText('{Serial}', {}));
K('qrcodeText', { text: '{Serial}', part: pid({ props: { fields: [fld('u1', 'serial', 'text', 'q')] } }) }, () => QC.qrcodeText('{Serial}', { props: { fields: [fld('u1', 'serial', 'text', 'q')] } }));
for (const part of qrParts) { K('codeNamesUsed', { part: pid(part) }, () => QC.codeNamesUsed(part)); K('usesQrcode', { part: pid(part) }, () => QC.usesQrcode(part)); }

const baseQr = () => ({ plane: { kind: 'base', name: 'top' }, at: [0, 0], angle: 0, text: 'https://example.com', ecc: 'M', size: 25, depth: 0.6, op: 'add', quiet: false, nozzle: 0.4, lines: 2 });
const vary = (o) => ({ ...baseQr(), ...o });
const long = (n) => 'x'.repeat(n);
const feats = [
  baseQr(), vary({ quiet: true }), vary({ text: 'A' }), vary({ ecc: 'L', text: long(200) }), vary({ ecc: 'H', text: long(100) }), vary({ ecc: 'Q', text: long(150), size: 60 }), vary({ text: long(400), ecc: 'L' }), vary({ text: long(500), ecc: 'L' }), vary({ text: long(271), ecc: 'L' }), vary({ text: long(272), ecc: 'L' }), vary({ text: long(1001), ecc: 'L' }),
  vary({ text: 'é€😀' }), vary({ text: '' }), vary({ text: 5 }), vary({ text: undefined }), vary({ ecc: 'Z' }), vary({ op: 'bump' }), vary({ size: 0 }), vary({ size: 0.05 }), vary({ size: 1e5 }), vary({ depth: 0 }), vary({ depth: 2000 }), vary({ nozzle: 0 }), vary({ nozzle: 11 }), vary({ lines: 0 }), vary({ lines: 11 }), vary({ lines: 2.5 }),
  vary({ angle: 4000 }), vary({ angle: -3600 }), vary({ angle: 'x' }), vary({ size: 5 }), vary({ size: 10, nozzle: 0.5, lines: 3 }), vary({ size: 20, quiet: true, nozzle: 0.6, lines: 3 }), vary({ size: 25.4, quiet: true, nozzle: 0.4, lines: 2 }), vary({ size: 12, text: 'WIFI:T:WPA;S:net;P:pw;;', ecc: 'H', nozzle: 0.2 }),
];
const encCache = {};
const enc = (text, ecc) => { const key = JSON.stringify([text, ecc]); if (!encCache[key]) { const q = QE.encodeQr(text, { ecc }); encCache[key] = { text, ecc, ok: q.ok, max: q.max ?? 0, version: q.version ?? 0, size: q.size ?? 0, bytes: q.bytes ?? 0, modules: q.ok ? Array.from(q.modules).join('') : '' }; } return encCache[key]; };
for (const f of feats) {
  const t = typeof f.text === 'string' ? f.text : '';
  if (typeof f.text === 'string') for (const e of ['L', 'M', 'Q', 'H']) if (e === f.ecc) enc(f.text, f.ecc);
  K('qrcodeProblem', { f }, () => QC.qrcodeProblem(f));
  if (typeof f.text === 'string' && f.text.length && f.text.length <= 1000) { K('qrcodeFacts', { f }, () => QC.qrcodeFacts(f)); if (QE.encodeQr(f.text, { ecc: f.ecc }).ok && ['L', 'M', 'Q', 'H'].includes(f.ecc)) for (const grow of [0, 0.01]) K('qrcodeRects', { f, grow }, () => { const r = QC.qrcodeRects(f, grow); return { n: r.length, sum: r.map((x) => x.reduce((a, b) => a + b, 0)).reduce((a, b) => a + b, 0), first: r.slice(0, 3), last: r.slice(-2), area: r.reduce((a, x) => a + (x[2] - x[0]) * (x[3] - x[1]), 0) }; }); }
  void t;
}
const reads = [
  baseQr(), { ...baseQr(), plane: { kind: 'bad' } }, { ...baseQr(), plane: { kind: 'bad2' } }, { ...baseQr(), text: 5 }, { ...baseQr(), text: long(1001) }, { ...baseQr(), text: long(1000) }, { ...baseQr(), at: [1] }, { ...baseQr(), at: [1, 'x'] }, { ...baseQr(), at: [1e10, 0] }, { ...baseQr(), angle: 5000 }, { ...baseQr(), ecc: 'X' }, { ...baseQr(), op: 'x' }, { ...baseQr(), quiet: 1 },
  { ...baseQr(), size: 0 }, { ...baseQr(), depth: 0 }, { ...baseQr(), nozzle: 100 }, { ...baseQr(), lines: 1.5 }, { ...baseQr(), lines: 11 }, { ...baseQr(), quiet: true, at: [3, -4.5], angle: 90 },
];
const readPlane = (p) => { if (p.kind === 'bad') throw new Error('The plane is off the part.'); if (p.kind === 'bad2') throw new Error('No dot at the end'); return { ...p, read: true }; };
for (const f of reads) K('readQrcode', { f }, () => { const g = { name: 'qr1', type: 'qrcode', id: 'f9' }; QC.readQrcode(f, g, { readPlane, ids: 1, types: 2 }); return g; });
const nameFeatures = (name) => [name + '1', 'f9'];
for (const f of [{ type: 'qrcode', plane: { kind: 'face', feature: 'f2', name: 'f2.top' } }, { type: 'qrcode', plane: { kind: 'face', feature: 'f2' } }, { type: 'qrcode', plane: { kind: 'face', feature: 'f9', name: 'f2.top' } }, { type: 'qrcode', plane: { kind: 'base', name: 'top' } }, { type: 'qrcode' }, { type: 'box', plane: { kind: 'face', feature: 'f2' } }, { type: 'qrcode', plane: { kind: 'face', name: 'n' } }]) K('qrcodeDeps', { f }, () => QC.qrcodeDeps(f, nameFeatures));
const maxB = Object.fromEntries(['L', 'M', 'Q', 'H'].map((e) => [e, QE.maxBytes(QE.MAX_VERSION, e)]));
process.stdout.write(JSON.stringify({ parts: PARTS, enc: Object.values(encCache), maxBytes: maxB, cases }));
