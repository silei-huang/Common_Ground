import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp, readFile, writeFile, rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';

const dir = await mkdtemp(join(tmpdir(), 'cg-linked-damage-integration-'));
const config = flatBattleFixture(JSON.parse(await readFile('server/config/battle.json', 'utf8')));
Object.assign(config, {test_deck: Array(5).fill('linked_damage'), mana_initial: 10,
  mana_regen_interval: 1e12, player_max_health: 2000, player_attack_range: 1});
config.test_card_levels.linked_damage = 18;
const path = join(dir, 'battle.json');
await writeFile(path, JSON.stringify(config));
const port = process.env.CG_TEST_LEASED_PORT ? Number(process.env.CG_TEST_LEASED_PORT) : await new Promise(resolve => {
  const s = net.createServer().listen(0, '127.0.0.1', () => {
    const p = s.address().port; s.close(() => resolve(p));
  });
});
const server = spawn('server/target/debug/common-ground-server', [], {
  env: {...process.env, CG_SERVER_PORT: String(port), CG_BATTLE_CONFIG: path},
  stdio: ['ignore', 'pipe', 'pipe']
});
const sockets = [];
async function until(predicate, description) {
  for (let i = 0; i < 300; i++) { const value = predicate(); if (value) return value; await delay(20); }
  throw new Error(description);
}
async function connect() {
  const socket = new WebSocket(`ws://127.0.0.1:${port}`), frames = [];
  sockets.push(socket);
  socket.onmessage = event => {
    const frame = JSON.parse(event.data);
    if (frame.type === 'snapshot') {
      frames.push(frame);
      socket.send(JSON.stringify({type: 'ack', seq: frame.seq, token: frame.ack_token}));
    }
  };
  await new Promise((resolve, reject) => { socket.onopen = resolve; socket.onerror = reject; });
  return {socket, frames};
}
try {
  await raceWithTimeout(new Promise((resolve, reject) => { server.stdout.once('data', resolve); server.once('exit', code => reject(Error(`server exited ${code}`))); }), 5000, () => { throw Error('server startup timeout'); });
  const a = await connect(), b = await connect();
  const initial = await until(() => a.frames.find(f => f.private?.hand?.length), 'initial hand');
  await until(() => b.frames.find(f => f.private?.hand?.length), 'peer initial hand');
  const card = initial.private.hand.find(c => c.kind === 'linked_damage');
  assert(card);
  assert.equal(card.display_name, '钻');
  assert.equal(card.preview_type, 'circle');
  assert.equal(card.preview_radius, 15);
  const enemy = initial.players.find(p => p.id === 2), own = initial.players.find(p => p.id === 1);
  const sign = Math.sign(own.position.x - enemy.position.x);
  b.socket.send(JSON.stringify({type:'move', x:enemy.position.x + 30*sign, y:enemy.position.y}));
  const close = await until(() => a.frames.find(f => {
    const x=f.players.find(p=>p.id===2); return Math.abs(x.position.x-own.position.x)<=94;
  }), 'enemy did not approach cast range');
  const target=close.players.find(p=>p.id===2).position;
  a.socket.send(JSON.stringify({type:'cast_card',card_id:card.id,x:target.x,y:target.y}));
  for(const client of [a,b]) {
    await until(()=>client.frames.some(f=>f.area_visuals?.some(v=>v.visual==='linked_damage_channel'&&v.source)), 'channel visual missing');
    await until(()=>client.frames.some(f=>f.players.find(p=>p.id===2)?.health===1975), 'authoritative first pulse missing');
  }
  console.log('PASS: both clients receive linked_damage channel and authoritative damage');
} finally {
  for (const socket of sockets) socket.close();
  server.kill();
  await rm(dir, {recursive: true, force: true});
}
