// Node oracle for render-bim.js (BimCraft 0.17.0): bimSite, fixturesOf, bimLamps (with stripLampsOf), bimIes.
// render-bim.js imports three and the viewer, so the oracle cuts those functions out of the unchanged source into a scratch file (with the
// imports they need from ifc-util.js, ifc-geo.js and coves-shape.js) and gives bimLamps a mock viewer: layers, hidden keys, key bounds.
//   node tests/fp20_b2_lamps_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
import { boot, clean, quiet, R } from './wall_e_common.mjs';
const out = process.argv[2], scratch = path.resolve(process.argv[3]), REL = process.argv[4];
const B = await boot(REL);
const APP = path.join(path.resolve(REL), 'app'), url = (f) => pathToFileURL(path.join(APP, f)).href;
const lines = fs.readFileSync(path.join(APP, 'render-bim.js'), 'utf8').split('\n');
const findLine = (re) => lines.findIndex((l) => re.test(l)) + 1;
const endOf = (start) => { for (let i = start; i < lines.length; i++) if (lines[i] === '}') return i + 1; return start; };
const grab = (a, b) => lines.slice(a - 1, b).join('\n');
const site = findLine(/^export function bimSite/), lampsA = findLine(/^export const LAMP_PSET/), lampsB = findLine(/^export function lampOp/) - 1;
const body = [`import { ids, val, lengthUnitMm } from '${url('ifc-util.js')}';`, `import { compound } from '${url('ifc-geo.js')}';`, `import { kelvinRgb } from '${url('coves-shape.js')}';`, 'const SOLID = 1;',
  grab(site, endOf(site)), grab(lampsA, lampsB)].join('\n');
const copy = path.join(scratch, 'render-bim-lamps-x.mjs'); fs.writeFileSync(copy, body);
const RB = await import(pathToFileURL(copy).href);
const base = B.fixtures.adoptFixture();
const oh = Number(/#(\d+)=IFCOWNERHISTORY/.exec(base)[1]);
const q = (s) => "'" + String(s).replace(/\\/g, '\\\\').replace(/'/g, "''") + "'";
let n = 3000, L = [];
const E = (s) => { L.push(`#${++n}=${s};`); return n; };
let gi = 0; const guid = () => '0LampOracle' + String(++gi).padStart(11, '0');
const prop = (k, v) => E(`IFCPROPERTYSINGLEVALUE(${q(k)},$,${v},$)`);
const pset = (name, props) => E(`IFCPROPERTYSET('${guid()}',#${oh},${q(name)},$,(${props.map(([k, v]) => '#' + prop(k, v)).join(',')}))`);
const def = (objs, ps) => E(`IFCRELDEFINESBYPROPERTIES('${guid()}',#${oh},$,$,(${objs.map((o) => '#' + o).join(',')}),#${ps})`);
const fixture = (name, objType) => E(`IFCLIGHTFIXTURE('${guid()}',#${oh},${name === null ? '$' : q(name)},$,${objType === undefined ? '$' : q(objType)},$,$,$,.NOTDEFINED.)`);
const covering = (name) => E(`IFCCOVERING('${guid()}',#${oh},${q(name)},$,$,$,$,$,.CEILING.)`);
const T = (t, v) => `${t}(${v})`;
const edits = (extra) => { L = []; n = 3000; const more = extra(); return { text: base.replace('ENDSEC;\nEND-ISO', () => L.join('\n') + '\nENDSEC;\nEND-ISO'), more }; };
const variants = {};
const add = async (name, fn, edit = []) => { const r = edits(fn); let text = r.text; for (const e of edit) text = text.replace(e[0], e[1]); variants[name] = { text, ...r.more }; };
await add('plain', () => ({}));
await add('lamps', () => {
  const f1 = fixture('Downlight'), f2 = fixture(null, 'ObjT'), f3 = fixture(null), f4 = fixture('Panel'), f5 = fixture('Odd'), f7 = fixture('Nullish'), f8 = fixture('Offsets');
  def([f1], pset('CadCraft_Light', [['Kind', T('IFCLABEL', q('Spot'))], ['Lumens', T('IFCREAL', '1200.5')], ['Color', T('IFCLABEL', q('#FFAA00'))], ['Angle', T('IFCREAL', '45')], ['On', T('IFCBOOLEAN', '.T.')]]));
  const ty = E(`IFCLIGHTFIXTURETYPE('${guid()}',#${oh},'T1',$,$,(#${pset('Pset_LightFixtureTypeCommon', [['TotalWattage', T('IFCREAL', '20')]])}),$,$,$,.NOTDEFINED.)`);
  E(`IFCRELDEFINESBYTYPE('${guid()}',#${oh},$,$,(#${f2},#${f3}),#${ty})`);
  def([f4], pset('CadCraft_Light', [['Kind', T('IFCLABEL', q('AREA'))], ['Offset', T('IFCLABEL', q('100 200 300'))], ['Ies', T('IFCLABEL', q('web-1'))], ['On', T('IFCBOOLEAN', '.F.')]]));
  def([f5], pset('CadCraft_Light', [['Kind', T('IFCLABEL', q('laser'))], ['On', T('IFCLABEL', q('False'))], ['Lumens', T('IFCLABEL', q('abc'))], ['Color', T('IFCLABEL', q('red'))], ['Angle', T('IFCREAL', '400')], ['Offset', T('IFCLABEL', q('a b c'))]]));
  def([f7], pset('CadCraft_Light', [['Lumens', '$'], ['Angle', '$'], ['Color', T('IFCLABEL', q('#ABCDEF'))]]));
  def([f8], pset('CadCraft_Light', [['Offset', T('IFCLABEL', q('1  3'))], ['Kind', T('IFCLABEL', q('Point'))]]));
  def([f8], pset('Pset_LightFixtureTypeCommon', [['TotalWattage', T('IFCREAL', '12.5')]]));
  const proxy = E(`IFCBUILDINGELEMENTPROXY('${guid()}',#${oh},'Typed proxy',$,$,$,$,$,.NOTDEFINED.)`);
  const ty2 = E(`IFCLIGHTFIXTURETYPE('${guid()}',#${oh},'T2',$,$,$,$,$,$,.NOTDEFINED.)`);
  E(`IFCRELDEFINESBYTYPE('${guid()}',#${oh},$,$,(#${proxy}),#${ty2})`);
  def([proxy], pset('Pset_LightFixtureTypeCommon', [['TotalWattage', T('IFCREAL', '-5')]]));
  const wall = E(`IFCWALL('${guid()}',#${oh},'W',$,$,$,$,$,.STANDARD.)`);
  E(`IFCRELDEFINESBYTYPE('${guid()}',#${oh},$,$,(#${wall}),#${ty})`);
  return { watch: [f1, f2, f3, f4, f5, f7, f8, proxy, wall] };
});
await add('strips', () => {
  const k = [];
  const c1 = covering('Cove 1'); k.push(c1);
  def([c1], pset('CadCraft_Strip', [['Lamps', T('IFCTEXT', q('0,0,0,500;100,100,50,800;bad;1,2,3;;300,0,10,9.5'))], ['Box', T('IFCTEXT', q('0,0,0,1000,200,50'))], ['Kelvin', T('IFCREAL', '3500')], ['On', T('IFCBOOLEAN', '.T.')]]));
  const c2 = covering('Cove 2'); k.push(c2);
  def([c2], pset('CadCraft_Strip', [['Lamps', T('IFCTEXT', q('10,10,10,100'))], ['Box', T('IFCTEXT', q('1,2,3'))]]));
  const c3 = covering('Cove 3'); k.push(c3);
  def([c3], pset('CadCraft_Strip', [['Lamps', T('IFCTEXT', q(''))], ['Box', T('IFCTEXT', q('0,0,0,1,1,1'))]]));
  const c4 = covering(''); k.push(c4);
  def([c4], pset('CadCraft_Strip', [['Lamps', T('IFCTEXT', q('5,5,5,50'))], ['Box', T('IFCTEXT', q('0,0,0,10,10,10'))], ['Kelvin', T('IFCTEXT', q('x'))], ['On', T('IFCLABEL', q('f'))]]));
  const c5 = covering('Cove 5'); k.push(c5);
  def([c5], pset('CadCraft_Strip', [['Lamps', T('IFCTEXT', q('5,5,5,50;6,6,6,60'))], ['Box', T('IFCTEXT', q('0,0,0,10,10,10'))], ['Kelvin', T('IFCREAL', '99999')]]));
  def([c5], pset('CadCraft_Light', [['On', T('IFCLABEL', q('.F.'))]]));
  const c6 = covering('Cove 6'); k.push(c6);
  def([c6], pset('CadCraft_Strip', [['Lamps', T('IFCTEXT', q('5,5,5,50'))], ['Box', T('IFCTEXT', q('0,0,0,10,10,10'))], ['Kelvin', T('IFCREAL', '1000')], ['On', T('IFCBOOLEAN', '.F.')]]));
  covering('NoSet'); k.push(n);
  return { watch: k };
});
await add('many', () => { const k = []; for (let i = 0; i < 203; i++) k.push(fixture('F' + i)); return { watch: k }; });
await add('many-strips', () => { const k = []; for (let i = 0; i < 40; i++) fixture('F' + i); const c = covering('Big'); k.push(c); def([c], pset('CadCraft_Strip', [['Lamps', T('IFCTEXT', q(Array.from({ length: 250 }, (_, i) => `${i},0,0,${100 + i}`).join(';')))], ['Box', T('IFCTEXT', q('0,0,0,1,1,1'))]])); return { watch: k }; });
const webs = { sorted: { w1: { file: 'a.ies', text: 'IESNA:LM-63-2002\nxx' }, w2: { file: 5, text: 'IESNA' }, w3: { text: 'not ies' }, w4: { file: '', text: 'IESNAx'.repeat(3) }, w5: 'str', w6: null, w7: { file: 'b.ies', text: 7 }, w8: { file: true, text: 'IESNA-2' }, w9: { file: 0, text: 'IESNA-3' }, x10: { file: 'long'.repeat(60), text: 'IESNA-4' }, [`n${'x'.repeat(90)}`]: { file: 'z', text: 'IESNA-5' } } };
const websBig = {}; for (let i = 10; i < 50; i++) websBig['w' + i] = { file: 'f' + i, text: 'IESNA' + i };
const iesText = (w) => { const s = JSON.stringify(w); return s; };
await add('ies', () => { const pid = Number(/#(\d+)=IFCPROJECT\(/.exec(base)[1]); def([pid], pset('CadCraft_LightIes', [['Webs', T('IFCTEXT', q(iesText(webs.sorted)))]])); return {}; });
await add('ies-big', () => { const pid = Number(/#(\d+)=IFCPROJECT\(/.exec(base)[1]); def([pid], pset('CadCraft_LightIes', [['Webs', T('IFCTEXT', q(iesText(websBig)))]])); return {}; });
await add('ies-bad', () => { const pid = Number(/#(\d+)=IFCPROJECT\(/.exec(base)[1]); def([pid], pset('CadCraft_LightIes', [['Webs', T('IFCTEXT', q('{not json'))]])); return {}; });
await add('ies-array', () => { const pid = Number(/#(\d+)=IFCPROJECT\(/.exec(base)[1]); def([pid], pset('CadCraft_LightIes', [['Webs', T('IFCTEXT', q('[{"text":"IESNA-a","file":"a"},{"text":"x"},{"text":"IESNA-b"}]'))]])); return {}; });
await add('ies-num', () => { const pid = Number(/#(\d+)=IFCPROJECT\(/.exec(base)[1]); def([pid], pset('CadCraft_LightIes', [['Webs', T('IFCTEXT', q('42'))]])); return {}; });
// sites
const siteText = (lat, lon) => (t) => t.replace(/(IFCSITE\([^;]*?\.ELEMENT\.,)\$,\$,/, `$1${lat},${lon},`);
const trueNorth = (dr) => (t) => { const m = /(IFCGEOMETRICREPRESENTATIONCONTEXT\(\$,'Model',3,1\.E-05,#\d+,)\$\)/.exec(t); const id = 9000 + (dr.length); return t.replace(m[0], `${m[1]}#${id})`).replace('ENDSEC;\nEND-ISO', `#${id}=IFCDIRECTION((${dr.join(',')}));\nENDSEC;\nEND-ISO`); };
const sites = { none: variants.plain.text, a: siteText('(40,30,0,0)', '(-105,15,30,500000)')(variants.plain.text), south: siteText('(-33,-52,-30,0)', '(151,12,0,0)')(variants.plain.text), polar: siteText('(91,0,0,0)', '(10,0,0,0)')(variants.plain.text), lon: siteText('(10,0,0,0)', '(181,0,0,0)')(variants.plain.text), short: siteText('(45)', '(7,30)')(variants.plain.text), empty: siteText('()', '(7,30)')(variants.plain.text),
  north1: trueNorth([0.6, 0.8])(siteText('(40,0,0,0)', '(-105,0,0,0)')(variants.plain.text)), north2: trueNorth([3, 4])(siteText('(40,0,0,0)', '(-105,0,0,0)')(variants.plain.text)), north3: trueNorth([0, 0])(siteText('(40,0,0,0)', '(-105,0,0,0)')(variants.plain.text)), north4: trueNorth([1])(siteText('(40,0,0,0)', '(-105,0,0,0)')(variants.plain.text)), north5: trueNorth([-1, 1e-12])(siteText('(40,0,0,0)', '(-105,0,0,0)')(variants.plain.text)), };
const rec = { sites: [], fixtures: [], lamps: [], ies: [], variants: {} };
for (const [name, text] of Object.entries(sites)) { const ed = await B.load(text); let r, th = null; try { r = clean(quiet(() => RB.bimSite(ed.api, ed.mid))); } catch (e) { th = String(e.message); } rec.sites.push({ name, text, result: r, threw: th }); }
const view = (watch, mode) => {
  const keyOf = (k) => k;
  const hidden = new Set(), missing = new Set();
  watch.forEach((k, i) => { if (mode === 'some' && i % 4 === 1) hidden.add(k); if (mode === 'some' && i % 5 === 2) missing.add(k); });
  const bounds = {}; for (const k of watch) { const i = k % 97; bounds[k] = { min: [i * 0.3 - 2, 1 + (i % 7) * 0.4, -i * 0.2], max: [i * 0.3 - 2 + 0.1 + (i % 5) * 0.8, 1.2 + (i % 7) * 0.4 + 0.3, -i * 0.2 + 0.05 + (i % 3) * 0.7] }; }
  return { hidden: [...hidden], missing: [...missing], bounds };  // bounds are a formula of the key (key % 97) in the Rust test too: not stored
};
for (const [name, v] of Object.entries(variants)) {
  const ed = await B.load(v.text);
  let fx, th = null; try { fx = clean([...quiet(() => RB.fixturesOf(ed.api, ed.mid))]); } catch (e) { th = String(e.message); }
  rec.fixtures.push({ name, result: fx, threw: th });
  const watch = [...(v.watch || [])];
  const allKeys = fx ? fx.map((x) => x[0]) : [];
  const keys = [...new Set([...watch, ...allKeys])];
  for (const mode of name.startsWith('many') ? ['all'] : ['all', 'some', 'layer1-hidden']) {
    const vw = view([...keys, ...keys.map((k) => k + 100000)], mode === 'layer1-hidden' ? 'all' : mode);
    const layers = new Map([[0, { group: { visible: true } }], [1, { group: { visible: mode !== 'layer1-hidden' } }]]);
    const viewer = { layers, vis: { state: (k) => (vw.hidden.includes(k) ? 0 : 1) }, keyBounds: ([k]) => (vw.missing.includes(k) ? null : vw.bounds[k] ?? null) };
    const ed2 = await B.load(v.text);
    let lamps, th2 = null; try { lamps = clean(quiet(() => RB.bimLamps(viewer, [{ mi: 0, api: ed.api, mid: ed.mid, keyBase: 0 }, { mi: 1, api: ed2.api, mid: ed2.mid, keyBase: 100000 }, { mi: 2, api: ed.api, mid: ed.mid, keyBase: 0 }]))); } catch (e) { th2 = String(e.message); }
    rec.lamps.push({ variant: name, mode, view: { hidden: vw.hidden, missing: vw.missing }, result: lamps, threw: th2 });
  }
  const mdl = { api: ed.api, mid: ed.mid };
  for (const opts of [{}, { cap: 3 }, { maxText: 12 }, { cap: 1000, maxText: 100 }]) { let r, th3 = null; try { r = clean(quiet(() => RB.bimIes([mdl, mdl], opts))); } catch (e) { th3 = String(e.message); } rec.ies.push({ variant: name, opts, result: r, threw: th3 }); }
  rec.variants[name] = v.text;
}
fs.writeFileSync(path.join(out, 'fp20_b2_lamps_oracle.json'), JSON.stringify(rec));
console.log('bytes', fs.statSync(path.join(out, 'fp20_b2_lamps_oracle.json')).size, 'lamps', rec.lamps.map((l) => `${l.variant}/${l.mode}:${l.result?.length ?? l.threw}`).join(' '), 'sites', JSON.stringify(rec.sites.map((s) => [s.name, s.result, s.threw])), 'ies', rec.ies.map((i) => `${i.variant}:${i.result ? Object.keys(i.result).length : i.threw}`).join(' '));
