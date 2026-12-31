// The Node oracle for systems-tree.js (BimCraft 0.17.0). Writes <out-dir>/systems_tree_oracle.json.
//   node tests/oracle_js/systems_tree.mjs <out-dir> <bimcraft-0.17.0 release folder>
import { imp, write } from './pure.mjs';
import fs from 'node:fs'; import os from 'node:os'; import path from 'node:path'; import { pathToFileURL } from 'node:url'; import { release } from './pure.mjs';
// sizeValue and bySize are not exported: run a copy with an export line added
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'systems-tree-'));
fs.writeFileSync(path.join(tmp, 'systems-tree.js'), fs.readFileSync(path.join(release(process.argv[3]), 'app', 'systems-tree.js'), 'utf8') + '\nexport { sizeValue, bySize, natural };\n');
const S = await import(pathToFileURL(path.join(tmp, 'systems-tree.js')).href);
const flat = (o) => JSON.parse(JSON.stringify(o, (k, v) => (v === Infinity ? '$Inf' : v === -Infinity ? '$-Inf' : typeof v === 'number' && Number.isNaN(v) ? '$NaN' : v)));
const out = { size: [], nat: [], tree: [], csv: [], text: [] };
const labels = ['1/2"', '1 1/2"', 'DN25', '300x200', '', 'abc', '3/4', '10', '2', '1  1/2', '1\u00a01/2', '1 1/0', '1/0', '12.5', 'DN 100', '0', '1 /2', '1 1/', ' 5', 'x9y', '1/2/3', '1 2/3 4/5', 5, null, undefined, '٣', '3/4"', '2 1/2"', '6 5/8'];
for (const l of labels) out.size.push({ l: l === undefined ? '$undef' : l, out: flat(S.sizeValue(l)) });
const pairs = [['a', 'B'], ['B', 'a'], ['a', 'A'], ['A', 'a'], ['item 2', 'item 10'], ['item 10', 'item 2'], ['x', 'x'], ['é', 'e'], ['', 'a'], ['1/2"', '3/4"'], ['DN25', 'DN100'], ['DN25', 'dn25'], ['300x200', '300x100'], [1, 2], [null, 'null'], ['Zebra', 'apple'], ['a-b', 'a b'], ['a_b', 'a-b']];
for (const [a, b] of pairs) out.nat.push({ a, b, nat: Math.sign(S.natural(a, b)), size: Math.sign(S.bySize(a, b)) });
const systems = [
  { id: 's1', kind: 'pipe', key: 'CW', name: 'Cold water', color: '#00f', source: [{ id: 100, name: 'Tank' }], ids: [1, 2] },
  { id: 's2', kind: 'duct', key: 'SA', name: 'Supply air 2', source: [{ id: 200, name: 'AHU-1' }, { id: 201, name: 'AHU-2' }] },
  { id: 's3', kind: 'electrical', key: 'L1', name: 'Lighting', source: [], ids: [] },
  { id: 's4', kind: 'pipe', key: 'HW', name: 'hot water', source: [{ id: 101, name: 'Boiler' }] },
  { id: 's5', kind: 'duct', key: 'SA', name: 'Supply air 10', source: [{ id: 202, name: 'AHU-3' }] },
  { id: 's6', kind: 'gas', key: 'NG', name: 'Gas', source: [{ id: 300, name: 'Meter' }] },
  { id: 's7', kind: 'pipe', key: 'CW', name: 'Cold water', source: [{ id: 102, name: 'Pump' }] },
  { id: 's8', kind: 'pipe', key: 'DW', name: 'Drain', source: [] },
];
const runs = [
  { id: 'r1', system: 's1', size: '1/2"', length: 3.5, ids: [10, 11] }, { id: 'r2', system: 's1', size: '1 1/2"', length: 2.25, ids: [12], open: [{ id: 13, name: 'stub' }] }, { id: 'r3', system: 's1', size: '1/2"', length: '4', ids: [14, 15] }, { id: 'r4', system: 's1', size: '3/4"', length: 'x', ids: [16] },
  { id: 'r5', system: 's2', size: '300x200', length: 10, ids: [20] }, { id: 'r6', system: 's2', size: '100x100', length: 1.005, ids: [21, 22] }, { id: 'r7', system: null, size: '1"', length: 1, ids: [90, 91], open: [{ id: 92, name: 'free end' }] }, { id: 'r8', system: 'nope', size: 'DN25', length: 2, ids: [93] },
  { id: 'r9', system: 's4', size: 'DN25', length: 7, ids: [30] }, { id: 'r10', system: 's4', size: 'DN100', length: 8, ids: [31] }, { id: 'r11', system: 's4', size: 'DN32', length: 8, ids: [32, 1] }, { id: 'r12', system: 's6', size: 'abc', length: 1, ids: [40] }, { id: 'r13', system: 's6', size: 'DN25', length: 1, ids: [41] },
  { id: 'r14', system: 's3', size: '', length: 0, ids: [50], open: [{ id: 51, name: 'open' }, { id: 52, name: 'open2' }] },
];
const fittings = [{ system: 's1', what: 'Elbow', n: 4, ids: [60, 61, 62, 63] }, { system: 's1', what: 'Valve ball', valve: true, n: 2, ids: [64, 65] }, { system: 's1', what: 'Tee', n: 1, ids: [66] }, { system: 's1', what: 'tee 2', valve: false, n: 3, ids: [67] }, { system: 'zz', what: 'Orphan', n: 1, ids: [94] }, { system: 's2', what: 'Damper', valve: true, n: 1, ids: [70] }];
const served = [{ system: 's1', id: 80, name: 'Sink 10' }, { system: 's1', id: 81, name: 'Sink 2' }, { system: 's1', id: 80, name: 'dup' }, { system: 's2', id: 82, name: 'Grille' }, { system: 'q', id: 83, name: 'lost' }, { system: 's1', id: 84, name: 'wc' }];
const loose = [{ id: 95, name: 'part 10' }, { id: 96, name: 'part 2' }, { id: 91, name: 'dup id' }];
const inputs = [
  { systems, runs, fittings, served, loose }, {}, { systems: [] }, { systems: [systems[0]] }, { systems: systems.slice(0, 2), runs: [runs[6]] }, { loose: [{ id: 1, name: 'a' }] }, { systems: [systems[2]], runs: [] },
  { systems: [{ ...systems[0] }, { ...systems[6], id: 's1', name: 'Replaced' }], runs: [{ id: 'q', system: 's1', size: 'DN50', length: 1, ids: [1] }] },
  { systems: [{ id: 'k', kind: 'zeta', key: 'Z', name: 'Z', source: [{ id: 1, name: 'x' }] }, { id: 'k2', kind: 'alpha', key: 'A', name: 'A', source: [{ id: 1, name: 'x' }] }] },
];
for (const inp of inputs) {
  const t = S.buildSystemsTree(inp);
  const rev = S.buildSystemsTree(inp, { sizeOrder: (a, b) => String(b).localeCompare(String(a), undefined, { numeric: true }) });
  out.tree.push({ inp, tree: flat(t), marks: flat(S.treeMarks(t)), rev: flat(rev), filters: ['', 'water', 'DN', 'ELBOW', 'sink', 'tank', '  grille ', 'zzz', '1/2', 'ahu'].map((q) => ({ q, out: flat(S.filterTree(t, q)) })), csv: flat(S.treeCsvRows(t)), csvFmt: flat(S.treeCsvRows(t, (x) => x.toFixed(1) + 'm')), text: S.csvText(S.treeCsvRows(t)) });
}
out.text = [[['a', 'b,c', 'd"e', 'f\ng', 1, null, undefined, 0, ''], []], [], [['x']]].map((rows) => ({ rows: flat(rows), out: S.csvText(rows) }));
fs.rmSync(tmp, { recursive: true, force: true });
write(process.argv[2] || '.', 'systems_tree_oracle.json', out);
