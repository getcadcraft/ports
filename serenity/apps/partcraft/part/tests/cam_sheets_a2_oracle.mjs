// Oracle for the pure parts of cam-sheets.js (PartCraft 0.17.0), run unchanged under node: loopToPrims, bboxExact, layerTexts.
//   node tests/cam_sheets_a2_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_sheets_a2_oracle.json
import { start } from './cam_a2_lib.mjs';
const { run, copy, rnd, finish } = await start(import.meta, process.argv);
const S = await copy('cam-sheets.js', 'bboxExact, layerTexts');
const loops = {
  rect: [{ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 10, y: 5 }, { x: 0, y: 5 }],
  bulged: [{ x: 0, y: 0, b: 0.5 }, { x: 10, y: 0 }, { x: 10, y: 5, b: -0.3 }, { x: 0, y: 5 }],
  semi: [{ x: 0, y: 0, b: 1 }, { x: 10, y: 0, b: 1 }],
  tiny: [{ x: 0, y: 0, b: 0.2 }, { x: 0, y: 1e-10 }, { x: 5, y: 5 }],
  dup: [{ x: 1, y: 1 }, { x: 1, y: 1 }, { x: 4, y: 1 }, { x: 4, y: 3 }],
  one: [{ x: 1, y: 1 }], empty: [],
  zeroB: [{ x: 0, y: 0, b: 0 }, { x: 3, y: 0, b: 1e-13 }, { x: 3, y: 3, b: 2 }],
  big: [{ x: 0, y: 0, b: -4 }, { x: 100, y: 0, b: 0.01 }, { x: 100, y: 50 }],
};
for (let c = 0; c < 12; c++) loops['r' + c] = Array.from({ length: 3 + (c % 6) }, () => ({ x: Math.round(rnd() * 400) / 4, y: Math.round(rnd() * 400) / 4, ...(rnd() < 0.5 ? { b: Math.round((rnd() * 4 - 2) * 100) / 100 } : {}) }));
for (const [name, l] of Object.entries(loops)) run('loopToPrims', { name, l }, () => S.loopToPrims(l));
run('bboxExact', { names: Object.keys(loops) }, () => Object.values(loops).filter((l) => l.length).map((l) => S.bboxExact([l])));
run('bboxExact', { names: ['rect+bulged'] }, () => S.bboxExact([loops.rect, loops.bulged]));
run('bboxExact', { names: [] }, () => S.bboxExact([]));
const dxf = (...ents) => ents.map((e) => ['0', e.type, '8', e.layer, '10', String(e.x), '20', String(e.y), '1', e.s].join('\n')).join('\n') + '\n0\nEOF\n';
const sample = dxf({ type: 'TEXT', layer: 'LABELS', x: 5, y: 3.5, s: 'P1' }, { type: 'MTEXT', layer: 'labels', x: 12.25, y: -1, s: 'P2' }, { type: 'LINE', layer: 'LABELS', x: 1, y: 1, s: 'no' }, { type: 'TEXT', layer: 'OTHER', x: 0, y: 0, s: 'x' }, { type: 'TEXT', layer: 'LABELS', x: 'abc', y: '', s: ' padded ' });
const cases = { sample, crlf: sample.replace(/\n/g, '\r\n'), cr: sample.replace(/\n/g, '\r'), empty: '', junk: 'hello\nworld', stop: '0\nTEXT\n8\nLABELS\nxx\nyy\n10\n3\n', odd: '0\nTEXT\n8\nLABELS\n10\n7\n20', trailing: sample + '  \n', tail: '0\nTEXT\n8\nLABELS\n1\nend', num: '  0  \n TEXT \n 8 \n LABELS \n 10 \n 1e2 \n 20 \n -.5 \n 1 \n a b \n', signs: '+0\nTEXT\n8\nLABELS\n010\n3\n' };
for (const [name, text] of Object.entries(cases)) for (const layer of ['LABELS', 'OTHER', 'NONE']) run('layerTexts', { name, text, layer }, () => S.layerTexts(text, layer));
finish();
