// Node oracle for drawing-revtable.js (0.17.0): readRevTable and revColumns.
//   node tests/oracle_js/drawing_revtable.mjs <partcraft-0.17.0>/app > tests/data/drawing_revtable_oracle.json
import { pathToFileURL } from "node:url";
import path from "node:path";
const appDir = path.resolve(process.argv[2] || ".");
const imp = (f) => import(pathToFileURL(path.join(appDir, f)).href);
const jn = (v) => JSON.parse(JSON.stringify(v, (k, x) => (typeof x === "number" && !Number.isFinite(x) ? (Number.isNaN(x) ? "NaN" : x > 0 ? "Inf" : "-Inf") : x === undefined ? null : x)));
const tryit = (f) => { try { return { r: jn(f()) }; } catch (e) { return { threw: String(e.message) }; } };
const R = await imp('drawing-revtable.js');
const raws = [null, undefined, 0, 'x', [], {}, { cols: [] }, { cols: 'x' }, { cols: [{ k: 'rev' }] }, { cols: [{ k: 'desc' }] }, { cols: [{ k: 'rev' }, { k: 'rev' }] }, { cols: [{ k: 'rev' }, { k: 'zz' }] },
  { cols: [{ k: 'rev' }, { k: 'desc' }, { k: 'date' }, { k: 'by' }] }, { cols: [{ k: 'by' }, { k: 'date' }, { k: 'desc' }, { k: 'rev' }] }, { cols: [{ k: 'rev' }, { k: 'desc' }, { k: 'date' }, { k: 'by' }, { k: 'rev' }] },
  { cols: [{ k: 'rev', head: 'R' }] }, { cols: [{ k: 'rev', head: '' }] }, { cols: [{ k: 'rev', head: 5 }] }, { cols: [{ k: 'rev', head: 'x'.repeat(24) }] }, { cols: [{ k: 'rev', head: 'x'.repeat(25) }] }, { cols: [{ k: 'rev', head: 'a\u0001b' }] }, { cols: [{ k: 'rev', head: 'a\u0085b' }] }, { cols: [{ k: 'rev', head: 'a\u00a0b' }] }, { cols: [{ k: 'rev', head: '\ud83d\ude00'.repeat(12) }] }, { cols: [{ k: 'rev', head: '\ud83d\ude00'.repeat(13) }] },
  { cols: [{ k: 'rev', w: 4 }, { k: 'desc', w: 120 }] }, { cols: [{ k: 'rev', w: 3.9 }] }, { cols: [{ k: 'rev', w: 120.1 }] }, { cols: [{ k: 'rev', w: '9' }] }, { cols: [{ k: 'rev', w: null }] }, { cols: [{ k: 'rev', w: NaN }] }, { cols: [{ k: 'rev', head: null }] },
  { cols: [null] }, { cols: [{ k: 'rev', extra: 1 }] }, { cols: [{ k: 'rev' }, [], { k: 'by' }] }, { cols: { length: 1, 0: { k: 'rev' } } }, [{ k: 'rev' }]];
const out = { read: [], cols: [] };
for (const r of raws) out.read.push({ raw: jn(r ?? null), undef: r === undefined, r: jn(R.readRevTable(r)) });
const tables = [undefined, null, ...raws.map((r) => R.readRevTable(r)).filter(Boolean), { cols: [{ k: 'rev', w: 60 }, { k: 'desc', w: 90 }, { k: 'date', w: 60 }, { k: 'by', w: 60 }] }, { cols: [{ k: 'rev', w: 100 }, { k: 'date', w: 100 }] }, { cols: [{ k: 'desc' }] }, { cols: [{ k: 'rev', head: 'N' }, { k: 'desc', head: 'Text', w: 30 }] }];
for (const t of tables) for (const [W, m] of [[420, 10], [297, 10], [210, 5], [210, 0], [100, 10], [60, 10], [50, 5], [420, 25], [30, 30]]) out.cols.push({ t: jn(t ?? null), undef: t === undefined, W, m, r: jn(R.revColumns(t, W, m)) });
out.consts = { keys: R.REV_KEYS, widths: R.REV_WIDTHS, head: R.REV_HEAD_MAX, wmin: R.REV_W_MIN, wmax: R.REV_W_MAX };
console.log(JSON.stringify(out));
