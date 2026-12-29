// Node oracle for sim-agents.js problemsOut (not exported, so its source line is evaluated on its own):
// node tests/fp20b3_simagents_oracle.mjs <out-file> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { clean } from './fp19f3_lib.mjs';
const src = fs.readFileSync(path.join(path.resolve(process.argv[3]), 'app', 'sim-agents.js'), 'utf8');
const LIMIT = Number(/const LIMIT = (\d+);/.exec(src)[1]);
const line = /const problemsOut = [^\n]*/.exec(src)[0];
const problemsOut = new Function('LIMIT', line + '; return problemsOut;')(LIMIT);
const P = (i, extra = {}) => ({ code: 'c' + i, severity: i % 2 ? 'warn' : 'error', text: 'text ' + i, about: Array.from({ length: i % 14 }, (_, k) => ({ id: 'g' + k, name: 'n' })), req: i, found: i * 1.5, ...extra });
const lists = [[], [P(1)], [P(2), P(3), P(13)], Array.from({ length: 120 }, (_, i) => P(i)), [P(1, { about: undefined })], [P(1, { about: null, req: undefined })], [{ code: 'x' }], [P(3, { about: [{}, { id: null }, { id: 0 }] })]];
const cases = lists.map((l) => { const a = JSON.parse(JSON.stringify(l)); return { list: a, out: clean(problemsOut(a)) }; });
fs.writeFileSync(process.argv[2], JSON.stringify(cases));
