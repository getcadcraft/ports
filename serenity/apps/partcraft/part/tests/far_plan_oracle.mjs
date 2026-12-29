// Node oracle for kernel.js farPlan (0.17.0; not exported: its source is cut out of the file and run on the real manifold-3d wasm):
//   node tests/far_plan_oracle.mjs <partcraft-0.17.0>/app <manifold-3d>/manifold.js > tests/data/far_plan_oracle.json
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const url = (f) => pathToFileURL(path.join(appDir, f)).href;
const V = await import(url('vec.js'));
const HF = await import(url('hole-far.js'));
const W = await import(pathToFileURL(path.resolve(process.argv[3])).href);
const M = await W.default(); M.setup();
const I18N = await import(url('i18n.js'));
I18N.init({ locale: 'en', strings: JSON.parse(readFileSync(path.join(appDir, 'lang/en.json'), 'utf8')) });
const src = readFileSync(path.join(appDir, 'kernel.js'), 'utf8');
const cut = (n) => src.match(new RegExp('^function ' + n + '\\([^]*?^}', 'm'))[0];
const fail = (m) => { throw new Error(m); };
const t = I18N.t;
const farPlan = new Function('V', 'fail', 't', 'farExit', 'sinkDepth', cut('bodyRange') + '\n' + cut('farPlan') + '\nreturn farPlan;')(V, fail, t, HF.farExit, HF.sinkDepth);

const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const run = (fn) => { try { const v = fn(); return { ok: J(v === undefined ? null : v) }; } catch (e) { return { err: String(e && e.message) }; } };
const cases = [];
const FRONT = { o: [0, 0, 0], x: [1, 0, 0], y: [0, 1, 0], n: [0, 0, 1] };
const TOPF = { o: [0, 20, 0], x: [1, 0, 0], y: [0, 0, -1], n: [0, 1, 0] };
const K = (name, a) => {
  const body = a.noBody ? null : M.Manifold.cube(a.size, false).translate(a.at || [0, 0, 0]);
  const ctx = { body, hasBody: () => !!body, bodyBox: () => body.boundingBox() };
  const r = run(() => [...farPlan(a.f, ctx, a.frame, a.sign, a.pts, a.hd, a.depth)].map(([id, at]) => [id, at]));
  cases.push({ name, args: J(a), out: r });
};
const P = (id, x, y) => ({ id, x, y });
const base = { size: [40, 20, 10], frame: FRONT, sign: 1, pts: [P('a', 10, 10)], hd: 4, depth: 10, f: { far: 'cbore', farD: 8, farDepth: 3, kind: 'simple' } };
// the hole starts on the face z = 0 (frame.n = +z) and goes along +z through the 10 mm plate when sign is 1 and the frame is at z 0
K('through, cbore far', base);
K('through, csink far', { ...base, f: { far: 'csink', farD: 8, farAngle: 90, kind: 'simple' } });
K('through, csink far 82', { ...base, f: { far: 'csink', farD: 9, farAngle: 82, kind: 'simple' } });
K('blind hole stays blind', { ...base, depth: 4 });
K('blind but through flag', { ...base, depth: 4, f: { ...base.f, through: true } });
K('far not wider', { ...base, f: { far: 'cbore', farD: 4, farDepth: 3, kind: 'simple' } });
K('far too deep', { ...base, f: { far: 'cbore', farD: 8, farDepth: 12, kind: 'simple' } });
K('far meets near cbore', { ...base, f: { far: 'cbore', farD: 8, farDepth: 6, kind: 'cbore', cboreDepth: 5, cboreD: 7 } });
K('far meets near csink', { ...base, f: { far: 'csink', farD: 10, farAngle: 90, kind: 'csink', csinkD: 10, csinkAngle: 90 } });
K('far meets near nut', { ...base, f: { far: 'cbore', farD: 8, farDepth: 5, kind: 'nut', nutSink: 1, nutDepth: 5 } });
K('near fits', { ...base, f: { far: 'cbore', farD: 8, farDepth: 2, kind: 'cbore', cboreDepth: 3, cboreD: 7 } });
K('two points', { ...base, pts: [P('a', 10, 10), P('b', 30, 10)] });
K('one point off the part', { ...base, pts: [P('a', 10, 10), P('b', 60, 10)] });
K('circle runs off the part', { ...base, pts: [P('a', 2, 10)] });
K('from the far face', { ...base, frame: { o: [0, 0, 10], x: [-1, 0, 0], y: [0, 1, 0], n: [0, 0, -1] }, sign: -1, pts: [P('a', -10, 10)] });
K('sign negative from inside', { ...base, frame: { o: [0, 0, 10], x: [1, 0, 0], y: [0, 1, 0], n: [0, 0, 1] }, sign: -1 });
K('top face frame', { ...base, frame: TOPF, pts: [P('a', 10, 5)], depth: 20 });
K('no body', { ...base, noBody: true });
K('moved body', { ...base, at: [5, 3, -2], pts: [P('a', 15, 13)] });
process.stdout.write(JSON.stringify({ cases }));
