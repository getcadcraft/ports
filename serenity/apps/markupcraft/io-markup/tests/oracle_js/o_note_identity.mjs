// MP_APP=<markupcraft-0.17.0>/app node o_note_identity.mjs <out.json>
// pdf-read.js noteIdentity (0.17.0). The module needs the PDF libraries, so the function's own text is cut out of the file and run alone (it uses nothing else).
// Records: version 1 with a good id and a topic, with other ids (too long, a space, empty, a number, a slash), the topic of every JSON type, other versions,
// not objects, broken JSON.
import fs from 'node:fs';
import path from 'node:path';
const src = fs.readFileSync(path.join(path.resolve(process.env.MP_APP || './app'), 'pdf-read.js'), 'utf8');
const at = src.indexOf('function noteIdentity(json) {');
const end = src.indexOf('\n}\n', at) + 3;
if (at < 0 || end < 3) throw new Error('noteIdentity not found');
const noteIdentity = new Function(src.slice(at, end) + '\nreturn noteIdentity;')();
const topic = '01234567-89ab-cdef-0123-456789abcdef';
const texts = [
  JSON.stringify({ v: 1, id: 'abc-1.2_x', bcfGuid: topic }),
  JSON.stringify({ v: 1, id: 'abc' }),
  JSON.stringify({ v: 1, bcfGuid: topic }),
  JSON.stringify({ v: 1 }),
  JSON.stringify({ v: 1, id: 'a'.repeat(80) }), JSON.stringify({ v: 1, id: 'a'.repeat(81) }),
  JSON.stringify({ v: 1, id: 'has space' }), JSON.stringify({ v: 1, id: '' }), JSON.stringify({ v: 1, id: 7 }), JSON.stringify({ v: 1, id: 'a/b' }), JSON.stringify({ v: 1, id: 'caf\u00e9' }), JSON.stringify({ v: 1, id: 'a\nb' }),
  JSON.stringify({ v: 1, id: 'k', bcfGuid: null }), JSON.stringify({ v: 1, id: 'k', bcfGuid: 5 }), JSON.stringify({ v: 1, id: 'k', bcfGuid: [1] }), JSON.stringify({ v: 1, id: 'k', bcfGuid: { a: 1 } }), JSON.stringify({ v: 1, id: 'k', bcfGuid: true }),
  JSON.stringify({ v: 2, id: 'k', bcfGuid: topic }), JSON.stringify({ v: '1', id: 'k' }), JSON.stringify({ id: 'k' }), JSON.stringify({ v: 1.0000001, id: 'k' }),
  '5', 'null', '"text"', '[1]', 'true', '', '{', '{"v":1,"id":"k"', 'not json', ' {"v":1,"id":"k"} ',
];
const out = texts.map((t) => { const r = noteIdentity(t); return { text: t, id: r.id ?? null, hasGuid: 'bcfGuid' in r && r.bcfGuid !== undefined, bcfGuid: r.bcfGuid === undefined ? null : r.bcfGuid }; });
fs.writeFileSync(process.argv[2], JSON.stringify(out).replace(/[\u0080-\uffff]/g, (c) => '\\u' + c.charCodeAt(0).toString(16).padStart(4, '0')));
