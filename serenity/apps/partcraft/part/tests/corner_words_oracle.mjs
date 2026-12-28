// Node oracle for corner-meet-words.js (cornerWords) and rim-corners-words.js (rimWords) (0.17.0).
//   node tests/corner_words_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/corner_words_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const CM = await import(url('corner-meet-words.js'));
const RM = await import(url('rim-corners-words.js'));
const cases = [];
const run = (fn) => { try { return { ok: fn() }; } catch (e) { return { err: String(e && e.message) }; } };
const vars = [{}, { call: 'chamfer', name: 'Part 1', at: '(1, 2, 3)', what: 'Fillet 2', out: '3', inside: '1', a: 4, b: 5, size: 2.5, room: 1.25, max: 0.75 }, { call: 'x{y}', name: '' }];
for (const [op, table, fn] of [['cornerWords', CM.CORNER_MEET_WORDS, CM.cornerWords], ['rimWords', RM.RIM_CORNER_WORDS, RM.rimWords]]) {
  for (const key of Object.keys(table)) for (const v of vars) cases.push({ op, args: { key, vars: v }, out: run(() => fn(key, v)) });
  cases.push({ op: op + 'Table', args: {}, out: { ok: table } });
}
console.log(JSON.stringify({ cases }));
