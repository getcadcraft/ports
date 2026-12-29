// node o_plant_detail.mjs <data.json> <oracle.json>   (MC_APP = the ModelCraft 0.17.0 app folder; default ./app)
// detail.js (DETAIL_KINDS, detailSlugFor, plantSlugFor, plantLook) and plants/plants.js (STAGES, sizeOf, yearsOf, yearsRange, stageScale, planStage) of 0.17.0, and
// detail-swap.js's colorsKey and fitMatrix (copied here: the module needs the entourage and the plant generators). <data.json> is what the Rust port embeds (src/plant_detail_data.json):
// the kinds, how many of them are starters, and the two species tables as written in detail.js; <oracle.json> the answers on a grid of inputs.
import fs from 'node:fs';
import path from 'node:path';
const A = (process.env.MC_APP || './app').replace(/\/?$/, '/');
const D = await import(path.resolve(A + 'detail.js'));
const P = await import(path.resolve(A + 'plants/plants.js'));
const src = fs.readFileSync(path.resolve(A + 'detail.js'), 'utf8');
const grab = (name) => { const m = new RegExp('const ' + name + ' = `([\\s\\S]*?)`;').exec(src); if (!m) throw new Error(name); return m[1]; };
const colors = (name) => JSON.parse(new RegExp('const ' + name + ' = (\\{[^}]*\\});').exec(src)[1].replace(/(\w+):/g, '"$1":').replace(/'/g, '"'));
const kinds = D.DETAIL_KINDS.map((k) => [k.slug, k.cat, k.form, [...k.size], k.starter]);
const fromEnt = JSON.parse(/const FROM_ENTOURAGE = (\{[\s\S]*?\});/.exec(src)[1].replace(/'/g, '"').replace(/,\s*\}/, '}'));
fs.writeFileSync(process.argv[2], JSON.stringify({ kinds, leaf: colors('LEAF_COLOR'), flower: colors('FLOWER_COLOR'), table: grab('TABLE'), habitat: grab('HABITAT_TABLE'), fromEntourage: fromEnt }, null, 0) + '\n');
const fix = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v, (k, x) => (typeof x === 'number' && !isFinite(x) ? (isNaN(x) ? '@nan' : x > 0 ? '@inf' : '@-inf') : x)));
const out = { lookups: [], slugs: [], entourage: [], stages: [], years: [], range: [], colorsKey: [], fit: [] };
// plantLook: every botanical name the table knows (with a cultivar and a hybrid mark), a genus alone, and names it does not know
const names = new Set();
for (const e of (grab('TABLE') + grab('HABITAT_TABLE')).split(/[;\n]/)) { const m = /^\s*([a-z ]+):/.exec(e); if (m) names.add(m[1].trim()); }
const botanicals = ['', null, undefined, 'Quercus', 'Quercus robur', "Prunus × carnea 'Italica'", "Acer rubrum 'October Glory'", 'x Cupressocyparis leylandii', 'ACER PALMATUM Atropurpureum', 'Nothing here', '123', 'Acer  saccharum  var. nigrum', "Betula nigra 'Heritage'", 'Cedrus', 'Salvia', 'Salvia officinalis', 'Lavandula × intermedia'];
for (const n of [...names].slice(0, 40)) botanicals.push(n.replace(/^./, (c) => c.toUpperCase()));
for (const n of [...names].filter((_, i) => i % 7 === 3)) botanicals.push(n + ' sp. nova');
for (const b of botanicals) out.lookups.push({ b: b === undefined ? '@undef' : b, r: fix(D.plantLook(b === undefined ? {} : { botanical: b })) });
out.lookups.push({ b: '@noarg', r: fix(D.plantLook()) });
// plantSlugFor: types x forms x foliage x sizes, with and without a botanical name
const types = ['tree', 'shrub', 'hedge', 'grass', 'perennial', 'groundcover', 'climber', 'bamboo', undefined];
const forms = ['rounded', 'upright', 'spreading', 'conifer', 'columnar', 'weeping', 'multistem', 'palm', 'fern', 'vine', 'turf', 'mat', 'succulent', 'clumping', 'mounded', undefined];
for (const type of types) for (const form of forms) for (const foliage of ['evergreen', 'deciduous', undefined]) for (const [h, s] of [[0, 0], [4, 3], [8, 3], [8, 6], [8, 9], [1, 2], [2, 1], [6, 5.5]]) {
  const o = { type, form, foliage, h, s };
  out.slugs.push({ o: fix(o), r: D.plantSlugFor(o) });
}
for (const b of ['Quercus robur', 'Acer palmatum', 'Nothing', 'Betula nigra']) for (const type of ['tree', 'shrub']) { const o = { type, form: 'rounded', botanical: b, h: 5, s: 4 }; out.slugs.push({ o, r: D.plantSlugFor(o) }); }
out.slugs.push({ o: '@noarg', r: D.plantSlugFor() });
for (const s of [...Object.keys(fromEnt), ...D.DETAIL_KINDS.map((k) => k.slug).slice(0, 12), 'nope', '', 'tree-deciduous-6m ', 'constructor', 'toString']) out.entourage.push({ s, r: D.detailSlugFor(s) });
// stages
const sp = (type, plant, mature, growth) => ({ type, growth, size: { mature, ...(plant ? { plant } : {}) } });
const species = [sp('tree', { h: 2, s: 1 }, { h: 12, s: 8 }, 'slow'), sp('tree', null, { h: 12, s: 8 }, undefined), sp('shrub', { h: 0.3, s: 0.3 }, { h: 1.5, s: 1.2 }, 'fast'), sp('hedge', { h: 0.6, s: 0.4 }, { h: 2, s: 0.8 }, 'medium'),
  sp('climber', { h: 0.5, s: 0.5 }, { h: 4, s: 2 }, 'fast'), sp('grass', { h: 0.2, s: 0.2 }, { h: 0.9, s: 0.9 }, 'slow'), sp('perennial', { h: 0.1, s: 0.1 }, { h: 0, s: 0 }, 'medium'), sp('groundcover', { h: 0.05, s: 0.05 }, { h: 0.2, s: 1 }, 'weird')];
for (const x of species) for (const st of ['plant', 'young', 'established', 'mature', 'weird', undefined]) {
  out.stages.push({ sp: fix(x), st: st ?? '@undef', size: fix(P.sizeOf(x, st)), years: P.yearsOf(x, st), scale: fix(P.stageScale(x, st ?? 'mature')), scaleFrom: fix(P.stageScale(x, st ?? 'mature', 'young')), plan: [P.planStage(st ?? 'mature', true), P.planStage(st ?? 'mature', false)] });
}
for (const which of ['plant', 'young', 'established', 'mature']) for (const list of [[], [species[0]], species, [species[2], species[4]], null]) out.range.push({ which, n: list === null ? -1 : list.length, idx: list === null ? [] : list.map((x) => species.indexOf(x)), r: fix(P.yearsRange(list, which)) });
// detail-swap's colorsKey and fitMatrix
const colorsKey = (found) => [found.bare ? 'bare' : '', found.colors.bark || '', found.colors.leaves || '', found.colors.flowers || '', found.look?.leaf || '', found.look?.flower || ''].join(',');
const scaleM = ([x, y, z]) => [x, 0, 0, 0, 0, y, 0, 0, 0, 0, z, 0, 0, 0, 0, 1];
for (const found of [{ bare: false, colors: {}, look: null }, { bare: true, colors: { bark: '#111111', leaves: '#222222', flowers: '#333333' }, look: { leaf: '#4f7a34', flower: '#f2f0e6' } }, { bare: false, colors: { leaves: '#222222' }, look: { slug: 'x', leaf: '', flower: '-' } }, { bare: true, colors: {}, look: { leaf: '#1' } }]) {
  found.fit = [1.5, 0.5, 2];
  out.colorsKey.push({ found: fix(found), key: colorsKey(found) });
  out.fit.push({ fit: found.fit, m: scaleM(found.fit) });
}
fs.writeFileSync(process.argv[3], JSON.stringify(out));
