// APP=<0.17.0 app folder> node --import ./loader.mjs ss_oracle.mjs > ../data/site_sources_oracle.json   (APP defaults to ./app)
// site-sources.js: the registry (KINDS, SOURCES, the field-name tables), guessKind, mapFeature, lonLatBox, siteAt, siteRows and contextItems
// on made-up layers in the shapes the readers return (a parcel with a hole, nested parcels, buildings, zoning, soils, flood zones, roads, areas).
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { readFileSync } from 'node:fs';
const APP = resolve(process.env.APP || './app');
const src = readFileSync(resolve(APP, 'site-sources.js'), 'utf8') + '\nexport { NAMES };\n';
const S = await import('data:text/javascript;base64,' + Buffer.from(src).toString('base64'));
const sq = (x0, y0, x1, y1) => [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]];
const pg = (...polys) => ({ t: 'pg', c: polys });
const F = (g, p) => ({ g, p });
const layer = (name, geom, fields, features) => ({ name, geom, fields, features });
const parcels = layer('parcels', 'pg', ['APN', 'Owner', 'SitusAddr', 'Use_Code', 'Acres'], [
  F(pg([sq(0, 0, 100, 100)]), { APN: '001', Owner: 'A. Owner', SitusAddr: '1 Main St', Use_Code: 'RES', Acres: '2.5 ac' }),
  F(pg([sq(20, 20, 60, 60), sq(30, 30, 40, 40)]), { APN: '002', Owner: 'B', SitusAddr: '3 Side', Use_Code: '' }),
  F(pg([sq(25, 25, 55, 55)]), { APN: '003', Owner: 'C', SitusAddr: '5 In' }),
  F(pg([sq(200, 200, 300, 300)]), { APN: '004' }),
  F(pg([sq(60, 0, 140, 50)]), { APN: '005', Owner: 'D' }),
  F({ t: 'pt', c: [10, 10] }, { APN: 'pt' }),
]);
const buildings = layer('bld', 'pg', ['HEIGHT', 'NAME'], [
  F(pg([sq(30, 30, 40, 40)]), { HEIGHT: '12.5 m', NAME: 'Barn' }),
  F(pg([sq(70, 10, 80, 20)]), { levels: 3 }),
  F(pg([sq(500, 500, 510, 510)]), { HEIGHT: 8 }),
  F(pg([sq(45, 45, 50, 50)]), { Height: 'tall', NumFloors: '4' }),
]);
const zoning = layer('zoning', 'pg', ['ZONE', 'ZONEDESC'], [
  F(pg([sq(0, 0, 50, 100)]), { ZONE: 'R1', ZONEDESC: 'Residential' }),
  F(pg([sq(50, 0, 100, 100)]), { ZONE: 'C2', ZONEDESC: 'Commercial' }),
]);
const soils = layer('soils', 'pg', ['MUSYM', 'MUKEY', 'MUNAME'], [
  F(pg([sq(0, 0, 100, 40)]), { MUSYM: 'Ab', MUKEY: '123', MUNAME: 'Aberdeen loam' }),
  F(pg([sq(0, 40, 100, 100)]), { MUSYM: '', MUKEY: '456', MUNAME: 'Key only' }),
]);
const flood = layer('flood', 'pg', ['FLD_ZONE', 'ZONE_SUBTY', 'SFHA_TF', 'STATIC_BFE'], [
  F(pg([sq(0, 0, 100, 25)]), { FLD_ZONE: 'AE', SFHA_TF: 'T', STATIC_BFE: '101.5' }),
  F(pg([sq(0, 25, 100, 100)]), { FLD_ZONE: 'X', SFHA_TF: 'F', STATIC_BFE: -9999 }),
]);
const roads = layer('roads', 'ln', ['highway', 'name', 'lanes', 'width'], [
  F({ t: 'ln', c: [[[0, 0], [10, 10]]] }, { highway: 'residential', name: 'Elm', lanes: '2', width: '6.5', surface: 'asphalt', oneway: 'yes' }),
  F({ t: 'ln', c: [[[0, 5], [10, 5]], [[0, 6], [10, 6]]] }, { highway: 'path', lanes: 1.6, oneway: true, width_from: 'x' }),
  F(pg([sq(0, 0, 1, 1)]), { highway: 'x' }),
]);
const areas = layer('areas', 'pg', ['natural', 'waterway', 'leisure', 'landuse', 'name'], [
  F(pg([sq(0, 0, 10, 10), sq(2, 2, 4, 4)]), { natural: 'water', name: 'Pond' }),
  F(pg([sq(10, 10, 20, 20)]), { leisure: 'park' }),
  F(pg([sq(20, 20, 30, 30)]), { landuse: 'industrial' }),
  F(pg([sq(30, 30, 40, 40)]), { landuse: 'grass', AREAKIND: 'water', TAG: 'forced' }),
  F({ t: 'pt', c: [1, 1] }, { natural: 'water' }),
]);
const mix = (kind, l, fields) => ({ ...(kind ? { kind } : {}), layer: l, ...(fields ? { fields } : {}) });
const L1 = [mix('parcels', parcels), mix('buildings', buildings), mix('zoning', zoning), mix('soils', soils), mix('flood', flood)];
const geo = (l) => ({ ...l, features: l.features.map((f) => ({ ...f, g: f.g.t === 'pg' ? { t: 'pg', c: f.g.c.map((poly) => poly.map((r) => r.map(([x, y]) => [-100 + x / 10000, 40 + y / 10000]))) } : f.g })) });
const sites = [
  ['all five', L1, { x: 35, y: 35, radius: 150 }],
  ['by guess', [mix(null, parcels), mix(null, zoning), mix(null, soils), mix(null, flood), mix(null, buildings)], { x: 35, y: 35, radius: 150 }],
  ['radius small', L1, { x: 35, y: 35, radius: 8 }],
  ['no parcel at point', L1, { x: 150, y: 150, radius: 100 }],
  ['no parcel layer', L1.slice(1), { x: 35, y: 35 }],
  ['empty', [], { x: 1, y: 1 }],
  ['unknown layer', [mix(null, layer('x', 'pg', ['foo'], [])), mix('parcels', parcels)], { x: 10, y: 10 }],
  ['override fields', [mix('zoning', layer('z', 'pg', ['MYZ', 'MYD'], [F(pg([sq(0, 0, 100, 100)]), { MYZ: 'Q9', MYD: 'Mixed' })]), { code: 'MYZ', desc: 'MYD' })], { x: 50, y: 50 }],
  ['grid 4', L1, { x: 35, y: 35, radius: 150, grid: 4 }],
  ['geographic', [mix('parcels', geo(parcels)), mix('buildings', geo(buildings)), mix('zoning', geo(zoning)), mix('flood', geo(flood))], { x: -100 + 35 / 10000, y: 40 + 35 / 10000, radius: 200, geographic: true }],
].map(([name, layers, opts]) => { const site = S.siteAt(layers, opts); return { name, layers, opts, site, rows: S.siteRows(site) }; });
const kindsCases = [
  ['flood', ['FLD_ZONE', 'ZONE_SUBTY', 'SFHA_TF']], ['soils', ['MUSYM', 'MUKEY', 'MUNAME']], ['parcels', ['APN', 'Owner']], ['zoning', ['ZONE', 'ZONEDESC']], ['buildings', ['HEIGHT', 'NumFloors']],
  ['none', ['foo']], ['objects', [{ name: 'APN' }, { name: 'OWNER' }, 'SITUS']], ['empty', []], ['pt layer', ['APN']],
].map(([name, fields]) => { const l = { geom: name === 'pt layer' ? 'pt' : 'pg', fields }; return { name, layer: l, out: S.guessKind(l) }; });
const maps = [
  ['parcels', { apn: '1', Owner_Name: 'x', 'SITE ADDRESS': 'y', USE: 'z' }, {}], ['buildings', { Height: 3, NUMFLOORS: 2, class: 'house', name: 'N' }, {}], ['zoning', { Zone: 'R', Description: 'd' }, {}],
  ['flood', { FLD_ZONE: 'A', STATIC_BFE: '5' }, { zone: 'FLD_ZONE' }], ['roads', { highway: 'a', WIDTH: 3 }, {}], ['areas', { natural: 'water' }, { cls: 'natural' }], ['nokind', { a: 1 }, {}], ['soils', null, {}],
  ['parcels', { OBJECTID: 5, PIN: 'p', PARCELID: 'q' }, {}],
].map(([kind, props, over]) => ({ kind, props, over, out: S.mapFeature(kind, props, over) }));
const boxes = [[40, -100, 100], [0, 0, 1000], [89.99, 10, 500], [-33.9, 151.2, 250]].map(([lat, lon, r]) => ({ lat, lon, r, out: S.lonLatBox(lat, lon, r) }));
const ctx = [['all', L1.concat([mix('roads', roads), mix('areas', areas)])], ['guess', [mix(null, roads), mix(null, areas), mix(null, parcels)]], ['unknown', [mix(null, layer('x', 'pg', ['foo'], []))]]].map(([name, layers]) => ({ name, layers, out: S.contextItems(layers) }));
console.log(JSON.stringify({ kinds: S.KINDS, names: S.NAMES, sources: S.SOURCES, sites, guess: kindsCases, maps, boxes, ctx }, (k, v) => (typeof v === 'number' && !Number.isFinite(v) ? '$' + (Number.isNaN(v) ? 'NaN' : v > 0 ? 'Inf' : '-Inf') : v)));
