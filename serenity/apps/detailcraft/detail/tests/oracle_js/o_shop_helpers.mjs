// DC_APP=<0.17.0 app folder> DC_TMP=<scratch folder> DC_EN=<0.17.0 app>/lang/en.json DC_ENGLISH_KEYS=sheet.field.more node --import ./reg.mjs o_shop_helpers.mjs <out.json> ../data/solidview_017_a.json ../data/solidview_017_b.json ../data/solidview_017_c.json
// shop.js of 0.17.0 (sadSize, bendNotes, rollNotes: not exported, the file is copied with its names exported; asmsOf, asmText): the assemblies of every part row of the
// ten models of the three solidview files and of one of columns in several assemblies, asmText at several widths, made-up lists of bends and of roll figures.
// i18n is the echo stub (key#[["name","value"]]) with sheet.field.more in English.
import fs from 'node:fs';
import path from 'node:path';
import { expose } from './expose.mjs';
const A = path.resolve((process.env.DC_APP || './app').replace(/\/?$/, '/'));
const M = await import(path.join(A, 'model.js'));
const { build } = await import(path.join(A, 'build.js'));
const { markParts } = await import(path.join(A, 'marks.js'));
const AT = await import(path.join(A, 'shop.js'));
const S = await expose('shop.js', ['sadSize', 'bendNotes', 'rollNotes'], 'shop');
const J = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v));
// the model of columns in several assemblies (a model file as model.js writes it)
const several = "{\"format\":\"detailcraft\",\"version\":2,\"name\":\"S\",\"grids\":{\"x\":[{\"label\":\"1\",\"at\":0},{\"label\":\"2\",\"at\":6000},{\"label\":\"3\",\"at\":12000}],\"y\":[{\"label\":\"A\",\"at\":0},{\"label\":\"B\",\"at\":6000}]},\"levels\":[{\"name\":\"model.level#[[\\\"n\\\",\\\"1\\\"]]\",\"z\":0},{\"name\":\"model.level#[[\\\"n\\\",\\\"2\\\"]]\",\"z\":4000}],\"members\":[{\"id\":\"c1\",\"type\":\"column\",\"profile\":\"W10x33\",\"material\":\"A992\",\"start\":[0,0,0],\"end\":[0,0,3500],\"rotation\":0,\"position\":\"middle\",\"name\":\"\",\"cuts\":[],\"holes\":[],\"phase\":1},{\"id\":\"b1\",\"type\":\"beam\",\"profile\":\"W12x26\",\"material\":\"A992\",\"start\":[0,0,3000],\"end\":[4000,0,3000],\"rotation\":0,\"position\":\"top\",\"name\":\"\",\"cuts\":[],\"holes\":[],\"phase\":1},{\"id\":\"c2\",\"type\":\"column\",\"profile\":\"W10x33\",\"material\":\"A992\",\"start\":[0,8000,0],\"end\":[0,8000,3500],\"rotation\":0,\"position\":\"middle\",\"name\":\"\",\"cuts\":[],\"holes\":[],\"phase\":1},{\"id\":\"b2\",\"type\":\"beam\",\"profile\":\"W12x26\",\"material\":\"A992\",\"start\":[0,8000,3000],\"end\":[4000,8000,3000],\"rotation\":0,\"position\":\"top\",\"name\":\"\",\"cuts\":[],\"holes\":[],\"phase\":1},{\"id\":\"c3\",\"type\":\"column\",\"profile\":\"W10x33\",\"material\":\"A992\",\"start\":[0,16000,0],\"end\":[0,16000,3500],\"rotation\":0,\"position\":\"middle\",\"name\":\"\",\"cuts\":[],\"holes\":[],\"phase\":1},{\"id\":\"c4\",\"type\":\"column\",\"profile\":\"W10x33\",\"material\":\"A992\",\"start\":[0,24000,0],\"end\":[0,24000,3500],\"rotation\":0,\"position\":\"middle\",\"name\":\"\",\"cuts\":[],\"holes\":[],\"phase\":1},{\"id\":\"b4\",\"type\":\"beam\",\"profile\":\"W12x26\",\"material\":\"A992\",\"start\":[0,24000,3000],\"end\":[4000,24000,3000],\"rotation\":0,\"position\":\"top\",\"name\":\"\",\"cuts\":[],\"holes\":[],\"phase\":1}],\"connections\":[{\"id\":\"j1\",\"type\":\"sheartab\",\"beam\":\"b1\",\"end\":\"start\",\"column\":\"c1\",\"params\":{\"tp\":10,\"width\":115,\"boltD\":20,\"hole\":22,\"grade\":\"A325\",\"rows\":3,\"pitch\":75,\"edge\":38,\"ev\":0,\"gap\":13,\"eh\":65,\"allowance\":30,\"weld\":6,\"plateGrade\":\"A36\",\"slot\":30}},{\"id\":\"j2\",\"type\":\"sheartab\",\"beam\":\"b2\",\"end\":\"start\",\"column\":\"c2\",\"params\":{\"tp\":12,\"width\":115,\"boltD\":20,\"hole\":22,\"grade\":\"A325\",\"rows\":3,\"pitch\":75,\"edge\":38,\"ev\":0,\"gap\":13,\"eh\":65,\"allowance\":30,\"weld\":6,\"plateGrade\":\"A36\",\"slot\":30}},{\"id\":\"j4\",\"type\":\"sheartab\",\"beam\":\"b4\",\"end\":\"start\",\"column\":\"c4\",\"params\":{\"tp\":14,\"width\":115,\"boltD\":20,\"hole\":22,\"grade\":\"A325\",\"rows\":3,\"pitch\":75,\"edge\":38,\"ev\":0,\"gap\":13,\"eh\":65,\"allowance\":30,\"weld\":6,\"plateGrade\":\"A36\",\"slot\":30}}],\"footings\":[],\"stairs\":[],\"bolts\":[],\"profiles\":[],\"seq\":4,\"phases\":[{\"n\":1,\"name\":\"\"}],\"numbering\":{\"perPhase\":true},\"issues\":[],\"formatVersion\":3}";
const cases = process.argv.slice(3).flatMap((f) => JSON.parse(fs.readFileSync(f, 'utf8'))).map((c) => ({ name: c.name, text: c.text }));
cases.push({ name: 'columns in several assemblies', text: several });
const models = cases.map((c) => {
  const m = new M.Model(M.emptyState('x'));
  m.load(c.text);
  const built = build(m.state), marks = markParts(built, { tol: 0.5, perPhase: false });
  const rows = marks.parts.map((row) => { const a = AT.asmsOf(marks, row); return { mark: row.mark, ids: row.ids, asms: a, text: [[86, 3], [30, 3], [12, 3]].map(([room, h]) => AT.asmText(a, room, h)) }; });
  return { name: c.name, text: c.text, rows };
});
const many = [['B2', 6], ['B10', 2], ['B1', 3], ['b1', 1], ['C3', 4], ['B1A', 2], ['B01', 1]];
const texts = [[86, 3], [40, 3], [20, 3], [12, 3], [300, 2.5]].map(([room, h]) => ({ room, h, text: AT.asmText(many, room, h) }));
const sad = [0, 1.04, 12.35, 99.96, 300.25, -7.5, 1000 / 3].map((v) => ({ v, s: S.sadSize(v) }));
const bends = [[{ at: 120, angle: 90, r: 6 }, { at: 260.55, angle: -45.25, r: 12.5 }], [], [{ at: 5, angle: 0, r: 3.04 }]].map((l) => ({ l, notes: S.bendNotes(l) }));
const rolls = [];
for (const r of [{ R: 3000, axis: 'strong', side: 1, chord: 2400, rise: 300, dev: 2460 }, { R: 850.5, axis: 'weak', side: -1, chord: 1000, rise: 140.2, dev: 1050 }]) for (const room of [200, 60, 30]) rolls.push({ r, room, lines: S.rollNotes(r, room) });
fs.writeFileSync(process.argv[2], JSON.stringify(J({ models, many, texts, sad, bends, rolls })));
