// Oracle for cam-worker.js camProgram (PartCraft 0.17.0), run unchanged under node on the solids and studies of
// cam_program_a3_oracle (read from tests/data): the program of every operation with the stock simulated, the pattern's plate, the two
// sides, the cycle time and the Z-map (summarised: counts and weighted sums).
//   node tests/cam_worker_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_worker_oracle.json
import { start } from './cam_a2_lib.mjs';
import { readFileSync } from 'node:fs';
const L = await start(import.meta, process.argv);
const W = await L.imp('worker-ops.js');
await L.imp('cam-worker.js');
const load = (n) => JSON.parse(readFileSync(new URL('./data/' + n, import.meta.url), 'utf8'));
const A = load('cam_program_a3_oracle.json'), B = load('cam_program_a3b_oracle.json');
const byName = {}; for (const c of [...A.cases, ...B.cases]) byName[c.name] = c;
const wsum = (x, w = 7) => { let s = 0; for (let i = 0; i < x.length; i++) s += x[i] * ((i % w) + 1); return s; };
const zsum = (z) => (z ? { nPos: z.positions.length, nIdx: z.indices.length, sumPos: wsum(z.positions), sumIdx: wsum(z.indices), ...(z.colors ? { nCol: z.colors.length, sumCol: wsum(z.colors) } : {}) } : null);
const moves = (m) => { const s = [0, 0, 0]; let f = 0; for (const q of m) { if (q.p) for (let k = 0; k < 3; k++) s[k] += q.p[k] * (1 + (m.indexOf(q) % 5)); f += q.f || 0; } return { n: m.length, first: m.slice(0, 3), last: m.slice(-2), sum: s, f }; };
const summ = (r) => ({ ...r, paths: r.paths.map((p) => ({ ...p, moves: moves(p.moves) })), zmap: zsum(r.zmap), ...(r.zmapA ? { zmapA: zsum(r.zmapA) } : {}) });
const jc = (x) => JSON.parse(JSON.stringify(x));
function go(label, name, pattern, cell = 1) {
  const c = byName[name];
  if (!c) { console.log('NO CASE', name); return; }
  const regen = (name in B.cases.reduce((o, x) => ((o[x.name] = 1), o), {}) ? B : A).regen;
  const tools = (name in B.cases.reduce((o, x) => ((o[x.name] = 1), o), {}) ? B : A).tools;
  const study = jc({ ...c.study, tools });
  if (pattern) study.setup.pattern = pattern;
  L.run('camProgram', { label, name, cell, pattern: pattern || null }, () => summ(W.OPS.camProgram({ study: jc(study), regen: jc(regen), cell }, { progress() {}, transfer() {} })));
}
const names = ['face', 'pocket_floor', 'pocket_hole', 'contour_tabs', 'drill_peck', 'program_mixed', 'sides_two', 'parallel_ball', 'tilted', 'rough_rows', 'waterline_ball', 'probe_top', 'thread_inside', 'errors', 'tool_not_fit', 'parallel_two_sided', 'rotary_along', 'turn_program', 'five_ball', 'deburr_chamfer', 'bore_hole', 'blend_two_lines', 'scallop_ball'];
for (const n of names) go(n, n, null);
go('face_cell0', 'face', null, 0); go('pocket_cell2', 'pocket_floor', null, 2);
const pat = (p) => p;
go('face_grid', 'face', pat({ kind: 'grid', nx: 2, ny: 2, dx: 170, dy: 40 }));
go('pocket_grid_off', 'pocket_floor', pat({ kind: 'grid', nx: 3, ny: 1, dx: 170, dy: 0, off: [1] }));
go('contour_list', 'contour_tabs', pat({ kind: 'list', list: [[0, 100], [170, 0]], order: 'place' }));
go('drill_overlap', 'drill_peck', pat({ kind: 'grid', nx: 2, ny: 1, dx: 30, dy: 0 }));
go('program_grid', 'program_mixed', pat({ kind: 'grid', nx: 2, ny: 1, dx: 180, dy: 0, order: 'place' }));
go('sides_pattern', 'sides_two', pat({ kind: 'grid', nx: 2, ny: 1, dx: 180, dy: 0 }));
go('turn_pattern', 'turn_program', pat({ kind: 'grid', nx: 2, ny: 1, dx: 180, dy: 0 }));
go('tilted_pattern', 'tilted', pat({ kind: 'grid', nx: 2, ny: 1, dx: 180, dy: 0 }));
go('probe_grid', 'probe_top', pat({ kind: 'grid', nx: 2, ny: 1, dx: 180, dy: 0 }));
// hostile: damaged studies
for (const [label, st] of [['not_object', null], ['no_version', {}], ['newer', { version: 99 }], ['no_tools', { version: byName.face.study.version }]]) L.run('camProgram', { label, study: st }, () => W.OPS.camProgram({ study: st, regen: jc(A.regen), cell: 1 }, { progress() {}, transfer() {} }));
L.finish();
