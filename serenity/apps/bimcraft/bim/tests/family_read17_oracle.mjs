// Node oracle for family-model.js 0.17.0 readFamily (versions 1 to 8, size tables and lookups, ranges, shared parameters, points, spans,
// panels, lofts, thin forms, voids and sketches), on valid, mutated and hostile recipes.
//   node tests/family_read17_oracle.mjs <out-json> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const REL = path.resolve(process.argv[3] || '.'), APP = path.join(REL, 'app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
(await imp('i18n.js')).init({ strings: JSON.parse(fs.readFileSync(path.join(APP, 'lang/en.json'), 'utf8')) });
const M = await imp('family-model.js');
const clean = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v === undefined ? null : v))));
const base = (o = {}) => ({ format: 'cadcraft-family', version: 1, key: 'fam-test', name: 'Test', kind: 'generic', host: 'none', params: [{ key: 'W', kind: 'length', value: 600 }],
  solids: [{ id: 's1', op: 'box', style: 'solid', x0: '0', y0: '0', z0: '0', x1: 'W', y1: '300', z1: '400' }], booleans: [], ...o });
const pipe = { name: 'Pipe', columns: [{ key: 'DN', kind: 'number' }, { key: 'OD', kind: 'length' }, { key: 'Spec', kind: 'words' }], rows: [[15, 21.3, 'A'], [20, 26.9, 'B'], [25, 33.7, 'C']] };
const look = (o = {}) => ({ table: 'Pipe', read: 'OD', keys: [{ col: 'DN', param: 'DN' }], match: 'exact', ...o });
const tp = (o = {}) => base({ tables: [pipe], params: [{ key: 'DN', kind: 'number', value: 15 }, { key: 'OD', kind: 'length', value: 20, lookup: look() }, { key: 'W', kind: 'length', value: 100 }], ...o });
const box = (o = {}) => ({ id: 's1', op: 'box', style: 'solid', x0: '0', y0: '0', z0: '0', x1: 'W', y1: '300', z1: '400', ...o });
const sq = [['0', '0'], ['W', '0'], ['W', '100'], ['0', '100']];
const pts3 = [{ name: 'A', at: [0, 0, 0] }, { name: 'B', at: [2000, 0, 0] }, { name: 'C', at: [2000, 0, 1200] }, { name: 'D', at: [0, 0, 1200] }];
const span = (o = {}) => ({ id: 's1', op: 'span', style: 'solid', from: 1, to: 2, shape: 'rect', width: '50', height: '100', ...o });
const panel = (o = {}) => ({ id: 's2', op: 'panel', style: 'solid', pts: [1, 2, 3], thickness: '20', side: 'front', ...o });
const loft = (o = {}) => ({ id: 's1', op: 'loft', style: 'solid', sections: [{ at: '0', profile: sq }, { at: '1', profile: [['0', '0'], ['2*W', '0'], ['2*W', '200'], ['0', '200']] }], path: [['0', '0', '0'], ['0', '0', '1000']], ...o });
const cases = [];
const C = (name, recipe) => cases.push({ name, in: clean(recipe), out: clean(M.readFamily(recipe)) });
C('plain', base());
C('bare version 2', { format: 'cadcraft-family', version: 2 });
C('bare version 9', { format: 'cadcraft-family', version: 9 });
for (const v of [0, 2, 3, 4, 5, 6, 7, 8, 9, 10, 1.5, '2', null, -1]) C('version ' + v, base({ version: v }));
C('version missing', (({ version, ...r }) => r)(base()));
C('tables ok', tp());
C('tables keys memo', tp({ tables: [{ ...pipe, keys: ['DN'] }] }));
C('tables none', tp({ tables: [] }));
C('tables bad', tp({ tables: 'x' }));
C('tables too many', base({ tables: Array.from({ length: 21 }, (_, i) => ({ ...pipe, name: 'P' + i })) }));
C('lookup unknown table', tp({ params: [{ key: 'DN', kind: 'number', value: 15 }, { key: 'OD', kind: 'length', value: 20, lookup: look({ table: 'Nope' }) }, { key: 'W', kind: 'length', value: 1 }] }));
C('lookup unknown column', tp({ params: [{ key: 'DN', kind: 'number', value: 15 }, { key: 'OD', kind: 'length', value: 20, lookup: look({ read: 'Nope' }) }, { key: 'W', kind: 'length', value: 1 }] }));
C('lookup bad match', tp({ params: [{ key: 'DN', kind: 'number', value: 15 }, { key: 'OD', kind: 'length', value: 20, lookup: look({ match: 'near' }) }, { key: 'W', kind: 'length', value: 1 }] }));
C('lookup self key', tp({ params: [{ key: 'DN', kind: 'number', value: 15 }, { key: 'OD', kind: 'length', value: 20, lookup: look({ keys: [{ col: 'DN', param: 'OD' }] }) }, { key: 'W', kind: 'length', value: 1 }] }));
C('lookup no keys', tp({ params: [{ key: 'DN', kind: 'number', value: 15 }, { key: 'OD', kind: 'length', value: 20, lookup: look({ keys: [] }) }, { key: 'W', kind: 'length', value: 1 }] }));
C('lookup 5 keys', tp({ params: [{ key: 'DN', kind: 'number', value: 15 }, { key: 'OD', kind: 'length', value: 20, lookup: look({ keys: Array(5).fill({ col: 'DN', param: 'DN' }) }) }, { key: 'W', kind: 'length', value: 1 }] }));
C('lookup not object', tp({ params: [{ key: 'DN', kind: 'number', value: 15 }, { key: 'OD', kind: 'length', value: 20, lookup: 'Pipe' }, { key: 'W', kind: 'length', value: 1 }] }));
C('lookup words column on number', tp({ params: [{ key: 'DN', kind: 'number', value: 15 }, { key: 'OD', kind: 'length', value: 20, lookup: look({ read: 'Spec' }) }, { key: 'W', kind: 'length', value: 1 }] }));
C('lookup words param', tp({ params: [{ key: 'DN', kind: 'number', value: 15 }, { key: 'Sp', kind: 'text', value: 'x', lookup: look({ read: 'Spec' }) }, { key: 'W', kind: 'length', value: 1 }] }));
C('lookup words key', tp({ params: [{ key: 'Sp', kind: 'text', value: 'A' }, { key: 'DN', kind: 'number', value: 15, lookup: look({ read: 'DN', keys: [{ col: 'Spec', param: 'Sp' }] }) }, { key: 'W', kind: 'length', value: 1 }] }));
C('lookup material', tp({ params: [{ key: 'DN', kind: 'number', value: 15 }, { key: 'M', kind: 'material', value: '', lookup: look({ read: 'Spec' }) }, { key: 'W', kind: 'length', value: 1 }] }));
C('lookup both formula', tp({ params: [{ key: 'DN', kind: 'number', value: 15 }, { key: 'OD', kind: 'length', value: 20, formula: 'DN*2', lookup: look() }, { key: 'W', kind: 'length', value: 1 }] }));
C('lookup instance', tp({ params: [{ key: 'DN', kind: 'number', value: 15 }, { key: 'OD', kind: 'length', value: 20, instance: true, lookup: look() }, { key: 'W', kind: 'length', value: 1 }] }));
C('lookup case differs', tp({ params: [{ key: 'DN', kind: 'number', value: 15 }, { key: 'OD', kind: 'length', value: 20, lookup: look({ table: 'PIPE', read: 'od', keys: [{ col: 'dn', param: 'DN' }] }) }, { key: 'W', kind: 'length', value: 1 }] }));
C('lookup null', tp({ params: [{ key: 'DN', kind: 'number', value: 15 }, { key: 'OD', kind: 'length', value: 20, lookup: null }, { key: 'W', kind: 'length', value: 1 }] }));
C('lookup zero', tp({ params: [{ key: 'DN', kind: 'number', value: 15 }, { key: 'OD', kind: 'length', value: 20, lookup: 0 }, { key: 'W', kind: 'length', value: 1 }] }));
C('lookup drives box', tp({ solids: [box({ x1: 'OD' })] }));
for (const [n, f] of [['formula lookup', 'lookup("Pipe","OD",DN)'], ['formula lookup words', 'lookup("Pipe","OD",Sp)'], ['formula lookup quoted', 'lookup("Pipe","OD","x")'], ['formula lookup bad table', 'lookup("Nope","OD",DN)'], ['formula lookup bad column', 'lookup("Pipe","Nope",DN)'], ['formula lookup match', 'lookup("Pipe","OD",DN,"lower")'], ['formula lookup bad match', 'lookup("Pipe","OD",DN,"near")'], ['formula lookup few keys', 'lookup("Pipe","OD")'], ['formula lookup read words', 'lookup("Pipe","Spec",DN)'], ['formula lookup arithmetic', '2*lookup("Pipe","OD",DN+5)+W'], ['formula lookup many keys', 'lookup("Pipe","OD",DN,DN,DN)'], ['formula lookup unknown name', 'lookup("Pipe","OD",Zed)']])
  C(n, base({ tables: [pipe], params: [{ key: 'DN', kind: 'number', value: 15 }, { key: 'Sp', kind: 'text', value: 'A' }, { key: 'W', kind: 'length', value: 100 }, { key: 'X', kind: 'length', value: 1, formula: f }] }));
C('formula lookup in a part', base({ tables: [pipe], params: [{ key: 'DN', kind: 'number', value: 15 }], parts: [{ id: 'p1', family: 'fam-other', at: ['lookup("Pipe","OD",DN)', '0', '0'] }] }));
C('formula lookup in a hotspot', base({ tables: [pipe], params: [{ key: 'DN', kind: 'number', value: 15 }, { key: 'W', kind: 'length', value: 100 }], hotspots: [{ id: 'h1', kind: 'point', axis: 'x', drives: 'W', at: ['lookup("Pipe","OD",DN)', '0', '0'] }] }));
C('formula lookup in a solid is not allowed', base({ tables: [pipe], params: [{ key: 'DN', kind: 'number', value: 15 }], solids: [box({ x1: 'lookup("Pipe","OD",DN)' })] }));
C('lookup in a formula param driving a hotspot', tp({ hotspots: [{ id: 'h1', kind: 'point', axis: 'x', drives: 'OD', at: ['0', '0', '0'] }] }));
C('sizes with a lookup param', tp({ sizes: [{ name: 'S1', values: { DN: 20, OD: 5, W: 7 } }] }));
C('wall with lookup width', { ...base({ host: 'wall', kind: 'door', base: 'door-single', params: [{ key: 'Width', kind: 'length', value: 900, lookup: look() }, { key: 'Height', kind: 'length', value: 2100 }, { key: 'DN', kind: 'number', value: 15 }], tables: [pipe] }) });
// ranges
const pr = (o) => base({ params: [{ key: 'W', kind: 'length', value: 600, ...o }] });
C('range ok', pr({ min: 100, max: 1000 })); C('range only min', pr({ min: 100 })); C('range only max', pr({ max: 1000 })); C('range value below', pr({ min: 700 })); C('range value above', pr({ max: 500 }));
C('range order', pr({ min: 900, max: 100 })); C('range strings', pr({ min: '100', max: '1000' })); C('range empty strings', pr({ min: '', max: '' })); C('range nonnumeric', pr({ min: 'x' })); C('range huge', pr({ max: 1e9 }));
C('range null', pr({ min: null, max: null })); C('range angle', base({ params: [{ key: 'A', kind: 'angle', value: 100, max: 90 }, { key: 'W', kind: 'length', value: 1 }] })); C('range number', base({ params: [{ key: 'N', kind: 'number', value: 5, min: 1, max: 9 }] }));
C('range integer', base({ params: [{ key: 'N', kind: 'integer', value: 5.4, min: 1.5, max: 9.5 }] })); C('range text', base({ params: [{ key: 'T', kind: 'text', value: 'x', min: 1 }, { key: 'W', kind: 'length', value: 1 }] }));
C('range on formula', base({ params: [{ key: 'W', kind: 'length', value: 600 }, { key: 'X', kind: 'length', value: 1, formula: 'W/2', min: 5 }] })); C('range yesno', base({ params: [{ key: 'Y', kind: 'yesno', value: 1, min: 0 }] }));
C('range label', pr({ min: 700, label: 'Width of it' })); C('range min only label', pr({ max: 500.5, label: 'Wide' })); C('range min equal', pr({ min: 600, max: 600 }));
// shared
const sh = (o) => base({ params: [{ key: 'W', kind: 'length', value: 600, shared: o }] });
C('shared ok', sh({ guid: 'a1b2c3d4-0000-4000-8000-000000000001', type: 'LENGTH', category: 'Dims', description: 'The width', visible: false, userModifiable: false, hideWhenNoValue: true, groupId: 'G1' }));
C('shared minimal', sh({ guid: '', type: 'X' })); C('shared bad guid', sh({ guid: 'zz', type: 'X' })); C('shared no type', sh({ guid: 'abc' })); C('shared long', sh({ guid: 'a'.repeat(36), type: 't'.repeat(100), category: 'c\u0001d', description: 'x'.repeat(600), groupId: 'g'.repeat(30) }));
C('shared guid 37', sh({ guid: 'a'.repeat(37), type: 'X' })); C('shared null', sh(null)); C('shared string', sh('x')); C('shared number type', sh({ guid: 'a', type: 5 }));
// points, spans and panels
const pf = (solids, o = {}) => base({ points: pts3, params: [{ key: 'W', kind: 'length', value: 100 }], solids, ...o });
C('points rect span', pf([span()])); C('points round span', pf([span({ shape: 'round', radius: '30', width: undefined, height: undefined })]));
C('points outline span', pf([span({ shape: 'outline', profile: [['0', '0'], ['W', '0'], ['W', '50']], width: undefined, height: undefined, start: '10', end: '-10', roll: '45', toward: 'y' })]));
C('points outline span 2', pf([span({ shape: 'outline', profile: [['0', '0'], ['W', '0']] })])); C('points shape bad', pf([span({ shape: 'hex' })])); C('points span same', pf([span({ to: 1 })]));
C('points span ref 0', pf([span({ from: 0 })])); C('points span ref 5', pf([span({ to: 5 })])); C('points span ref 1.5', pf([span({ to: 1.5 })])); C('points span string ref', pf([span({ to: '2' })]));
C('points span expression start', pf([span({ start: 'p1.x + W', end: 'dist_1_2/2' })])); C('points span bad start', pf([span({ start: 'nope' })]));
C('points span void', pf([span({ void: true }), box({ id: 's9' })])); C('points panel', pf([panel(), span()])); C('points panel 4', pf([panel({ pts: [1, 2, 3, 4], side: 'middle' })]));
C('points panel 2', pf([panel({ pts: [1, 2] })])); C('points panel dup', pf([panel({ pts: [1, 2, 2] })])); C('points panel 5', pf([panel({ pts: [1, 2, 3, 4, 1] })])); C('points panel bad side', pf([panel({ side: 'top' })])); C('points panel no thickness', pf([panel({ thickness: undefined })]));
C('points panel null pt', pf([panel({ pts: [1, 2, null] })])); C('points panel non array', pf([panel({ pts: 'abc' })]));
C('points none but span', base({ solids: [span()] })); C('points on wall', { ...base({ host: 'wall', kind: 'door', base: 'door-single', params: [{ key: 'Width', kind: 'length', value: 900 }, { key: 'Height', kind: 'length', value: 2100 }] }), points: pts3 });
C('points one', pf([box()], { points: [pts3[0]] })); C('points 13', pf([box()], { points: Array.from({ length: 13 }, (_, i) => ({ name: 'P' + i, at: [i * 100, 0, 0] })) })); C('points 12', pf([box()], { points: Array.from({ length: 12 }, (_, i) => ({ name: 'P' + i, at: [i * 100, 0, 0] })) }));
C('points same', pf([box()], { points: [pts3[0], pts3[1], { name: 'X', at: [0, 0, 0] }] })); C('points bad at', pf([box()], { points: [pts3[0], { name: 'x', at: [1, 2] }, pts3[2]] })); C('points at string', pf([box()], { points: [pts3[0], { name: 'x', at: ['5', '0', '0'] }, pts3[2]] }));
C('points huge', pf([box()], { points: [pts3[0], { name: 'x', at: [1e8, 0, 0] }] })); C('points not object', pf([box()], { points: [pts3[0], 5, pts3[2]] })); C('points empty', pf([box()], { points: [] })); C('points non array', pf([box()], { points: 'abc' }));
C('points names in formulas', pf([box({ x1: 'p2.x - p1.x' })])); C('points distance in formulas', pf([box({ x1: 'dist_1_2' })])); C('points unknown name', pf([box({ x1: 'p9.x' })]));
C('points param named p1.x', pf([box()], { params: [{ key: 'p1', kind: 'length', value: 1 }, { key: 'dist_1_2', kind: 'length', value: 1 }] })); C('points long name', pf([box()], { points: [{ name: 'n'.repeat(60), at: [0, 0, 0] }, pts3[1]] }));
// loft
C('loft ok', base({ solids: [loft()] })); C('loft smooth false', base({ solids: [loft({ smooth: false })] })); C('loft one section', base({ solids: [loft({ sections: [{ at: '0', profile: sq }] })] }));
C('loft 13 sections', base({ solids: [loft({ sections: Array.from({ length: 13 }, (_, i) => ({ at: String(i / 12), profile: sq })) })] })); C('loft short outline', base({ solids: [loft({ sections: [{ at: '0', profile: sq.slice(0, 2) }, { at: '1', profile: sq }] })] }));
C('loft bad point', base({ solids: [loft({ sections: [{ at: '0', profile: [['0', '0'], ['W'], ['W', '100']] }, { at: '1', profile: sq }] })] })); C('loft bad at', base({ solids: [loft({ sections: [{ at: 'nope!', profile: sq }, { at: '1', profile: sq }] })] }));
C('loft no at', base({ solids: [loft({ sections: [{ profile: sq }, { at: '1', profile: sq }] })] })); C('loft bad section', base({ solids: [loft({ sections: [5, { at: '1', profile: sq }] })] }));
C('loft 33 path', base({ solids: [loft({ path: Array.from({ length: 33 }, (_, i) => ['0', '0', String(i * 10)]) })] })); C('loft 1 path', base({ solids: [loft({ path: [['0', '0', '0']] })] }));
C('loft outline 65', base({ solids: [loft({ sections: [{ at: '0', profile: Array.from({ length: 65 }, (_, i) => [String(i), '0']) }, { at: '1', profile: sq }] })] })); C('loft void', base({ solids: [loft({ void: true }), box({ id: 's2' })] }));
C('loft with radius', base({ solids: [loft({ radius: '5' })] })); C('loft outline with bulge', base({ solids: [loft({ sections: [{ at: '0', profile: [['0', '0', 0.5], ['W', '0'], ['W', '100']] }, { at: '1', profile: sq }] })] }));
// thin
const thin = (o = {}) => ({ t: '5', side: 'left', ends: 'square', ...o });
const ex = (o = {}) => ({ id: 's1', op: 'extrude', style: 'solid', plane: 'xy', at: '0', profile: sq, depth: '100', ...o });
C('extrude', base({ solids: [ex()] })); C('thin extrude', base({ solids: [ex({ profile: sq.slice(0, 2), thin: thin() })] })); C('thin extrude 2', base({ solids: [ex({ profile: sq.slice(0, 2), thin: thin({ side: 'center', ends: 'round', t: 'W/10' }) })] }));
C('thin extrude one point', base({ solids: [ex({ profile: sq.slice(0, 1), thin: thin() })] })); C('thin extrude short no thin', base({ solids: [ex({ profile: sq.slice(0, 2) })] })); C('thin extrude arc 2', base({ solids: [ex({ profile: [['0', '0', 0.5], ['W', '0']] })] }));
C('thin bad side', base({ solids: [ex({ thin: thin({ side: 'up', ends: 'pointy' }) })] })); C('thin no t', base({ solids: [ex({ thin: { side: 'left' } })] })); C('thin not object', base({ solids: [ex({ thin: 5 })] })); C('thin null', base({ solids: [ex({ thin: null })] }));
C('thin bad t', base({ solids: [ex({ thin: thin({ t: 'nope' }) })] })); C('thin numeric t', base({ solids: [ex({ thin: thin({ t: 5 }) })] })); C('thin on box', base({ solids: [box({ thin: thin() })] }));
C('thin revolve', base({ solids: [{ id: 's1', op: 'revolve', style: 'solid', plane: 'xz', at: '0', profile: sq.slice(0, 2), thin: thin(), axis: ['0', '0', '0', '100'], angle: '360' }] }));
C('thin sweep', base({ solids: [{ id: 's1', op: 'sweep', style: 'solid', path: [['0', '0', '0'], ['0', '0', '1000']], profile: [['0', '0'], ['W', '0']], thin: thin() }] }));
C('thin sweep long path', base({ solids: [{ id: 's1', op: 'sweep', style: 'solid', path: Array.from({ length: 33 }, (_, i) => ['0', '0', String(i * 10)]), profile: [['0', '0'], ['W', '0']], thin: thin() }] }));
C('thin sweep no profile', base({ solids: [{ id: 's1', op: 'sweep', style: 'solid', path: [['0', '0', '0'], ['0', '0', '1000']], thin: thin() }] }));
C('sweep', base({ solids: [{ id: 's1', op: 'sweep', style: 'solid', path: [['0', '0', '0'], ['0', '0', '1000']], radius: '20' }] })); C('sweep no radius', base({ solids: [{ id: 's1', op: 'sweep', style: 'solid', path: [['0', '0', '0'], ['0', '0', '1000']] }] }));
C('thin loft', base({ solids: [loft({ sections: [{ at: '0', profile: sq.slice(0, 2) }, { at: '1', profile: sq.slice(0, 3) }], thin: thin() })] })); C('thin loft short', base({ solids: [loft({ sections: [{ at: '0', profile: sq.slice(0, 1) }, { at: '1', profile: sq }], thin: thin() })] }));
C('thin field names', base({ solids: [ex({ thin: thin({ t: 'W/0' }) })] })); C('thin unknown name', base({ solids: [ex({ thin: thin({ t: 'Zed' }) })] }));
// void
C('void solid', base({ solids: [box(), box({ id: 's2', void: true })] })); C('void only', base({ solids: [box({ void: true })] })); C('void operand', base({ solids: [box(), box({ id: 's2', void: true })], booleans: [{ id: 'b1', op: 'difference', a: 's1', b: 's2' }] }));
C('void with part', base({ solids: [box({ void: true })], parts: [{ id: 'p1', family: 'fam-other' }] })); C('void false', base({ solids: [box({ void: false })] })); C('void string', base({ solids: [box({ void: 'true' })] }));
// sketch
const skx = (o = {}) => ex({ guides: [[0, 0, 100, 0]], cons: [{ id: 'c1', t: 'dist', r: ['v1', 'v2'], val: 'W/2' }, { id: 'c2', t: 'horizontal', r: ['s1'] }], ...o });
C('sketch', base({ solids: [skx()] })); C('sketch numeric', base({ solids: [skx({ cons: [{ id: 'c1', t: 'dist', r: ['v1', 'v2'], val: 120 }] })] })); C('sketch bad formula', base({ solids: [skx({ cons: [{ id: 'c1', t: 'dist', r: ['v1', 'v2'], val: 'nope + 1' }] })] }));
C('sketch plane name', base({ planes: [{ name: 'Mid', axis: 'x', offset: '50' }], solids: [skx({ cons: [{ id: 'c1', t: 'dist', r: ['v1', 'v2'], val: 'Mid * 2' }] })] })); C('sketch junk', base({ solids: [skx({ cons: [{ id: 'cx', t: 'dist', r: ['v1'], val: 1 }, { id: 'c1', t: 'nope', r: ['v1'] }, 5, { id: 'c3', t: 'equal', r: [] }, { id: 'c4', t: 'equal', r: ['v1', 's2'], locked: true, sign: -1, dirs: [1, -1], dir: [0.5, 2] }], guides: [[1, 2, 3], [1, 2, 3, 'x'], [0, 0, 1, 1]] })] }));
C('sketch only guides', base({ solids: [ex({ guides: [[0, 0, 10, 10]] })] })); C('sketch revolve', base({ solids: [{ id: 's1', op: 'revolve', style: 'solid', plane: 'xz', at: '0', profile: sq, axis: ['0', '0', '0', '100'], angle: '360', cons: [{ id: 'c1', t: 'vertical', r: ['s1'] }] }] }));
C('sketch valued without value', base({ solids: [skx({ cons: [{ id: 'c1', t: 'radius', r: ['v1'] }, { id: 'c2', t: 'radius', r: ['v1'], show: true }] })] }));
// the usual refusals on top
C('unknown op', base({ solids: [box({ op: 'blob' })] })); C('not an object', 5); C('array', []); C('null', null); C('wrong format', { ...base(), format: 'x' }); C('no key', { ...base(), key: 'x y' }); C('2 params same', base({ params: [{ key: 'W', kind: 'length', value: 1 }, { key: 'W', kind: 'length', value: 2 }] }));
C('params p1.x clash', base({ params: [{ key: 'p1', kind: 'length', value: 1 }] }));
C('everything', base({ points: pts3, tables: [pipe], params: [{ key: 'DN', kind: 'number', value: 15, min: 10, max: 30 }, { key: 'OD', kind: 'length', value: 20, lookup: look() }, { key: 'W', kind: 'length', value: 100, shared: { guid: 'abc', type: 'LENGTH' } }], solids: [span(), panel(), ex({ profile: sq.slice(0, 2), thin: thin() }), loft({ id: 's4' }), box({ id: 's5', void: true })] }));
fs.writeFileSync(process.argv[2], JSON.stringify({ cases }));
console.log(cases.length, 'cases', cases.filter((c) => c.out.ok).length, 'ok');
