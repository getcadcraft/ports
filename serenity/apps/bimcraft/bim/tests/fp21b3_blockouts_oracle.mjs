// Node oracle for beam-blockouts.js (BimCraft 0.17.0):  node tests/fp21b3_blockouts_oracle.mjs <out-dir> <release folder>
import path from 'node:path'; import fs from 'node:fs';
import { boot, clean, thrown } from './fp21b3_lib.mjs';
const B = await boot(process.argv[3]);
const BO = await B.imp('beam-blockouts.js');
const t = (f) => { try { return clean(f()); } catch (e) { return { threw: thrown(e) }; } };
const rect = (w, d) => ({ width: w, depth: d, loops: [[[-w / 2, -d / 2], [w / 2, -d / 2], [w / 2, d / 2], [-w / 2, d / 2]]] });
const ibeam = { width: 200, depth: 400, loops: [[[-100, -200], [100, -200], [100, -180], [8, -180], [8, 180], [100, 180], [100, 200], [-100, 200], [-100, 180], [-8, 180], [-8, -180], [-100, -180]]] };
const hollow = { width: 200, depth: 300, loops: [[[-100, -150], [100, -150], [100, 150], [-100, 150]], [[-80, -130], [-80, 130], [80, 130], [80, -130]]] };
const secs = { rect: rect(300, 500), ibeam, hollow };
const beams = { straight: { len: 6000, bulge: 0, endRise: 0 }, curved: { len: 6000, bulge: 0.2, endRise: 0 }, sloped: { len: 6000, bulge: 0, endRise: 200 }, short: { len: 300, bulge: 0, endRise: 0 } };
const lists = {
  none: [], one: [{ along: 3000, length: 400, width: 200 }], deep: [{ along: 1500, length: 300, width: 150, depth: 200, across: 20, down: 100 }],
  ends: [{ along: 0, length: 400, width: 100 }, { along: 6000, length: 600, width: 100, across: -30 }], mixed: [{ along: 3000, length: 400, width: 200 }, { along: 1000, length: 200, width: 100, depth: 150, down: 50, across: 40 }],
  small: [{ along: 3000, length: 5, width: 200 }], smallW: [{ along: 3000, length: 50, width: 5 }], smallD: [{ along: 3000, length: 50, width: 50, depth: 5 }], off: [{ along: 9000, length: 100, width: 100 }], outside: [{ along: 3000, length: 100, width: 100, across: 400 }],
  outsideDeep: [{ along: 3000, length: 100, width: 100, depth: 50, down: 900 }], messy: [{ along: '3000', length: 'x', width: 200, depth: -5, down: -3, across: null }], over: Array.from({ length: 25 }, (_, i) => ({ along: 100 + i * 200, length: 100, width: 100 })),
  web: [{ along: 3000, length: 300, width: 40, across: 0 }], hole: [{ along: 3000, length: 300, width: 100, across: 0 }],
};
const out = { clean: [], boxes: [], removed: [], mirror: [], text: [], from: [], clear: [] };
for (const [bn, beam] of Object.entries(beams)) for (const [sn, sec] of Object.entries(secs)) for (const [ln, list] of Object.entries(lists)) {
  out.clean.push({ bn, sn, ln, beam, sec, list, r: t(() => BO.cleanBlockouts(list, beam, sec)), r2: t(() => BO.cleanBlockouts(list, beam, sec, [0])) });
  out.boxes.push({ beam, sec, list, r: t(() => BO.blockoutBoxes(beam, list, sec)) });
  out.removed.push({ beam, sec, list, r: t(() => BO.removedVolume(beam, list, sec)), r2: t(() => BO.removedVolume(beam, list, sec, [[0, 2000], [2500, 1500]])) });
}
for (const [ln, list] of Object.entries(lists).filter(([k]) => k !== 'messy')) {
  out.mirror.push({ list, r: t(() => BO.mirrorBlockouts(list)) });
  out.text.push({ list, r: t(() => BO.blockoutsText(list, (v) => Math.round(v / 25.4 * 1e6) / 1e6)) });
}
for (const [tx, k] of [['3000,400,200,0,0,0;1000,200,100,150,40,50', 1], ['1,2,3,4,5,6', 25.4], ['', 1], ['1,2,3;4,5,6,7,8,9', 1], ['a,b,c,d,e,f', 1], ['1.2345678,2,3,4,5,6;;', 0.5], [Array.from({ length: 30 }, (_, i) => `${i},1,1,0,0,0`).join(';'), 1]]) out.from.push({ tx, k, r: t(() => BO.blockoutsFromText(tx, k)) });
const cols = [{ shape: 'round', at: [3000, 0], width: 200 }, { shape: 'rect', at: [3000, 20], width: 200, depth: 100, angle: 0 }, { shape: 'rect', at: [3000, 0], width: 100, depth: 100, angle: 45 }, { shape: 'rect', at: [100, 0], width: 100, depth: 100 }, { shape: 'round', at: [3000, 500], width: 100 }];
for (const c of cols) for (const [ln, list] of Object.entries(lists)) out.clear.push({ c, ln, list, r: t(() => BO.columnClear([0, 0], [6000, 0], c, list.map((b) => ({ along: 0, length: 0, width: 0, depth: 0, across: 0, down: 0, ...b })), 500)), r0: t(() => BO.columnClear([0, 0], [0, 0], c, list, 500)) });
fs.writeFileSync(path.join(process.argv[2], 'fp21b3_blockouts_oracle.json'), JSON.stringify(out));
console.log('ok', JSON.stringify(out).length, out.clean.filter((x) => x.r.threw).length);
