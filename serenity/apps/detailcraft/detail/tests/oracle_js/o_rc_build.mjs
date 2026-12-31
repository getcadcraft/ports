// DC_APP=<0.17.0 app folder> DC_KEYONLY=1 node --import ./reg.mjs o_rc_build.mjs <out.json>   (writes data/rc_build_017_oracle.json)
// rc-detail.js cleanRc + rcBuild of 0.17.0 (t returns the key): a column on a footing's starters, a beam, a slab with a mesh layer, edge bars and an opening,
// a wall with an opening, and one loose bar on a host.
import fs from 'node:fs';
import path from 'node:path';
const A = path.resolve((process.env.DC_APP || './app').replace(/\/?$/, '/'));
const Rd = await import(path.join(A, 'rc-detail.js'));
const J = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v, (k, x) => (typeof x === 'number' && !isFinite(x) ? '@nan' : x)));
const raw = {"settings":{"code":"aci","fc":28,"fy":420,"stock":12000,"lapClass":"B","colLap":"compression","exposure":"interior"},"elements":[{"id":"c1","kind":"column","name":"C1","x":0,"y":0,"z0":0,"z1":3000,"w":400,"d":400},{"id":"b1","kind":"beam","name":"B1","a":[0,0,3000],"b":[6000,0,3000],"w":300,"h":600,"top":{"bar":"#6","n":2},"bot":{"bar":"#7","n":3},"stir":{"bar":"#3","hook":135,"s":250,"ends":{"len":1200,"s":125},"first":50}},{"id":"s1","kind":"slab","name":"S1","x":0,"y":0,"z":3200,"L":6000,"B":4500,"t":200,"edges":{"on":true,"bar":"#4","s":400},"open":[{"x":500,"y":-300,"w":900,"h":900}],"mesh":{"bottom":{"type":{"name":"M1","dL":6,"dC":6,"pL":200,"pC":200}}}},{"id":"w1","kind":"wall","name":"","a":[0,0],"b":[8000,0],"z0":0,"z1":3000,"t":250,"cover":25,"faces":2,"open":[{"at":1000,"sill":900,"w":1200,"h":1500}],"top":"splice","trim":{"bar":"Ø12.5"}}],"loose":[{"id":"x1","pts":[[0,0,0],[1000,0,0]],"db":12.7,"rc":50,"host":{"guid":"G1","cls":"IfcBeam","name":"B9"}}]};
const rc = Rd.cleanRc(raw);
const state = { rc, footings: [{ id: 'f1', x: 0, y: 0, top: 0, L: 300, B: 300, rotation: 0, starters: { on: true, bar: '#8', projection: 600 } }] };
const rb = Rd.rcBuild(state);
fs.writeFileSync(process.argv[2], JSON.stringify({ raw, items: J(rb.items), loose: J(rb.loose), schedule: J({ ...rb.schedule, byElement: Object.fromEntries(rb.schedule.byElement) }), mesh: J(rb.mesh), settings: J(rb.settings), labels: J([...rb.labels]), byIdKeys: [...rb.byId.keys()] }));
