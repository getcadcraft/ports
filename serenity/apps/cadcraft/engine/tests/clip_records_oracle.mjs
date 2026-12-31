// Oracle for clip.rs read_clip_with / Clipboard::put (clipboard.js readClip: extended records and `xrec`; CadCraft 0.17.0):
//   node tests/clip_records_oracle.mjs <0.17.0 app dir> > tests/data/clip_records_oracle.json
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = path.resolve(process.argv[2] || '../../apps-src/cadcraft-0.17.0/app');
const { readClip } = await import(pathToFileURL(path.join(APP, 'clipboard.js')).href);
const base = (entities, blocks) => ({ format: 'cadcraft-clipboard', version: 1, id: 'abc', time: 5, units: 'mm', space: 'model', from: 'x', entities, blocks: blocks || [], layers: [] });
const line = (extra = {}) => ({ type: 'line', layer: '0', color: null, x1: 0, y1: 0, x2: 5, y2: 5, ...extra });
const dict = (records, extra = {}) => ({ records, ...extra });
const rec = (name, data, extra = {}) => ({ name, data, ...extra });
const ok = [rec('APP', [[1, 'text'], [10, { x: 1, y: 2, z: 3 }], [40, 1.5], [70, 5], [90, 100000], [160, 9007199254740991], [160, '9223372036854775807'], [280, 200], [290, 1], [310, 'ff00'], [1071, 5]])];
const cases = [
  ['plain', base([line()])],
  ['records', base([line({ _dwgXrecords: dict(ok) })])],
  ['records_dict_opts', base([line({ _dwgXrecords: dict(ok, { hardOwner: 1, cloning: 3, ownerReactor: true }) })])],
  ['records_in_block', base([{ type: 'insert', layer: '0', x: 0, y: 0, block: 'B' }], [{ name: 'B', entities: [line({ _dwgXrecords: dict(ok) })] }])],
  ['records_on_text', base([{ type: 'text', layer: '0', x: 0, y: 0, h: 1, s: 'a', _dwgXrecords: dict(ok) }])],
  ['records_big_coord', base([line({ _dwgXrecords: dict([rec('A', [[40, 1e15], [10, { x: 1e15, y: 1, z: 1 }]])]) })])],
  ['records_empty_list', base([line({ _dwgXrecords: dict([]) })])],
  ['records_not_object', base([line({ _dwgXrecords: [] })])],
  ['records_extra_field', base([line({ _dwgXrecords: dict(ok, { foo: 1 }) })])],
  ['records_hard_bad', base([line({ _dwgXrecords: dict(ok, { hardOwner: 2 }) })])],
  ['records_cloning_bad', base([line({ _dwgXrecords: dict(ok, { cloning: 6 }) })])],
  ['records_reactor_bad', base([line({ _dwgXrecords: dict(ok, { ownerReactor: 1 }) })])],
  ['record_acad', base([line({ _dwgXrecords: dict([rec('ACAD_FOO', [[1, 'x']])]) })])],
  ['record_dup', base([line({ _dwgXrecords: dict([rec('a', [[1, 'x']]), rec('A', [[1, 'x']])]) })])],
  ['record_noname', base([line({ _dwgXrecords: dict([rec('', [[1, 'x']])]) })])],
  ['record_ctrl_name', base([line({ _dwgXrecords: dict([rec('a\u0001', [[1, 'x']])]) })])],
  ['record_proto', base([line({ _dwgXrecords: dict([rec('__proto__', [[1, 'x']])]) })])],
  ['record_constructor', base([line({ _dwgXrecords: dict([rec('constructor', [[1, 'x']])]) })])],
  ['record_extra_field', base([line({ _dwgXrecords: dict([rec('a', [[1, 'x']], { hard: true })]) })])],
  ['record_cloning', base([line({ _dwgXrecords: dict([rec('a', [[1, 'x']], { cloning: 2, ownerReactor: false })]) })])],
  ['record_cloning_bad', base([line({ _dwgXrecords: dict([rec('a', [[1, 'x']], { cloning: -1 })]) })])],
  ['pair_1005', base([line({ _dwgXrecords: dict([rec('a', [[1005, 'x']])]) })])],
  ['pair_handle', base([line({ _dwgXrecords: dict([rec('a', [[330, 'x']])]) })])],
  ['pair_code_float', base([line({ _dwgXrecords: dict([rec('a', [[1.5, 'x']])]) })])],
  ['pair_unknown_code', base([line({ _dwgXrecords: dict([rec('a', [[3000, 'x']])]) })])],
  ['pair_str_num', base([line({ _dwgXrecords: dict([rec('a', [[1, 5]])]) })])],
  ['pair_str_long', base([line({ _dwgXrecords: dict([rec('a', [[1, 'x'.repeat(65535)]])]) })])],
  ['pair_str_toolong', base([line({ _dwgXrecords: dict([rec('a', [[1, 'x'.repeat(65536)]])]) })])],
  ['pair_bin_odd', base([line({ _dwgXrecords: dict([rec('a', [[310, 'abc']])]) })])],
  ['pair_bin_nonhex', base([line({ _dwgXrecords: dict([rec('a', [[310, 'zz']])]) })])],
  ['pair_pt_two', base([line({ _dwgXrecords: dict([rec('a', [[10, { x: 1, y: 2 }]])]) })])],
  ['pair_pt_four', base([line({ _dwgXrecords: dict([rec('a', [[10, { x: 1, y: 2, z: 3, w: 4 }]])]) })])],
  ['pair_dbl_str', base([line({ _dwgXrecords: dict([rec('a', [[40, '1']])]) })])],
  ['pair_bool_2', base([line({ _dwgXrecords: dict([rec('a', [[290, 2]])]) })])],
  ['pair_i8_256', base([line({ _dwgXrecords: dict([rec('a', [[280, 256]])]) })])],
  ['pair_i8_neg', base([line({ _dwgXrecords: dict([rec('a', [[280, -1]])]) })])],
  ['pair_i16_over', base([line({ _dwgXrecords: dict([rec('a', [[60, 32768]])]) })])],
  ['pair_i16_min', base([line({ _dwgXrecords: dict([rec('a', [[60, -32768]])]) })])],
  ['pair_i32_over', base([line({ _dwgXrecords: dict([rec('a', [[90, 2147483648]])]) })])],
  ['pair_i32_float', base([line({ _dwgXrecords: dict([rec('a', [[90, 1.5]])]) })])],
  ['pair_i64_str_ok', base([line({ _dwgXrecords: dict([rec('a', [[160, '-9223372036854775808']])]) })])],
  ['pair_i64_str_over', base([line({ _dwgXrecords: dict([rec('a', [[160, '9223372036854775808']])]) })])],
  ['pair_i64_str_zero_lead', base([line({ _dwgXrecords: dict([rec('a', [[160, '012']])]) })])],
  ['pair_i64_str_junk', base([line({ _dwgXrecords: dict([rec('a', [[160, '12x']])]) })])],
  ['pair_i64_unsafe_num', base([line({ _dwgXrecords: dict([rec('a', [[160, 9007199254740992]])]) })])],
  ['pair_short', base([line({ _dwgXrecords: dict([rec('a', [[1]])]) })])],
  ['xrec_ok', base([line({ xrec: [{ name: 'MY', cloning: 2, hard: false, data: [[1, 'x'], [10, { x: 1, y: 2 }]] }] })])],
  ['xrec_defaults', base([line({ xrec: [{ name: 'MY', data: [[70, true]] }] })])],
  ['xrec_reserved', base([line({ xrec: [{ name: 'ACAD_X', data: [] }] })])],
  ['xrec_ref', base([line({ xrec: [{ name: 'MY', data: [[330, 'AB']] }] })])],
  ['xrec_not_list', base([line({ xrec: 5 })])],
  ['xrec_empty', base([line({ xrec: [] })])],
  ['xrec_in_block', base([{ type: 'insert', layer: '0', x: 0, y: 0, block: 'B' }], [{ name: 'B', entities: [line({ xrec: [{ name: 'a', data: [] }] })] }])],
  ['xrec_bad_in_block', base([{ type: 'insert', layer: '0', x: 0, y: 0, block: 'B' }], [{ name: 'B', entities: [line({ xrec: [{ name: 'ACAD', data: [] }] })] }])],
  ['private_field', base([line({ _other: 1 })])],
];
const out = [];
for (const [name, clip] of cases) for (const include of [true, false]) {
  const raw = JSON.stringify(clip);
  const r = readClip(raw, { includeRecords: include });
  out.push({ name, include, raw, out: r.error !== undefined ? { error: r.error } : { clip: r.clip } });
}
console.log(JSON.stringify(out));
