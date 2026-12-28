// Node oracle for drawing-units.js (0.17.0): the unit a drawing shows lengths in (mm, cm, m, ft, in, fractions, feet and inches, a unit of one's own).
//   node tests/drawing_units_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/drawing_units_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const U = await import(url('drawing-units.js'));
const cases = [];
const jsonable = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : jsonable(v) }; } catch (e) { return { err: String(e && e.message) }; } };
const C = (op, args, fn) => cases.push({ op, args, out: run(fn) });
const own = { unit: 'own', name: 'Hand', mark: 'hd', mm: 101.6 };
const unitsList = [undefined, null, { unit: 'mm' }, { unit: 'mm', dual: true }, { unit: 'cm' }, { unit: 'cm', dual: true }, { unit: 'm' }, { unit: 'ft' }, { unit: 'in' }, { unit: 'in', style: 'fraction', step: 16 }, { unit: 'in', style: 'fraction', step: 64, dual: true }, { unit: 'ftin', style: 'fraction', step: 8 }, { unit: 'ftin' }, own, { ...own, dual: true }, ];
const U2 = unitsList.filter((x) => x);
// readOwnUnit
for (const v of [own, { name: ' <b>Hand</b> ', mark: 'h\u0001d', mm: '25.4' }, { name: 'x', mark: 'y', mm: 0.001 }, { name: 'x', mark: 'y', mm: 1e6 }, { name: 'x', mark: 'y', mm: 1e6 + 1 }, { name: 'x', mark: 'y', mm: 0 }, { name: '', mark: 'y', mm: 5 }, { name: 'x', mark: '  ', mm: 5 }, { name: 'x'.repeat(40), mark: 'm'.repeat(20), mm: 5 }, { name: 'x', mark: 'y' }, { name: 'x', mark: 'y', mm: null }, { name: 'x', mark: 'y', mm: [] }, { name: 'x', mark: 'y', mm: true }, { name: 5, mark: 'y', mm: 5 }, null, undefined, 'text', 7, [], { name: 'x', mark: 'y', mm: '' }, { name: 'x', mark: 'y', mm: 'abc' }, { name: 'x', mark: 'y', mm: Infinity }]) C('readOwnUnit', { v: v === undefined ? '$undefined' : v }, () => U.readOwnUnit(v));
// readUnits, with and without `metric`
const readIn = [...unitsList, { unit: 'own', name: 'x', mark: 'y', mm: 0.0005 }, { unit: 'zz' }, { unit: 'in', style: 'weird' }, { unit: 'in', step: 15 }, { unit: 'in', step: 0 }, { unit: 'in', step: 16.5 }, { unit: 'in', style: 'decimal', step: 8 }, { unit: 'mm', style: 'fraction', step: 16 }, { unit: 'cm', style: 'fraction' }, { unit: 'ftin', style: 'fraction' }, { unit: 'in', places: 3 }, { unit: 'mm', places: 2, dual: true }, { unit: 'cm', places: 5 }, { unit: 'm', places: -1 }, { unit: 'm', places: 1.5 }, { unit: 'mm', dual: 'yes' }, 'in', 5, [], { unit: 'own' }, { unit: 'own', name: 'a', mark: 'b', mm: 2, places: 4 }, { unit: 'in', style: 'fraction', step: 2, dual: true, places: 1 }];
readIn.forEach((v) => { C('readUnits', { v: v === undefined ? '$undefined' : v }, () => U.readUnits(v)); C('readUnits', { v: v === undefined ? '$undefined' : v, metric: true }, () => U.readUnits(v, true)); });
// small helpers on the readable ones
U2.forEach((u) => {
  C('isInch', { u }, () => U.isInch(u)); C('perOf', { u }, () => U.perOf(u)); C('isMetricPick', { u }, () => U.isMetricPick(u)); C('markFor', { u }, () => U.markFor(u));
  C('choiceOf', { u }, () => U.choiceOf(u)); C('plain', { u }, () => U.plain(u));
});
C('isInch', { u: null }, () => U.isInch(null)); C('perOf', { u: null }, () => U.perOf(null)); C('markFor', { u: null }, () => U.markFor(null)); C('choiceOf', { u: null }, () => U.choiceOf(null)); C('plain', { u: null }, () => U.plain(null)); C('isMetricPick', { u: null }, () => U.isMetricPick(null));
for (const choice of [...U.CHOICES, 'bad', 'own', undefined]) for (const [step, dual, o] of [[undefined, false, undefined], [8, true, undefined], [32, false, own], [16, true, { name: '', mark: 'x', mm: 4 }]]) C('unitsFor', { choice: choice === undefined ? '$undefined' : choice, step: step === undefined ? '$undefined' : step, dual, own: o === undefined ? '$undefined' : o }, () => U.unitsFor(choice, step, dual, o));
C('consts', {}, () => ({ CHOICES: U.CHOICES, MEASURE_CHOICES: U.MEASURE_CHOICES, PICK_MM: U.PICK_MM, OWN_MM: U.OWN_MM, FRACTION_STEPS: U.FRACTION_STEPS }));
// the drawing uses...
const drawings = [undefined, {}, { units: { unit: 'mm' } }, { units: { unit: 'in' } }, { units: { unit: 'mm', dual: true } }, { units: { unit: 'cm' } }, { dims: [{ units: { unit: 'm' } }] }, { dims: [{ units: { unit: 'ft' } }] }, { sheets: [{ units: { unit: 'own' } }] }, { sheets: [{ dims: [{ units: { unit: 'cm' } }] }] }, { sheets: [{ dims: [{ units: { unit: 'ft' } }] }] }, { dims: [{}, { units: { unit: 'mm' } }] }, { dims: [{ units: { unit: 'ftin' } }] }, { units: { unit: 'own', name: 'a', mark: 'b', mm: 2 } }, { dims: [{ units: null }] }];
drawings.forEach((d) => { const a = d === undefined ? '$undefined' : d; C('drawingUsesUnits', { d: a }, () => U.drawingUsesUnits(d)); C('drawingUsesMetric', { d: a }, () => U.drawingUsesMetric(d)); C('drawingUsesFeetOwn', { d: a }, () => U.drawingUsesFeetOwn(d)); });
// unitsOfDim on canonical units
const canon = [undefined, { unit: 'mm' }, { unit: 'in' }, { unit: 'in', style: 'fraction', step: 16 }, { unit: 'cm' }, { unit: 'ft', dual: true }, { unit: 'ftin', style: 'fraction', step: 16 }, own];
for (const sheet of canon) for (const m of canon) C('unitsOfDim', { drawing: sheet ? { units: sheet } : {}, m: m ? { units: m } : {} }, () => U.unitsOfDim(sheet ? { units: sheet } : {}, m ? { units: m } : {}));
C('unitsOfDim', { none: 1 }, () => U.unitsOfDim(undefined, undefined));
// figures
const lens = [0, 12.7, 25.4, 10, -3.2, 0.0004, -0.0001, 1000.123456, 304.8, 33.3333, 1e-9, 127, 1.5, 1219.2, NaN, 1e21, 5e5];
for (const u of [...unitsList, undefined]) for (const mm of lens) for (const o of [{}, { dec: 2 }, { sym: 'Ø', mark: true }, { sym: 'R', exact: true, dec: 0 }, { mark: true, exact: true, dec: 4 }]) C('figure', { mm, u: u === undefined ? '$undefined' : u, opts: o }, () => U.figure(mm, u, o));
C('figure', { mm: 5, u: '$undefined', opts: '$undefined' }, () => U.figure(5, undefined));
for (const t of ['0.500', '-0.25', '10.5', 'x 0.5 y', '0.5 [0.25]', '(0.5)', '0.', '.5', 'Ø0.250', '100.05', '-0.00', 'R0.1 0.2', '00.5', '1.0.5', '0.50.5', '', '0 .5']) C('noLeadZero', { text: t }, () => U.noLeadZero(t));
// rules and styled figures
const drs = [undefined, {}, { standard: 'asme' }, { standard: 'iso' }, { dimText: 'level' }, { dimText: 'inline', standard: 'asme' }, { decimal: 'comma' }, { decimal: 'lang', language: 'de' }, { decimal: 'lang', language: 'en' }, { decimal: 'lang' }, { zeros: 'trim' }, { decimal: 'comma', zeros: 'trim', standard: 'asme' }, { decimal: 'lang', language: 'pt-BR' }, { decimal: 'lang', language: 'zz-ZZ-nope' }, { decimal: 'lang', language: '' }];
for (const d of drs) for (const lang of [undefined, 'en', 'fr']) C('dimRules', { d: d === undefined ? '$undefined' : d, lang: lang === undefined ? '$undefined' : lang }, () => U.dimRules(d, lang));
const langs = ['en', 'en-US', 'en-GB', 'en-ZA', 'en-IN', 'de', 'de-CH', 'de-AT', 'fr', 'fr-CA', 'fr-CH', 'es', 'es-MX', 'es-ES', 'es-AR', 'es-US', 'es-CL', 'es-CO', 'it', 'it-CH', 'pt', 'pt-BR', 'pt-PT', 'nl', 'ru', 'pl', 'sv', 'da', 'nb', 'no', 'nn', 'fi', 'cs', 'sk', 'sl', 'hr', 'sr', 'bg', 'ro', 'hu', 'el', 'tr', 'uk', 'be', 'lt', 'lv', 'et', 'is', 'ca', 'gl', 'eu', 'id', 'vi', 'ms', 'ja', 'zh', 'zh-TW', 'ko', 'th', 'he', 'ar', 'fa', 'hi', 'bn', 'ur', 'sw', 'af', 'az', 'ka', 'kk', 'hy', 'mk', 'sq', 'bs', 'mt', 'ga', 'cy', 'fil', 'ta', 'te', 'ml', 'ne', 'my', 'km', 'lo', 'am', 'zu', 'xx', 'zzz', 'e', 'not a tag', '', 'EN', 'DE-de', 'de_DE', 'lb', 'gsw', 'fo', 'kl', 'ky', 'mn', 'uz', 'tk'];
for (const l of langs) C('commaLang', { code: l }, () => U.commaLang(l));
const rulesSets = [undefined, { level: false, comma: false, trim: true, asme: false }, { level: false, comma: true, trim: false, asme: false }, { level: false, comma: false, trim: false, asme: true }, { level: true, comma: true, trim: true, asme: true }, { level: false, comma: false, trim: false, asme: false }];
const texts = ['25.400', '0.500', '1.250 [31.75]', 'Ø12.50', '10.0', '100', '0.', '12.', '12.0 mm', '-0.250', '.5', '1.0.0', 'R10.000', '3.14159', '0.0500 ±0.0100', 'text 1.50 and 2.00', '1000.000', '5.', '0.00', '1.2,5', ',5.5', 'x.5', '.5.5'];
for (const r of rulesSets) for (const t of texts) for (const inch of [false, true]) C('styleFigure', { text: t, rules: r === undefined ? '$undefined' : r, inch }, () => U.styleFigure(t, r, inch));
C('styleFigure', { text: 5, rules: '$undefined', inch: false, num: true }, () => U.styleFigure(5, undefined));
// tolerances
for (const u of [...unitsList, undefined]) {
  for (const mm of [0, 0.05, -0.05, 0.0254, 0.01, 1e-7, 0.123456, 12.7, -0.0001, 5e-7, 4e-7]) for (const signed of [false, true]) C('tolWords', { mm, u: u === undefined ? '$undefined' : u, signed }, () => U.tolWords(mm, u, { signed }));
  for (const [hi, lo] of [[25.4, 24.4], [12.7, 12.5], [0.1, -0.1], [100.0001, 99.9999], [1, 1], [304.8, 300]]) for (const sym of ['', 'Ø']) C('limitWords', { hi, lo, u: u === undefined ? '$undefined' : u, sym }, () => U.limitWords(hi, lo, u, sym));
  for (const mm of [0, 10, 25.4, 12.7, 33, 0.3, 1e-4, -5.55, 123.456]) C('roundedFrom', { mm, u: u === undefined ? '$undefined' : u }, () => U.roundedFrom(mm, u));
}
console.log(JSON.stringify({ cases }));
