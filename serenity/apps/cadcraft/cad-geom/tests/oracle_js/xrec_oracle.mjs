// Oracle for xrec.rs (xrec.js cleanXrec, CadCraft 0.17.0):
//   node tests/oracle_js/xrec_oracle.mjs <0.17.0 app dir> > tests/data/xrec_oracle.json
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = path.resolve(process.argv[2] || '../../apps-src/cadcraft-0.17.0/app');
const { cleanXrec } = await import(pathToFileURL(path.join(APP, 'xrec.js')).href);
const rec = (name, data, extra = {}) => ({ name, data, ...extra });
const cases = [
  [rec('MY_APP', [[1, 'text'], [10, { x: 1, y: 2 }], [40, 2.5], [70, 3], [310, 'ff00']])],
  [rec('MY_APP', [[10, { x: 1, y: 2, z: 3 }]], { cloning: 2, hard: false })],
  [rec('MY_APP', [], { cloning: 9 })],
  [rec('MY_APP', [[70, true], [71, false]], { cloning: 2.5 })],
  [rec('a', [[1, 'x']]), rec('A', [[1, 'y']])],
  [rec('a', [[1, 'x']]), rec('b', [[1, 'y']])],
  [rec('ACAD_X', [[1, 'x']])], [rec('acdbfoo', [[1, 'x']])], [rec('AdSk', [])], [rec('aec_wall', [])], [rec('*U', [])], [rec('', [])],
  [rec('x\u0001y', [])], [rec('__proto__', [])], [rec('n'.repeat(255), [])], [rec('n'.repeat(256), [])],
  [rec('r', [[5, 'AB']])], [rec('r', [[330, 'AB']])], [rec('r', [[1005, 'AB']])], [rec('r', [[105, 'AB']])],
  [rec('r', [[1.5, 'AB']])], [rec('r', [[-1, 'AB']])], [rec('r', [[1072, 1]])], [rec('r', [[2000, 1]])],
  [rec('r', [[1, 5]])], [rec('r', [[40, 'x']])], [rec('r', [[40, null]])], [rec('r', [[70, 2 ** 53]])], [rec('r', [[70, 2 ** 53 - 1]])], [rec('r', [[70, 1.5]])], [rec('r', [[70, '1']])],
  [rec('r', [[10, { x: 1 }]])], [rec('r', [[10, { x: 1, y: 2, z: 'a' }]])], [rec('r', [[10, { x: 1, y: 2, w: 9 }]])], [rec('r', [[10, 5]])], [rec('r', [[10, null]])],
  [rec('r', [[310, 'abc']])], [rec('r', [[310, 'zz']])], [rec('r', [[310, 'AbCd']])], [rec('r', [[310, 'a'.repeat(510)]])], [rec('r', [[310, 'a'.repeat(512)]])],
  [rec('r', [[1, 'a'.repeat(65536)]])], [rec('r', [[1, 'a'.repeat(65537)]])],
  [rec('r', [[1]])], [rec('r', [[1, 'a', 'b']])], [rec('r', [1])], [rec('r', 'data')], [rec('r', null)], [{ data: [] }], [{ name: 5, data: [] }], [null], [5], ['x'],
  [], null, 'abc', {}, 7,
  [rec('r', [[999, 'x'], [1000, 'x'], [1011, { x: 0, y: 0 }], [1041, 1], [1071, 2], [170, 1], [290, 1], [420, 5], [460, 0.5], [102, '{X']])],
  [rec('r', [[1070, 3], [1071, -4], [60, -32768], [100, 'x'], [310, ''], [319, 'aa']])],
  [rec('r', [[10, { x: 1, y: 2, z: undefined }]])],
  [rec('r', [[40, 1e308]])],
  [rec('r', [[-0, 'x']])], [rec('r', [[70, -0]])],
];
for (let i = 0; i < 64; i++) if (i === 0) cases.push(Array.from({ length: 64 }, (_, k) => rec('n' + k, [])));
cases.push(Array.from({ length: 65 }, (_, k) => rec('n' + k, [])));
cases.push([rec('big', Array.from({ length: 8192 }, () => [1, 'x']))]);
cases.push([rec('big', Array.from({ length: 8193 }, () => [1, 'x']))]);
const out = cases.map((c) => { const r = cleanXrec(c); return { input: c, out: r === null ? null : r }; });
console.log(JSON.stringify(out));
