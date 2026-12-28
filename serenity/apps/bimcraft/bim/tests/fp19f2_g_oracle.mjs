// The Node oracle for readStatusFile / jsonRows of work-status.js and readCsv of interop/tabular.js (BimCraft 0.17.0).
//   node tests/fp19f2_g_oracle.mjs <out-file> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const APP = path.join(path.resolve(process.argv[3]), 'app');
const WS = await import(pathToFileURL(path.join(APP, 'work-status.js')).href);
const TB = await import(pathToFileURL(path.join(APP, 'interop/tabular.js')).href);
const clean = (x) => JSON.parse(JSON.stringify(x === undefined ? null : x));
const cases = [];
// an input is {t: text} or {b: [bytes]}
const toIn = (i) => (i.b ? Uint8Array.from(i.b) : i.t);
const add = async (fn, args, f) => { let out; try { out = clean(await f(...args)); } catch (e) { out = { $throws: true, code: e.code ?? null }; } cases.push({ fn, args, out }); };
const enc = (s) => ({ b: [...new TextEncoder().encode(s)] });
const CSVS = ['a,b,c\n1,2,3\n4,5,6\n', 'a;b;c\r\n1;2;3\r\n', 'a\tb\tc\n1\t2\t3', '\uFEFFkey,status\n"x, y",done\n"a ""q"" b",started\n', '', '\n\n', 'a\n1\n2', 'a,b\n\n1,2\n,\n3,4', 'a,b,a,\n1,2,3,4\n', "key,status\n'=SUM(1),'+x\n'-y,'@z\n'ok,'\n", 'title line\n\nkey;cost;start\nA;1,5;2024-01-02\nB;;\n', '"a\nb",c\n1,2', 'x', ',\n,\n', 'a,b\n"unterminated,1', ' key ,\u00a0status\t\n a\u2003b , done \n', 'a,b\n1\n1,2,3,4\n', 'a;b;c,d\n1;2;3,4\n', '"a,b";c\n1;2\n', 'k,v\r1,2\r\n3,4\n\r5,6', 'a,b\n' + 'é,ü\n'.repeat(3), 'a,b\n\u0001x\u007f,\u2028y\n', 'a,b\n' + 'z'.repeat(300) + ',1\n', 'a,b\n1,\ud83d\ude00long\n'];
for (const s of CSVS) { await add('readStatusFile', [{ t: s }, 'f.csv'], (i, n) => WS.readStatusFile(toIn(i), n)); await add('readStatusFile', [enc(s), 'f.csv'], (i, n) => WS.readStatusFile(toIn(i), n)); await add('readCsv', [{ t: s }], (i) => TB.readCsv(toIn(i))); }
const JS = ['[{"key":"a","status":"done"},{"key":"b","cost":12.5,"x":null,"y":true}]', '{"a":{"status":"done"},"b":{"id":"zz","status":"started","n":{"deep":1}}}', '{"2":{"s":1},"1":{"s":2},"b":{"s":3},"01":{"s":4}}', '[1,2,{"a":1},[3],null]', '[]', '{}', '"str"', '12', 'null', '[{"a":1}', '\uFEFF[{"a":"x"}]', '  \n [ {"a" : "x\\u0000y\\ny" } ]', '[{"  ":1,"":2,"k":3,"k ":4}]', '{"a":{"id":1,"id (value)":2}}', '[{"1":1,"0":2,"b":3,"a":4}]', '[{"big":12345678901234567890,"small":1e-7,"f":0.1,"neg":-0}]', '{"a":{"x":1},"a":{"x":2}}', '[{"k":"' + 'q'.repeat(400) + '"}]', '[{"' + 'n'.repeat(200) + '":1}]', '[{"a":{"b":1}},{"a":[1]},{"a":"ok"}]'];
for (const s of JS) for (const nm of ['f.json', 'f.txt', 'F.JSON', '']) await add('readStatusFile', [{ t: s }, nm], (i, n) => WS.readStatusFile(toIn(i), n));
for (const s of JS.slice(0, 6)) await add('readStatusFile', [enc(s), 'x.json'], (i, n) => WS.readStatusFile(toIn(i), n));
// a long list of columns (cap 200) and many rows
await add('readStatusFile', [{ t: JSON.stringify([Object.fromEntries(Array.from({ length: 260 }, (_, i) => ['c' + i, i]))]) }, 'f.json'], (i, n) => WS.readStatusFile(toIn(i), n));
await add('readStatusFile', [{ t: JSON.stringify(Array.from({ length: 120 }, (_, i) => ({ k: i }))) }, 'f.json'], (i, n) => WS.readStatusFile(toIn(i), n));
await add('readStatusFile', [{ t: 'a,' .repeat(600) + 'z\n1,2' }, 'f.csv'], (i, n) => WS.readStatusFile(toIn(i), n));
await add('readStatusFile', [{ b: [0x50, 0x4b, 3, 4, 0, 0] }, 'f.xlsx'], (i, n) => WS.readStatusFile(toIn(i), n));
await add('readStatusFile', [{ b: [0xef, 0xbb, 0xbf, 0x5b, 0x7b, 0x22, 0x61, 0x22, 0x3a, 0x31, 0x7d, 0x5d] }, 'f.dat'], (i, n) => WS.readStatusFile(toIn(i), n));
await add('readStatusFile', [{ b: [0x61, 0x2c, 0x62, 0x0a, 0xff, 0xfe, 0x2c, 0x31] }, 'f.csv'], (i, n) => WS.readStatusFile(toIn(i), n));
fs.writeFileSync(process.argv[2], JSON.stringify({ generator: 'fp19f2_g_oracle.mjs', cases }));
console.log('cases', cases.length, fs.statSync(process.argv[2]).size);
