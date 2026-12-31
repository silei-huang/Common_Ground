import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp, readFile, writeFile, rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';

const dir = await mkdtemp(join(tmpdir(), 'cg-group-teleport-integration-'));
const config = flatBattleFixture(JSON.parse(await readFile('server/config/battle.json', 'utf8')));
Object.assign(config, {test_deck: Array(5).fill('group_teleport'), mana_initial: 10,
  mana_regen_interval: 1e12, player_max_health: 2000, player_attack_range: 1});
config.test_card_levels.group_teleport = 18;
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
  const card = initial.private.hand.find(c => c.kind === 'group_teleport');
  assert(card);
  assert.equal(card.display_name, '群体传送');
  assert.equal(card.preview_type, 'circle');
  assert.equal(card.preview_radius, 25);
  assert.equal(card.max_cast_distance, 150);
  assert.equal(card.cast_half_only, true);
  const owner = initial.players.find(p => p.id === 1);
  const target = {x: Math.min(initial.width / 2, owner.position.x + 20), y: owner.position.y};
  a.socket.send(JSON.stringify({type: 'cast_card', card_id: card.id, ...target}));
  await until(() => a.frames.find(f => f.private?.temporary_apparition === true && f.private?.temporary_apparition_range === 150), 'temporary apparition not granted');
  const temporary = {x: owner.position.x, y: Math.min(initial.height, owner.position.y + 20)};
  a.socket.send(JSON.stringify({type:'move', ...temporary}));
  await until(() => a.frames.find(f => {const p=f.players.find(p=>p.id===1); return p && Math.hypot(p.position.x-temporary.x,p.position.y-temporary.y)<1e-6 && !f.private.temporary_apparition;}), 'temporary teleport not observed');
  await until(() => b.frames.find(f => {const p=f.players.find(p=>p.id===1); return p && Math.hypot(p.position.x-temporary.x,p.position.y-temporary.y)<1e-6;}), 'peer did not receive temporary teleport');
  const arrived = frames => frames.find(f => { const p=f.players.find(p => p.id === 1); return p && Math.hypot(p.position.x-target.x,p.position.y-target.y)<1e-6; });
  const first = await until(() => arrived(a.frames), 'caster did not receive teleport');
  const second = await until(() => arrived(b.frames), 'peer did not receive teleport');
  assert.equal(first.players.find(p => p.id === 1).position.x, second.players.find(p => p.id === 1).position.x);
  console.log('PASS: two clients receive authoritative group_teleport placement');
} finally {
  for (const socket of sockets) socket.close();
  server.kill();
  await rm(dir, {recursive: true, force: true});
}
