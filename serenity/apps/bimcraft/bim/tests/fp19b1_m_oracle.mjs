// Node oracle for isCallout, hidesClass and openingLabel of sheet-content-read.js (BimCraft 0.17.0), run from their own source lines (the
// same text, evaluated here, with the real openingType and t); writes data/fp19b1_m_oracle.json.
//   node tests/fp19b1_m_oracle.mjs <out-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
import { session } from './fp19f4_lib.mjs';
const OUT = process.argv[2], REL = process.argv[3];
const s = await session(REL, fs.readFileSync(path.join(OUT, 'fp19f4_ops_base.ifc'), 'utf8'));
const MO = await s.imp('model-openings.js'), I = await s.imp('i18n.js');
const src = fs.readFileSync(path.join(REL, 'app', 'sheet-content-read.js'), 'utf8');
const line = (re) => src.split('\n').find((l) => re.test(l)).replace(/\/\/ .*$/, '');
const F = new Function('openingType', 'openingTypeName', 't', `${line(/^const isCallout/)}\n${line(/^const hidesClass/)}\n${line(/^const openingLabel/)}\nreturn { isCallout, hidesClass, openingLabel };`)(MO.openingType, MO.openingTypeName, I.t);
const out = { callout: [], hides: [], label: [] };
for (const r of ['callout-1', 'callout-', 'callout-12a', 'xcallout-3', 'callout-007', '', 'plan', null, undefined, 5, 'callout-1\n']) out.callout.push({ ref: r === undefined ? '__undef' : r, out: F.isCallout(r) });
for (const [h, c] of [[[], 'IfcWall'], [['IfcWall'], 'ifcwall'], [['IFCDOOR', 'IfcSpace'], 'IfcSpace'], [['IfcDoor'], 'IfcWindow'], [['İ'], 'i']]) out.hides.push({ hidden: h, cls: c, out: F.hidesClass({ hiddenClasses: new Set(h) }, c) });
for (const o of [{ mark: 'D1' }, { name: 'Front door', mark: '' }, { typeKey: 'win-fixed' }, { typeKey: 'door-single' }, { typeKey: 'nope', kind: 'door' }, { typeKey: 'nope', kind: 'window' }, { mark: '', name: '', typeKey: undefined, kind: 'door' }]) {
  let r; try { r = F.openingLabel(o); } catch (e) { r = '__throws'; } out.label.push({ o: JSON.parse(JSON.stringify(o)), out: r });
}
fs.writeFileSync(path.join(OUT, 'fp19b1_m_oracle.json'), JSON.stringify(out));
console.log(JSON.stringify(out.label));
