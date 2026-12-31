// MC_APP=<modelcraft-0.17.0>/app MC_TMP=<scratch folder> node o_tray_solid.mjs <out.json> <manifold-3d>/manifold.js <data/tool_tray_solid_oracle.json: its settings, tool lists and rectangles are the inputs>
// tool-tray-solid.js (0.17.0) on the real manifold-3d 3.5.4 wasm, the manifold half: pocketShape, checkTray, rectCross, extrudeTris, boundsOfShape (not exported: the file is copied
// with its names exported), traySolid (joined and cut with print-solid.js booleanTris), arrange, fitToTools; each case is a (settings, tools) pair from the data file.
// A result is written {ok: value} or, for a refusal, {err, code, extra}.
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = path.resolve(process.env.MC_APP || './app');
const M = await (await import(pathToFileURL(path.resolve(process.argv[3])).href)).default();
M.setup();
const input = JSON.parse(fs.readFileSync(process.argv[4], 'utf8'));
const PS = await import(path.join(APP, 'print-solid.js'));
// a copy of the module with its private names exported (the app is not touched); its relative imports point into the app
const src = fs.readFileSync(path.join(APP, 'tool-tray-solid.js'), 'utf8').replace(/(from\s+)(['"])(\.{1,2}\/[^'"]+)\2/g, (m, a, q, p) => a + q + pathToFileURL(path.resolve(APP, p)).href + q);
const dir = fs.mkdtempSync(path.join(path.resolve(process.env.MC_TMP || os.tmpdir()), 'tray-'));
fs.writeFileSync(path.join(dir, 'tts.mjs'), src + '\nexport { rectCross, extrudeTris, boundsOfShape };\n');
const T = await import(pathToFileURL(path.join(dir, 'tts.mjs')).href);
const cut = (keep, cutters) => PS.booleanTris(M, [keep], cutters, 'subtract');
const join = (list) => PS.booleanTris(M, list, [], 'union');
const wrap = (f) => { try { return { ok: f() }; } catch (e) { const { code, ...extra } = e; return { err: e.message, code, extra }; } };
const digest = (tris) => { let s = 0, a = 0; const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity]; for (const t of tris) for (const p of t) for (let k = 0; k < 3; k++) { s += p[k]; a += Math.abs(p[k]); lo[k] = Math.min(lo[k], p[k]); hi[k] = Math.max(hi[k], p[k]); } return { tris: tris.length, s, a, lo, hi }; };
const shapeSum = (cs) => ({ area: cs.area(), b: cs.bounds(), nv: cs.numVert(), nc: cs.numContour() });
const cases = input.cases.map((c) => {
  const S = T.cleanSettings(c.S0), items = c.raw.map(T.cleanItem).filter(Boolean);
  const tray = wrap(() => { const r = T.traySolid({ M, join, cut, settings: c.S0, items: c.raw }); return { stats: r.stats, d: digest(r.tris) }; });
  return {
    s: c.s, t: c.t, S0: c.S0, raw: c.raw,
    check: wrap(() => T.checkTray(M, S, items)),
    pockets: wrap(() => items.map((it) => { const cs = T.pocketShape(M, S, it); try { return { ...shapeSum(cs), bb: T.boundsOfShape(M, S, it) }; } finally { cs.delete?.(); } })),
    tray,
    arrange: wrap(() => T.arrange(M, S, items)),
    fit: wrap(() => T.fitToTools(M, S, items)),
  };
});
const rect = input.rect.map((r) => { const cs = T.rectCross(M, r.w, r.d, r.r); try { return { w: r.w, d: r.d, r: r.r, ...shapeSum(cs) }; } finally { cs.delete?.(); } });
const base = T.rectCross(M, 10, 6, 1);
const ext = input.ext.map((e) => ({ z0: e.z0, h: e.h, d: digest(T.extrudeTris(M, base, e.z0, e.h)) }));
fs.rmSync(dir, { recursive: true, force: true });
fs.writeFileSync(process.argv[2], JSON.stringify({ cases, rect, limits: { edge: T.TRAY.edge }, ext }, (k, v) => (typeof v === 'number' && !isFinite(v) ? (v > 0 ? '@inf' : v < 0 ? '@-inf' : '@nan') : v)));
