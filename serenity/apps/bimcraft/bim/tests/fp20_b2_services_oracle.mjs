// Node oracle for services-view.js (BimCraft 0.17.0): isServiceClass, standardColor, readServices, levelsOf.
// Writes <out-dir>/fp20_b2_services_oracle.json.
//   node tests/fp20_b2_services_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, quiet } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const SV = await B.imp('services-view.js');
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const base = B.fixtures.adoptFixture();
const oh = Number(/#(\d+)=IFCOWNERHISTORY/.exec(base)[1]);
const wallId = Number(/#(\d+)=IFCWALL\('[^']*',#\d+,'W-A'/.exec(base)[1]);
function build(variant) {
  let n = 800; const L = [], ids = {};
  const E = (s, k) => { L.push(`#${++n}=${s};`); if (k) ids[k] = n; return n; };
  let g = 0; const guid = () => '0ServicesTst' + String(++g).padStart(10, '0');
  const el = (cls, name, k) => E(`${cls}('${guid()}',#${oh},'${name}',$,$,$,$,$,$)`, k);
  const sys = (cls, name, pre, k, long = '$', obj = '$') => E(`${cls}('${guid()}',#${oh},${name === null ? '$' : "'" + name + "'"},$,${obj},${long},${pre})`, k);
  const assign = (grp, members) => E(`IFCRELASSIGNSTOGROUP('${guid()}',#${oh},$,$,(${members.map((m) => '#' + m).join(',')}),$,#${grp})`);
  const port = (name, k) => E(`IFCDISTRIBUTIONPORT('${guid()}',#${oh},'${name}',$,$,$,$,.SINK.,.PIPE.,.DOMESTICCOLDWATER.)`, k);
  const p1 = el('IFCPIPESEGMENT', 'P1', 'p1'), p2 = el('IFCPIPESEGMENT', 'P2', 'p2'), p3 = el('IFCPIPESEGMENT', 'P3', 'p3'), p4 = el('IFCPIPESEGMENT', 'P4', 'p4');
  const v1 = el('IFCVALVE', 'V1', 'v1'), d1 = el('IFCDUCTSEGMENT', 'D1', 'd1'), d2 = el('IFCDUCTFITTING', 'D2', 'd2'), ft = el('IFCFLOWTERMINAL', 'T1', 'ft');
  const lamp = el('IFCLAMP', 'L1', 'lamp'), sp = E(`IFCSPACE('${guid()}',#${oh},'Room',$,$,$,$,$,.ELEMENT.,.INTERNAL.,$)`), plain = el('IFCBUILDINGELEMENTPROXY', 'Prox', 'prox');
  const sA = sys('IFCDISTRIBUTIONSYSTEM', 'Cold water', '.DOMESTICCOLDWATER.', 'sA');
  const sB = sys('IFCDISTRIBUTIONSYSTEM', 'Return air', '.VENTILATION.', 'sB');
  const sC = sys('IFCSYSTEM', 'Misc stuff', '$', 'sC').toString();
  E(`IFCSYSTEM('${guid()}',#${oh},'Misc stuff',$,$)`);
  const sD = E(`IFCSYSTEM('${guid()}',#${oh},'Sprinkler loop',$,$)`, 'sD');
  const sE = sys('IFCDISTRIBUTIONCIRCUIT', 'Lighting 1', '.NOTDEFINED.', 'sE');
  const sF = sys('IFCDISTRIBUTIONSYSTEM', 'Gas', '.GAS.', 'sF');
  const sG = sys('IFCDISTRIBUTIONSYSTEM', 'Elsewhere', '.USERDEFINED.', 'sG', '$', "'Exhaust fan system'");
  assign(sA, [p1, p2]); assign(sB, [d1, d2]); assign(sD, [p3]); assign(sE, [lamp]); assign(sF, [p4, p1]); assign(sG, [ft]);
  const mk = (grp, key, label, color) => { const ps = [['Key', key], ['Label', label], ['Color', color]].filter((x) => x[1] !== null).map(([k, v]) => E(`IFCPROPERTYSINGLEVALUE('${k}',$,IFCLABEL('${v}'),$)`)); const s = E(`IFCPROPERTYSET('${guid()}',#${oh},'CadCraft_MepSystem',$,(${ps.map((i) => '#' + i).join(',')}))`); E(`IFCRELDEFINESBYPROPERTIES('${guid()}',#${oh},$,$,(#${grp}),#${s})`); };
  mk(sF, 'pipe:hw', 'Custom hot', '#AABBCC');
  const bad = variant === 'proto';
  if (bad) mk(sB, 'pipe:constructor', null, null);
  // a custom group of only a pset, plain IFCSYSTEM named by the set
  const sH = E(`IFCSYSTEM('${guid()}',#${oh},'Zone',$,$)`, 'sH'); mk(sH, 'duct:exhaust', 'Zone exhaust', 'nothex'); assign(sH, [d1]);
  // ports: valve V1 with port a (assigned to system sA), pipe P3 with a nested port b; the two ports connected
  const pa = port('Pa', 'pa'), pb = port('Pb', 'pb'), pc = port('Pc', 'pc');
  E(`IFCRELCONNECTSPORTTOELEMENT('${guid()}',#${oh},$,$,#${pa},#${v1})`);
  E(`IFCRELNESTS('${guid()}',#${oh},$,$,#${p3},(#${pb}))`);
  E(`IFCRELNESTS('${guid()}',#${oh},$,$,#${plain},(#${pc},#${wallId}))`);
  E(`IFCRELCONNECTSPORTS('${guid()}',#${oh},$,$,#${pa},#${pb},$)`);
  assign(sA, [pa]);
  const text = base.replace('ENDSEC;\nEND-ISO', () => L.join('\n') + '\nENDSEC;\nEND-ISO');
  return { text, ids };
}
const cases = [];
for (const [name, variant, keyBase, withTrades] of [['plain', 'plain', 0, false], ['based', 'plain', 100000, true], ['proto', 'proto', 0, false]]) {
  const { text, ids } = build(variant);
  const ed = await B.load(text);
  const classOf = new Map(); const log = console.log; 
  for (const id of ed.api.GetLineIDsWithType ? [] : []) void id;
  const list = quiet(() => { const l = []; const v = ed.api.GetLineIDsWithType(ed.mid, B.WebIFC.IFCPRODUCT, true); for (let i = 0; i < v.size(); i++) l.push(v.get(i)); return l; });
  for (const id of list) classOf.set(id, quiet(() => ed.api.GetLine(ed.mid, id, false).constructor.name));
  const trades = withTrades ? new Map([[keyBase + wallId, 'plumb'], [keyBase + ids.prox, 'hvac'], [keyBase + ids.sp, 'elec']]) : null;
  let result = null, threw = null;
  try { result = quiet(() => SV.readServices(ed.api, B.WebIFC, ed.mid, classOf, keyBase, trades)); } catch (e) { threw = String(e.message); }
  cases.push({ name, text, keyBase, classOf: [...classOf], trades: trades ? [...trades] : null, threw, items: result ? [...result.items] : null, systems: result ? result.systems : null });
}
const keys = ['pipe:cw', 'pipe:hwr', 'duct:conduit', 'duct:tray', 'pipe:nope', 'duct:', 'pipe', 'x:y', '', null, undefined, 'pipe:cw:extra', 'pipe:constructor', 'duct:__proto__'];
const preds = [null, 'DOMESTICCOLDWATER', 'ventilation', 'VENTILATION', 'GAS', 'FIREPROTECTION', 'NOTDEFINED', 'DRAINAGE', 'LIGHTING', 'ELECTRICAL', 'weird'];
const names = [null, '', 'Exhaust air', 'Hot Water return', 'cold_water', 'fire protection', 'Sprinkler', 'natural gas', 'gasket', 'a.gas.b', 'Return Air', 'outsideair', 'Fresh air', 'supply air', 'ventilation', 'Cable tray', 'electric', 'train', 'soil stack', 'refrigerant', 'chilled', 'heating', 'Fire  protect', 'Outdoor  air'];
const colors = [];
for (const k of keys) for (const p of preds) for (const nm of names) { let r; try { r = quiet(() => SV.standardColor(k, p, nm)); } catch (e) { r = 'THROW'; } colors.push([k ?? null, p, nm, r ?? null]); }
const sample = colors.filter((c, i) => i % 7 === 0 || c[3] === 'THROW' && i % 5 === 0);
const classes = ['IfcPipeSegment', 'IfcDuctFitting', 'IfcCableCarrierSegment', 'IfcCable', 'IfcFlowTerminal', 'IfcValve', 'IfcPump', 'IfcFan', 'IfcBoiler', 'IfcChiller', 'IfcTank', 'IfcSensor', 'IfcController', 'IfcElectricDistributionBoard', 'IfcDamper', 'IfcFilter', 'IfcUnitaryEquipment', 'IfcAirTerminal', 'IfcAirTerminalBox', 'IfcSpaceHeater', 'IfcSanitaryTerminal', 'IfcWasteTerminal', 'IfcLightFixture', 'IfcLamp', 'IfcOutlet', 'IfcSwitchingDevice', 'IfcWall', 'IfcSpace', 'ifcpipe', '', null, 'IfcPipe', 'IfcFilterX'];
const isSvc = classes.map((c) => [c, SV.isServiceClass(c)]);
const models = [{ mi: 0, unit: 1, z: 0, storeys: [{ id: 1, name: 'L1', elevation: 0, guid: 'a' }, { id: 2, name: 'L2', elevation: 3, guid: 'b' }] }, { mi: 1, unit: 0.001, z: 0.1, storeys: [{ id: 5, name: 'Ground', elevation: 100, guid: 'c' }, { id: 6, name: 'L2', elevation: 3050 }, { id: 7, name: 'L2', elevation: 3000 }] }, { mi: 2, storeys: [{ id: 9, name: 'X', elevation: 0.2 }, { id: 10, name: 'Y' }] }, { mi: 3, storeys: [] }];
const levels = clean(SV.levelsOf(models));
const hex = [[0, 0, 0], [1, 1, 1], [0.5, 0.25, 0.75], [-1, 2, 0.001], [0.1, 0.44, 0.76]].map((v) => [v, SV.hexOf(v)]);
fs.writeFileSync(path.join(out, 'fp20_b2_services_oracle.json'), JSON.stringify({ cases, colors: sample, isSvc, models, levels, hex }));
console.log('ok', cases.map((c) => [c.name, c.threw, c.items?.length, c.systems?.length]), sample.length);
