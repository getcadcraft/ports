// node --import ./reg.mjs o_live_session.mjs ../data/live_session_oracle.json   (DC_APP = the DetailCraft 0.17.0 app folder)
// live-session.js leaveSession of 0.17.0 with clients that log what is called on them: none, over, host, host whose end() throws, guest, role missing.
import fs from 'node:fs';
import path from 'node:path';
const A = path.resolve((process.env.DC_APP || './app').replace(/\/?$/, '/'));
const { leaveSession } = await import(path.join(A, 'live-session.js'));
const mk = (o, log) => ({ ...o, end() { log.push('end'); if (o.throws) throw new Error('not connected'); }, leave() { log.push('leave'); } });
const cases = [];
for (const [name, o] of [['none', null], ['over', { final: true, role: 'host' }], ['host', { final: false, role: 'host' }], ['host throws', { final: false, role: 'host', throws: true }], ['guest', { final: false, role: 'guest' }], ['no role', { final: false }], ['final unset', { role: 'host' }]]) {
  const log = [];
  const r = leaveSession(o === null ? null : mk(o, log));
  cases.push({ name, o, r, log });
}
fs.writeFileSync(process.argv[2], JSON.stringify(cases));
