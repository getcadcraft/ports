// Node oracle for project-info.js (BimCraft 0.17.0), the parts that stand apart from the open model. Writes data/fp22_b4_info_oracle.json:
//   node tests/oracle_js/fp22_b4_info.mjs tests/data <bimcraft-0.17.0 release folder>
import { imp, run, save } from '../fp22_b2_lib.mjs';
const P = await imp('project-info.js');
const tmodes = { en: undefined, up: (k, en) => en.toUpperCase(), key: (k) => '[' + k + ']' };
const T = (m) => tmodes[m];
// checkInfoValue
const vals = [null, undefined, '', '  ', 'yes', ' Y ', 'Sí', 'no', 'N', 'maybe', true, false, 1, 0, 2, '1', '0', 5, '5', ' 5,5 ', '1,2,3', 'abc', 'Infinity', '0x10', -3.25, '2024-02-29', '2023-02-29', '2024-13-01', '2024-00-10', '2024-04-31', '0000-01-01', '2024-1-1', ' 2024-05-06 ', 'javascript:alert(1)', ' JavaScript:x', 'data:text/html,x', 'vbscript:x', 'https://a.b/c', 'a\u0000b\tc\nd', 'x'.repeat(400), 'y'.repeat(5000), 'l1\r\nl2\rl3\u0001\u007f', ['a', 'b'], [5], {}, { a: 1 }, '\u00a0text\u00a0', 'é\u0301'];
for (const kind of P.KINDS.concat(['bogus'])) for (const v of vals) run('checkInfoValue', [kind, v === undefined ? null : v], (k, x) => { const r = P.checkInfoValue(k, x); return r.ok ? { ok: true, value: r.value ?? null } : { ok: false, error: r.error }; });
// cleanCodes
const codeSets = [null, 5, 'x', [], [null, 5, 'x', [], {}, { name: ' ' }], [{ name: 'IBC', edition: '2021', adopted: '2022-01-01', note: 'n' }, { name: 'NFPA\n13', edition: 2019, adopted: '2020-02-30', note: ' x ' }, { adopted: 'soon' }, { note: 'only' }],
  Array.from({ length: 120 }, (_, i) => ({ name: 'C' + i })), [{ name: 'n'.repeat(200), edition: 'e'.repeat(100), note: 'z'.repeat(400), adopted: '2022-1-1' }]];
for (const c of codeSets) run('cleanCodes', [c], (r) => { const errors = []; const out = P.cleanCodes(r, errors); return { out, errors }; });
run('codesText', [null], P.codesText);
for (const c of codeSets) run('codesText', [Array.isArray(c) ? c.filter((x) => x && typeof x === 'object') : c], P.codesText);
// ready groups
for (const m of Object.keys(tmodes)) run('readyGroups', [m], (mm) => P.readyGroups(T(mm)));
// cleanInfo
const ready = P.readyGroups();
const clone = (o) => JSON.parse(JSON.stringify(o));
const mut = (f) => { const o = clone({ groups: ready }); f(o); return o; };
const raws = {
  nul: null, empty: '', badjson: '{nope', num: 5, strnull: 'null', str: '"x"', objNoGroups: { a: 1 }, arr0: [], groupsNotArray: { groups: 5 },
  ready: { groups: ready }, readyJson: JSON.stringify({ groups: ready }), readyArr: ready,
  noProject: { groups: ready.slice(1) }, projectKinds: mut((o) => { o.groups[0].fields[0].kind = 'number'; o.groups[0].fields[0].value = 'Villa'; o.groups[0].fields[1].kind = 'date'; }),
  projectMissingFields: { groups: [{ id: 'project', name: 'Project', fields: [{ key: 'project.phase', name: 'Phase', kind: 'longtext', value: 'Design' }] }] },
  nonObjects: { groups: [null, 5, 'x', [], { name: '' }, { name: 'Dup' }, { name: 'dup' }, { name: 'Ok', fields: [null, 5, { name: '' }, { name: 'A' }, { name: 'a' }, { name: 'B', kind: 'weird' }, { name: 'C', kind: null }, { name: 'D', kind: 7 }] }] },
  keys: { groups: [{ id: 'g', name: 'G', fields: [{ key: 'g.one', name: 'One' }, { key: 'g.one', name: 'Two' }, { key: 'BAD KEY', name: 'Three' }, { key: 'g.', name: 'Four' }, { name: 'Five', key: 'x'.repeat(30) + '.y' }, { name: 'Ünïcödé Ñame', key: 5 }, { name: '日本語' }, { name: 'ﬁne ½ ²' }] }] },
  ids: { groups: [{ id: 'Same', name: 'A' }, { id: 'same', name: 'B' }, { id: '  S a m e!', name: 'C' }, { name: 'Éclair Ünïcode' }, { id: 5, name: 'Five' }, { id: '日本', name: 'Jp' }, { name: '日本語' }] },
  values: { groups: [{ id: 'v', name: 'V', fields: [{ name: 'N', kind: 'number', value: '1,5' }, { name: 'Bad N', kind: 'number', value: 'abc' }, { name: 'Y', kind: 'yesno', value: 'si' }, { name: 'Bad Y', kind: 'yesno', value: 'perhaps' }, { name: 'D', kind: 'date', value: '2024-02-29' }, { name: 'Bad D', kind: 'date', value: '2024-02-30' }, { name: 'L', kind: 'link', value: 'javascript:x' }, { name: 'LT', kind: 'longtext', value: 'a\r\nb\u0002c' }] }] },
  foreign: { groups: [{ id: 'xset', name: 'Other', foreign: true, set: 'Other', fields: [{ name: 'P', kind: 'number', value: 4 }, { name: 'Q', kind: 'date' }] }, { id: 'project', name: 'P', foreign: true, fields: [] }] },
  codes: { groups: [], codes: [{ name: 'IBC', adopted: '2022-01-01' }, { adopted: 'x' }] }, codesNotArray: { groups: [], codes: 'x' },
  manyGroups: { groups: Array.from({ length: 45 }, (_, i) => ({ name: 'G' + i, fields: [{ name: 'F' }] })) },
  manyFields: { groups: Array.from({ length: 6 }, (_, g) => ({ name: 'G' + g, fields: Array.from({ length: 120 }, (_, i) => ({ name: 'F' + i })) })) },
  longNames: { groups: [{ name: 'n'.repeat(100), fields: [{ name: 'f'.repeat(100), value: 'v'.repeat(400) }] }] },
};
for (const [name, raw] of Object.entries(raws)) for (const m of ['en', 'up', 'key']) run('cleanInfo', [name, m], (n, mm) => P.cleanInfo(raws[n], { t: T(mm) }));
// newGroupId, newKey
const infos = { ready: { groups: ready }, none: { groups: [] }, dup: { groups: [{ id: 'g', fields: [{ key: 'g.field' }, { key: 'g.field2' }] }, { id: 'g2', fields: [] }] } };
for (const [n] of Object.entries(infos)) for (const name of ['Group', 'g', 'g2', '', 'Project', 'Éclair', '日本', 'a'.repeat(40)]) run('newGroupId', [n, name], (nn, nm) => P.newGroupId(infos[nn], nm));
for (const [n] of Object.entries(infos)) for (const gid of ['g', 'project']) for (const name of ['Field', 'field', '', 'Name', 'Ünï']) run('newKey', [n, gid, name], (nn, gg, nm) => P.newKey(infos[nn], gg, nm));
// infoValue / infoText / infoMap
const filled = P.cleanInfo({ groups: [{ id: 'a', name: 'A', fields: [{ key: 'a.n', name: 'N', kind: 'number', value: 12.5 }, { key: 'a.y', name: 'Y', kind: 'yesno', value: true }, { key: 'a.f', name: 'F', kind: 'yesno', value: false }, { key: 'a.t', name: 'T', value: 'text' }, { key: 'a.e', name: 'E' }, { key: 'a.d', name: 'D', kind: 'date', value: '2024-01-02' }, { key: 'a.z', name: 'Z', kind: 'number', value: 0 }] }], codes: [{ name: 'IBC', edition: '2021' }, { name: 'X' }, { edition: 'Y' }, {}] }).info;
infos.filled = filled;
for (const key of ['a.n', 'a.y', 'a.f', 'a.t', 'a.e', 'a.d', 'a.z', 'nope', 'project.name']) {
  run('infoValue', ['filled', key], (n, k) => P.infoValue(infos[n], k));
  run('infoText', ['filled', key], (n, k) => P.infoText(infos[n], k));
  run('infoText', ['filled', key, 'words'], (n, k) => P.infoText(infos[n], k, { yes: 'Ja', no: 'Nein' }));
}
run('infoValue', ['none', 'a'], (n, k) => P.infoValue(infos[n], k));
run('infoMap', ['filled'], (n) => P.infoMap(infos[n]));
run('infoMap', ['filled', 'words'], (n) => P.infoMap(infos[n], { yes: 'Ja', no: 'Nein' }));
run('infoMap', ['ready'], (n) => P.infoMap(infos[n]));
// infoCsv / readInfoCsv
const odd = P.cleanInfo({ groups: [{ id: 'o', name: 'Odd, "group"', fields: [{ name: 'f1', value: '=SUM(A1)' }, { name: 'f2', value: "'=quoted" }, { name: 'f3', value: '-5' }, { name: 'f4', value: '-5x' }, { name: 'f5', value: '+1,5' }, { name: 'f6', value: 'a;b' }, { name: 'f7', value: 'line\nbreak' }, { name: 'f8', kind: 'number', value: -2.5 }, { name: 'f9', kind: 'number', value: 1e21 }, { name: 'f10', kind: 'yesno', value: true }, { name: 'f11', value: '@at' }, { name: 'f12', value: '-1e5' }, { name: 'f13', value: '12.' }, { name: 'f14', value: '\tTab' }] }] }).info;
infos.odd = odd; infos.ready2 = { groups: ready };
for (const n of ['ready2', 'filled', 'odd', 'none']) run('infoCsv', [n], (nn) => P.infoCsv(infos[nn]));
const csvs = { odd: P.infoCsv(odd), filled: P.infoCsv(filled), edited: P.infoCsv(filled).replace('a.t,text', 'a.t,changed').replace(',12.5', ',13'), empty: '', head: 'a,b\r\n1,2\r\n', bom: '\ufeffGroup,Field,Key,Kind,Value\r\nA,N,a.n,number,7\r\n',
  byName: 'Group,Field,Key,Kind,Value\nA,t,,text,by name\na,Y,,yesno,no\nZZ,N,,x,1\nA,Nope,,x,1\n', bad: 'Group,Field,Key,Kind,Value\nA,N,a.n,number,abc\nA,Y,a.y,yesno,maybe\nA,D,a.d,date,2024-02-30\nA,T,a.t,text,\n', same: P.infoCsv(filled), short: 'Group,Field,Key,Kind,Value\nA,N\nA,N,a.n\n,,,,\n\n\r\n', quotes: 'Group,Field,Key,Kind,Value\n"A","T","a.t","text","a ""q"" ,x\ny"\n', cr: 'Group,Field,Key,Kind,Value\rA,T,a.t,text,cr\rA,N,a.n,number,3\r\n', formula: "Group,Field,Key,Kind,Value\nA,T,a.t,text,'=x\nA,T,a.t,text,''-y\nA,T,a.t,text,'plain\n", big: 'x'.repeat(400001), many: 'Group,Field,Key,Kind,Value\n' + 'A,T,a.t,text,v\n'.repeat(1200), noeol: 'Group,Field,Key,Kind,Value\nA,T,a.t,text,last' };
for (const [name] of Object.entries(csvs)) for (const inf of ['filled', 'odd']) run('readInfoCsv', [name, inf], (n, i) => { const r = P.readInfoCsv(csvs[n], infos[i]); return { info: r.info, changed: r.changed, errors: r.errors }; });
// set names, stored value
const groupsForNames = [{ id: 'a', name: 'Alpha' }, { id: 'b', name: 'alpha' }, { id: 'c', name: 'CadCraft_x' }, { id: 'd', name: '1bad' }, { id: 'e', name: 'ok name-1.2_x' }, { id: 'f', name: 'x'.repeat(60) }, { id: 'g', name: 'x'.repeat(61) }, { id: 'h', name: 'Foreign' }, { id: 'i', name: 'Ünï' }, { id: 'j', name: 'a' }, { id: 'k', name: 'cadcraft_' }];
// setNames and rowOf are not exported: copied here from the source text
import fs from 'node:fs'; import path from 'node:path'; import { APP } from '../fp22_b2_lib.mjs';
const src = fs.readFileSync(path.join(APP, 'project-info.js'), 'utf8');
const lineOf = (start) => src.split('\n').find((l) => l.startsWith(start));
const grab = (name) => { const i = src.indexOf(name); let d = 0, j = src.indexOf('{', i); const st = i; for (let k = j; k < src.length; k++) { if (src[k] === '{') d++; else if (src[k] === '}') { d--; if (d === 0) return src.slice(st, k + 1); } } };
const setNames = new Function(lineOf('const SET_RE') + '\n' + grab('function setNames') + '; return setNames;')();
run('setNames', ['all', []], (n, f) => [...setNames(groupsForNames, f)]);
run('setNames', ['foreign', ['Foreign', 'ALPHA', 'ok name-1.2_x']], (n, f) => [...setNames(groupsForNames, f)]);
run('setNames', ['dupids', []], () => [...setNames([{ id: 'a', name: 'X' }, { id: 'a', name: 'X' }], [])]);
const storedValue = new Function('checkInfoValue', 'LIMITS', 'asBool', grab('function storedValue') + '; return storedValue;')(P.checkInfoValue, P.LIMITS, (v) => v === true || v === 1 || v === 'T' || v === '.T.' || String(v).toLowerCase() === 'true');
for (const kind of P.KINDS) for (const v of [null, '', 'T', '.T.', 'F', 'true', 'TRUE', 1, 0, 2, true, false, 'abc', '12', 12, ' 2024-01-02 ', '2024-02-30', 'javascript:a', 'x'.repeat(500)]) run('storedValue', [kind, v], (k, x) => storedValue(k, x) ?? null);
const rowOf = new Function('IFC_TYPE', lineOf('const rowOf') + '; return rowOf;')({ text: 'IFCLABEL', longtext: 'IFCTEXT', date: 'IFCLABEL', number: 'IFCREAL', yesno: 'IFCBOOLEAN', link: 'IFCLABEL' });
for (const f of [{ name: 'a', kind: 'text', value: 'x' }, { name: 'a', kind: 'number', value: 0 }, { name: 'b', kind: 'yesno', value: false }, { name: 'c', kind: 'date', value: null }, { name: 'd', kind: 'link' }, { name: 'e', kind: 'longtext', value: 'l' }]) run('rowOf', [f], rowOf);
save('fp22_b4_info_oracle.json', { infos: { ready: { groups: ready }, ready2: { groups: ready }, none: infos.none, dup: infos.dup, filled: infos.filled, odd: infos.odd }, raws, csvs: Object.fromEntries(Object.entries(csvs).filter(([k]) => k !== 'big' && k !== 'many')), groupsForNames });
