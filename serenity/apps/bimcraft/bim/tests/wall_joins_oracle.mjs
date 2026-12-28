// The Node oracle for the record and rules of joins-model.js (BimCraft 0.17.0): readJoins, writeJoins, loserOf, joinElements, allowed,
// removeJoins, switchJoins. Writes tests/data/wall_joins_oracle.json.
//   node tests/wall_joins_oracle.mjs <out-dir> <scratch-dir> <bimcraft-0.17.0 release folder>
import path from 'node:path'; import fs from 'node:fs'; import { pathToFileURL } from 'node:url';
import { boot, clean, quiet, R, apply, END } from './wall_e_common.mjs';
const B = await boot(process.argv[4]);
const J = await B.imp('joins-model.js');
{
  const src = fs.readFileSync(path.join(B.APP, 'joins-model.js'), 'utf8').replace(/(from|import) '\.\/([^']+)'/g, (m, k, f) => `${k} '${pathToFileURL(path.join(B.APP, f)).href}'`) + '\nexport { writeJoins, allowed, samePair };\n';
  fs.writeFileSync(path.join(process.argv[3], '_joins_priv17.mjs'), src);
}
const P = await import(pathToFileURL(path.resolve(process.argv[3], '_joins_priv17.mjs')).href);
const out = process.argv[2]; fs.mkdirSync(out, { recursive: true });
const tryit = (fn) => { try { return { ok: clean(quiet(fn)) }; } catch (e) { return { threw: String(e.message) }; } };
const base = B.fixtures.adoptFixture();
const wallLine = base.split('\n').find((l) => l.startsWith('#48='));
const guid = (n) => '0JoinFixture' + String(n).padStart(10, '0');
let next = 900;
const el = (cls, n, name, extra = {}) => wallLine.replace('#48=IFCWALL(', `#${next++}=${cls}(`).replace("'0AdoptFixture000000001'", `'${guid(n)}'`).replace("'W-A',$,$,#33,#47,'W-A'", `'${name}',$,$,${extra.noPlacement ? '$' : '#33'},${extra.noRep ? '$' : '#47'},'${name}'`);
const lines = [
  el('IFCCOLUMN', 1, 'Col1'), el('IFCBEAM', 2, 'Beam1'), el('IFCSLAB', 3, 'Slab1'), el('IFCCOLUMNSTANDARDCASE', 4, 'Col2'), el('IFCBEAM', 5, 'NoRep', { noRep: true }), el('IFCBEAM', 6, 'NoPlace', { noPlacement: true }),
  el('IFCSLAB', 7, 'RoofSlab'), el('IFCSLAB', 8, 'StairSlab'), el('IFCSLAB', 9, 'FreeSlab'),
  `#${next++}=IFCROOF('${guid(50)}',#4,'Roof',$,$,#33,#47,'R',.FLAT_ROOF.);`, `#${next++}=IFCSTAIR('${guid(51)}',#4,'Stair',$,$,#33,#47,'S',.STRAIGHT_RUN_STAIR.);`,
];
const idOfGuid = (n) => lines.findIndex((l) => l.includes(`'${guid(n)}'`)) + 900;
lines.push(`#${next++}=IFCRELAGGREGATES('${guid(60)}',#4,$,$,#${idOfGuid(50)},(#${idOfGuid(7)}));`, `#${next++}=IFCRELAGGREGATES('${guid(61)}',#4,$,$,#${idOfGuid(51)},(#${idOfGuid(8)}));`);
const withEls = apply(base, [R(END, lines.join('\n') + '\n' + END)]);
const texts = { plain: base, els: withEls };
const G = (n) => guid(n);
const ops = [], reads = [], cases = [];
const mk = async (name, text, mut) => { const ed = await B.load(texts[text]), w = new B.ModelWriter(B.WebIFC, ed.api, ed.mid); quiet(() => w.run(mut)); const t = new TextDecoder().decode(ed.save()); texts[name] = t; return name; };
const list1 = [{ a: G(1), b: G(3), wins: G(1) }, { a: G(2), b: G(3), wins: G(3) }, { a: G(1), b: G(2), wins: G(2) }];
await mk('joined', 'els', (w) => P.writeJoins(w, list1));
await mk('junk', 'els', (w) => w.upsertPset(w.api.GetLineIDsWithType(w.mid, 103090709).get(0), 'CadCraft_Joins', [['List', 'IFCTEXT', 'a,b,c;x,y;;p,q,r,s;' + G(1) + ',' + G(3) + ',' + G(3)]]));
await mk('empty', 'els', (w) => w.upsertPset(w.api.GetLineIDsWithType(w.mid, 103090709).get(0), 'CadCraft_Joins', [['List', 'IFCTEXT', '']]));
for (const t of ['plain', 'els', 'joined', 'junk', 'empty']) {
  reads.push(await B.readOp('readJoins-' + t, texts[t], (w) => J.readJoins(w), { text: t }));
  reads.push(await B.readOp('joinElements-' + t, texts[t], (w) => [...J.joinElements(w).values()].map(({ id, ...e }) => ({ id, ...e })), { text: t }));
}
// allowed
const E = (kind, guid, name = '') => ({ kind, guid, name });
const kinds = ['wall', 'floor', 'column', 'beam'];
for (const x of [undefined, ...kinds.map((k) => E(k, 'x'))]) for (const y of [undefined, ...kinds.map((k) => E(k, 'y')), E('wall', 'x')]) cases.push({ x: x ?? null, y: y ?? null, out: tryit(() => P.allowed(x, y)) });
for (const [name, text, list] of [['write', 'els', list1], ['write-none', 'els', []], ['write-over', 'joined', [list1[0]]], ['write-plain', 'plain', list1]]) ops.push(await B.runOp('writeJoins-' + name, texts[text], (w) => { P.writeJoins(w, list); return { ok: 1 }; }, { text, list }));
const pr = (...ps) => ps;
for (const [t, pairs] of [['joined', [[G(1), G(3)]]], ['joined', [[G(3), G(1)]]], ['joined', [[G(1), G(3)], [G(2), G(3)], [G(1), G(2)]]], ['joined', [[G(1), G(9)]]], ['joined', []], ['els', [[G(1), G(3)]]], ['junk', [[G(1), G(3)]]], ['junk', [['a', 'b']]]]) {
  ops.push(await B.runOp(`removeJoins-${t}-${pairs.length}`, texts[t], (w) => ({ n: J.removeJoins(w, pairs) }), { text: t, pairs }));
  ops.push(await B.runOp(`switchJoins-${t}-${pairs.length}`, texts[t], (w) => ({ n: J.switchJoins(w, pairs) }), { text: t, pairs }));
}
ops.push(await B.runOp('switchJoins-twice', texts.joined, (w) => { J.switchJoins(w, [[G(1), G(3)]]); return { n: J.switchJoins(w, [[G(3), G(1)]]) }; }, { text: 'joined', pairs: [[G(1), G(3)]], twice: true }));
fs.writeFileSync(path.join(out, 'wall_joins_oracle.json'), JSON.stringify({ texts, reads, cases, ops }));
console.log('bytes', fs.statSync(path.join(out, 'wall_joins_oracle.json')).size, 'ops', ops.length, 'threw', ops.filter((o) => o.threw).length, JSON.stringify([...new Set(ops.filter((o) => o.threw).map((o) => o.threw))]));
console.log(JSON.stringify(reads.map((r) => [r.name, r.threw ?? (r.result ?? []).length])));
