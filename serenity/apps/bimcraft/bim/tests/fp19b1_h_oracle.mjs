// Node oracle for the reading half of cutters-model.js (BimCraft 0.17.0): readCutters, massesOf, sourcesOf, sourceOf, anyElement on cutting
// solids written into a building text; writes data/fp19b1_h_oracle.json and data/fp19b1_h_base.ifc (the text the Rust test reads).
//   node tests/fp19b1_h_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs';
import { session, clean, extendModel } from './fp19f4_lib.mjs';
const REL = process.argv[3], OUT = process.argv[2];
const base0 = fs.readFileSync(path.join(OUT, 'fp19f4_ops_base.ifc'), 'utf8');
const text = extendModel(base0, ({ E, pset, guid, q, project }) => {
  const mkGroup = (name, props) => { const g = E(`IFCGROUP('${guid()}',#5,${q(name)},$,$)`); pset(g, 'CadCraft_Cutter', props); return g; };
  const T = (v) => `'${v}'`;
  const wall = E(`IFCWALL('${guid()}',#5,'Host wall',$,$,#25,$,$,$)`);
  const wall2 = E(`IFCWALL('${guid()}',#5,'Second wall',$,$,#25,$,$,$)`);
  const op1 = E(`IFCOPENINGELEMENT('${guid()}',#5,'Opening',$,$,#25,$,$,.OPENING.)`);
  const op2 = E(`IFCOPENINGELEMENT('${guid()}',#5,'Opening',$,$,#25,$,$,.OPENING.)`);
  const op3 = E(`IFCOPENINGELEMENT('${guid()}',#5,'Added',$,$,#25,$,$,.OPENING.)`);
  const op4 = E(`IFCOPENINGELEMENT('${guid()}',#5,'Free',$,$,#25,$,$,.OPENING.)`);
  E(`IFCRELVOIDSELEMENT('${guid()}',#5,$,$,#${wall},#${op1})`); E(`IFCRELVOIDSELEMENT('${guid()}',#5,$,$,#${wall2},#${op2})`);
  E(`IFCRELPROJECTSELEMENT('${guid()}',#5,$,$,#${wall},#${op3},$)`);
  pset(op1, 'CadCraft_CutterOpening', [['Element', 'IFCTEXT', T('abc')], ['Volume', 'IFCREAL', '1.5'], ['Area', 'IFCREAL', '3.']]);
  pset(op2, 'CadCraft_CutterOpening', [['Element', 'IFCTEXT', T('def')]]);
  pset(op3, 'CadCraft_CutterOpening', [['Element', 'IFCTEXT', T('ghi')], ['Volume', 'IFCREAL', '7.']]);
  pset(op4, 'CadCraft_CutterOpening', [['Element', 'IFCTEXT', T('jkl')]]);
  const g1 = mkGroup('Box cutter', [['Shape', 'IFCLABEL', T('box')], ['Width', 'IFCREAL', '0.5'], ['Depth', 'IFCREAL', '0.25'], ['Height', 'IFCREAL', '2.'], ['Storey', 'IFCTEXT', T('2BZcAxAFjFDvARdcNdGZPs')], ['Origin', 'IFCTEXT', T('1,2,3')], ['Angles', 'IFCTEXT', T('0,0,90')], ['Failed', 'IFCTEXT', T('a,,b')]]);
  const g2 = mkGroup('Cylinder', [['Shape', 'IFCLABEL', T('cylinder')], ['Diameter', 'IFCREAL', '0.1'], ['Height', 'IFCREAL', '1.'], ['Targets', 'IFCTEXT', T('x,y,,z')], ['Layer', 'IFCINTEGER', '2'], ['Mode', 'IFCLABEL', T('keep')], ['Mass', 'IFCTEXT', T('g1:1.5;g2:x;bad;g3:-2')]]);
  const g3 = mkGroup('Outline', [['Shape', 'IFCLABEL', T('outline')], ['Points', 'IFCTEXT', T('0,0;1,0;1,1;bad;0,1')], ['Targets', 'IFCTEXT', T('all')], ['Mode', 'IFCLABEL', T('weird')], ['Layer', 'IFCTEXT', T('')], ['LastBox', 'IFCTEXT', T('0,0,0,1,1,1')], ['Source', 'IFCTEXT', T('src')], ['Derived', 'IFCTEXT', T('dd')]]);
  const g4 = mkGroup('Junk', [['Shape', 'IFCLABEL', T('hexagon')], ['Width', 'IFCTEXT', T('abc')], ['Origin', 'IFCTEXT', T('1,x,3')], ['Layer', 'IFCINTEGER', '0']]);
  E(`IFCRELASSIGNSTOGROUP('${guid()}',#5,$,$,(#${op1},#${op3}),$,#${g1})`); E(`IFCRELASSIGNSTOGROUP('${guid()}',#5,$,$,(#${op2}),$,#${g2})`); E(`IFCRELASSIGNSTOGROUP('${guid()}',#5,$,$,(#${op4}),$,#${g4})`);
  const proxy = E(`IFCBUILDINGELEMENTPROXY('${guid()}',#5,'Site mass',$,$,#25,$,$,$)`); pset(proxy, 'CadCraft_SiteMass', [['Kind', 'IFCLABEL', T('x')]]);
  E(`IFCBUILDINGELEMENTPROXY('${guid()}',#5,'Plain proxy',$,$,#25,#${E(`IFCPRODUCTDEFINITIONSHAPE($,$,())`)},$,$)`);
  const furn = E(`IFCFURNITURE('${guid()}',#5,'Chair',$,$,#25,#${E(`IFCPRODUCTDEFINITIONSHAPE($,$,())`)},$,$)`);
  const tp = E(`IFCWALLTYPE('${guid()}',#5,'T',$,$,$,$,$,$,.STANDARD.)`); E(`IFCRELDEFINESBYTYPE('${guid()}',#5,$,$,(#${wall},#${furn}),#${tp})`);
});
fs.writeFileSync(path.join(OUT, 'fp19b1_h_base.ifc'), text);
const s = await session(REL, text);
const CM = await s.imp('cutters-model.js');
const U = await s.imp('ifc-util.js');
let out = {};
s.writer().run((w) => {
  const rd = CM.readCutters(w);
  out.cutters = rd.map((c) => ({ guid: c.guid, name: c.name, shape: c.shape, width: c.width, depth: c.depth, height: c.height, diameter: c.diameter, points: c.points, storey: c.storey, origin: c.origin, angles: c.angles,
    targets: c.targets, openings: c.openings.map((x) => ({ element: x.element, volume: x.volume, area: x.area, added: x.added, hosted: x.host !== null && x.host !== undefined, id: String(x.id) })), hasRel: c.rel !== null, failed: c.failed, source: c.source, ofSolid: c.ofSolid,
    derived: c.derived, layer: c.layer, lastBox: c.lastBox, mode: c.mode, massChanges: c.massChanges }));
  out.masses = CM.massesOf(w).map((m) => m.guid);
  out.sources = CM.sourcesOf(w).map((m) => [m.guid, m.name]);
  out.sourceOf = out.sources.map(([g]) => CM.sourceOf(w, g)?.name ?? null).concat([CM.sourceOf(w, 'nope')?.name ?? null, CM.sourceOf(w, '')?.name ?? null]);
  // the private helpers are run from their own source lines (the same text, evaluated here)
  const fs2 = fs.readFileSync(path.join(REL, 'app', 'cutters-model.js'), 'utf8');
  const grab = (name) => { const i = fs2.indexOf('function ' + name + '('); let d = 0, j = fs2.indexOf('{', i); for (let k = j; k < fs2.length; k++) { if (fs2[k] === '{') d++; if (fs2[k] === '}' && --d === 0) return fs2.slice(i, k + 1); } return ''; };
  const { ids, val } = U;
  const safe = (w2, cls) => { try { return ids(w2.api, w2.mid, cls); } catch (e) { return []; } };
  const any = new Function('safe', 'val', grab('anyElement') + '\nreturn anyElement;')(safe, val);
  const free = new Function('val', grab('freeSolidOf') + '\nreturn freeSolidOf;')(val);
  const gids = []; for (const id of ids(w.api, w.mid, 'IFCWALL')) gids.push(val(w.api.GetLine(w.mid, id, false).GlobalId));
  for (const id of ids(w.api, w.mid, 'IFCFURNITURE')) gids.push(val(w.api.GetLine(w.mid, id, false).GlobalId));
  out.anyElement = gids.concat(['none']).map((g) => { const id = any(w, g); return id === null ? null : val(w.api.GetLine(w.mid, id, false).GlobalId); });
  out.freeSolid = gids.map((g) => free(w, g)?.name ?? null);
  return null;
});
// idMap: the openings' express ids differ nowhere (same text), so ids are compared as given
fs.writeFileSync(path.join(OUT, 'fp19b1_h_oracle.json'), JSON.stringify(clean(out)));
console.log('cutters', out.cutters.length, 'masses', out.masses.length, 'sources', out.sources.length);
