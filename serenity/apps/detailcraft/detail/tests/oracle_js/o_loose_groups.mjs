// DC_APP=<0.17.0 app folder> DC_KEYONLY=1 node --import ./reg.mjs o_loose_groups.mjs <out.json>   (writes data/loose_groups_017_oracle.json)
// rc-detail.js looseGroups of 0.17.0: loose bars that share a mark and host, a bar with too few points, curved bars with radii of their own, bars out of plane.
import fs from 'node:fs';
import path from 'node:path';
const A = path.resolve((process.env.DC_APP || './app').replace(/\/?$/, '/'));
const Rd = await import(path.join(A, 'rc-detail.js'));
const J = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v));
const list = [{"id":"x1","bar":"#4","pts":[[0,0,0],[1000,0,0]],"rc":0,"mark":"1","host":{"guid":"g1","name":"H1"}},{"id":"x2","bar":"#4","pts":[[0,0,0],[1000,0,0]],"rc":0,"mark":"1","host":{"guid":"g1","name":"H1"}},{"id":"x3","bar":"Ø10","pts":[[0,0,0],[0,0,500],[400,0,500]],"rc":50,"mark":"","host":null},{"id":"x4","bar":"zz","pts":[[0,0,0]],"rc":0},{"id":"x5","bar":"#5","pts":[[0,0,0],[300,0,0],[300,300,0],[0,300,0],[0,600,0]],"rc":40},{"id":"x6","bar":"#5","pts":[[0,0,0],[300,0,0],[300,300,0],[0,300,0],[0,600,0]],"rc":40,"radii":[60,80,40]},{"id":"x7","bar":"#5","pts":[[0,0,0],[300,0,0],[300,300,0],[300,300,400]],"rc":40},{"id":"x8","bar":"#5","pts":[[0,0,0],[300,0,0],[300,300,0],[300,300,400]],"rc":40},{"id":"x9","bar":"#6","pts":[[0,0,0],[300,0,0],[450,150,0],[450,450,0]],"rc":50,"mark":"k","host":{"guid":"","name":"N"}},{"id":"x10","bar":"#5","pts":[[0,0,0],[300,0,0],[300,300,0],[600,300,100]],"rc":40}];
fs.writeFileSync(process.argv[2], JSON.stringify({ list, groups: J(Rd.looseGroups(list)) }));
