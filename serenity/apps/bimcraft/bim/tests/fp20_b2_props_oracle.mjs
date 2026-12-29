// Node oracle for props-sheet.js (BimCraft 0.17.0): propsTable, kindsOf, tableToCsv, readPropsTable (CSV), kindOfType.
// Writes <out-dir>/fp20_b2_props_oracle.json.
//   node tests/fp20_b2_props_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, quiet } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const PS = await B.imp('props-sheet.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const base = B.fixtures.adoptFixture();
const idOf = (name) => Number(new RegExp('#(\\d+)=IFCWALL\\(\'[^\']*\',#\\d+,\'' + name + '\'').exec(base)[1]);
const gidOf = (name) => new RegExp('#\\d+=IFCWALL\\(\'([^\']*)\',#\\d+,\'' + name + '\'').exec(base)[1];
const oh = Number(/#(\d+)=IFCOWNERHISTORY/.exec(base)[1]);
const wA = idOf('W-A'), wB = idOf('W-B'), wC = idOf('W-C');
let n = 800; const L = [];
const E = (s) => { L.push(`#${++n}=${s};`); return n; };
let g = 0; const guid = () => '0PropsSheet' + String(++g).padStart(11, '0');
const q = (s) => "'" + String(s).replace(/'/g, "''") + "'";
const pset = (ids, name, props) => { const ps = props.map(([k, v]) => E(`IFCPROPERTYSINGLEVALUE(${q(k)},$,${v},$)`)); const s = E(`IFCPROPERTYSET('${guid()}',#${oh},${q(name)},$,(${ps.map((i) => '#' + i).join(',')}))`); E(`IFCRELDEFINESBYPROPERTIES('${guid()}',#${oh},$,$,(${ids.map((i) => '#' + i).join(',')}),#${s})`); return s; };
pset([wA], 'My_Set', [['Label', 'IFCLABEL(\'hello, "world"\')'], ['Real', 'IFCREAL(2.5)'], ['Flag', 'IFCBOOLEAN(.T.)'], ['No', 'IFCBOOLEAN(.F.)'], ['Logic', 'IFCLOGICAL(.U.)'], ['Count', 'IFCINTEGER(5)'], ['Len', 'IFCLENGTHMEASURE(3000.)'], ['Dur', 'IFCDURATION(\'P1D\')'], ['Desc', 'IFCDESCRIPTIVEMEASURE(\'abc\')'], ['Text', 'IFCTEXT(\'=cmd\')'], ['Cnt', 'IFCCOUNTMEASURE(3.)'], ['Unset', '$'], ['Rat', 'IFCRATIOMEASURE(0.25)'], ['Pos', 'IFCPOSITIVERATIOMEASURE(0.5)'], ['Ident', "IFCIDENTIFIER('id')"], ['Neg', 'IFCREAL(-1.5E-7)'], ['Big', 'IFCREAL(123456789012345678.)'], ['Vol', 'IFCVOLUMEMEASURE(2.)']]);
pset([wA, wB], 'Pset_WallCommon', [['FireRating', "IFCLABEL('EI60')"], ['IsExternal', 'IFCBOOLEAN(.T.)']]);
pset([wB], 'Set10', [['b', "IFCLABEL('x')"]]); pset([wB], 'Set2', [['a', "IFCLABEL('y')"], ['B', "IFCLABEL('z')"], ['b', "IFCLABEL('w')"]]);
pset([wC], 'CadCraft_Internal', [['Secret', "IFCLABEL('s')"]]);
pset([wC], 'CadCraft_Tags', [['Tag', "IFCLABEL('t1')"]]);
// an element quantity, an enumerated and a list property, a type with property sets
const l1 = E('IFCQUANTITYLENGTH(\'Length\',$,$,4500.,$)'), a1 = E('IFCQUANTITYAREA(\'Area\',$,$,12.5,$)'), c1 = E('IFCQUANTITYCOUNT(\'Count\',$,$,3.,$)');
const qs = E(`IFCELEMENTQUANTITY('${guid()}',#${oh},'Qto_WallBaseQuantities',$,$,(#${l1},#${a1},#${c1}))`);
E(`IFCRELDEFINESBYPROPERTIES('${guid()}',#${oh},$,$,(#${wA}),#${qs})`);
const en = E("IFCPROPERTYENUMERATEDVALUE('Surface',$,(IFCLABEL('Rough'),IFCLABEL('Smooth')),$)"), li = E("IFCPROPERTYLISTVALUE('Sizes',$,(IFCLABEL('S'),IFCLABEL('M')),$,$)");
const es = E(`IFCPROPERTYSET('${guid()}',#${oh},'Enums',$,(#${en},#${li}))`);
E(`IFCRELDEFINESBYPROPERTIES('${guid()}',#${oh},$,$,(#${wC}),#${es})`);
const tp = E("IFCPROPERTYSINGLEVALUE('FireRating',$,IFCLABEL('TYPE-EI30'),$)"), tp2 = E("IFCPROPERTYSINGLEVALUE('TypeOnly',$,IFCLABEL('t'),$)");
const tps = E(`IFCPROPERTYSET('${guid()}',#${oh},'Pset_WallCommon',$,(#${tp},#${tp2}))`);
const wt = E(`IFCWALLTYPE('${guid()}',#${oh},'Type One',$,$,(#${tps}),$,$,$,.STANDARD.)`);
E(`IFCRELDEFINESBYTYPE('${guid()}',#${oh},$,$,(#${wA},#${wC}),#${wt})`);
const text = base.replace('ENDSEC;\nEND-ISO', () => L.join('\n') + '\nENDSEC;\nEND-ISO');
const empty = base;
const all = [gidOf('W-A'), gidOf('W-B'), gidOf('W-C')];
const reads = [];
const runs = [['all', text, all, undefined], ['dups', text, [all[1], all[1], 'nope', all[0]], undefined], ['none', text, [], undefined], ['narrow', text, all, 9], ['one-col', text, all, 1], ['plain', empty, all, undefined], ['partial', text, [all[2]], 12]];
for (const [name, t, guids, max] of runs) {
  const ed = await B.load(t);
  const tab = quiet(() => PS.propsTable(ed, guids, max === undefined ? {} : { maxColumns: max }));
  reads.push({ name, text: t === text ? 'full' : 'plain', guids, max: max ?? null, table: clean(tab), csv: quiet(() => PS.tableToCsv(tab)) });
}
const ed0 = await B.load(text);
const kinds = clean(quiet(() => PS.kindsOf(ed0)));
const types = ['IFCREAL', 'IFCBOOLEAN', 'IFCLOGICAL', 'IFCINTEGER', 'IFCLENGTHMEASURE', 'IFCDURATION', 'IFCDESCRIPTIVEMEASURE', 'IFCTEXT', 'IFCLABEL', 'IFCCOUNTMEASURE', 'IFCTIMESTAMP', 'IFCPOSITIVERATIOMEASURE', 'IFCIDENTIFIER', '', 'IFCNUMERICTHING'];
const csvs = [
  'GlobalId,Name,Pset.A\r\nabc,Wall,1\r\n', 'name;globalid;x\n;g1;1,5\n', '\ufeffjunk\nGlobalId\tKind\n\'=1\tread only\n\'+x\ty\n\'plain\tz\n', 'a,b\n1,2\n', '', ' GlobalID ,Name\n g ,  n  \n\n,\n',
  'GlobalId,Name,Mark\nread only,read only,text\nx1,A,m\nx2,B,\n,,\n', 'x,y\nGlobalId\n1\n',
  'A,B\nA,B\nA,B\nA,B\nA,B\nA,B\nA,B\nA,B\nA,B\nA,B\nGlobalId,Name\n1,2\n', 'GlobalId,Name\n"multi\nline",q"x\n"a""b",c\n',
];
const csvReads = [];
for (const c of csvs) { let r, t = null; try { r = clean(await PS.readPropsTable(c, 'f.csv')); } catch (e) { r = null; t = e.code ?? String(e.message); } csvReads.push({ input: c, result: r, threw: t }); }
const zipThrew = await (async () => { try { await PS.readPropsTable(new Uint8Array([0x50, 0x4b, 3, 4, 0]), 'x.xlsx'); return null; } catch (e) { return 'threw'; } })();
fs.writeFileSync(path.join(out, 'fp20_b2_props_oracle.json'), JSON.stringify({ texts: { full: text, plain: empty }, reads, kinds, csvReads, zipThrew }));
console.log('ok', reads.length, JSON.stringify(reads[0].table.head));
