// Node oracle for attachments.js (clean, cleanName, cleanType, b64Size) (0.17.0).
//   node tests/attachments_oracle.mjs /path/to/partcraft-0.17.0/app > tests/data/attachments_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const AT = await import(pathToFileURL(path.join(appDir, 'attachments.js')).href);
const cases = [];
const jsonable = (x) => JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v)));
const run = (fn) => { try { const v = fn(); return { ok: v === undefined ? null : jsonable(v) }; } catch (e) { return { err: String(e && e.message) }; } };
const C = (op, args, fn) => cases.push({ op, args, out: run(fn) });
const U = '$undefined';
const un = (v) => (v === undefined ? U : v);
// a `{ $rep: [text, n] }` stands for text repeated n times (so the saved file stays small)
const expand = (x) => (Array.isArray(x) ? x.map(expand) : x && typeof x === 'object' ? (x.$rep ? x.$rep[0].repeat(x.$rep[1]) : Object.fromEntries(Object.entries(x).map(([k, v]) => [k, expand(v)]))) : x);
// Math.random is replaced by a fixed sequence so the ids it makes can be compared
const realRandom = Math.random;
const seeded = (fn) => { let k = 0; Math.random = () => ((++k) * 0.0137 + 0.003) % 1; try { return fn(); } finally { Math.random = realRandom; } };

for (const s of ['a.txt', 'dir/sub\\file.pdf', '  spaced.txt  ', '', '...', '.hidden', 'a\u0001b\u200e.txt', 'x/', '/', 'é.png', 'n'.repeat(130) + '.txt', 'n'.repeat(130), 'n'.repeat(120) + '.ext', 'n'.repeat(130) + '.abcdefghijklm', 'a'.repeat(125) + '.tar.gz', '.' + 'a'.repeat(130), 5, null, undefined, 'x.y.z', 'C:\\a\\b.txt', '\u202eevil.txt', '😀'.repeat(70) + '.png']) C('cleanName', { s: un(s) }, () => AT.cleanName(s));
for (const s of ['application/pdf', 'Image/PNG', 'text/plain', 'x/y', '/x', 'a/', 'a/b/c', '-a/b', 'a/-b', 'application/vnd.ms-excel+xml', 'a'.repeat(61) + '/b', 'a'.repeat(62) + '/b', 'a/' + 'b'.repeat(81), 'a/' + 'b'.repeat(82), '', 5, null, undefined, 'a b/c', 'é/é']) C('cleanType', { s: un(s) }, () => AT.cleanType(s));
for (const s of ['', 'QUJD', 'QUI=', 'QQ==', 'QQ=', 'Q===', '====', 'QUJD=', 'QU=D', 'QUJ', 'QU Jd', 'QUJD\n', 'AAAA'.repeat(10), 'é===', null, undefined, 5, 'QUJDRA==', 'A+/=', 'A+/-']) C('b64Size', { s: un(s) }, () => AT.b64Size(s));
const att = (o = {}) => ({ id: 'a1', name: 'f.txt', type: 'text/plain', data: 'QUJD', added: '2026-12-23T08:00:00Z', ...o });
const lists = [undefined, null, 5, 'x', {}, [], [att()], [att(), att()], [att(), att({ id: 'a2' })], [att({ id: 'bad' })], [att({ id: 'A1' })], [att({ id: 'a' })], [att({ id: 'a' + 'z'.repeat(20) })], [att({ id: 'a' + 'z'.repeat(21) })], [att({ id: 5 })], [att({ id: undefined })], [att({ name: 'x.txt' }), att({ id: 'a2', name: 'X.TXT' }), att({ id: 'a3', name: 'x.txt' })], [att({ name: 'a.b.c' }), att({ id: 'a2', name: 'a.b.c' })], [att({ name: '.hidden' }), att({ id: 'a2', name: '.hidden' })],
  [att({ name: 'n'.repeat(118) + '.txt' }), att({ id: 'a2', name: 'n'.repeat(118) + '.txt' })], [att({ name: '' }), att({ id: 'a2', name: '' })], [att({ type: 'Bad Type' })], [att({ type: 'IMAGE/PNG' })], [att({ added: '2026-12-23T08:00:00' })], [att({ added: 5 })], [att({ added: undefined })], [att({ data: 'QUJ' })], [att({ data: '' })], [att({ data: 5 })], [att({ data: undefined })], [att({ data: 'QQ==' }), att({ id: 'a2', data: 'QUI=' })],
  [null, 5, 'x', [], {}, att()], [att({ data: { $rep: ['A', 4 * 1024 * 1024] } }), att({ id: 'a2', data: { $rep: ['A', 4 * 1024 * 1024] } }), att({ id: 'a3', data: { $rep: ['A', 4 * 1024 * 1024] } })], [att({ data: { $rep: ['A', 14 * 1024 * 1024] } })], [att({ data: { $rep: ['A', 13981012] } })], [att({ data: { $rep: ['A', 13981016] } })], [att({ data: { $rep: ['A', 13981008] } })],
  Array.from({ length: 105 }, (_, k) => att({ id: `a${k + 1}`, name: `f${k}.txt` })), Array.from({ length: 4 }, (_, k) => att({ id: `a${k + 1}`, name: 'same.txt', data: { $rep: ['A', 11 * 1024 * 1024] } }))];
lists.forEach((raw) => C('clean', { raw: un(raw) }, () => seeded(() => { const r = AT.clean(expand(raw)); return { list: r.list.map((a) => ({ ...a, data: a.data.length > 100 ? `len:${a.data.length}` : a.data })), dropped: r.dropped }; })));
C('consts', {}, () => ({ MAX_FILE: AT.MAX_FILE, MAX_TOTAL: AT.MAX_TOTAL, MAX_COUNT: AT.MAX_COUNT, MAX_NAME: AT.MAX_NAME }));
console.log(JSON.stringify({ cases }));
