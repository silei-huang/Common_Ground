import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp, readFile, writeFile, rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';

const dir = await mkdtemp(join(tmpdir(), 'cg-multi-ice-snowman-integration-'));
const config = flatBattleFixture(JSON.parse(await readFile('server/config/battle.json', 'utf8')));
Object.assign(config, {test_deck: ['multi_ice','troll'], mana_initial: 20, mana_max: 20,
  mana_regen_interval: 1e12, player_max_health: 2000, player_attack_range: 1});
config.test_card_levels.multi_ice = 18;
config.test_card_levels.troll = 18;config.card_definitions.troll.levels[18].max_hp=200;config.card_definitions.troll.parameters.spawn_windup=60;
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
  const peer=await until(()=>b.frames.find(f=>f.private?.hand?.some(c=>c.kind==='troll')), 'peer troll hand');
  const card=initial.private.hand.find(c=>c.kind==='multi_ice'),troll=peer.private.hand.find(c=>c.kind==='troll');assert(card&&troll);
  const enemy=initial.players.find(p=>p.id===2);
  b.socket.send(JSON.stringify({type:'cast_card',card_id:troll.id,x:enemy.position.x-25,y:enemy.position.y}));
  const unit=await until(()=>b.frames.flatMap(f=>f.units??[]).find(u=>u.name==='巨怪'),'troll spawn');
  a.socket.send(JSON.stringify({type:'cast_card',card_id:card.id,x:unit.position.x,y:unit.position.y}));
  for(const client of [a,b])await until(()=>client.frames.some(f=>f.projectiles?.some(v=>v.visual==='multi_ice_marker')),'marker missing');
  await until(()=>a.frames.at(-1)?.private?.casting===false,'caster did not unlock');
  a.socket.send(JSON.stringify({type:'cast_card',card_id:card.id,x:enemy.position.x,y:enemy.position.y}));
  for(const client of [a,b])await until(()=>client.frames.some(f=>f.projectiles?.some(v=>v.visual==='multi_ice_snowman')),'snowman missing');
  console.log('PASS: both clients see authoritative kill marker become a temporary snowman');
} finally {
  for (const socket of sockets) socket.close();
  server.kill();
  await rm(dir, {recursive: true, force: true});
}
