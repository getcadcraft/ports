// Node oracle for model-beams.js (BimCraft 0.17.0): node tests/fp20b3_beams_oracle.mjs <out-file> <bimcraft-0.17.0 release folder>
// The real file is loaded; its host imports are replaced by stubs, except model-arcs.js, beam-cuts.js and beam-blockouts.js (real).
import path from 'node:path'; import fs from 'node:fs'; import os from 'node:os'; import { pathToFileURL } from 'node:url';
import { clean } from './fp19f3_lib.mjs';
const APP = path.join(path.resolve(process.argv[3]), 'app');
let src = fs.readFileSync(path.join(APP, 'model-beams.js'), 'utf8');
const REAL = ['model-arcs.js', 'beam-cuts.js', 'beam-blockouts.js'];
const stubFile = path.join(os.tmpdir(), `fp20b3-beamstub-${process.pid}.mjs`);
fs.writeFileSync(stubFile, `const P = new Proxy(function () {}, { get: (t, k) => (k === 'then' ? undefined : P), apply: () => P });
export const op = P, pinGuardProps = P, readLevels = P, ids = (api, mid, type) => api.ids(type), val = P, MATERIALS = P, memberSpec = P, profileDef = P, setTyping = P, setWeight = P, sectionRecord = P, sectionLoops = P, memberProfiles = P, profileKey = P, readColumns = P;
export const round = (v, d = 6) => { const r = Math.round(v * 10 ** d) / 10 ** d; return Object.is(r, -0) ? 0 : r; };`);
src = src.replace(/from '\.\/([^']+)'/g, (m, f) => `from '${REAL.includes(f) ? pathToFileURL(path.join(APP, f)).href : pathToFileURL(stubFile).href}'`);
const out = path.join(os.tmpdir(), `fp20b3-beams-${process.pid}.mjs`); fs.writeFileSync(out, src);
const E = await import(pathToFileURL(out).href);
const r = (v) => clean(v); const cases = [];
const rec = (fn, args, v) => cases.push({ fn, args, out: r(v) });
for (const [len, rise] of [[1000, 0], [1000, 500], [3000, -400], [0, 0], [5, undefined], [4000, null], [4000, NaN], [1e6, 1e3], [3, 4]]) rec('beamTrueLen', [len, rise ?? null], E.beamTrueLen(len, rise));
const pairs = [[[0, 0], [1000, 0]], [[0, 0], [0, 0]], [[100, 100], [4100, 100]], [[0, 0], [3000, 2000]], [[0, 0], [50, 0]]];
for (const [a, b] of pairs) for (const bulge of [0, 1e-12, 0.1, -0.5, 2.4, 10, null]) rec('beamArcPoints', [a, b, bulge], E.beamArcPoints(a, b, bulge ?? undefined));
// isCut / piecesText are file-private: evaluate their source lines
const grab = (name) => new Function('round', 'w', `${/const isCut = [^\n]*/.exec(src)[0]}; ${/const piecesText = [^\n]*/.exec(src)[0]}; return ${name};`);
const w = { u: (v) => v / 25.4 };
const round6 = (v, d = 6) => { const q = Math.round(v * 10 ** d) / 10 ** d; return Object.is(q, -0) ? 0 : q; };
const piecesText = grab('piecesText')(round6, w), isCut = grab('isCut')(round6, w);
for (const [pieces, len] of [[[[0, 3000]], 3000], [[[0.4, 3000.3]], 3000], [[[0.6, 3000]], 3000], [[[0, 2000]], 3000], [[[0, 1000], [1500, 1500]], 3000], [[], 3000], [[[250, 2500.123456789]], 3000], [[[0, 1e-7], [1e7, 33.333333333]], 1e7], [[[-0.1, 3000.2]], 3000]]) { rec('isCut', [pieces, len], isCut(pieces, len)); rec('piecesText', [pieces, len, 25.4], piecesText(w, pieces, len)); }
// readBeamCuts: a fake model whose project carries the set
const mk = (ps, unitMm) => ({ unitMm, api: { ids: (t) => (t === 'IFCPROJECT' ? [1] : []) }, mid: 0, readPset: () => ps });
for (const [ps, unit] of [[null, 1], [{ Cut: true, Gap: 50 }, 1], [{ Cut: 'T', Gap: '2' }, 25.4], [{ Cut: '.T.', Gap: -5 }, 1], [{ Cut: '.F.', Gap: 10 }, 1], [{ Cut: 'true', Gap: 'x' }, 1], [{ Cut: 't', Gap: 0.5 }, 1000], [{ Cut: 'T.', Gap: 3 }, 1], [{ Cut: '.t', Gap: 3 }, 1], [{ Cut: 1, Gap: 3 }, 1], [{ Cut: 'yes' }, 1], [{ Gap: 1 }, 1], [{ Cut: false, Gap: null }, 1], [{ Cut: 'TRUE ', Gap: 1 }, 1]]) rec('readBeamCuts', [ps, unit], E.readBeamCuts(mk(ps, unit)));
fs.writeFileSync(process.argv[2], JSON.stringify(cases));
