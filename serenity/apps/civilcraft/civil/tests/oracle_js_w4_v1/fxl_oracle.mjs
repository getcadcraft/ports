// node --import ./loader.mjs fxl_oracle.mjs   (APP = the 0.17.0 app folder; default ./app)
// fxl-read.js keeps meaningOf private: a copy of the module with it exported is made in a temporary folder that links to the app's files.
import { readFileSync, writeFileSync, mkdtempSync, readdirSync, symlinkSync, realpathSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
const APP = realpathSync(resolve(process.env.APP || './app'));
const tmp = mkdtempSync(join(tmpdir(), 'fx-'));
for (const f of readdirSync(APP)) if (f !== 'fxl-read.js') symlinkSync(join(APP, f), join(tmp, f));
writeFileSync(join(tmp, 'fxl-read.js'), readFileSync(join(APP, 'fxl-read.js'), 'utf8').replace('const meaningOf =', 'export const meaningOf ='));
const I = await import(pathToFileURL(join(APP, 'i18n.js')).href);
I.init({ strings: JSON.parse(readFileSync(join(APP, 'lang/en.json'), 'utf8')) });
const F = await import(pathToFileURL(join(tmp, 'fxl-read.js')).href);
const out = { meaning: [], read: [], merge: [] };
for (const w of ['Start', 'BEGIN', 'StartLine', 'start arc', 'BeginCurve', 'curveStart', 'ArcEnd', 'EndCurve', 'stop-curve', 'End', 'Stop', 'EndFigure', 'Close', 'CloseShape', 'closeline', 'Beginning', 'startjoinsequence', 'nothing', '', '123', 'Arc', 'Start Curve Now', 'endsequence']) out.meaning.push([w, F.meaningOf(w)]);
const X = (b) => `<?xml version="1.0"?><FeatureCodeLibrary version="2">${b}</FeatureCodeLibrary>`;
const texts = {
  full: X(`<Layers><Layer id="L1" name="Roads"/><Layer id="L2">Water</Layer><LayerDefinition code="L3" Name="Trees"/></Layers>
    <PointFeatureDefinition Code="mh" Name="Manhole" Layer="L1"><Symbol Name="mh"/><AttributeDefinition Name="Depth"/><AttributeDefinition Name="Dia"/><LineStyle>dash</LineStyle></PointFeatureDefinition>
    <LineFeatureDefinition Code="ew" Description="Edge of water" LayerName="Water"><Colour>red</Colour></LineFeatureDefinition>
    <PolygonFeatureDefinition><Code>bld</Code><Name>Building</Name><Layer>L3</Layer><Fill>solid</Fill></PolygonFeatureDefinition>
    <PolylineFeature Code="fn"/><AreaFeatureDefinition Code="pk" Name="Park" Layer="L2"/>
    <ControlCodeDefinition Code="b" Action="Start"/><ControlCodeDefinition Code="e" Type="End"/><ControlCode Code="c" Function="CloseLine"/><ControlCodeDefinition Code="arcs" Action="Start Arc"/>
    <ControlCodeDefinition Code="arce" Meaning="End Curve"/><ControlCodeDefinition Code="zz" Action="Dance"/><ControlCodeDefinition Code="bad code" Action="Start"/>
    <Symbols><Symbol/><Symbol/></Symbols><Blocks><Block/></Blocks><AttributeDefinitions><A/><B/><C/></AttributeDefinitions><Mystery/><Mystery/><Other/>`),
  generic: X(`<FeatureDefinition Type="Point"><Code>TREE</Code><Name>Tree</Name></FeatureDefinition><FeatureDefinition GeometryType="Line" code="FN"/><FeatureDefinition Type="Surface" Code="XX"/>
    <FeatureDefinition Type="Point"/><FeatureDefinition Type="Point" Code="TREE"/><FeatureDefinition Type="Point" Code="a b"/><FeatureDefinition Type="Area"><Code>pond*</Code></FeatureDefinition>
    <FeatureDefinition Type="Line" Code="s&amp;t" Name="Ampers"/><FeatureDefinition kind="polygon"><Code><Name>CC</Name></Code></FeatureDefinition>`),
  short: X(`<ControlCodes><Start>B</Start><End>E,x</End><Close>C</Close><StartCurve>PC</StartCurve><EndCurve code="PT"/><Skip>Q</Skip><Begin value="beg"/></ControlCodes>`),
  shortmix: X(`<ControlCodes><ControlCode Code="B" Action="Begin"/><Start>S1</Start></ControlCodes><Extra/>`),
  controlsonly: X(`<ControlCodeDefinition Code="B" Action="Start"/>`),
  badcontrols: X(`<ControlCodeDefinition Code="B"/><ControlCodeDefinition Action="Start"/><ControlCodeDefinition Code="thirteenchars!" Action="End"/>`),
  bom: '\uFEFF' + X(`<PointFeatureDefinition Code="a"/>`),
  prefixed: `<fx:Lib xmlns:fx="urn:x"><fx:PointFeatureDefinition fx:Code="NS" Name="Namespaced"/></fx:Lib>`,
  upper: X(`<POINTFEATUREDEFINITION CODE="up" NAME="Up"/><pointfeaturedefinition code="UP"/>`),
  emptyfound: X(`<PointFeatureDefinition/>`), nofeatures: X(`<Other/>`), landxml: '<LandXML><PointFeatureDefinition Code="a"/></LandXML>', notxml: 'hello', blank: '', spaces: '   <a/>', unclosed: '<Lib><PointFeatureDefinition Code="a">', mismatch: '<a><b></a></b>',
  many: X(Array.from({ length: 30 }, (_, i) => `<Odd${i}/>`).join('') + `<PointFeatureDefinition Code="K"/>`),
  dupctl: X(`<ControlCodeDefinition Code="B" Action="Start"/><ControlCodeDefinition Code="b" Action="Start"/><ControlCodeDefinition Code="B" Action="End"/>`),
};
const libs = {};
for (const [k, text] of Object.entries(texts)) {
  let r;
  try { const v = F.readFxl(text); libs[k] = v; r = { ok: v }; } catch (e) { r = { err: e.code, msg: e.code === 'xml' ? e.message : null, isErr: e instanceof F.FxlError }; }
  out.read.push({ k, text, r });
}
// mergeLibrary
const oldKeys = [
  { code: 'MH', group: 'MH', use: 'points', label: 'Manhole', layer: 'Roads', es: 'Node', existing: true }, { code: 'TREE*', group: 'TREE', use: 'points', label: 'Trees' }, { code: 'FN', group: 'FN', use: 'breakline', label: 'Fence' },
  { code: 'EW', group: 'EW', use: 'breakline', label: 'Edge of water', layer: 'Water' }, { code: 'bad code', group: 'x' }, { code: 'POND?', group: 'P', use: 'off', label: '' },
];
const oldLC = { on: false, begin: ['B', 'S2'], end: ['E'], close: ['C', 'CLOSE'], pc: ['ARCS'] };
let n = 0;
for (const [k, lib] of Object.entries(libs)) for (const take of ['file', 'mine']) for (const [ok, olc] of [['mix', oldLC], ['none', undefined]]) for (const [okk, keys] of [['old', oldKeys], ['nokeys', undefined]]) {
  out.merge.push({ k, take, ok, okk, oldKeys: keys ?? null, oldLC: olc ?? null, lib, r: F.mergeLibrary(keys, olc, lib, { take }) }); n++;
}
out.merge.push({ k: 'default take', lib: libs.full, oldKeys, oldLC, r: F.mergeLibrary(oldKeys, oldLC, libs.full) });
out.merge.push({ k: 'empty lib', lib: { keys: [], lineCodes: {} }, oldKeys, oldLC, r: F.mergeLibrary(oldKeys, oldLC, { keys: [], lineCodes: {} }) });
out.merge.push({ k: 'no lineCodes', lib: { keys: [] }, oldKeys: null, oldLC: null, r: F.mergeLibrary(null, null, { keys: [] }) });
console.log(JSON.stringify(out));
