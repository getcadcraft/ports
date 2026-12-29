// Oracle for script-grammar.js (0.17.0): the GBNF text, the JSON Schema text, the two download files and scriptFromJson (valid and hostile answers).
// Every module that registers a parameter field is loaded first (the browser has them all loaded; script-grammar.js itself imports only params-part.js).
//   node tests/script_grammar_oracle.mjs <app dir> tests/data/script_grammar_oracle.json
import { setup } from './fp19b/common.mjs';
const S = await setup(process.argv);
const { run, imp, appDir } = S;
for (const f of ['moveface', 'braille', 'shape', 'resizehole', 'emboss', 'scaleface', 'rib', 'tab-slot', 'helix', 'reblend', 'hardware', 'sheet-form', 'lipgroove', 'directface', 'threads', 'qrcode', 'sheetmetal', 'gear', 'cellgrid', 'part', 'script']) { try { await imp(f + '.js'); } catch (e) { /* not loadable here */ } }
const G = await imp('script-grammar.js');
const g = G.scriptGrammar();
run('gbnf', null, () => g.gbnf);
run('schemaText', null, () => JSON.stringify(g.schema, null, 2) + '\n');
run('version', null, () => g.version);
// the two files carry the same text as 'gbnf' and 'schemaText': only their names and media types are saved, and which text each holds
run('files', null, () => G.grammarFiles().map((f) => ({ name: f.name, type: f.type, holds: f.text === g.gbnf ? 'gbnf' : f.text === JSON.stringify(g.schema, null, 2) + '\n' ? 'schemaText' : 'other' })));
run('lists', null, () => ({ features: G.GRAMMAR_FEATURES, top: G.GRAMMAR_TOP, entities: G.GRAMMAR_ENTITIES, sketch: G.GRAMMAR_SKETCH_WORDS, relations: G.GRAMMAR_RELATIONS, dimensions: G.GRAMMAR_DIMENSIONS }));
const sk = { kind: 'sketch', name: 'Base', settings: { on: 'top', geometry: [{ type: 'line', id: 'l1', p1: 'a', p2: 'b' }, { type: 'point', id: 'a', x: 0, y: 0 }, { type: 'point', id: 'b', x: '10 mm', y: 5, construction: true },
  { type: 'circle', id: 'c1', center: 'a', radius: 'r' }, { type: 'arc', id: 'ar', center: 'a', start: 'a', end: 'b' }, { type: 'spline', id: 's', mode: 'fit', points: ['a', 'b'], closed: true }, { type: 'ellipse', id: 'e', center: 'a', major: 'b', radius: 3 }, { type: 'conic', id: 'k', start: 'a', apex: 'b', end: 'a', rho: 0.5 }],
  relations: [{ type: 'coincident', refs: ['a', 'b'] }, { type: 'distance', refs: ['a', 'b'], value: 10, driven: true, plus: 0.1, decimals: 2, label: 'd1', side: -1 }, { type: 'radius', refs: ['c1'], expr: 'r * 2' }, { type: 'offsetlink', refs: ['a'], of: 'b' }] } };
const ex = { kind: 'extrude', name: 'Pad', settings: { sketch: 'Base', depth: 10, taper: { expr: 'w / 2' }, edge: [{ faces: ['f1.top', 'f1.side'], at: [1, 2, '3'] }], face: [{ name: 'f2.top' }], kind2: 'blind', flag: true, none: null, list: [1, 2], obj: { a: 1 }, str: 'a b', word: 'hello', neg: '-3', num: '12', spec: 'yes' } };
const good = [
  [sk, ex], { statements: [sk] }, [{ kind: 'kernel', name: 'exact' }, { kind: 'part', name: 'My Part', settings: { resolution: 64, printClearance: 0.2 } }, { kind: 'param', name: 'w', settings: { value: '20', note: 'width' } }],
  [{ kind: 'expect', name: 'volume', settings: { op: '=', value: 100, tol: 0.5, id: 'v1', note: 'n' } }, { kind: 'expect', name: 'size x', settings: { op: 'between', value: 1, value2: '2' } }, { kind: 'rollback', name: 'Pad' }],
  [{ kind: 'drawing', settings: { a: [1, 2] } }, { kind: 'material', settings: {} }, { kind: 'configs', settings: { x: 1 } }, { kind: 'rules', settings: [] }, { kind: 'props', settings: {} }, { kind: 'study', name: 'dim-1', settings: { q: 1 } }],
  [{ kind: 'lpattern', name: 'P', settings: { seeds: ['Pad', 'x y'], dir: 'line L ident', count: 3 } }, { kind: 'cpattern', name: 'C', settings: { seeds: 'body', axis: null, count: 4 } }, { kind: 'mirror', name: 'M', settings: { plane: 'face Base end', seeds: ['Pad'] } }, { kind: 'revolve', name: 'R', settings: { sketch: 'S', axis: 'x' } }, { kind: 'hole', name: 'H', settings: { sketch: 'S', d: { expr: 'dd' }, kind: 'simple' } }],
  [{ kind: 'fillet', name: 'F', settings: { r: 2, edges: 'all' } }, { kind: 'cpattern', name: 'C2', settings: { axis: { a: 1 } } }, { kind: 'lpattern', name: 'L2', settings: { dir: 'bogus dir' } }, { kind: 'mirror', name: 'M2', settings: { plane: 'front' } }],
  [{ kind: 'gear', name: 'G', settings: { module: 2, teeth: 20 } }, { kind: 'sheetbase', name: 'SB', settings: { t: { expr: 'tt' }, r: 1 } }],
];
good.forEach((d) => run('scriptFromJson', d, () => G.scriptFromJson(d)));
const bad = [
  null, undefined, 5, {}, [], { statements: [] }, { statements: 'x' }, [5], [null], [[]], [{}], [{ kind: 'nope' }], [{ kind: 'kernel', name: 'fast' }], [{ kind: 'kernel' }], [{ kind: 'part', settings: { resolution: 1.5 } }], [{ kind: 'part', settings: { printClearance: 3 } }], [{ kind: 'part', settings: { printClearance: -1 } }], [{ kind: 'part', name: 'a"b\nc\u007f' }],
  [{ kind: 'param', name: '9x', settings: { value: 1 } }], [{ kind: 'param', name: 'x', settings: { value: '1;\nrm' } }], [{ kind: 'param', name: 'x', settings: {} }], [{ kind: 'param', name: 'x', settings: { value: 1e999 } }], [{ kind: 'param', name: 'x', settings: { value: '  1 + 2  ' } }], [{ kind: 'param', name: 'x', settings: { value: '   ' } }], [{ kind: 'param', name: 'x', settings: { value: 'a\tb' } }],
  [{ kind: 'param', name: 'x', settings: { value: 1, note: 'a"b\\c\n' + 'z'.repeat(300) } }], [{ kind: 'param', name: 'x', settings: { value: 'h°×÷≤≥≠−–·"\'' } }],
  [{ kind: 'expect', name: 'volume', settings: { op: '~', value: 1 } }], [{ kind: 'expect', name: 'bogus', settings: { op: '=', value: 1 } }], [{ kind: 'expect', name: 'mass', settings: { op: '<', value: 1, id: 'a b' } }], [{ kind: 'expect', name: 'mass', settings: { op: '=', value: 1, tol: 'x' } }], [{ kind: 'expect', name: 'mass', settings: { op: 'between', value: 1 } }], [{ kind: 'expect', name: 'mass', settings: { op: '<', value: 1, id: ['ab'] } }], [{ kind: 'expect', name: 'mass', settings: { op: '<', value: 1, id: 5 } }],
  [{ kind: 'rollback', name: '' }], [{ kind: 'rollback', name: 5 }], [{ kind: 'rollback', name: 'yes' }], [{ kind: 'rollback', name: 'a b' }], [{ kind: 'rollback', name: 'null' }], [{ kind: 'study', name: 'A', settings: {} }], [{ kind: 'study', name: 'a'.repeat(32), settings: {} }], [{ kind: 'study', name: 'a'.repeat(31), settings: {} }],
  [{ kind: 'drawing', settings: { s: '\u007f' } }], [{ kind: 'drawing', settings: 5 }], [{ kind: 'drawing' }],
  [{ kind: 'extrude', name: 'P', settings: {} }], [{ kind: 'extrude', name: 'P', settings: { sketch: 5 } }], [{ kind: 'extrude', name: 'P', settings: { sketch: 'S', 'bad key': 1 } }], [{ kind: 'extrude', name: 'P', settings: { sketch: 'S', k: 1e999 } }],
  [{ kind: 'extrude', name: 'P', settings: { sketch: 'S', id: 'x1' } }], [{ kind: 'extrude', name: 'P', settings: { sketch: 'S', id: 'f12345678901234567' } }], [{ kind: 'extrude', name: 'P', settings: { sketch: 'S', id: ['f1'] } }], [{ kind: 'extrude', name: 'P', settings: { sketch: 'S', suppressed: true, depth: { expr: '5' } } }], [{ kind: 'extrude', name: 'P', settings: { sketch: 'S', depth: { expr: 5 } } }],
  [{ kind: 'extrude', name: 'P', settings: { sketch: 'S', edge: [{ faces: ['a'] }] } }], [{ kind: 'extrude', name: 'P', settings: { sketch: 'S', edge: [null] } }], [{ kind: 'extrude', name: 'P', settings: { sketch: 'S', edge: [{ faces: ['a b', 'c'] }] } }], [{ kind: 'extrude', name: 'P', settings: { sketch: 'S', edge: [{ faces: ['a', 'c'], at: 'x' }] } }], [{ kind: 'extrude', name: 'P', settings: { sketch: 'S', face: [5] } }], [{ kind: 'extrude', name: 'P', settings: { sketch: 'S', face: [{ name: '#x' }] } }], [{ kind: 'extrude', name: 'P', settings: { sketch: 'S', face: [{ name: 'a#x', at: [1, 'x y'] }] } }], [{ kind: 'extrude', name: 'P', settings: { sketch: 'S', edge: 'x', face: 5 } }],
  [{ kind: 'lpattern', name: 'P', settings: { seeds: [5] } }], [{ kind: 'lpattern', name: 'P', settings: { seeds: 'body' } }], [{ kind: 'lpattern', name: 'P', settings: { dir: 'line x\n#y' } }], [{ kind: 'lpattern', name: 'P', settings: { dir: true } }],
  [{ kind: 'sketch', name: 'S', settings: { on: 5 } }], [{ kind: 'sketch', name: 'S', settings: { on: 'face x # y' } }], [{ kind: 'sketch', name: 'S', settings: { on: 'plane P' } }], [{ kind: 'sketch', name: 'S', settings: { geometry: [{ type: 'blob', id: 'a' }] } }], [{ kind: 'sketch', name: 'S', settings: { geometry: [null] } }], [{ kind: 'sketch', name: 'S', settings: { geometry: [{ type: 'point', id: '9', x: 1, y: 1 }] } }],
  [{ kind: 'sketch', name: 'S', settings: { geometry: [{ type: 'point', id: 'a', x: 1 }] } }], [{ kind: 'sketch', name: 'S', settings: { geometry: [{ type: 'spline', id: 's', mode: 'x', points: [] }] } }], [{ kind: 'sketch', name: 'S', settings: { geometry: [{ type: 'spline', id: 's', mode: 'fit', points: ['a', 5] }] } }],
  [{ kind: 'sketch', name: 'S', settings: { relations: [{ type: 'blob', refs: ['a'] }] } }], [{ kind: 'sketch', name: 'S', settings: { relations: [{ type: 'distance', refs: [] }] } }], [{ kind: 'sketch', name: 'S', settings: { relations: [{ type: 'distance', refs: ['a'], value: 'x' }] } }], [{ kind: 'sketch', name: 'S', settings: { relations: [{ type: 'distance', refs: ['a'], expr: 5 }] } }], [{ kind: 'sketch', name: 'S', settings: { relations: [{ type: 'distance', refs: ['a'], plus: null }] } }],
  [{ kind: 'sketch', name: 'S', settings: { relations: [{ type: 'offsetlink', refs: ['a'] }] } }], [{ kind: 'sketch', name: 'S', settings: { relations: [{ type: 'coincident', refs: ['a'], label: '9', side: 1 }] } }], [{ kind: 'sketch', name: 'S', settings: { relations: [{ type: 'coincident', refs: ['a'], side: 2, driven: true, plus: 1 }] } }], [{ kind: 'sketch', name: 'S', settings: { relations: [{ type: 'angle', refs: ['a', 'b'], value: 45.5, upper: 1e-7, lower: -1, decimals: 3, driven: 1 }] } }],
  [{ kind: 'sketch', name: 'S', settings: { id: 'f3', suppressed: true } }], [{ kind: 'sketch', name: 'S', settings: { relations: 'x', geometry: 'y' } }],
  [sk, 5], [ex, { kind: 'x' }], [{ kind: 'extrude', name: 'P' }], [{ kind: 'point', name: 'p', settings: { x: 1 } }],
];
bad.forEach((d) => run('scriptFromJson', d, () => G.scriptFromJson(d)));
// a JSON text is parsed first
{ const t1 = JSON.stringify([{ kind: 'kernel', name: 'mesh' }]); run('scriptFromJson', t1, () => G.scriptFromJson(t1)); }
{ const t2 = '{"statements": [{"kind": "rollback", "name": "A"}]}'; run('scriptFromJson', t2, () => G.scriptFromJson(t2)); }
run('scriptFromJsonSyntax', '{nope', () => { try { G.scriptFromJson('{nope'); return 'no error'; } catch (e) { return e.name; } });
run('scriptFromJson', 'null', () => G.scriptFromJson('null'));
run('scriptFromJson', { many: 20000 }, () => G.scriptFromJson(Array.from({ length: 20000 }, () => ({ kind: 'kernel', name: 'exact' }))).length);
run('scriptFromJson', { many: 20001 }, () => G.scriptFromJson(Array.from({ length: 20001 }, () => ({ kind: 'kernel', name: 'exact' }))).length);
S.save();
