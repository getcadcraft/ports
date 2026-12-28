// The Node oracle for the stand-alone parts of cam-finish.js (PartCraft 0.17.0): grownTool, cuspHeight, spacingFor,
// perpDeviation (private), simplify, thin, finishHeights, cutLine and emitRuns (with a drop cutter written here from plain
// polynomials, so both sides compute the same surface), surfaceDistance and isoLines. cam-finish.js and cam-paths.js are
// copied to the OS temp directory with their imports made absolute and the private names exported; the JS under test is
// unchanged. Writes tests/data/cam_finish_oracle.json, read by tests/cam_finish_oracle.rs.
//   node tests/cam_finish_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_finish_oracle.json
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
const [appArg, outArg] = process.argv.slice(2);
if (!appArg || !outArg) { console.error('usage: node cam_finish_oracle.mjs <app dir> <out.json>'); process.exit(2); }
const appDir = new URL(appArg.endsWith('/') ? appArg : appArg + '/', 'file:///');
const langDir = new URL('../lang/', import.meta.url);
const I18N = await import(new URL('i18n.js', appDir).href);
I18N.init({ locale: 'en', strings: { ...JSON.parse(readFileSync(new URL('0.14.0/en.json', langDir), 'utf8')), ...JSON.parse(readFileSync(new URL('en.json', langDir), 'utf8')) } });
const dir = mkdtempSync(join(tmpdir(), 'cfn-'));
const copy = (name, extra) => { const s = readFileSync(new URL(name, appDir), 'utf8').replace(/from '\.\/([^']+)'/g, (m, f) => `from '${new URL(f, appDir).href}'`) + extra; const f = join(dir, name.replace('.js', '-copy.mjs')); writeFileSync(f, s); return import('file://' + f); };
const F = await copy('cam-finish.js', '\nexport { perpDeviation };\n');
const { Path } = await copy('cam-paths.js', '\nexport { Path };\n');
const enc = (v) => JSON.parse(JSON.stringify(v, (k, x) => (x === undefined ? '$undef' : typeof x === 'number' && !Number.isFinite(x) ? (Number.isNaN(x) ? '$NaN' : x > 0 ? '$Inf' : '$-Inf') : (x instanceof Float64Array ? Array.from(x) : x))) ?? 'null');
const cases = [];
const run = (fn, input, f) => { let out; try { out = { ok: f() }; } catch (e) { out = { error: e.message }; } cases.push({ fn, input: enc(input), out: enc(out) }); };
let seed = 99;
const rnd = () => { seed = (seed * 1103515245 + 12345) % 2147483648; return seed / 2147483648; };

// ---- tools and arithmetic
for (const tool of [{ kind: 'ball', d: 6 }, { kind: 'bull', d: 10, cornerR: 2 }, { kind: 'flat', d: 8, cornerR: 0 }, { kind: 'flat', d: 8 }]) for (const leave of [0, 0.3, -1, undefined, NaN]) run('grownTool', { tool, leave }, () => F.grownTool(tool, leave));
for (const R of [1, 3, 5]) for (const s of [0, 0.5, 1, 2, 5, 6, 12]) run('cuspHeight', { R, s }, () => F.cuspHeight(R, s));
for (const R of [1, 3, 5]) for (const h of [0, 0.001, 0.05, 0.5, 2.9, 3, 5, 9]) run('spacingFor', { R, h }, () => F.spacingFor(R, h));
const randPts = (n) => Array.from({ length: n }, (_, i) => [i * 0.5 + rnd() * 0.01, Math.sin(i / 5) * 3 * 0 + (i * i) * 0.003 + rnd() * 0.002, (i % 7) * 0.01 + rnd() * 0.001]);
for (const [a, b, p] of [[[0, 0, 0], [10, 0, 0], [5, 3, 4]], [[0, 0, 0], [0, 0, 0], [1, 1, 1]], [[1, 2, 3], [4, 6, 3], [9, 9, 9]], [[0, 0, 0], [10, 0, 0], [-4, 0, 3]]]) run('perpDeviation', { a, b, p }, () => F.perpDeviation(a, b, p));
for (const n of [0, 1, 2, 3, 10, 40, 200]) for (const eps of [0, 0.001, 0.05, 1]) { const pts = randPts(n); run('simplify', { pts, eps }, () => F.simplify(pts, eps)); run('thin', { pts, eps }, () => F.thin(pts, eps)); }
const flatLine = Array.from({ length: 12 }, (_, i) => [i, 0, 1]);
run('thin', { pts: flatLine, eps: 0.01 }, () => F.thin(flatLine, 0.01)); run('simplify', { pts: flatLine, eps: 0.01 }, () => F.simplify(flatLine, 0.01));
for (const [params, top, clampZ] of [[{ clearance: 5, retract: 2, bottom: null }, 10, undefined], [{ clearance: 5, retract: 8, bottom: -3 }, 10, undefined], [{ clearance: 1, retract: 1, bottom: 0 }, 10, 14], [{ clearance: 5, retract: 2, bottom: null }, 10, 11.5], [{ clearance: 5, retract: 2, bottom: null }, 10, 3]]) run('finishHeights', { params, top, clampZ }, () => F.finishHeights({ params }, { model: { stock: { max: [0, 0, top] } }, ...(clampZ !== undefined ? { clampZ } : {}) }));

// ---- a drop cutter from plain arithmetic
const mkDr = (R, cx, cy, rad2, wave) => ({ R, ok: (x, y) => (x - cx) * (x - cx) + (y - cy) * (y - cy) < rad2, tip: (x, y) => 2 + 0.03 * x * y - 0.012 * x * x + 0.008 * y * y + wave * Math.abs((x - cx) % 3 - 1.5) });
const drs = { smooth: [4, 10, 8, 60, 0], rough: [2, 10, 8, 80, 0.4], tiny: [1, 3, 3, 4, 0.1], big: [8, 10, 8, 500, 0] };
run('drs', {}, () => drs);
for (const [name, [R, cx, cy, rad2, wave]] of Object.entries(drs)) {
  const dr = mkDr(R, cx, cy, rad2, wave);
  for (const [a, b] of [[[0, 0], [20, 16]], [[2, 8], [18, 8]], [[10, -5], [10, 25]], [[10, 8], [10, 8]], [[1, 1], [2, 1]], [[-30, 0], [-20, 0]], [[0, 16], [20, 0]]]) for (const [tol, ds] of [[0.01, 0], [0.05, 0.5], [0.002, 2]]) run('cutLine', { name, a, b, tol, ds }, () => F.cutLine(dr, a, b, ds ? { tol, ds } : { tol }));
}
// ---- emitRuns
const spd = { feed: 800, plunge: 200 };
const runsets = {
  two: [[[2, 8, 3], [6, 8, 3.5], [10, 8, 4]], [[12, 8, 4], [14, 9, 4.2]]],
  far: [[[1, 8, 3], [3, 8, 3]], [[18, 8, 3], [19, 8, 3]], [[4, 10, 2], [5, 10, 2]]],
  one: [[[10, 8, 3], [11, 8, 3]]], none: [],
};
run('runsets', {}, () => runsets);
for (const [rn, runs] of Object.entries(runsets)) for (const [dn, dspec] of [['smooth', drs.smooth], ['rough', drs.rough]]) for (const linkMax of [0.5, 5, 50]) for (const [sk, [stock, withPos]] of [[() => 10, false], [() => 2.5, true], [(x, y) => 3.4 + 0.1 * x, true]].entries()) {
  const dr = mkDr(...dspec);
  run('emitRuns', { rn, dn, linkMax, sk, withPos }, () => {
    const P = new Path(); if (withPos) P.rapid(0, 0, 9);
    const warns = [];
    const ctx = { sp: spd, tool: { d: 2 * dr.R }, h: { retract: 6, clearance: 12 }, stockAt: stock, warn: (m) => warns.push(m) };
    F.emitRuns(runs, ctx, P, dr, 0.02, linkMax);
    return { moves: P.moves, pos: P.pos, warns };
  });
}
// ---- surfaceDistance and isoLines
const surf = (hf, min, max) => ({ box: { min, max }, heightAt: hf });
const models = {
  hill: surf((x, y) => (((x - 10) ** 2 + (y - 8) ** 2) < 49 ? 6 - 0.04 * ((x - 10) ** 2 + (y - 8) ** 2) : -Infinity), [0, 0, 0], [20, 16, 6]),
  box: surf(() => 4, [0, 0, 0], [12, 9, 4]),
  ring: surf((x, y) => { const r2 = (x - 10) ** 2 + (y - 10) ** 2; return r2 < 81 && r2 > 16 ? 3 + 0.01 * x : -Infinity; }, [0, 0, 0], [20, 20, 4]),
  slope: surf((x, y) => (x < 15 ? 0.3 * x + 0.1 * y : -Infinity), [0, 0, 0], [20, 10, 6]),
};
for (const [mn, m] of Object.entries(models)) for (const c of [0.5, 1, 2]) for (const from of ['top', 'edge']) {
  run('surfaceDistance', { mn, c, from }, () => { const r = F.surfaceDistance(m, c, from); const fin = Array.from(r.g).filter((v) => v < Infinity); return { nx: r.nx, ny: r.ny, c: r.c, x0: r.x0, y0: r.y0, top: r.top, nfin: fin.length, sum: fin.reduce((s, v) => s + v, 0), max: Math.max(...fin), sample: [0, 7, 33, 100, 211].map((k) => r.g[k % r.g.length]), hsum: Array.from(r.H).filter((v) => v > -Infinity).reduce((s, v) => s + v, 0) }; });
  if (c === 1) for (const level of [0.5, 2, 4.5, 8, 1000]) run('isoLines', { mn, c, from, level }, () => { const r = F.surfaceDistance(m, c, from); const ls = F.isoLines(r, level); return { n: ls.length, lens: ls.map((l) => l.length), sums: ls.map((l) => [l.reduce((s, p) => s + p[0], 0), l.reduce((s, p) => s + p[1], 0)]), first: ls.map((l) => l[0]), last: ls.map((l) => l[l.length - 1]), all: ls.length && ls.length <= 2 && ls[0].length < 80 ? ls : null }; });
}
run('surfaceDistance', { mn: 'capped', c: 0.01, from: 'top' }, () => { const r = F.surfaceDistance(models.box, 0.05, 'top', 5000); return { nx: r.nx, ny: r.ny, c: r.c }; });
writeFileSync(outArg, JSON.stringify(cases));
console.log(cases.length, 'cases');
