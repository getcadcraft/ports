// Node oracle for params-uses.js (0.17.0), run with the catalog the Rust `t` reads (lang/en.json laid over lang/0.14.0/en.json): a key in neither is its own text.
//   node tests/oracle_js/params_uses_oracle.mjs <partcraft-0.17.0>/app > tests/data/params_uses_oracle.json
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const appDir = path.resolve(process.argv[2] || '.');
const I18N = await import(pathToFileURL(path.join(appDir, 'i18n.js')).href);
import { readFileSync } from 'node:fs';
const here = path.dirname(new URL(import.meta.url).pathname);
const lang = (p) => JSON.parse(readFileSync(path.join(here, '../../lang', p), 'utf8'));
I18N.init({ locale: 'en', strings: { ...lang('0.14.0/en.json'), ...lang('en.json') } });
const U = await import(pathToFileURL(path.join(appDir, 'params-uses.js')).href);
const J = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (v instanceof Map ? { map: [...v] } : typeof v === 'number' && !Number.isFinite(v) ? null : v))));
const clone = (x) => JSON.parse(JSON.stringify(x));
const run = (fn) => { try { return { ok: J(fn()) }; } catch (e) { return { err: String(e && e.message) }; } };
const ext = (id, name, extra = {}) => ({ id, name, type: 'extrude', depth: 10, sketch: null, ...extra });
const base = () => ({
  features: [ext('f1', 'Extrude1', { buildWhen: 'wall > 2' }), ext('f2', 'Extrude2', { values: { r1: { depth: 'width/2' } } }), ext('f3', 'Hole1', { picture: 'logo' }),
    { id: 'f4', name: 'Sketch1', type: 'sketch', sketch: { pictures: [{ param: 'logo' }], entities: [], constraints: [] } }],
  params: { vars: [{ name: 'width', expr: '40' }, { name: 'depth', expr: 'width * 2' }, { name: 'wall', expr: '3' }, { name: 'unused', expr: '1' }, { name: 'half', expr: 'depth / 2' }, { name: 'loop_a', expr: 'loop_b' }, { name: 'loop_b', expr: 'loop_a + 1' }],
    links: [{ target: 'f1.depth', expr: 'width' }, { target: 'f2.depth', expr: 'depth + 1' }, { target: 'f2.depth2', expr: 'half' }, { target: 'f9.nothing', expr: 'wall' }, { target: 'f1.depth2', expr: ' wall ' }],
    wlinks: [{ name: 'wall', target: 'f1.word' }, { name: 'width', target: 'f4.text' }, { name: 'zzz', target: 'f4.t' }],
    shared: { vars: [{ name: 'sharedA', expr: '5' }, { name: 'width', expr: '99' }] } },
  configs: { rows: [{ name: 'Small', values: { width: 10, wall: 1 } }, { name: 'Big', values: { depth: 5, nope: 1 } }] },
  studies: { script: { scripts: [{ name: 's1', text: "p = param('width') + param(\"wall\") + xparam('wall') + param ( 'half' )" }, { name: 's2', text: 'all = params()' }, { name: 's3', text: "param(name) param('x y') cs.param('depth')" }] },
    design: { source: { params: [{ name: 'width' }, { name: 'width' }, { name: 'nope' }] } } },
  paramSweep: { specs: [{ name: 'wall' }, { name: 'half' }] },
  rules: [{ id: 'r1', when: 'width > 3', value: 'wall + 1', target: 'depth' }, { id: 'r2', when: '', target: 'half' }, { id: 'r3', when: 'sharedA', target: 'nothing' }],
  drawing: { sheets: [{ title: 'Width {param:width} and { param: wall } {param:nope}', cfg: { cols: ['depth', 'zz'] }, items: [{ text: 'a {param:half}{param:' }, 5, null, ['{param:unused}']] }] },
  props: { fields: [{ kind: 'formula', name: 'Vol', value: '{width * wall} {depth} {nonsense ** }{{half}' }, { kind: 'text', name: 'T', value: '{wall}' }, { kind: 'formula', name: 'N', value: 5 }] },
  picParams: [{ name: 'logo', follow: 'width + wall' }, { name: 'other', follow: '' }, { name: 'width', follow: 'wall' }],
  expects: [{ expr: 'width > 1', expr2: 'wall' }, { expr: 5 }],
  drawingSet: { x: ['{param:width}', { y: 'a{param:half}b{param:half}' }] },
});
const cases = [];
const K = (op, args, fn) => cases.push({ op, args: J(args), out: run(fn) });
const parts = { base: base() };
const noShared = base(); delete noShared.params.shared; parts.noShared = noShared;
const empty = { features: [], params: { vars: [], links: [] } }; parts.empty = empty;
const bare = {}; try { parts.bare = bare; } catch {}
const noFeat = base(); delete noFeat.features; parts.noFeat = noFeat;
const onlyPic = { features: [{ id: 'q', name: 'Q', picture: 'p1' }], params: { vars: [{ name: 'a', expr: '1' }], links: [] }, picParams: [{ name: 'p1' }, { name: 'a' }] }; parts.onlyPic = onlyPic;
const pass = (m) => [...m].map(([k, v]) => [k, v]);
for (const [n, p] of Object.entries(parts)) {
  K('paramUses', [n], () => pass(U.paramUses(clone(p))));
  K('paramSources', [n], () => pass(U.paramSources(clone(p))));
  K('paramSourceEach', [n], () => { const q = clone(p); const out = {}; for (const nm of ['width', 'depth', 'wall', 'unused', 'half', 'logo', 'a', 'p1', 'sharedA', 'zzz', 'loop_a']) out[nm] = U.paramSource(q, nm); return out; });
  K('texts', [n], () => { const q = clone(p); const s = U.paramSources(q); const o = {}; for (const [k, v] of s) o[k] = [U.sourceText(v), U.sourceTitle(v)]; o['null'] = [U.sourceText(null), U.sourceTitle(null), U.sourceText(undefined)]; return o; });
  K('counts', [n], () => { const m = U.paramUses(clone(p)); const o = {}; for (const [k, v] of m) o[k] = [U.codeUses(v), U.usesCount(v)]; o.none = [U.codeUses(null), U.usesCount(undefined)]; return o; });
  for (const [from, to] of [['width', 'w2'], ['wall', 'thick'], ['half', 'h']]) K('renameElsewhere', [n, from, to], () => { const q = clone(p); U.renameElsewhere(q, from, to); return q; });
}
for (const s of ["param('a')", 'params()', 'params ( )', "xparam('a') param( \"b_1\" )", "param('a' )param('a')", "param('9a')", "param('" + 'x'.repeat(41) + "')", "param('" + 'x'.repeat(40) + "')", "param('a\")", 'my_param(\'a\')', 'param\n(\t\'a\'\n)', 'paramsx()', 'params(1)', "$param('a')", '', null, 5, "param('é')", 'param(\'a\')params()'])
  K('scriptParams', [s], () => U.scriptParams(s));
const out = JSON.stringify({ parts, cases });
process.stdout.write(out + '\n');
