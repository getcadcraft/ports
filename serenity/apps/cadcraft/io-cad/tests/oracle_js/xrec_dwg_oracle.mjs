// Oracle for xrec_dwg.rs (xrec.js xrecFromDwg / linkXrec, CadCraft 0.17.0):
//   node tests/oracle_js/xrec_dwg_oracle.mjs <0.17.0 app dir> > tests/data/xrec_dwg_oracle.json
// Models of cc-dwg's shape (objects by handle) with good, reserved, damaged and hostile records; the records read and what is skipped, and
// the objects and entities after linkXrec.
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = path.resolve(process.argv[2] || '../../apps-src/cadcraft-0.17.0/app');
const { xrecFromDwg, linkXrec } = await import(pathToFileURL(path.join(APP, 'xrec.js')).href);
const xr = (h, data, extra = {}) => ({ handle: h, type: 'XRECORD', owner: 'D1', data, ...extra });
const good = [[1000, 'hello'], [40, 2.5], [10, { x: 1, y: 2, z: 3 }], [70, 7], [310, 'AB01'], [1071, 5]];
const dict = (entries, extra = {}) => ({ handle: 'D1', type: 'DICTIONARY', entries, ...extra });
const many = Object.fromEntries(Array.from({ length: 70 }, (_, i) => ['R' + i, 'X' + i]));
const manyObjs = Array.from({ length: 70 }, (_, i) => xr('X' + i, [[1, 'v' + i]]));
const from = [
  { name: 'good', e: { extDict: 'D1' }, objs: [dict({ MINE: 'A1', OTHER: 'A2' }, { hardOwner: 1 }), xr('A1', good, { cloning: 3 }), xr('A2', [[1, 'x']])] },
  { name: 'reserved', e: { extDict: 'D1' }, objs: [dict({ ACAD_X: 'A1', acdb_y: 'A2', ADSK_Z: 'A3', AEC_W: 'A4', '*star': 'A5', Mine: 'A6' }), ...['A1', 'A2', 'A3', 'A4', 'A5', 'A6'].map((h) => xr(h, [[1, 'x']]))] },
  { name: 'damaged', e: { extDict: 'D1' }, objs: [dict({ P: 'A1', I: 'A2', D: 'A3', U: 'A4', OK: 'A5' }), xr('A1', [[1, 'x']], { partial: true }), xr('A2', [[1, 'x']], { incompleteData: true }), xr('A3', [[1, 'x']], { damaged: 1 }), xr('A4', [[1, 'x']], { undecoded: true }), xr('A5', [[1, 'x']])] },
  { name: 'not_xrecord', e: { extDict: 'D1' }, objs: [dict({ SUB: 'A1', NONE: 'A9', OK: 'A2' }), { handle: 'A1', type: 'DICTIONARY', entries: {} }, xr('A2', [[1, 'x']])] },
  { name: 'refs', e: { extDict: 'D1' }, objs: [dict({ A: 'A1', B: 'A2', C: 'A3', D: 'A4' }), xr('A1', [[330, 'ABC']]), xr('A2', [[1005, '1F']]), xr('A3', [[1, 'x'], [40, NaN]]), xr('A4', [[1, 7]])] },
  { name: 'many', e: { extDict: 'D1' }, objs: [dict(many), ...manyObjs] },
  { name: 'no_dict', e: { extDict: 'ZZ' }, objs: [dict({ A: 'A1' }), xr('A1', [[1, 'x']])] },
  { name: 'no_ext', e: {}, objs: [dict({ A: 'A1' }), xr('A1', [[1, 'x']])] },
  { name: 'no_entries', e: { extDict: 'D1' }, objs: [{ handle: 'D1', type: 'DICTIONARY' }] },
  { name: 'entries_null', e: { extDict: 'D1' }, objs: [{ handle: 'D1', type: 'DICTIONARY', entries: null }] },
  { name: 'order', e: { extDict: 'D1' }, objs: [dict({ b: 'A1', 2: 'A2', 1: 'A3', a: 'A4' }), xr('A1', [[1, 'b']]), xr('A2', [[1, 'two']]), xr('A3', [[1, 'one']]), xr('A4', [[1, 'a']])] },
  { name: 'cloning', e: { extDict: 'D1' }, objs: [dict({ A: 'A1', B: 'A2', C: 'A3', D: 'A4' }, { hardOwner: 0 }), xr('A1', [[1, 'x']], { cloning: 7 }), xr('A2', [[1, 'x']], { cloning: 0 }), xr('A3', [[1, 'x']], { cloning: 2.5 }), xr('A4', undefined)] },
  { name: 'numeric_handle', e: { extDict: 255 }, objs: [{ handle: 255, type: 'DICTIONARY', entries: { A: 256 } }, { handle: 256, type: 'XRECORD', data: [[1, 'n']] }] },
  { name: 'dup_names', e: { extDict: 'D1' }, objs: [dict({ Mine: 'A1', MINE: 'A2' }), xr('A1', [[1, 'a']]), xr('A2', [[1, 'b']])] },
  { name: 'bad_values', e: { extDict: 'D1' }, objs: [dict({ A: 'A1', B: 'A2', C: 'A3', D: 'A4', E: 'A5' }), xr('A1', [[310, 'xyz']]), xr('A2', [[10, { x: 1 }]]), xr('A3', [[70, 1.5]]), xr('A4', [[70, true]]), xr('A5', [[9999, 'x']])] },
];
const out = { from: [], link: [] };
for (const c of from) {
  const byH = new Map(c.objs.map((o) => [String(o.handle), o]));
  const r = xrecFromDwg(c.e, byH);
  out.from.push({ name: c.name, e: c.e, objs: c.objs, result: r });
}
const rec = (name, data, extra = {}) => ({ name, cloning: 1, hard: true, data, ...extra });
const links = [
  { name: 'empty', pending: [], objects: [{ handle: '1', type: 'X' }] },
  { name: 'fresh', pending: [[{ type: 'line' }, [rec('MINE', [[1, 'a'], [40, 1]])]]], objects: [] },
  { name: 'has_handle', pending: [[{ type: 'line', handle: 'AB' }, [rec('MINE', [[1, 'a']]), rec('TWO', [[70, 3]], { cloning: 2 })]]], objects: [{ handle: 'AB', type: 'LINE' }] },
  { name: 'existing_dict', pending: [[{ type: 'line', handle: 'AB', extDict: '00D1' }, [rec('MINE', [[1, 'a']]), rec('NEW', [[1, 'b']])]]], objects: [{ handle: 'D1', type: 'DICTIONARY', entries: { mine: 'Q1' }, raw: 'zz', hardOwner: 1 }, { handle: 'Q1', type: 'XRECORD', data: [] }] },
  { name: 'dict_without_entries', pending: [[{ type: 'line', handle: 'AB', extDict: 'D1' }, [rec('NEW', [[1, 'b']])]]], objects: [{ handle: 'D1', type: 'DICTIONARY', raw: 1 }] },
  { name: 'dict_missing', pending: [[{ type: 'line', handle: 'AB', extDict: 'GONE' }, [rec('NEW', [[1, 'b']])]]], objects: [{ handle: 'X1', type: 'LINE' }] },
  { name: 'invalid_skipped', pending: [[{ type: 'line' }, [rec('ACAD_X', [[1, 'a']])]], [{ type: 'circle' }, 'nope'], [{ type: 'arc' }, [rec('OK', [[1, 'a']])]]], objects: [] },
  { name: 'two_entities', pending: [[{ type: 'line' }, [rec('A', [[1, 'a']])]], [{ type: 'circle', handle: '7' }, [rec('B', [[1, 'b']])]]], objects: [{ handle: '7', type: 'CIRCLE' }, null, { type: 'x' }] },
  { name: 'no_cloning', pending: [[{ type: 'line' }, [{ name: 'C', data: [[1, 'x']] }]]], objects: [] },
];
for (const c of links) {
  const pending = c.pending.map(([e, x]) => [structuredClone(e), x]);
  const objects = structuredClone(c.objects);
  const before = JSON.stringify(objects);
  const res = linkXrec(pending, objects);
  out.link.push({ name: c.name, pending: c.pending, objects: c.objects, entities: pending.map(([e]) => e), result: res, objectsUntouched: JSON.stringify(objects) === before });
}
console.log(JSON.stringify(out, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? '$' + String(v).replace('Infinity', 'Inf').replace('-Inf', '-Inf') : v === undefined ? null : v)));
