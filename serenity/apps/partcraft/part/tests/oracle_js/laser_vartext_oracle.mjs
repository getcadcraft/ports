// Oracle for laser/laser-vartext.js (0.17.0): cleanVtext, fullVtext, serialText, formatDate, formatTime, parseCsv, namesIn, columnOf (through
// makeBatch), sentTexts, makeBatch and planBatch (with laser-plan.js's plan as the planner and a fixed letter shaper). Output JSON
// { clean, full, serial, dates, csv, names, sent, batch, plan }, each a list of { in…, out }.
// usage: JSAPP=<folder holding the 0.17.0 app/> node laser_vartext_oracle.mjs > laser_vartext_oracle.json   (default folder: partcraft-0.17.0)
import { pathToFileURL } from 'node:url';
import path from 'node:path';
const app = process.env.JSAPP || process.argv[2] || 'partcraft-0.17.0';
const at = (f) => import(pathToFileURL(path.resolve(app, 'app/laser', f)).href);
const V = await at('laser-vartext.js');
const M = await at('laser-model.js');
const P = await at('laser-plan.js');
const clean = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v));
const out = { clean: [], full: [], serial: [], dates: [], csv: [], names: [], sent: [], batch: [], plan: [] };

// --- cleanVtext / fullVtext
const vin = [
  null, 0, 'x', [], {}, { marks: [] },
  { marks: [{ layer: 'Text', text: 'SN {serial}', as: 'serial' }, { layer: 'Text', text: 'SN {serial}', as: 'fixed' }, { layer: 'T2', text: 'a', as: 'skip' }, { layer: '', text: 'a', as: 'skip' },
    { layer: 'T3', text: 'b', as: 'auto' }, { layer: 'T3', text: 'b', as: 'nope' }, { layer: 'T4', text: 'c', as: 'column', column: ' Name ' }, { layer: 'T5', text: 'd', as: 'column' }, null, 5, { layer: 7, text: 8, as: 'date' }] },
  { marks: Array.from({ length: 600 }, (_, i) => ({ layer: 'L' + i, text: 't', as: 'fixed' })) },
  { marks: 'not an array' },
  { marks: [{ layer: 'a\u0000b\tc\nd\u007fe', text: 'x'.repeat(2100), as: 'time' }] },
  { serial: {} }, { serial: [] }, { serial: { start: 1, step: 1, digits: 0, before: '', after: '' } },
  { serial: { start: 100, step: 5, digits: 6, before: 'SN-', after: '/X' } },
  { serial: { start: '12', step: '3', digits: '4' } }, { serial: { start: 1.5, step: 2.5, digits: 2.4 } }, { serial: { start: 0.4, step: 0.4 } },
  { serial: { start: -5, step: -1, digits: 3 } }, { serial: { start: 1e12, step: 1e6 } }, { serial: { start: 1e12 + 1 } }, { serial: { start: -1e12, step: -1e6, digits: 20 } },
  { serial: { start: true, step: false, digits: null, before: null, after: 5 } }, { serial: { start: '', step: '', digits: '' } }, { serial: { step: 0 } }, { serial: { step: 0.2 } },
  { serial: { digits: 21 } }, { serial: { digits: -1 } }, { serial: { before: 'p'.repeat(100), after: 'q\u0001'.repeat(30) } }, { serial: { start: [7], step: [2], digits: ['3'] } },
  { serial: { start: {}, step: [1, 2] } }, { serial: 5 }, { serial: 'x' },
  { date: 'DD.MM.YYYY' }, { date: 'YYYY-MM-DD' }, { date: 'bad' }, { date: 5 }, { time: 'h:MM AM' }, { time: 'HH:MM' }, { time: 'HH:MM:SS' }, { time: 'x' },
  { copies: {} }, { copies: { cols: 3, rows: 2, gapX: 5, gapY: 1.5 } }, { copies: { cols: 1, rows: 1, gapX: 2, gapY: 2 } }, { copies: { cols: 0, rows: 101, gapX: -1, gapY: 10001 } },
  { copies: { cols: '4', rows: 2.5, gapX: '3.5', gapY: [1] } }, { copies: { cols: 100, rows: 100, gapX: 0, gapY: 10000 } }, { copies: { cols: true, rows: null, gapX: null, gapY: true } },
  { copies: { gapX: 3 } }, { copies: [] }, { copies: 5 },
  { count: 5 }, { count: 0 }, { count: 5001 }, { count: -3 }, { count: '7' }, { count: 2.5 }, { count: 2.4 }, { count: true }, { count: 5000 },
  { source: 'the host\'s own' }, { source: 'x'.repeat(200) }, { source: 12 }, { source: null }, { source: 'tab\there\u0002' },
  { marks: [{ layer: 'A', text: 'a', as: 'serial' }], serial: { start: 10 }, date: 'YYMMDD', time: 'HH:MM:SS', copies: { cols: 2, rows: 2 }, count: 12, source: 'list.csv' },
];
for (const v of vin) { out.clean.push({ in: clean(v), out: clean(V.cleanVtext(clean(v))) }); out.full.push({ in: clean(v), out: clean(V.fullVtext(clean(v))) }); }
out.full.push({ in: 'undefined', out: clean(V.fullVtext(undefined)) });

// --- serialText
for (const s of [{ start: 1, step: 1, digits: 0, before: '', after: '' }, { start: 7, step: 3, digits: 4, before: 'SN', after: 'x' }, { start: -2, step: 1, digits: 3, before: '', after: '' },
  { start: 5, step: -2, digits: 2, before: 'A-', after: '' }, { start: 1e12, step: 1e6, digits: 20, before: '', after: '' }, { start: 0, step: 1, digits: 8, before: '#', after: '#' }, { start: 99, step: 1, digits: 1, before: '', after: '' }]) {
  for (const k of [0, 1, 2, 5, 50, 4999]) out.serial.push({ serial: s, k, out: V.serialText(s, k) });
}

// --- formatDate / formatTime
const dts = [[2025, 0, 1, 0, 0, 0], [2025, 11, 31, 23, 59, 59], [2024, 1, 29, 12, 5, 9], [2031, 6, 4, 9, 7, 3], [999, 2, 3, 13, 30, 0], [12345, 4, 5, 1, 2, 3], [2000, 9, 10, 12, 0, 0], [2000, 9, 10, 11, 59, 0], [2000, 9, 10, 0, 1, 0]];
for (const [y, mo, d, h, mi, s] of dts) {
  const dt = new Date(2000, 0, 1); dt.setFullYear(y, mo, d); dt.setHours(h, mi, s, 0);
  out.dates.push({ d: { y: dt.getFullYear(), mo: dt.getMonth(), d: dt.getDate(), h: dt.getHours(), mi: dt.getMinutes(), s: dt.getSeconds() },
    dates: V.DATE_FORMATS.concat(['junk']).map((f) => V.formatDate(dt, f)), times: V.TIME_FORMATS.concat(['junk']).map((f) => V.formatTime(dt, f)), dateFormats: V.DATE_FORMATS.concat(['junk']), timeFormats: V.TIME_FORMATS.concat(['junk']) });
}

// --- parseCsv
const sum = (r) => (r.rows && r.rows.length > 50 ? { ...r, rows: undefined, rowCount: r.rows.length, firstRow: r.rows[0], lastRow: r.rows[r.rows.length - 1], rowSum: r.rows.reduce((a, x) => a + x.length, 0) } : r);
const csvs = ['', '\n', 'a,b,c\n1,2,3\n4,5,6', 'a;b;c\n1;2;3', 'a\tb\tc\n1\t2\t3', '\ufeffName,Qty\r\nx,1\r\ny,2\r\n', 'a,b\n"x, y","he said ""hi"""\n"multi\nline",3', 'a,,a,A,a\n1,2,3,4,5',
  ',,\n1,2,3', 'h1,h2\n\n\n1,2\n   ,  \n3,4', 'a,b\n1\n1,2,3,4', ' a , b \n 1 , 2 ', 'a,b\r1,2\r\n3,4\n5,6', 'x', 'x,"unterminated\nfoo', '"a"b,c\n1,2', 'a;b,c;d\n1,2', 'a,b;c;d;e\n', 'a,b\n1,"2\r3"',
  '\n\n  \nx,y\n1,2', 'a,b\n"   quoted start",x', 'a,b\n   "quoted after space",x', 'α,β\né,ü\n😀,x', 'a,b\n' + 'x'.repeat(700) + ',y', 'a\u0001,b\u0007\n1\u001f,\u007f2',
  Array.from({ length: 70 }, (_, i) => 'c' + i).join(',') + '\n' + Array.from({ length: 70 }, (_, i) => i).join(','),
  'a,b\n' + Array.from({ length: 5003 }, (_, i) => i + ',' + (i * 2)).join('\n'), 'a,b\n' + Array.from({ length: 5001 }, (_, i) => i + ',' + (i * 2)).join('\n'), 'a,b\n' + Array.from({ length: 5000 }, (_, i) => i + ',x').join('\n'),
  'z'.repeat(2000001), 'a,b\n' + 'q'.repeat(1999990), '"a,b\n1,2', 'a,"b""\n', '"""",x\n', ',\n,', 'a,b', 'a,b\n,', ';;;;\n1;2;3;4', ',;\t\n', '"x;y;z",b;c;d\n1,2'];
out.csv.length = 0;
const addCsv = (name, text, recipe) => { out.csv.push({ name, in: recipe ? null : text, recipe, out: clean(sum(V.parseCsv(text))) }); };
// the long ones are kept as a recipe the Rust test rebuilds: { rows: n, kind: 'dbl' | 'x' } = "a,b" and n rows, { z: n }, { q: n }
const genRows = (n, kind) => 'a,b\n' + Array.from({ length: n }, (_, i) => (kind === 'x' ? i + ',x' : i + ',' + (i * 2))).join('\n');
for (const t of csvs) {
  if (t.length < 2000) addCsv('c' + out.csv.length, t);
}
addCsv('rows5003', genRows(5003, 'dbl'), { rows: 5003, kind: 'dbl' });
addCsv('rows5001', genRows(5001, 'dbl'), { rows: 5001, kind: 'dbl' });
addCsv('rows5000', genRows(5000, 'x'), { rows: 5000, kind: 'x' });
addCsv('big z', 'z'.repeat(2000001), { z: 2000001 });
addCsv('z at the cap', 'z'.repeat(2000000), { z: 2000000 });
addCsv('q big', 'a,b\n' + 'q'.repeat(1999990), { q: 1999990 });
addCsv('null input', '');
for (const x of [null, undefined]) out.csv.push({ name: 'nullish ' + x, in: '', recipe: { nullish: true }, out: clean(V.parseCsv(x)) });

// --- namesIn
for (const s of ['', 'plain', '{a}', '{a}{b}', 'x {serial} y {Date} z', '{}', '{{a}}', '{a{b}', '{a\nb}', '{' + 'n'.repeat(100) + '}', '{' + 'n'.repeat(101) + '}', '{ spaced name }', '}{a}', 'é{é😀}', '{😀'.repeat(1) + '}', '{' + '😀'.repeat(50) + '}', '{' + '😀'.repeat(51) + '}', '{a}}', '{{{a}}}', 'tab\t{x}\t']) out.names.push({ in: s, out: V.namesIn(s) });

// --- sentTexts / makeBatch
const T = (layer, words, extra = {}) => ({ layer, words, ...extra });
const textsA = [T('Text', 'SN {serial}'), T('Text', 'Name: {Name}'), T('Text', 'plain'), T('Mark', 'Date {date} {time}'), T('Other', 'x {Missing} y')];
const list1 = { headers: ['Name', 'Qty', 'Note'], rows: [['Ann', '1', 'a'], ['Bob', '2', 'b {serial}'], ['Cy', '3', '{Name}'], ['Di', '4', 'd']], off: [2] };
const list2 = { headers: ['Name'], rows: [['Ann'], ['Bob']] };
const toSet = (l) => (l ? { ...l, off: l.off ? new Set(l.off) : undefined } : null);
const NOW = (() => { const d = new Date(2000, 0, 1); d.setFullYear(2026, 11, 30); d.setHours(15, 4, 9, 0); return d; })();
const nowJ = { y: 2026, mo: 11, d: 30, h: 15, mi: 4, s: 9 };
const bcases = [
  [{}, textsA, null], [{}, [], null], [{}, [T('Text', 'plain')], null], [{ copies: { cols: 2, rows: 2 } }, [], null], [{ count: 3 }, [T('Text', 'SN {serial}')], null],
  [{ count: 1 }, [], null], [{ count: 2 }, [], null], [{}, textsA, list1], [{}, textsA, list2], [{}, [], list1], [{}, [T('Text', 'x')], { headers: ['A'], rows: [] }],
  [{ marks: [{ layer: 'Text', text: 'plain', as: 'fixed' }] }, textsA, null], [{ marks: [{ layer: 'Text', text: 'SN {serial}', as: 'skip' }] }, textsA, list1],
  [{ marks: [{ layer: 'Text', text: 'plain', as: 'serial' }, { layer: 'Mark', text: 'Date {date} {time}', as: 'date' }] }, textsA, null],
  [{ marks: [{ layer: 'Text', text: 'plain', as: 'time' }] }, textsA, list1], [{ marks: [{ layer: 'Text', text: 'plain', as: 'column', column: 'qty' }] }, textsA, list1],
  [{ marks: [{ layer: 'Text', text: 'plain', as: 'column', column: 'zzz' }] }, textsA, list1], [{ marks: [{ layer: 'Text', text: 'plain', as: 'column', column: 'qty' }] }, textsA, null],
  [{ marks: [{ layer: 'Text', text: 'plain', as: 'column' }] }, textsA, list1], [{ serial: { start: 100, step: 7, digits: 5, before: 'SN-' }, count: 4, date: 'DD MMM YYYY', time: 'h:MM AM' }, textsA, null],
  [{ serial: { start: -3, step: 2, digits: 3 }, count: 4, date: 'YYMMDD', time: 'HH:MM:SS' }, [T('Text', '{Serial} {DATE} {Time}')], null], [{ copies: { cols: 3, rows: 2 }, count: 20 }, [T('Text', 'N{serial}')], null],
  [{ copies: { cols: 3, rows: 2 } }, [T('Text', 'N{serial}')], null], [{ copies: { cols: 100, rows: 100 } }, [T('Text', 'N{serial}')], null], [{ count: 5000 }, [T('Text', '{serial}')], null], [{}, [T('Text', ' { Name } ')], list1],
  [{}, [T('Text', '{name}{NAME}{ Name }')], list1], [{}, [T('Text', '{Note}')], list1], [{}, [T('Text', '{Note} {serial} {nope}')], list1], [{}, [T('Text', 'x'.repeat(100) + ' {nope}')], null],
  [{ copies: { cols: 2, rows: 1 } }, [T('A', 'p'), T('B', 'q {serial}')], { headers: ['x'], rows: [['1'], ['2'], ['3'], ['4'], ['5']], off: [0, 4] }], [{ source: 's' }, [T('Text', '{Qty}')], { headers: ['Qty', 'qty'], rows: [['1', '2']] }],
  [null, textsA, list1], ['junk', [], null], [{ serial: { step: 0 }, count: 3 }, [T('Text', '{serial}')], null],
];
for (const [v, texts, list] of bcases) {
  out.sent.push({ vtext: clean(v), texts, out: clean(V.sentTexts(clean(v), texts)) });
  const b = clean(V.makeBatch(clean(v), texts, toSet(clean(list)), NOW));
  if (b && b.values.length > 20) { b.valueCount = b.values.length; b.valueFirst = b.values.slice(0, 3); b.valueLast = b.values.slice(-3); b.valueChars = b.values.reduce((a, x) => a + x.serial.length + x.words.join('').length, 0); delete b.values; }
  out.batch.push({ vtext: clean(v), texts, list: list ? clean(list) : null, now: nowJ, out: b });
}

// --- planBatch
const sq = (x, y, w, h) => [{ x, y }, { x: x + w, y }, { x: x + w, y: y + h }, { x, y: y + h }];
const L = (name, mode, o = {}) => ({ name, mode, ...o });
const jobOf = (layers, extra = {}, machine = {}) => M.cleanJob({ machine: { bedW: 300, bedH: 200, tol: 0.25, ...machine }, layers, ...extra });
const shapesOf = (t, words) => (words.includes('~') ? null : [{ layer: t.layer, loops: [sq(0, 0, 3 * words.length, 5)], closed: true }, ...(words.includes('open') ? [{ layer: t.layer, loops: [[{ x: 0, y: 0 }, { x: 4, y: 9 }]], closed: false }] : [])]);
const shapesJ = (t, words) => shapesOf(t, words);
const stills = [{ layer: 'Cut', loops: [sq(0, 0, 40, 30), sq(8, 8, 10, 8)] }, { layer: 'Cut', loops: [[{ x: 60, y: 15, b: 1 }, { x: 78, y: 15, b: 1 }]] }, { layer: 'Score', loops: [sq(2, 2, 36, 26)] }, { layer: 'Off', loops: [sq(0, 0, 5, 5)] }];
const pics = [{ layer: 'Img', x: 0, y: 40, w: 20, h: 10, pw: 4, ph: 2, gray: [0, 64, 128, 255, 10, 20, 30, 40] }];
const run = (name, job, input, bcase, planner = P.plan) => {
  const [v, texts, list] = bcase;
  const batch = V.makeBatch(clean(v), texts, toSet(clean(list)), NOW);
  if (!batch) return;
  let res;
  try { res = V.planBatch(clean(job), clean(input), batch, shapesJ, (j, i) => planner(clean(j), clean(i))); } catch (e) { res = { error: e.message }; }
  out.plan.push({ name, job: clean(job), input: clean(input), vtext: clean(v), texts, list: list ? clean(list) : null, now: nowJ, out: clean(res) });
};
const base = () => [L('Cut', 'cut', { speed: 600, power: 80 }), L('Score', 'score'), L('Engrave', 'engrave'), L('Text', 'engrave'), L('Mark', 'score'), L('Off', 'off')];
const TX = [T('Text', 'SN {serial}'), T('Mark', 'D {date}')];
run('count 3 one bed', jobOf(base()), { shapes: stills }, [{ count: 3, copies: { cols: 3, rows: 1, gapX: 5 } }, TX, null]);
run('grid 2x2 two beds', jobOf(base()), { shapes: stills }, [{ count: 6, copies: { cols: 2, rows: 2, gapX: 3, gapY: 4 } }, TX, null]);
run('serial with list', jobOf(base()), { shapes: stills }, [{ serial: { start: 5, digits: 3, before: 'S' } }, [T('Text', '{Name} {serial}')], list1]);
run('single piece text layer off', jobOf(base()), { shapes: stills }, [{ count: 1 }, [T('Off', '{serial}')], null]);
run('single piece on', jobOf(base()), { shapes: stills }, [{ count: 1 }, [T('Text', '{serial}')], null]);
run('layer off warning', jobOf(base()), { shapes: stills }, [{ count: 2 }, [T('Off', '{serial}'), T('Gone', '{serial}'), T('Off', '{serial}')], null]);
run('pending letters', jobOf(base()), { shapes: stills }, [{ count: 2 }, [T('Text', '~{serial}')], null]);
run('pending but single', jobOf(base()), { shapes: stills }, [{ count: 1 }, [T('Off', '~{serial}')], null]);
run('pictures', jobOf(base().concat([L('Img', 'image', { interval: 0.5 })])), { shapes: stills, pictures: pics }, [{ count: 2, copies: { cols: 2 } }, TX, null]);
run('no shapes', jobOf(base()), { shapes: [] }, [{ count: 2 }, [T('Off', '{serial}')], null]);
run('no box all off', jobOf(base()), { shapes: [{ layer: 'Off', loops: [sq(0, 0, 5, 5)] }] }, [{ count: 2 }, [T('Off', '{serial}')], null]);
run('starts and tabs', jobOf([L('Cut', 'cut', { tabs: { count: 0, length: 1 } }), L('Text', 'engrave')], { starts: [{ layer: 'Cut', at: [40, 30], dir: 'cw' }], tabAt: [{ layer: 'Cut', at: [20, 0] }] }), { shapes: stills }, [{ count: 2, copies: { cols: 2 } }, TX.slice(0, 1), null]);
run('bed too small', jobOf(base(), {}, { bedW: 60, bedH: 40 }), { shapes: stills }, [{ copies: { cols: 2, rows: 1, gapX: 30 }, count: 2 }, TX.slice(0, 1), null]);
run('rotary x', jobOf(base(), {}, { rotary: { kind: 'chuck', axis: 'x', objectDia: 15 }, bedW: 60, bedH: 40 }), { shapes: stills }, [{ copies: { cols: 3, rows: 1 }, count: 3 }, TX.slice(0, 1), null]);
run('rotary y', jobOf(base(), {}, { rotary: { kind: 'chuck', axis: 'y', objectDia: 15 }, bedW: 60, bedH: 40 }), { shapes: stills }, [{ copies: { cols: 3, rows: 1 }, count: 3 }, TX.slice(0, 1), null]);
run('z axis', jobOf([L('Cut', 'cut', { passes: 2, zOffset: -1, zStep: 1 }), L('Text', 'engrave')], {}, { zAxis: true, zMin: -3, zMax: 0.5 }), { shapes: stills }, [{ count: 3, copies: { cols: 3 } }, TX.slice(0, 1), null]);
run('no tol', M.cleanJob({ machine: { bedW: 300, bedH: 200 }, layers: base() }), { shapes: stills }, [{ count: 2 }, TX, null]);
run('open text', jobOf(base()), { shapes: stills }, [{ count: 2 }, [T('Text', 'open {serial}')], null]);
run('date time notes', jobOf(base()), { shapes: stills }, [{ count: 2, date: 'DD.MM.YYYY', time: 'HH:MM:SS' }, [T('Text', '{date} {time}')], null]);
run('serial not burned', jobOf(base()), { shapes: stills }, [{ count: 2 }, [T('Text', '{serial}'), T('Off', '{serial}')], null]);
run('serial only off layer', jobOf(base()), { shapes: stills }, [{ count: 2 }, [T('Off', '{serial}'), T('Text', '{Date}')], null]);
run('column list copies', jobOf(base()), { shapes: stills }, [{ copies: { cols: 2, rows: 2 } }, [T('Text', '{Name}')], { headers: ['Name'], rows: Array.from({ length: 9 }, (_, i) => ['n' + i]) }]);
run('errors still planned', jobOf(base()), { shapes: stills }, [{ count: 2 }, [T('Text', '{Missing}')], null]);
run('stills with bad shapes', jobOf(base()), { shapes: [null, { layer: 'Cut' }, { layer: 'Cut', loops: [[{ x: 0, y: 0 }]] }, ...stills] }, [{ count: 2 }, TX, null]);
run('gap zero', jobOf(base()), { shapes: stills }, [{ copies: { cols: 2, rows: 2, gapX: 0, gapY: 0 }, count: 4 }, TX, null]);
process.stdout.write(JSON.stringify(out) + '\n');
