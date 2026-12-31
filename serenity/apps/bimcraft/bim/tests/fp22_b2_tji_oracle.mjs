// Node oracle for tji-table.js (BimCraft 0.17.0). The tables are made up for the test (not a maker's numbers). Writes data/fp22_b2_tji_oracle.json:
//   node tests/fp22_b2_tji_oracle.mjs tests/data <bimcraft-0.17.0 release folder>
import { imp, run, save } from './fp22_b2_lib.mjs';
const T = await imp('tji-table.js');
const parse = (input) => {
  const r = T.parseTjiTable(input);
  if (r.ok) r.table = { ...r.table, rows: r.table.rows.map((x) => ({ ...x, spans: [...x.spans].map(([k, l]) => [k, l]) })) };
  return r;
};
const imperial = { format: 'cadcraft-tji-table', version: 1, manufacturer: 'Acme', product: 'Joists', edition: '2024', source: 'made-up, page 1', units: 'imperial', example: true,
  cases: [{ id: 'A', live: 40, dead: 10, deflection: 'L/480', bearing: 1.75, note: 'n' }, { id: 'B', live: 30, dead: 10, deflection: 'L/360', bearing: 3.5 }],
  rows: [{ series: 'S2', depth: 11.875, spans: { A: { 16: '17-6', 19.2: '16-0', 24: '14-3 1/2' }, B: { 16: 19, 24: '15-0' } } }, { series: 'S1', depth: 9.5, label: 'Nine and a half', spans: { A: { 16: '15-6', 19.2: 14.25, 24: '12-6' } } },
    { series: 'S3', depth: 9.5, spans: { A: { 16: '15-0', 24: '12-0' } } }, { series: 'S4', depth: 14, spans: { A: { 12: '25-0', 16: '22-6.5', 24: '18' } } }] };
const metric = { format: 'cadcraft-tji-table', version: 1, manufacturer: ' Metric Co ', product: '', edition: 'v2', source: 'src', units: 'metric', cases: [{ id: 'K1', live: 1.9, dead: 0.5, deflection: 'L/360', bearing: 45 }],
  rows: [{ series: 'M', depth: 241, spans: { K1: { 400: 5.2, 600: '4.4' } } }, { series: 'N', depth: 302, label: 'N302', spans: { K1: { 400: 6.1, 600: 5.3 } } }] };
const csv = `# manufacturer = CsvCo\n# product = Beams\n# edition = 3\n# source = the document, p. 4\n# units = imperial\n# example = yes\n# case = A; 40; 10; L/480; 1.75\n# case = B; 30; 10; L/360\n# note = ignored\nseries,depth,case,spacing,span\nS1,9.5,A,16,15-6\nS1,9.5,A,24,12-6\nS1,9.5,B,16,16-0\nS2,11.875,A,16,17-6\nS2,11.875,A,24,14-0\n`;
const csvCRLF = csv.replace(/\n/g, '\r\n');
const csvMetric = `# manufacturer = M\n# edition = 1\n# source = s\n# units = metric\n# case = X; 1.9; 0.5; L/360; 45\nseries,depth,case,spacing,span\nQ,241,X,400,5.2\nQ,241,X,600,4.4\n`;
const tables = { imperial, metric, csv, csvCRLF, csvMetric, jsonText: JSON.stringify(imperial), jsonSpaced: '  ' + JSON.stringify(metric) + '\n' };
const clone = (o) => JSON.parse(JSON.stringify(o));
const mut = (f) => { const o = clone(imperial); f(o); return o; };
const broken = { notObject: 5, nul: null, arr: [], wrongFormat: { format: 'x' }, badJson: '{nope', empty: '', version2: mut((o) => { o.version = 2; }), noVersion: mut((o) => { delete o.version; }), versionStr: mut((o) => { o.version = '1'; }), noMaker: mut((o) => { o.manufacturer = '  '; delete o.edition; delete o.source; }),
  units: mut((o) => { o.units = 'feet'; }), noCases: mut((o) => { o.cases = []; }), casesNotArray: mut((o) => { o.cases = 'x'; }), dupCase: mut((o) => { o.cases.push({ id: 'A' }); }), blankCase: mut((o) => { o.cases.push({ id: ' ' }, null, 5); }), noRows: mut((o) => { o.rows = []; }),
  badRow: mut((o) => { o.rows.push({ series: '', depth: 5, spans: {} }, { series: 'X', depth: -1 }, null, { series: 'Y', depth: 'abc', spans: {} }, { series: 'Z', depth: 10, spans: {} }); }), unknownCase: mut((o) => { o.rows[0].spans.ZZ = { 16: 10 }; }),
  badSpan: mut((o) => { o.rows[0].spans.A.xx = '10'; o.rows[0].spans.A[28] = 'abc'; o.rows[0].spans.A[30] = -3; o.rows[0].spans.A[32] = '15-'; o.rows[0].spans.A[''] = 4; }), spansNull: mut((o) => { o.rows[0].spans = null; }), bySpNull: mut((o) => { o.rows[0].spans.A = null; }),
  exampleStr: mut((o) => { o.example = 'true'; }), numericStrings: mut((o) => { o.rows[1].depth = ' 9.5 '; o.cases[0].live = '40'; o.cases[0].bearing = 'x'; o.cases[1].bearing = null; o.cases[1].note = 5; }), csvOddHeader: '# manufacturer = A\n# edition = 1\n# source = s\n# units = imperial\n# case = A;1;2;L/1;3\nSeries , DEPTH,Case,Spacing,SPAN\nS,10,A,16,10-0\nS,10,A,24\n\n',
  csvNoCases: '# manufacturer = A\nseries,depth,case,spacing,span\n', csvFormatOverride: '# format = other\n# manufacturer = A\n', csvCasesShort: '# manufacturer = A\n# edition = 1\n# source = s\n# units = imperial\n# case = ;1\n# case = A\n# case = B;;;;\nseries,depth,case,spacing,span\nS,10,A,16,10-0\nS,10,B,16,10-0\n',
  csvLineBreak: '# manufacturer = A\u2028b\n# edition = 1\n# source = s\n# units = imperial\n# case = A;1;2;L/1;3\nseries,depth,case,spacing,span\nS,10,A,16,10-0\n', csvKeys: '#manufacturer=A\n#   edition   =   1  \n# source = s\n# UNITS = Imperial\n# units = imperial\n#nokey\n# 1x = no\n# case = A;1;2;L/1;3\nseries,depth,case,spacing,span\nS,10,A,16,10-0\n' };
const all = { ...tables, ...broken };
const T0 = (name) => (name === null ? null : all[name]);
for (const name of Object.keys(all)) run('parseTjiTable', [name], (n) => parse(all[n]));
const cases = [undefined, 'A', 'B', 'K1', 'zz'];
const spans = [0, 3000, 4500, 5000, 5400, 8000, 1e9, -5];
const spacings = [400, 406.4, 405, 390, 487.68, 609.6, 300, 304.8, 0, 350];
const pk = (n, o) => { const r = n === null ? null : T.parseTjiTable(all[n]); return T.pickTji(r && r.ok ? r.table : null, o); };
for (const t of ['imperial', 'metric', 'csv', 'csvMetric']) for (const c of cases) for (const sp of spacings) { const m = t === 'metric' || t === 'csvMetric'; const S = m ? [3000, 5500, 9000] : [3000, 5000, 6000, 8000]; for (const span of S.slice(0, sp === 400 || sp === 406.4 ? 3 : 1)) run('pickTji', [t, { span, spacing: sp, caseId: c }], pk); }
for (const span of spans) run('pickTji', ['imperial', { span, spacing: 406.4, caseId: 'A' }], pk);
run('pickTji', ['imperial', undefined], pk); run('pickTji', ['imperial', {}], pk); run('pickTji', [null, { span: 1, spacing: 1 }], pk); run('pickTji', ['wrongFormat', { span: 1, spacing: 1 }], pk);
const mx = (n, size, sp, c) => { const r = n === null ? null : T.parseTjiTable(all[n]); return T.tjiMaxSpan(r && r.ok ? r.table : null, size, sp, c); };
for (const t of ['imperial', 'metric', 'csv']) for (const size of ['Nine and a half', 'S2 11.875 in', 'S3 9.5 in', 'N302', 'M 241 mm', 'zz']) for (const [sp, c] of [[406.4, 'A'], [609.6, 'A'], [400, 'K1'], [600, 'K1'], [406.4, undefined], [500, 'A']]) run('tjiMaxSpan', [t, size, sp, c], mx);
run('tjiMaxSpan', [null, 'x', 1, 'A'], mx);
const as = (n, c) => T.tjiAssumptions(T.parseTjiTable(all[n]).table, c);
for (const t of ['imperial', 'metric', 'csv', 'csvMetric']) for (const c of cases) run('tjiAssumptions', [t, c], as);
const W = (k, f) => k + (f ? JSON.stringify(f) : '');
const st = (n, c) => T.tjiStatement(T.parseTjiTable(all[n]).table, c, W);
for (const t of ['imperial', 'metric', 'csv', 'csvMetric', 'numericStrings']) for (const c of cases) run('tjiStatement', [t, c], st);
const active = (ops) => {
  const log = []; const seen = [];
  const un = T.onActiveTji((a) => seen.push(a ? a.caseId : null));
  log.push(T.activeTji(), T.activeTjiKey());
  for (const o of ops) {
    if (o.op === 'set') { const r = T.parseTjiTable(o.table ? all[o.table] : null); T.setActiveTji(o.table ? (r.ok ? r.table : null) : null, o.c); }
    if (o.op === 'off') un();
    const a = T.activeTji();
    log.push({ case: a ? a.caseId : null, id: a ? a.table.id : null, key: T.activeTjiKey(), seen: [...seen] });
  }
  un(); T.setActiveTji(null); return log;
};
run('active', [[{ op: 'set', table: 'imperial' }, { op: 'set', table: 'imperial', c: 'B' }, { op: 'set', table: 'metric', c: '' }, { op: 'off' }, { op: 'set', table: 'csv', c: 'A' }, { op: 'set' }]], active);
save('fp22_b2_tji_oracle.json', { tables: all });
