// Oracle for patchesOf and curvedShadow of sheet-projcut.js.
//   node tests/asm_sheet_patches_oracle.mjs <app dir> tests/data/sheet_patches_oracle.json <manifold-3d/manifold.js>
// Pieces come from the JS kernel's sheet states of the parts in tests/fixtures (real manifold-3d wasm). patchesOf is run
// through a copy of the module that exports its private names, handed the real sheet-mesh helpers as installSheetProjcut
// would; the maps back (`back`) are sampled at points of each patch's shadow.
import { readFileSync } from 'node:fs';
import { setup, withExports } from './fp19b/common.mjs';
const S = await setup(process.argv, { manifold: true });
const { run, imp, M, appDir } = S;
const K = await imp('kernel.js');
const SM = await imp('sheet-mesh.js');
const X = await withExports(appDir, 'sheet-projcut.js', ['patchesOf', 'curvedShadow']);
X.installSheetProjcut({}, { fail: () => {}, stateFor: () => {}, edit: () => {}, store: () => {}, sketchOf: () => {}, panelPoint: SM.panelPoint, panelFlat: SM.panelFlat, bendFlat: SM.bendFlat, clipKeep: SM.clipKeep, secDirs: SM.secDirs, RMIN: SM.RMIN });
const fixture = JSON.parse(readFileSync(new URL('./fixtures/sheet_mesh_installers.json', import.meta.url), 'utf8')).cases;
const extra = JSON.parse(readFileSync(new URL('./fixtures/sheet_b2_parts.json', import.meta.url), 'utf8')).cases;
const want = ['bent', 'bent_z', 'hem_closed', 'contour_bent', 'flange_arc', 'flange_on_bent', 'flange_profiled'];
const extraWant = ['loft_rects', 'roll', 'roll_unroll_r', 'corner_miter', 'form_on_bend'];
const parts = [...fixture.filter((c) => want.includes(c.name)), ...extra.filter((c) => extraWant.includes(c.name))];
const unit = (a) => { const l = Math.hypot(...a); return a.map((x) => x / l); };
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const frame = (n, o) => { const nn = unit(n), h = Math.abs(nn[2]) < 0.9 ? [0, 0, 1] : [1, 0, 0]; const x = unit(cross(h, nn)), y = cross(nn, x); return { F: { o, x, y }, d: nn.map((q) => -q) }; };
const frames = [frame([0, 0, 1], [0, 0, 80]), frame([0.3, 0.2, 1], [10, 5, 90]), frame([0, 1, 0], [30, -40, 20]), frame([0.5, -0.6, 0.7], [20, 60, 70])];
const sumSh = (loops) => ({ n: loops.length, pts: loops.map((l) => l.length), area: loops.map((l) => l.reduce((s, p, i) => s + p[0] * l[(i + 1) % l.length][1] - l[(i + 1) % l.length][0] * p[1], 0) / 2), first: loops.map((l) => l[0]), last: loops.map((l) => l[l.length - 1]), sx: loops.map((l) => l.reduce((s, p) => s + p[0], 0)), sy: loops.map((l) => l.reduce((s, p) => s + p[1], 0)) });
for (const { name, part } of parts) {
  const r = K.regenerate(part, M, { batch: false });
  const st = [...r.sheetmetal.values()].pop();
  if (!st) continue;
  for (const pc of st.pieces) {
    if (!['panel', 'bend', 'roll', 'cleg'].includes(pc.k)) continue;
    if (pc.k === 'cleg' || (pc.k === 'bend' && pc.sec?.arc)) {
      const f = frames[1];
      run('curvedShadow', { name, pc, F: f.F, th: st.t }, () => { const q = X.curvedShadow(pc, f.F, st.t); return { n: q.length, ...sumSh(q), q0: q[0], qn: q[q.length - 1] }; });
      continue;
    }
    if (pc.k === 'bend' && pc.virtual) continue;
    if (name === 'flange_arc') continue;   // its circular wall's region is large: only the curved shadows are asked of it
    for (const f of frames) {
      run('patchesOf', { name, pc, F: f.F, d: f.d, th: st.t }, () => {
        const got = X.patchesOf(st, pc, f.F, f.d, st.t);
        return {
          patches: got.patches.map((p) => {
            const pts = p.shadow.flat(), stepN = Math.max(1, Math.ceil(pts.length / 12));
            const probes = pts.filter((_, i) => i % stepN === 0);
            const c = pts.reduce((s, q) => [s[0] + q[0] / pts.length, s[1] + q[1] / pts.length], [0, 0]);
            probes.push(c);
            return { step: p.step, rule: p.rule, shadow: sumSh(p.shadow), back: probes.map((q) => p.back(q) ?? null) };
          }),
          edges: got.edges.map((e) => ({ a: e.a, b: e.b })),
        };
      });
    }
  }
}
S.save();
