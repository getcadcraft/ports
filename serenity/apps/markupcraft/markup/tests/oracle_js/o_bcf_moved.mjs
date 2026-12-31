// MP_APP=<markupcraft-0.17.0>/app node o_bcf_moved.mjs <out.json>
// model.js cleanBcfGuid and slip.js bcfMovedOn (0.17.0): GUIDs good (either case) and bad (short, long, no dashes, not hex, newline at the end, spaces, not a string),
// and markups with and without a BCF topic whose replies have `bcf-…` ids, other ids, none, and a number for an id. The fresh ids are random: the data says
// "@new" for a reply whose id was replaced.
import fs from 'node:fs';
import path from 'node:path';
const A = path.resolve((process.env.MP_APP || './app')) + '/';
const M = await import(path.join(A, 'model.js'));
const S = await import(path.join(A, 'slip.js'));
const guids = ['01234567-89ab-cdef-0123-456789abcdef', '01234567-89AB-CDEF-0123-456789ABCDEF', '01234567-89ab-cdef-0123-456789abcde', '01234567-89ab-cdef-0123-456789abcdef0', '0123456789abcdef0123456789abcdef', '0123456g-89ab-cdef-0123-456789abcdef', '01234567-89ab-cdef-0123-456789abcdef\n', ' 01234567-89ab-cdef-0123-456789abcdef', '', '01234567-89ab-cdef-0123-456789abcdef-', 5, null, undefined, '0123456\u0661-89ab-cdef-0123-456789abcdef'];
const out = { clean: guids.map((v) => [v === undefined ? '@undef' : v, M.cleanBcfGuid(v) ?? null]) };
const reps = (ids) => ids.map((id, i) => ({ id, author: 'a' + i, date: '2026-01-0' + (i + 1), text: 't' + i, kind: 'note', status: '' }));
const cases = [
  { name: 'imported with bcf replies', bcfGuid: '01234567-89ab-cdef-0123-456789abcdef', replies: reps(['bcf-1', 'r-2', 'bcf-3', 'BCF-4']) },
  { name: 'imported, no replies', bcfGuid: '01234567-89ab-cdef-0123-456789abcdef', replies: [] },
  { name: 'imported, replies missing', bcfGuid: '01234567-89ab-cdef-0123-456789abcdef' },
  { name: 'not imported', bcfGuid: undefined, replies: reps(['bcf-1']) },
  { name: 'null guid', bcfGuid: null, replies: reps(['bcf-1']) },
  { name: 'empty guid', bcfGuid: '', replies: reps(['bcf-1']) },
  { name: 'id a number', bcfGuid: 'x', replies: reps([7, 'bcf-8']) },
];
out.moved = cases.map((c) => {
  const r = S.bcfMovedOn(c);
  return { name: c.name, bcfGuid: c.bcfGuid ?? null, replies: c.replies ?? null, r: r === null ? null : { bcfGuid: r.bcfGuid, replies: r.replies.map((x, i) => (c.replies[i].id === x.id ? x : { ...x, id: '@new' })) } };
});
fs.writeFileSync(process.argv[2], JSON.stringify(out).replace(/[\u0080-\uffff]/g, (c) => '\\u' + c.charCodeAt(0).toString(16).padStart(4, '0')));
