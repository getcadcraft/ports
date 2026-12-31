// DC_APP=<0.17.0 app folder> DC_KEYONLY=1 node --import ./reg.mjs o_rc_model.mjs <out.json>   (writes data/rc_model_017_oracle.json)
// model.js of 0.17.0 (a Model over starterState, levels renamed "Level 1/2"): addRc, updateRc, setRcSettings, saveMeshType, addLoose, removeLoose, removeRc,
// deleteMeshType, setPhaseOf; model A leaves rc with elements, model B (the only element removed, nothing else touched) leaves no rc at all.
import fs from 'node:fs';
import path from 'node:path';
const A = path.resolve((process.env.DC_APP || './app').replace(/\/?$/, '/'));
const M = await import(path.join(A, 'model.js'));
const J = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v));
const call = (m, op, ...a) => m.change(op, (tx) => tx[op](...a));
const mk = (name) => { const st = M.starterState(name); st.levels = st.levels.map((l, i) => ({ ...l, name: 'Level ' + (i + 1) })); return new M.Model(st); };
const beam = { kind: 'beam', name: 'B1', a: [0, 0, 3000], b: [4000, 0, 3000], w: 300, h: 600, stir: { bar: '#3', hook: 135, s: 250, ends: { len: 1200, s: 125 }, first: 50, rule: { k: 'fixed', n: 5 } } };
const beam2 = { kind: 'beam', name: 'B2', a: [0, 0, 3000], b: [4000, 0, 3000], w: 300, h: 600 };
const col = { kind: 'column', name: 'C1', x: 0, y: 0, z0: 0, z1: 3000, w: 400, d: 400, phase: 2 };
const wall = { kind: 'wall', name: 'W1', a: [0, 0], b: [4000, 0], z0: 0, z1: 3000, phase: 5 };
const ids = {};
const a = mk('T');
ids.r1 = call(a, 'addRc', beam);
ids.r2 = call(a, 'addRc', col);
call(a, 'updateRc', ids.r1, { h: 650, top: { bar: '#7', n: 3 } });
call(a, 'updateRc', ids.r2, { phase: 3 });
call(a, 'setRcSettings', { code: 'ec2', fc: 35, stock: 9000 });
call(a, 'saveMeshType', { name: 'M1', dL: 6, dC: 6, pL: 200, pC: 200 });
call(a, 'saveMeshType', { name: 'M1', dL: 8, dC: 8, pL: 200, pC: 200 });
try { call(a, 'saveMeshType', { name: 'M2', dL: 1 }); } catch (e) { /* the refusal is the Rust side's to compare */ }
ids.loose = call(a, 'addLoose', [{ pts: [[0, 0, 0], [1000, 0, 0]], db: 12.7, rc: 50 }, { pts: [[0, 0, 0], [0, 800, 0]], db: 19, rc: 40, bar: '#6' }]);
call(a, 'removeLoose', [ids.loose[0]]);
call(a, 'removeRc', [ids.r2]);
call(a, 'deleteMeshType', 'M1');
call(a, 'saveMeshType', { name: 'M3', dL: 6, dC: 6, pL: 200, pC: 200 });
call(a, 'removeLoose', null);
for (const f of [() => call(a, 'updateRc', 'nope', { h: 700 }), () => call(a, 'addRc', { kind: 'footing' }), () => call(a, 'updateRc', ids.r1, { phase: 0 })]) { try { f(); } catch (e) { /* refusals */ } }
call(a, 'setPhaseOf', [{ kind: 'rc', id: ids.r1 }], 2);
ids.r3 = call(a, 'addRc', wall);
const b = mk('B');
ids.b1 = call(b, 'addRc', beam2);
call(b, 'removeRc', [ids.b1]);
fs.writeFileSync(process.argv[2], JSON.stringify({ ids, a: { state: J(a.state), json: a.toJSON() }, b: { state: J(b.state), json: b.toJSON() } }));
