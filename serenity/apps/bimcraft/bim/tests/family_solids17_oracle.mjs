// Node oracle for family-model.js 0.17.0 evaluateFamily on the solids it builds from points, lofts, spans, panels, thin forms, voids and
// sketches (plus the older solids beside them, arrays, nested families and Boolean trees), at given values and element points.
//   node tests/family_solids17_oracle.mjs <out-json> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
const REL = path.resolve(process.argv[3] || '.'), APP = path.join(REL, 'app');
const imp = (f) => import(pathToFileURL(path.join(APP, f)).href);
(await imp('i18n.js')).init({ strings: JSON.parse(fs.readFileSync(path.join(APP, 'lang/en.json'), 'utf8')) });
const M = await imp('family-model.js');
const clean = (x) => (x === undefined ? null : JSON.parse(JSON.stringify(x, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? null : v === undefined ? null : v))));
const arr = (m) => [...m].map(([k, v]) => [k, v]);
const base = (o = {}) => ({ format: 'cadcraft-family', version: 1, key: 'fam-test', name: 'Test', kind: 'generic', host: 'none', params: [{ key: 'W', kind: 'length', value: 600 }],
  solids: [{ id: 's1', op: 'box', style: 'solid', x0: '0', y0: '0', z0: '0', x1: 'W', y1: '300', z1: '400' }], booleans: [], ...o });
const box = (o = {}) => ({ id: 's1', op: 'box', style: 'solid', x0: '0', y0: '0', z0: '0', x1: 'W', y1: '300', z1: '400', ...o });
const sq = [['0', '0'], ['W', '0'], ['W', '100'], ['0', '100']];
const pts3 = [{ name: 'A', at: [0, 0, 0] }, { name: 'B', at: [2000, 0, 0] }, { name: 'C', at: [2000, 0, 1200] }, { name: 'D', at: [0, 0, 1200] }];
const pf = (solids, o = {}) => base({ points: pts3, params: [{ key: 'W', kind: 'length', value: 100 }], solids, ...o });
const span = (o = {}) => ({ id: 's1', op: 'span', style: 'solid', from: 1, to: 2, shape: 'rect', width: '50', height: '100', ...o });
const panel = (o = {}) => ({ id: 's2', op: 'panel', style: 'solid', pts: [1, 2, 3], thickness: '20', side: 'front', ...o });
const loft = (o = {}) => ({ id: 's1', op: 'loft', style: 'solid', sections: [{ at: '0', profile: sq }, { at: '1', profile: [['0', '0'], ['2*W', '0'], ['2*W', '200'], ['0', '200']] }], path: [['0', '0', '0'], ['0', '0', '1000']], ...o });
const thin = (o = {}) => ({ t: '5', side: 'left', ends: 'square', ...o });
const ex = (o = {}) => ({ id: 's1', op: 'extrude', style: 'solid', plane: 'xy', at: '0', profile: sq, depth: '100', ...o });
const rev = (o = {}) => ({ id: 's1', op: 'revolve', style: 'solid', plane: 'xz', at: '0', profile: [['10', '0'], ['W', '0'], ['W', '100']], axis: ['0', '0', '0', '100'], angle: '360', ...o });
const swp = (o = {}) => ({ id: 's1', op: 'sweep', style: 'solid', path: [['0', '0', '0'], ['0', '0', '1000']], profile: [['0', '0'], ['W', '0']], thin: thin(), ...o });
const cases = [];
const E = (name, recipe, values = {}, ctx = {}) => {
  const r = M.readFamily(recipe);
  if (!r.ok) { cases.push({ name, recipe: clean(recipe), values, ctx, readErrors: clean(r.errors) }); return; }
  const jsCtx = { ...ctx };
  if (ctx.resolve) jsCtx.resolve = (k) => { const m = ctx.resolve[k]; if (!m) return null; const rr = M.readFamily(m); return rr.ok ? rr.family : null; };
  const ev = M.evaluateFamily(r.family, values, jsCtx);
  const out = ev.ok ? { ok: true, values: clean(ev.values), texts: clean(ev.texts), notes: clean(ev.notes), solids: clean(arr(ev.solids)), voids: clean(arr(ev.voids)), roots: clean(ev.roots),
    instances: clean(arr(ev.instances)), hotspots: clean(ev.hotspots), connectors: clean(ev.connectors), planes: clean(ev.planes), symbol: clean(ev.symbol), ...(ev.points ? { points: clean(ev.points), measure: clean(ev.measure) } : {}) } : { ok: false, error: clean(ev.error) };
  cases.push({ name, recipe: clean(recipe), values, ctx, out });
};
const abs = [[1000, 500, 0], [3000, 500, 0], [3000, 500, 1200], [1000, 500, 1200]];
const slant = [[0, 0, 0], [1500, 700, 300], [1500, 700, 1500], [0, 0, 1200]];
// spans
E('span rect', pf([span()])); E('span rect abs', pf([span()]), {}, { points: abs }); E('span rect slant', pf([span()]), {}, { points: slant }); E('span flip', pf([span({ roll: '30' })]), {}, { points: slant, flip: true });
E('span round', pf([span({ shape: 'round', radius: '30', width: undefined, height: undefined })])); E('span round small', pf([span({ shape: 'round', radius: '0.001', width: undefined, height: undefined })]));
E('span outline', pf([span({ shape: 'outline', profile: [['0', '0'], ['W', '0'], ['W', '50']], width: undefined, height: undefined, start: '10', end: '-10', roll: '45', toward: 'y' })]), {}, { points: slant });
E('span outline flip', pf([span({ shape: 'outline', profile: [['0', '0'], ['W', '0'], ['W', '50']], width: undefined, height: undefined, roll: '45' })]), {}, { points: slant, flip: true });
E('span outline cross', pf([span({ shape: 'outline', profile: [['0', '0'], ['W', '50'], ['W', '0'], ['0', '50']], width: undefined, height: undefined })]));
E('span short', pf([span({ start: '1000', end: '1000' })])); E('span start expr', pf([span({ start: 'p1.x + W', end: 'dist_1_2/2' })])); E('span bad expr', pf([span({ roll: 'nope' })]));
E('span flat', pf([span({ width: '0' })])); E('span toward z', pf([span({ toward: 'z' })]), {}, { points: slant }); E('span vertical', pf([span({ from: 2, to: 3 })])); E('span reverse', pf([span({ from: 2, to: 1 })]), {}, { points: slant });
E('span hidden', pf([span({ visible: '0' })])); E('span hidden bad', pf([span({ visible: '0', width: '0' })])); E('span void', pf([span({ void: true }), box({ id: 's9' })])); E('span void hidden', pf([span({ void: true, visible: '0' }), box({ id: 's9' })]));
E('span array', pf([span({ array: { count: '3', dx: '100', dy: '0', dz: '50' } })]));
E('span detail coarse', pf([span({ detail: 'fine' })]), {}, { detail: 'coarse' });
E('points same', pf([box()]), {}, { points: [[0, 0, 0], [0, 0, 0.5], [1, 1, 1], [5, 5, 5]] }); E('points too few', pf([box()]), {}, { points: [[0, 0, 0]] }); E('points junk', pf([box()]), {}, { points: 'abc' });
E('points only box', pf([box()])); E('points two', pf([span()], { points: pts3.slice(0, 2) }), {}, { points: [[0, 0, 0], [3, 4, 12]] }); E('points formulas', pf([box({ x1: 'p2.x - p1.x + dist_1_3', z1: 'p3.z' })]), {}, { points: slant });
// panels
E('panel front', pf([panel(), span()])); E('panel 4', pf([panel({ pts: [1, 2, 3, 4], side: 'middle' })])); E('panel warped', pf([panel({ pts: [1, 2, 3, 4] })]), {}, { points: [[0, 0, 0], [1000, 0, 0], [1000, 0, 1000], [0, 300, 1000]] });
E('panel back', pf([panel({ side: 'back' })])); E('panel flip', pf([panel({ side: 'front' })]), {}, { flip: true }); E('panel flip middle', pf([panel({ side: 'middle' })]), {}, { flip: true }); E('panel flip back', pf([panel({ side: 'back' })]), {}, { flip: true });
E('panel line', pf([panel({ pts: [1, 2, 3] })]), {}, { points: [[0, 0, 0], [1000, 0, 0], [2000, 0, 0], [0, 0, 1]] }); E('panel thin', pf([panel({ thickness: '0' })]));
E('panel two panels', pf([panel(), panel({ id: 's3', pts: [1, 3, 4] })]), {}, { points: slant }); E('panel hidden', pf([panel({ visible: '0' }), span()]));
E('panel bad expr', pf([panel({ thickness: 'x+' })]));
E('panel in boolean', pf([panel(), span()], { booleans: [{ id: 'b1', op: 'difference', a: 's1', b: 's2' }] }));
// loft
E('loft', base({ solids: [loft()] })); E('loft values', base({ solids: [loft()] }), { W: 300 }); E('loft rough', base({ solids: [loft({ smooth: false })] }));
E('loft bend', base({ solids: [loft({ path: [['0', '0', '0'], ['0', '0', '100'], ['500', '0', '110'], ['1000', '0', '1000']] })] }));
E('loft three', base({ solids: [loft({ sections: [{ at: '0', profile: sq }, { at: '0.5', profile: [['0', '0'], ['W', '0'], ['W/2', '300']] }, { at: '1', profile: sq }] })] }));
E('loft order', base({ solids: [loft({ sections: [{ at: '0.5', profile: sq }, { at: '0.2', profile: sq }] })] })); E('loft crossing', base({ solids: [loft({ sections: [{ at: '0', profile: [['0', '0'], ['W', '100'], ['W', '0'], ['0', '100']] }, { at: '1', profile: sq }] })] }));
E('loft hidden', base({ solids: [loft({ visible: '0' }), box({ id: 's2' })] })); E('loft void', base({ solids: [loft({ void: true }), box({ id: 's2' })] })); E('loft bad expr', base({ solids: [loft({ path: [['0', '0', '0'], ['0', '0', 'nope']] })] }));
E('loft section expr', base({ solids: [loft({ sections: [{ at: '0', profile: sq }, { at: 'W/W', profile: [['0', '0'], ['2*W', '0'], ['2*W', 'nope'], ['0', '200']] }] })] }));
E('loft zero path', base({ solids: [loft({ path: [['0', '0', '0'], ['0', '0', '0']] })] })); E('loft array', base({ solids: [loft({ array: { count: '2', dx: '700', dy: '0', dz: '0' } })] }));
E('loft thin', base({ solids: [loft({ sections: [{ at: '0', profile: sq.slice(0, 2) }, { at: '1', profile: sq.slice(0, 3) }], thin: thin() })] })); E('loft thin round', base({ solids: [loft({ sections: [{ at: '0', profile: sq.slice(0, 3) }, { at: '1', profile: sq.slice(0, 3) }], thin: thin({ ends: 'round', side: 'center' }) })] }));
E('loft thin bad t', base({ solids: [loft({ sections: [{ at: '0', profile: sq.slice(0, 2) }, { at: '1', profile: sq.slice(0, 3) }], thin: thin({ t: '0' }) })] }));
E('loft thin hidden bad', base({ solids: [loft({ sections: [{ at: '0', profile: sq.slice(0, 2) }, { at: '1', profile: sq.slice(0, 3) }], thin: thin({ t: '0' }), visible: '0' }), box({ id: 's2' })] }));
E('loft nested', base({ params: [{ key: 'W', kind: 'length', value: 100 }], solids: [box()], parts: [{ id: 'p1', family: 'fam-kid', at: ['100', '0', '0'], rot: '90' }] }), {}, { resolve: { 'fam-kid': base({ key: 'fam-kid', solids: [loft()] }) } });
// thin forms
E('thin extrude', base({ solids: [ex({ profile: sq.slice(0, 2), thin: thin() })] })); E('thin extrude center round', base({ solids: [ex({ profile: sq.slice(0, 3), thin: thin({ side: 'center', ends: 'round', t: 'W/10' }) })] }));
E('thin extrude right', base({ solids: [ex({ profile: sq.slice(0, 3), thin: thin({ side: 'right' }) })] })); E('thin extrude arc', base({ solids: [ex({ profile: [['0', '0', 0.5], ['W', '0'], ['W', '200']], thin: thin() })] }));
E('thin extrude tight arc', base({ solids: [ex({ profile: [['0', '0', 1.5], ['50', '0'], ['50', '200']], thin: thin({ t: '40' }) })] })); E('thin extrude cross', base({ solids: [ex({ profile: [['0', '0'], ['W', '0'], ['W', '100'], ['W/2', '-50']], thin: thin() })] }));
E('thin extrude thick', base({ solids: [ex({ profile: sq.slice(0, 2), thin: thin({ t: '0.001' }) })] })); E('thin extrude hidden bad', base({ solids: [ex({ profile: sq.slice(0, 2), thin: thin({ t: '0' }), visible: '0' }), box({ id: 's2' })] }));
E('thin extrude bad expr', base({ solids: [ex({ profile: sq.slice(0, 2), thin: thin({ t: 'Zed' }) })] })); E('thin extrude yz', base({ solids: [ex({ plane: 'yz', profile: sq.slice(0, 3), thin: thin() })] })); E('thin extrude xz', base({ solids: [ex({ plane: 'xz', profile: sq.slice(0, 3), thin: thin() })] }));
E('thin extrude array', base({ solids: [ex({ profile: sq.slice(0, 3), thin: thin(), array: { count: '2', dx: '10', dy: '20', dz: '30' } })] })); E('thin extrude array yz', base({ solids: [ex({ plane: 'yz', profile: sq.slice(0, 3), thin: thin({ ends: 'round' }), array: { count: '2', dx: '10', dy: '20', dz: '30' } })] }));
for (const k of [1, 2, 3]) E('thin extrude nested turn ' + k, base({ params: [{ key: 'W', kind: 'length', value: 100 }], solids: [box()], parts: [{ id: 'p1', family: 'fam-kid', at: ['100', '0', '0'], rot: String(90 * k) }] }), {}, { resolve: { 'fam-kid': base({ key: 'fam-kid', solids: [ex({ profile: sq.slice(0, 3), thin: thin({ ends: 'round' }) })] }) } });
E('thin extrude nested xz turn', base({ solids: [box()], parts: [{ id: 'p1', family: 'fam-kid', at: ['100', '0', '0'], rot: '90' }] }), {}, { resolve: { 'fam-kid': base({ key: 'fam-kid', solids: [ex({ plane: 'xz', profile: sq.slice(0, 3), thin: thin() })] }) } });
E('thin extrude nested yz turn', base({ solids: [box()], parts: [{ id: 'p1', family: 'fam-kid', at: ['100', '0', '0'], rot: '90' }] }), {}, { resolve: { 'fam-kid': base({ key: 'fam-kid', solids: [ex({ plane: 'yz', profile: sq.slice(0, 3), thin: thin() })] }) } });
E('thin revolve', base({ solids: [rev({ thin: thin() })] })); E('thin revolve arc', base({ solids: [rev({ profile: [['10', '0', 0.4], ['W', '0'], ['W', '100']], thin: thin({ t: '2' }) })] })); E('thin revolve axis', base({ solids: [rev({ profile: [['-50', '0'], ['50', '0']], thin: thin({ side: 'center', t: '20' }) })] }));
E('thin sweep', base({ solids: [swp()] })); E('thin sweep arc', base({ solids: [swp({ profile: [['0', '0', 0.5], ['W', '0'], ['W', '60']] })] })); E('thin sweep bend', base({ solids: [swp({ path: [['0', '0', '0'], ['0', '0', '100'], ['500', '0', '110'], ['1000', '0', '1000']] })] }));
E('thin sweep hidden', base({ solids: [swp({ visible: '0' }), box({ id: 's2' })] })); E('thin sweep bad t', base({ solids: [swp({ thin: thin({ t: '-1' }) })] })); E('thin sweep zero', base({ solids: [swp({ path: [['0', '0', '0'], ['0', '0', '0']] })] }));
E('thin sweep round', base({ solids: [swp({ thin: thin({ ends: 'round', side: 'center' }), profile: [['0', '0'], ['W', '0'], ['W', '70']] })] })); E('thin sweep array', base({ solids: [swp({ array: { count: '2', dx: '10', dy: '20', dz: '30' } })] }));
E('thin sweep long outline', base({ solids: [swp({ profile: Array.from({ length: 40 }, (_, i) => [String(i * 10), String((i % 2) * 20)]), thin: thin({ ends: 'round', t: '3' }) })] }));
E('old sweep', base({ solids: [{ id: 's1', op: 'sweep', style: 'solid', path: [['0', '0', '0'], ['0', '0', '1000']], radius: '20' }] }));
// voids
E('void box', base({ solids: [box(), box({ id: 's2', void: true, x0: '10', x1: '50' })] })); E('void hidden', base({ solids: [box(), box({ id: 's2', void: true, visible: '0' })] })); E('void array', base({ solids: [box(), box({ id: 's2', void: true, array: { count: '3', dx: '100', dy: '0', dz: '0' } })] }));
E('void operand', base({ solids: [box(), box({ id: 's2', void: true })], booleans: [{ id: 'b1', op: 'difference', a: 's1', b: 's2' }] })); E('void first operand', base({ solids: [box(), box({ id: 's2', void: true })], booleans: [{ id: 'b1', op: 'difference', a: 's2', b: 's1' }] }));
E('void extrude', base({ solids: [box(), ex({ id: 's2', void: true })] })); E('void nested', base({ solids: [box()], parts: [{ id: 'p1', family: 'fam-kid', at: ['100', '0', '0'], rot: '90' }] }), {}, { resolve: { 'fam-kid': base({ key: 'fam-kid', solids: [box(), box({ id: 's2', void: true })] }) } });
E('void nested 2 levels', base({ solids: [box({ id: 'a1', void: true })], parts: [{ id: 'p1', family: 'fam-kid', at: ['0', '0', '0'] }] }), {}, { resolve: { 'fam-kid': base({ key: 'fam-kid', solids: [box(), box({ id: 's2', void: true })], parts: [{ id: 'q1', family: 'fam-kid2', at: ['5', '0', '0'] }] }), 'fam-kid2': base({ key: 'fam-kid2', solids: [box({ id: 'z1', void: true }), box({ id: 'z2' })] }) } });
E('void wall door', base({ host: 'wall', kind: 'door', base: 'door-single', params: [{ key: 'Width', kind: 'length', value: 900 }, { key: 'Height', kind: 'length', value: 2100 }], solids: [box({ x1: 'Width', y1: 'WallThickness', z1: 'Height' }), box({ id: 's2', void: true, x1: 'Width', y1: 'WallThickness', z1: 'Height' })] }), {}, { wallThickness: 200 });
E('void with notes', base({ solids: [box(), box({ id: 's2', void: true })], params: [{ key: 'W', kind: 'length', value: 100 }, { key: 'X', kind: 'length', value: 1, formula: 'W*2' }] }), { W: 5 });
// the old solids beside them
E('box', base({})); E('extrude', base({ solids: [ex()] })); E('extrude neg', base({ solids: [ex({ depth: '-50' })] })); E('revolve', base({ solids: [rev()] }));
E('extrude nested turns', base({ solids: [box()], parts: [{ id: 'p1', family: 'fam-kid', at: ['100', '0', '0'], rot: '270' }] }), {}, { resolve: { 'fam-kid': base({ key: 'fam-kid', solids: [ex({ plane: 'xz' }), ex({ id: 's3', plane: 'yz' }), ex({ id: 's4' }), { id: 's5', op: 'sweep', style: 'solid', path: [['0', '0', '0'], ['0', '0', '100']], radius: '5' }] }) } });
E('nested span refused', base({ solids: [box()], parts: [{ id: 'p1', family: 'fam-kid', at: ['0', '0', '0'] }] }), {}, { resolve: { 'fam-kid': pf([span()], { key: 'fam-kid' }) } });
E('nested notes', base({ solids: [box()], parts: [{ id: 'p1', family: 'fam-kid', at: ['0', '0', '0'] }] }), {}, { resolve: { 'fam-kid': base({ key: 'fam-kid', tables: [{ name: 'T', columns: [{ key: 'A', kind: 'number' }, { key: 'B', kind: 'length' }], rows: [[1, 10], [2, 20]] }], params: [{ key: 'A', kind: 'number', value: 5 }, { key: 'B', kind: 'length', value: 3, lookup: { table: 'T', read: 'B', keys: [{ col: 'A', param: 'A' }], match: 'exact' } }] }) } });
E('mesh boolean', pf([span({ id: 's1' }), box({ id: 's5', x1: '50', y1: '50', z1: '50' })], { booleans: [{ id: 'b1', op: 'union', a: 's1', b: 's5' }] }));
// (a solid with sketch relations needs gsolve.js's 0.17 solver: the Rust answers the marker fam.err.eval17 for it, see the test)
fs.writeFileSync(process.argv[2], JSON.stringify({ cases }));
console.log(cases.length, 'cases', cases.filter((c) => c.out?.ok).length, 'ok', cases.filter((c) => c.readErrors).length, 'unreadable');
