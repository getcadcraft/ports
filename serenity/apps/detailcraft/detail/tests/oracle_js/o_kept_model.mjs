// node --import ./reg.mjs o_kept_model.mjs ../data/kept_model_oracle.json   (DC_APP = the DetailCraft 0.17.0 app folder)
// model.js of 0.17.0: keepMarks / releaseMarks and a file with keptMarks (bad records and repeated ids dropped, the last one of an id kept in the first's place).
import fs from 'node:fs';
import path from 'node:path';
const A = path.resolve((process.env.DC_APP || './app').replace(/\/?$/, '/'));
const M = await import(path.join(A, 'model.js'));
const J = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v));
const mk = (name) => { const st = M.starterState(name); st.levels = st.levels.map((l, i) => ({ ...l, name: 'Level ' + (i + 1) })); return new M.Model(st); };
const call = (m, op, ...a) => m.change(op, (tx) => tx[op](...a));
const k = (id, m, p, s, ids) => ({ id, m, p, s, ids });
const list = [
  k('part:B1', 'B1', 1, '0123456789ABCDEF', ['m1', 'm2']),
  k('asm:1-A2', '1-A2', 2, 'FEDCBA9876543210', ['m3']),
  k('part:B1', 'B1', 3, '0123456789ABCDEF', ['m9', 'bad id', 'x'.repeat(81)]),
  k('foot:F1', 'F1', 1.5, '0123456789ABCDEF', 'nope'),
  k('part:X', 'X', 1, '0123456789ABCDEF', []),
  k('part:B2', 'B2', 1, '0123456789abcdef', []),
  null, 7, k('part:B3', 'B3', 1000, '0123456789ABCDEF', ['m4']),
];
const a = mk('K');
call(a, 'keepMarks', list.slice(0, 2));
const s1 = J(a.state);
call(a, 'keepMarks', list.slice(2));
const s2 = J(a.state), j2 = a.toJSON();
call(a, 'releaseMarks');
const file = { format: 'detailcraft', version: 2, name: 'KP', grids: { x: [{ label: '1', at: 0 }], y: [{ label: 'A', at: 0 }] }, levels: [{ name: 'Level 1', z: 0 }],
  members: [], connections: [], footings: [], stairs: [], bolts: [], profiles: [], phases: [{ n: 1, name: '' }], numbering: { perPhase: false }, issues: [], keptMarks: list };
const b = mk('X');
b.load(JSON.stringify(file));
fs.writeFileSync(process.argv[2], JSON.stringify({ list, s1, s2, j2, released: J(a.state), file, read: { state: J(b.state), json: b.toJSON() } }));
