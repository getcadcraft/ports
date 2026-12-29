// node --import ./reg.mjs o_purlin_model.mjs ../data/purlin_model_oracle.json   (DC_APP = the DetailCraft 0.17.0 app folder; DC_KEYONLY=1 for the key echo)
// model.js of 0.17.0: addConnection / updateConnection of a purlin cleat over a beam, and a file with purlin connections read (params cleaned against
// PURLIN_DEFAULTS, a purlin that is its own support or a missing member dropped).
import fs from 'node:fs';
import path from 'node:path';
const A = path.resolve((process.env.DC_APP || './app').replace(/\/?$/, '/'));
const M = await import(path.join(A, 'model.js'));
const J = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v));
const call = (m, op, ...a) => m.change(op, (tx) => tx[op](...a));
const err = (f) => { try { f(); return null; } catch (e) { return e.message; } };
const mk = (name) => { const st = M.starterState(name); st.levels = st.levels.map((l, i) => ({ ...l, name: 'Level ' + (i + 1) })); return new M.Model(st); };
const a = mk('P');
const beam = call(a, 'addMember', { type: 'beam', profile: 'W12x50', start: [0, 0, 3000], end: [6000, 0, 3000] });
const pu = call(a, 'addMember', { type: 'beam', profile: 'C6x13', start: [1000, -2000, 3200], end: [1000, 2000, 3200] });
const j1 = call(a, 'addConnection', { type: 'purlin', purlin: pu, support: beam, params: { rows: 3, tp: 8, slotPu: 4 } });
const errs = [
  err(() => call(a, 'addConnection', { type: 'purlin', purlin: pu, support: beam })),
  err(() => call(a, 'addConnection', { type: 'purlin', purlin: beam, support: beam })),
  err(() => call(a, 'addConnection', { type: 'purlin', purlin: 'm999', support: beam })),
];
call(a, 'updateConnection', j1, { weld: 6, walls: 0 });
const file = {
  format: 'detailcraft', version: 2, name: 'PU',
  grids: { x: [{ label: '1', at: 0 }], y: [{ label: 'A', at: 0 }] }, levels: [{ name: 'Level 1', z: 0 }],
  members: [
    { id: 'm1', type: 'beam', profile: 'W12x50', material: 'A992', start: [0, 0, 3000], end: [6000, 0, 3000] },
    { id: 'm2', type: 'beam', profile: 'C6x13', material: 'A992', start: [1000, -2000, 3200], end: [1000, 2000, 3200] },
  ],
  connections: [
    { id: 'j1', type: 'purlin', purlin: 'm2', support: 'm1', params: { tp: 99999, rows: 4, grade: '', side: 1, hole: 'x', weld: 7 } },
    { id: 'j2', type: 'purlin', purlin: 'm1', support: 'm1', params: {} },
    { id: 'j3', type: 'purlin', purlin: 'm9', support: 'm1', params: {} },
  ],
  footings: [], stairs: [], bolts: [], profiles: [], phases: [{ n: 1, name: '' }], numbering: { perPhase: true }, issues: [],
};
const b = mk('X');
const warnings = b.load(JSON.stringify(file));
fs.writeFileSync(process.argv[2], JSON.stringify({ ids: { beam, pu, j1 }, errs, a: { state: J(a.state), json: a.toJSON() }, file, read: { warnings: J(warnings), state: J(b.state), json: b.toJSON() } }));
