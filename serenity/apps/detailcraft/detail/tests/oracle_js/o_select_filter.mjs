// node --import ./reg.mjs o_select_filter.mjs ../data/select_filter_oracle.json   (DC_APP = the DetailCraft 0.17.0 app folder; DC_KEYONLY=1)
// select-filter.js filterMembers and combine of 0.17.0 on a model made with model.js (beams, columns and a brace of several profiles, materials and phases,
// connections between them, two locked members), built with build.js and marked with marks.js. The ops that made the model are in the file, to be replayed.
import fs from 'node:fs';
import path from 'node:path';
const A = path.resolve((process.env.DC_APP || './app').replace(/\/?$/, '/'));
const M = await import(path.join(A, 'model.js'));
const { build } = await import(path.join(A, 'build.js'));
const { markParts } = await import(path.join(A, 'marks.js'));
const F = await import(path.join(A, 'select-filter.js'));
const J = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v));
const st = M.starterState('S');
st.levels = st.levels.map((l, i) => ({ ...l, name: 'Level ' + (i + 1) }));
const m = new M.Model(st);
const ops = [];
const call = (op, ...a) => { ops.push([op, ...J(a)]); return m.change(op, (tx) => tx[op](...a)); };
const mem = (type, profile, start, end, extra = {}) => { try { return call('addMember', { type, profile, start, end, ...extra }); } catch (e) { throw new Error(profile + ': ' + e.message); } };
const c1 = mem('column', 'W12x50', [0, 0, 0], [0, 0, 3000]);
const c2 = mem('column', 'W12x50', [6000, 0, 0], [6000, 0, 3000]);
const c3 = mem('column', 'HSS6x6x1/4', [12000, 0, 0], [12000, 0, 3000]);
const b1 = mem('beam', 'W16x31', [0, 0, 3000], [6000, 0, 3000]);
const b2 = mem('beam', 'W16x31', [6000, 0, 3000], [12000, 0, 3000]);
const b3 = mem('beam', 'W12x26', [0, 5000, 3000], [4000, 5000, 3000]);
const b4 = mem('beam', 'C10x15.3', [0, 8000, 3000], [2500, 8000, 3000]);
const br = mem('brace', 'HSS4x4x1/4', [0, 0, 0], [6000, 0, 3000]);
call('addConnection', { type: 'endplate', beam: b1, end: 'start', column: c1 });
call('addConnection', { type: 'sheartab', beam: b2, end: 'end', column: c3 });
call('addConnection', { type: 'baseplate', column: c1 });
call('setPhaseOf', [{ kind: 'member', id: b2 }, { kind: 'member', id: c3 }], 2);
call('setPhaseOf', [{ kind: 'member', id: b4 }], 3);
call('setLocked', [b1, c2], true);
const state = m.state, built = build(state), marks = markParts(built, { perPhase: true });
const ids = [c1, c2, c3, b1, b2, b3, b4, br];
const crits = [
  {}, { match: 'any' }, { types: [] }, { types: ['beam'] }, { types: ['beam', 'brace'] }, { types: ['column'], match: 'any' },
  { profile: 'W12x50' }, { profile: 'w12*' }, { profile: 'W12*, HSS*' }, { profile: 'W*x31' }, { profile: '*' }, { profile: '*x*x*' }, { profile: 'HSS4x4x1/4,C10x15.3' },
  { material: 'A992' }, { material: 'a*' }, { material: 'nothing' }, { profile: ' ' }, { profile: ',,' },
  { mark: 'B1' }, { mark: 'b1' }, { mark: 'C*' }, { mark: 'B*, A1' }, { mark: 'c1, x' }, { mark: 'a*' },
  { phases: [1] }, { phases: [2] }, { phases: [2, 3] }, { phases: [9] },
  { min: 3000 }, { max: 3000 }, { min: 2500, max: 4000 }, { min: '5000' }, { max: '' }, { min: 0, max: 0 }, { min: 6708.2 }, { min: 6708, max: 6708.5 }, { min: 'x' },
  { locked: true }, { locked: false }, { connected: true }, { connected: false },
  { types: ['beam'], profile: 'W16*' }, { types: ['beam'], profile: 'W16*', match: 'any' }, { types: ['column'], phases: [2], match: 'all' }, { locked: true, connected: true }, { locked: true, connected: true, match: 'any' },
  { types: ['beam'], min: 5000, locked: false }, { mark: 'B*', phases: [3] }, { phases: [1], hidden: 1 },
];
const pm = (id) => marks.partMark.get(id), am = (id) => marks.asmMark.get(marks.asmOf.get(id));
crits.push({ mark: pm(b1) }, { mark: String(pm(b1)).toLowerCase() }, { mark: `${pm(c1)}, ${pm(b3)}` }, { mark: '*-' + String(pm(b1)).split('-').pop().replace(/\d+$/, '') + '*' }, { mark: am(b1) || 'none' }, { mark: [pm(c3), am(c3)].filter(Boolean).join(',') },
  { mark: pm(b1), match: 'any', types: ['column'] }, { mark: pm(br), phases: [1] }, { mark: String(pm(b1)).toUpperCase() });
const hiddens = [[], [2], [1, 2, 3]];
const withins = [null, [c1, b1, b2], []];
const cases = [];
for (const [ci, crit] of crits.entries()) for (const [hi, hidden] of hiddens.entries()) {
  if (hi && ci % 3) continue;
  for (const [wi, within] of withins.entries()) {
    if (wi && (ci + hi) % 4) continue;
    for (const useBuilt of [true, false]) {
      if (!useBuilt && ci % 5) continue;
      const r = F.filterMembers(state, crit, { built: useBuilt ? built : null, marks: useBuilt ? marks : null, hidden: new Set(hidden), within: within ? new Set(within) : null });
      cases.push({ crit, hidden, within, useBuilt, r: r === null ? null : r.map((x) => x.id) });
    }
  }
}
const sel = [{ kind: 'member', id: c1 }, { kind: 'member', id: b3 }, { kind: 'connection', id: 'j1' }, { kind: 'footing', id: 'f1' }];
const found = [state.members.find((x) => x.id === b3), state.members.find((x) => x.id === br), state.members.find((x) => x.id === c2)];
const combines = F.MODES.concat(['nonsense']).map((mode) => ({ mode, r: J(F.combine(sel, found, mode)) }));
combines.push({ mode: 'add', empty: true, r: J(F.combine([], found, 'add')) }, { mode: 'keep', none: true, r: J(F.combine(sel, [], 'keep')) });
fs.writeFileSync(process.argv[2], JSON.stringify({ ops, ids, cases, found: found.map((x) => x.id), sel, combines }));
