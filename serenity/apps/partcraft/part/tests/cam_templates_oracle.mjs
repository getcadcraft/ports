// Oracle for cam-templates.js (PartCraft 0.17.0), run unchanged under node with a mock localStorage.
//   node tests/cam_templates_oracle.mjs /path/to/apps-src/partcraft-0.17.0/app tests/data/cam_templates_oracle.json
import { start } from './cam_a2_lib.mjs';
const { run, imp, finish } = await start(import.meta, process.argv);
const K = await imp('cam-copy.js'); const C = await imp('cam.js'); const T = await imp('cam-tools.js'); const M = await imp('cam-templates.js');
const mkStudy = () => {
  const s = C.newStudy();
  s.tools = [T.newTool('flat', { id: 'ta', number: 1, d: 6 }), T.newTool('drill', { id: 'tb', number: 2, d: 5 })];
  const face = { name: 'f1.top', at: [1, 2, 3] };
  s.ops = [C.newOp('pocket', { id: 'p1', name: 'Pocket 1', tool: 'ta', geo: { faces: [face], edges: [] }, params: { tabAt: [[1, 2]], startAt: [1, 1] } }),
    C.newOp('drill', { id: 'd1', name: 'Drill 1', tool: 'tb', geo: { faces: [], edges: [] } })];
  return s;
};
const study = mkStudy();
const pk = K.copyOps(study, ['p1', 'd1'], 'src', [0, 0, 0, 1, 1, 1]);
study.setup.sides = { about: 'x', pinTool: 'tb', pins: [[1, 2]] };
const pkSetup = K.copySetup(study, 'whole', null);
const mock = (init, { limit = null, off = false } = {}) => {
  const m = new Map(init || []);
  const size = (skip) => [...m].reduce((a, [k, v]) => a + (k === skip ? 0 : Buffer.byteLength(k) + Buffer.byteLength(v)), 0);
  return { m, getItem(k) { if (off) throw new Error('off'); return m.has(k) ? m.get(k) : null; },
    setItem(k, v) { if (off) throw new Error('off'); if (limit !== null && size(k) + Buffer.byteLength(k) + Buffer.byteLength(v) > limit) throw new Error('full'); m.set(k, v); } };
};
const P = { pk, pkSetup };
run('fixtures', {}, () => P);
const resolve = (a) => (a && typeof a === 'object' && a.$rep ? a.$rep[0].repeat(a.$rep[1]) : a && typeof a === 'object' && a.$p ? P[a.$p] : a && typeof a === 'object' && a.$entry ? { name: a.$entry, packet: P[a.$p2] } : a);
// scenario: {init: [[k, v]], opts, steps: [[f, ...args]]}; the store is the last argument of the step
const scenario = (name, init, opts, steps) => run('scenario', { name, init, opts, steps }, () => {
  const st = mock(init, opts);
  const res = steps.map(([f, ...a]) => {
    const args = a.map(resolve);
    try {
      switch (f) {
        case 'templateName': return M.templateName(...args);
        case 'saved': return M.savedTemplates(st);
        case 'save': return M.saveTemplate(args[0], args[1], st, args[2] || {});
        case 'rename': return M.renameTemplate(args[0], args[1], st);
        case 'delete': return M.deleteTemplate(args[0], st);
        case 'export': return M.exportTemplate(args[0]);
        case 'import': return M.importTemplate(args[0], args[1], st);
        case 'savedNull': return M.savedTemplates(null);
        case 'saveNull': return M.saveTemplate(args[0], args[1], null);
        case 'bare': return M.bare(args[0]);
        default: throw new Error('?');
      }
    } catch (e) { return { thrown: e.message }; }
  });
  return { res, store: [...st.m] };
});
for (const s of ['', '  ', 'A  b\tc', 'x'.repeat(100), 'a\u0001b\u007fc', '  Ünï  Çode ', 'a\u00a0b\u2003c', null, undefined, 0, 12, true, 'y'.repeat(79) + ' z', 'ABC']) scenario('name', [], {}, [['templateName', s]]);
scenario('empty', [], {}, [['saved'], ['savedNull'], ['saveNull', 'x', { $p: 'pk' }]]);
scenario('basic', [], {}, [['save', 'First', { $p: 'pk' }], ['save', 'first', { $p: 'pk' }], ['save', 'FIRST', { $p: 'pkSetup' }, { replace: true }], ['saved'], ['save', '', { $p: 'pk' }], ['save', 'E', { ops: [] }], ['save', 'Second', { $p: 'pkSetup' }], ['rename', 'second', 'Third'], ['rename', 'nobody', 'x'], ['rename', 'Third', ''], ['rename', 'Third', 'first'], ['rename', 'Third', 'THIRD'], ['delete', 'third'], ['delete', 'third'], ['saved']]);
scenario('export', [], {}, [['save', ' Spaced   name ', { $p: 'pkSetup' }], ['saved'], ['export', { $entry: 'My  tpl', $p2: 'pk' }]]);
const _unused = 0;
const exported = (name, packet) => M.exportTemplate({ name, packet });
const file = (o) => JSON.stringify(o);
const good = exported('Shared', pk);
scenario('import', [], {}, [['import', good, 'fallback'], ['import', good, 'fallback'], ['import', good, 'fallback'], ['saved'],
  ['import', file({ format: 'partcraft-cam-template', version: 1, packet: pk }), 'From file'], ['import', file({ format: 'partcraft-cam-template', version: 1, packet: pk }), ''],
  ['import', file({ format: 'partcraft-cam-template', version: 1, name: 'z'.repeat(90), packet: pk }), 'f'], ['import', file({ format: 'partcraft-cam-template', version: 1, name: 'z'.repeat(90), packet: pk }), 'f'],
  ['import', 'not json', 'f'], ['import', 'null', 'f'], ['import', '[]', 'f'], ['import', file({ format: 'x', version: 1 }), 'f'], ['import', file({ format: 'partcraft-cam-template', version: 2, packet: pk }), 'f'],
  ['import', file({ format: 'partcraft-cam-template', version: '1', packet: pk }), 'f'], ['import', file({ format: 'partcraft-cam-template', version: 1, packet: { kind: 'other' } }), 'f'],
  ['import', file({ format: 'partcraft-cam-template', version: 1 }), 'f'], ['import', { $rep: ['x', 2.5 * 1024 * 1024 + 1] }, 'f']]);
// damaged stores
const stored = (names) => JSON.stringify({ version: 1, templates: names.map((n) => ({ name: n, packet: pk })) });
scenario('broken', [['partcraft.camtemplates', 'garbage']], {}, [['saved'], ['save', 'New', { $p: 'pk' }], ['saved']]);
scenario('brokenNull', [['partcraft.camtemplates', 'null']], {}, [['saved'], ['save', 'New', { $p: 'pk' }]]);
scenario('noTemplates', [['partcraft.camtemplates', '{"version":1}']], {}, [['saved'], ['save', 'New', { $p: 'pk' }]]);
scenario('emptyRaw', [['partcraft.camtemplates', '']], {}, [['saved'], ['save', 'New', { $p: 'pk' }]]);
scenario('badEntries', [['partcraft.camtemplates', JSON.stringify({ version: 1, templates: [null, 5, { name: '', packet: pk }, { name: 'NoPacket' }, { name: 'Bad', packet: { kind: 'x' } }, { name: 'Good', packet: pk }, { name: 'Bad', packet: pk }] })]], {},
  [['saved'], ['save', 'bad', { $p: 'pk' }], ['rename', 'Bad', 'Renamed'], ['delete', 'NoPacket'], ['delete', 'Good'], ['saved']]);
scenario('full', [['partcraft.camtemplates', stored(Array.from({ length: 100 }, (_, i) => 'T' + i))]], {}, [['save', 'More', { $p: 'pk' }], ['save', 'T5', { $p: 'pk' }], ['save', 'T5', { $p: 'pk' }, { replace: true }]]);
scenario('storageFull', [], { limit: 50 }, [['save', 'A', { $p: 'pk' }], ['saved']]);
scenario('storageFullBroken', [['partcraft.camtemplates', 'garbage']], { limit: 40 }, [['save', 'A', { $p: 'pk' }]]);
scenario('storageOff', [], { off: true }, [['saved'], ['save', 'A', { $p: 'pk' }], ['rename', 'A', 'B'], ['delete', 'A'], ['import', good, 'f']]);
scenario('bare', [], {}, [['bare', { $p: 'pkSetup' }], ['bare', { $p: 'pk' }]]);
run('tooBig', {}, () => { const st = mock([]); const big = { ...pk, from: 'x', ops: pk.ops.map((o) => ({ ...o, name: 'n'.repeat(2.5 * 1024 * 1024) })) }; try { return M.saveTemplate('big', big, st); } catch (e) { return { thrown: e.message }; } });
finish();
