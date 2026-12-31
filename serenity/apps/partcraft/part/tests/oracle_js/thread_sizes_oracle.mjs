// Node oracle for thread-sizes.js (0.17.0): scripts of operations on the module's global state (the list, the part's sizes, USER_SIZES and the
// rows put into THREAD_TABLES), each script starting from resetSizes(); after every operation the state is saved too. Run with the catalog the
// Rust `t` reads (lang/en.json laid over lang/0.14.0/en.json).
//   node tests/oracle_js/thread_sizes_oracle.mjs <partcraft-0.17.0>/app > tests/data/thread_sizes_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const here = path.dirname(new URL(import.meta.url).pathname);
const lang = (p) => JSON.parse(readFileSync(path.join(here, '../../lang', p), 'utf8'));
let stored = null, readBack = null;
globalThis.localStorage = { getItem: () => readBack, setItem: (k, v) => { stored = v; } };
const I18N = await import(pathToFileURL(path.join(appDir, 'i18n.js')).href);
I18N.init({ locale: 'en', strings: { ...lang('0.14.0/en.json'), ...lang('en.json') } });
const T = await import(pathToFileURL(path.join(appDir, 'threads.js')).href);
const S = await import(pathToFileURL(path.join(appDir, 'thread-sizes.js')).href);
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const builtIn = Object.fromEntries(S.SIZE_FORMS.map((f) => [f, Object.keys(T.THREAD_TABLES[f]).length]));
const snapshot = () => ({
  list: J(S.getList()), all: J(S.allSizes()), forms: Object.fromEntries(S.SIZE_FORMS.map((f) => [f, J(S.sizesOfForm(f))])),
  tables: Object.fromEntries(S.SIZE_FORMS.map((f) => [f, J(Object.entries(T.THREAD_TABLES[f]).slice(builtIn[f]))])),
  isUser: J(['M7x1', 'M7x1.5', 'Odd', '1/4-20 UNC', 'nope'].map((n) => ['iso', 'unc'].map((f) => T.isUserSize(f, n)))),
});
const ok = (raw) => ({ name: 'M7x1', form: 'iso', d: 7, pitch: 1, unit: 'mm', starts: 1, note: 'mine', ...raw });
const hostile = [null, 5, 'x', [], {}, { name: '' }, { name: '   ' }, { name: 'a'.repeat(41), form: 'iso' }, { name: 'a<b', form: 'iso' }, { name: 'M6', form: 'iso', d: 6, pitch: 1 }, { name: '1/4-20 UNC', form: 'unc', d: 6, pitch: 1.27 },
  ok({ name: 'dup' }), ok({ form: 'nope' }), ok({ form: undefined }), ok({ unit: 'cm' }), ok({ unit: null }), ok({ d: 0.4 }), ok({ d: 1001 }), ok({ d: '7' }), ok({ d: null }), ok({ pitch: 0 }), ok({ pitch: -1 }), ok({ pitch: 1001 }), ok({ pitch: 501, unit: 'tpi' }), ok({ pitch: 20, unit: 'tpi' }),
  ok({ pitch: 7 }), ok({ pitch: 8 }), ok({ starts: 0 }), ok({ starts: 9 }), ok({ starts: 1.5 }), ok({ starts: '2' }), ok({ starts: null }), ok({ starts: 4, pitch: 2 }), ok({ starts: 8, pitch: 3, d: 6 }), ok({ note: 5 }), ok({ note: 'x'.repeat(121) }), ok({ note: null }), ok({ note: '  padded  ' }),
  ok({ name: '  Spaced   name\t here ' }), ok({ clsExt: '6g', clsInt: '6H' }), ok({ clsExt: ' None ' }), ok({ clsInt: '-' }), ok({ clsExt: 5 }), ok({ clsExt: 'x'.repeat(13) }), ok({ clsExt: '!bad' }), ok({ clsExt: '' }), ok({ clsInt: 'a b/c.d-e' }), ok({ clsInt: null }),
  ok({ form: 'tr', d: 20, pitch: 8 }), ok({ form: 'tr', d: 20, pitch: 4 }), ok({ form: 'acme', d: 10, pitch: 4, unit: 'tpi' }), ok({ form: 'unc', d: 6.35, pitch: 20, unit: 'tpi' }), ok({ form: 'bsw', d: 3, pitch: 2.9 }), ok({ form: 'bsw', d: 3, pitch: 1.5 }), ok({ d: 0.5, pitch: 0.49 }), ok({ d: 1000, pitch: 999 }),
  ok({ name: 'M6' }), ok({ name: 'Tr20x4', form: 'tr', d: 20, pitch: 4 }), ok({ name: '1/4-20 UNC' })];
const scripts = [];
const script = (name, ops) => scripts.push({ name, ops });
script('check', hostile.map((h) => ['check', h, []]).concat([['check', ok({}), ['M7x1']], ['check', ok({}), ['x']]]));
const a = ok({ name: 'A7', d: 7, pitch: 1 }), b = ok({ name: 'B8', d: 8, pitch: 1.25, clsExt: '6g' }), c = ok({ name: 'C1/4', form: 'unc', d: 6.35, pitch: 20, unit: 'tpi', starts: 2, clsInt: 'none' }), d = ok({ name: 'D20', form: 'tr', d: 20, pitch: 4, note: 'tr' });
script('save', [['save', a, -1], ['save', b], ['save', c, -1], ['save', a, -1], ['save', ok({ name: 'A7', d: 7.5 }), 0], ['save', d, 99], ['save', b, 1], ['save', 5, -1], ['save', ok({ name: 'E', pitch: 20 }), 0], ['remove', 0], ['remove', 99], ['remove', -1], ['remove', 1.5], ['remove', 0], ['remove', 0], ['remove', 0]]);
script('list', [['setList', [a, b, c]], ['setList', [d, a]], ['setList', []], ['setList', [a, a]], ['clashes', [a, b, d]], ['setList', [a, b]], ['clashes', [a, b, d]], ['clashes', []]]);
script('merge', [['setList', [a, b]], ['merge', [b, c, d], false], ['merge', [ok({ name: 'B8', d: 9 }), a], true], ['merge', [], true], ['merge', Array.from({ length: 201 }, (_, i) => ok({ name: 'N' + i })), false], ['merge', Array.from({ length: 150 }, (_, i) => ok({ name: 'N' + i })), false], ['merge', Array.from({ length: 80 }, (_, i) => ok({ name: 'M' + i })), true]]);
script('part', [['adopt', undefined], ['adopt', null], ['adopt', 5], ['adopt', [a, b]], ['used', { features: [{ type: 'thread', form: 'iso', size: 'A7' }, { type: 'thread', form: 'iso', size: 'auto' }, { type: 'thread', form: 'unc', size: 'auto' }, { type: 'thread', form: 'iso', size: 'A7' }, { type: 'thread', form: 'tr', size: 'A7' }, { type: 'hole', form: 'iso', size: 'A7' }, { type: 'thread', form: 'iso', size: 'M6' }] }], ['used', {}],
  ['setList', [ok({ name: 'A7', d: 7.25, pitch: 0.75 }), c]], ['adopt', [a, d]], ['adopt', [a, a]], ['adopt', [a, 5]], ['adopt', [a, ok({ name: 'M6' })]], ['adopt', Array.from({ length: 201 }, (_, i) => ok({ name: 'P' + i }))], ['adopt', [ok({ name: 'A7', form: 'unc', d: 6.35, pitch: 20, unit: 'tpi' })]], ['reset'], ['reset']]);
script('worker', [['setList', [a, b]], ['worker', [c, d]], ['worker', []], ['worker', undefined], ['setList', [a]], ['adopt', [b]], ['worker', [b, a]]]);
const text = (o) => JSON.stringify(o);
script('file', [['setList', [a, b, c, d]], ['listText', null], ['listText', [a]], ['listText', []], ['readText', S.listText([a, b, c, d])], ['readText', 'not json'], ['readText', 'null'], ['readText', '[]'], ['readText', text({ format: 'other', version: 1, sizes: [] })], ['readText', text({ format: 'partcraft-thread-sizes', sizes: [] })],
  ['readText', text({ format: 'partcraft-thread-sizes', version: 0, sizes: [] })], ['readText', text({ format: 'partcraft-thread-sizes', version: 1.5, sizes: [] })], ['readText', text({ format: 'partcraft-thread-sizes', version: 2, sizes: [] })], ['readText', text({ format: 'partcraft-thread-sizes', version: 1 })], ['readText', text({ format: 'partcraft-thread-sizes', version: 1, sizes: [a, b] })],
  ['readText', text({ format: 'partcraft-thread-sizes', version: 1, sizes: [a, 5] })], ['readText', text({ format: 'partcraft-thread-sizes', version: 1, sizes: [a, ok({ name: 'A7' })] })], ['readText', text({ format: 'partcraft-thread-sizes', version: 1, sizes: [a, { d: 5 }] })], ['readText', text({ format: 'partcraft-thread-sizes', version: 1, sizes: Array.from({ length: 201 }, (_, i) => ok({ name: 'N' + i })) })],
  ['load', null], ['load', ''], ['load', S.listText([a, c])], ['load', text({ version: 1, sizes: [a, 5, c] })], ['load', 'junk'], ['load', text({ format: 'partcraft-thread-sizes', version: 1, sizes: [b] })]]);
const out = [];
for (const s of scripts) {
  S.resetSizes();
  const steps = [];
  for (const [op, x, y] of s.ops) {
    stored = null;
    let res;
    try {
      if (op === 'check') res = S.checkSize(x, y);
      else if (op === 'save') res = y === undefined ? S.saveSize(x) : S.saveSize(x, y);
      else if (op === 'remove') res = S.removeSize(x);
      else if (op === 'setList') res = S.setList(x);
      else if (op === 'clashes') res = S.clashes(x);
      else if (op === 'merge') res = S.mergeSizes(x, y);
      else if (op === 'adopt') { try { res = { ok: S.adoptPartSizes(x) }; } catch (e) { res = { threw: String(e.message) }; } }
      else if (op === 'used') res = S.usedSizes(x);
      else if (op === 'reset') res = S.resetSizes();
      else if (op === 'worker') res = S.setWorkerSizes(x);
      else if (op === 'listText') res = x === null ? S.listText() : S.listText(x);
      else if (op === 'readText') res = S.readListText(x);
      else if (op === 'load') { readBack = x; res = S.loadList(); }
      steps.push({ op, args: J([x, y]), out: J(res === undefined ? null : res), stored, state: snapshot() });
    } catch (e) { steps.push({ op, args: J([x, y]), threw: String(e && e.message), state: snapshot() }); }
  }
  out.push({ name: s.name, steps });
}
process.stdout.write(JSON.stringify({ scripts: out }) + '\n');
