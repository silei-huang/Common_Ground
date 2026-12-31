import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp, readFile, writeFile, rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';

const dir = await mkdtemp(join(tmpdir(), 'cg-troll-integration-'));
const config = flatBattleFixture(JSON.parse(await readFile('server/config/battle.json', 'utf8')));
const kind = ['centaur_archer', 'six_spiders', 'spider_maker', 'self_protecting_statue', 'splitting_cat', 'slingshot', 'biting_flies', 'one_book', 'three_books', 'fire_breathing_dragon', 'self_protecting_crab', 'firework_shooter', 'accelerating_bottle'].includes(process.env.CG_M71_SUMMON)
  ? process.env.CG_M71_SUMMON : 'troll';
const expected = kind === 'centaur_archer'
  ? {name: '马人', cost: 3, health: 342}
  : kind === 'six_spiders' ? {name: '小蜘蛛', cost: 3, health: 88}
  : kind === 'spider_maker' ? {name: '蜘蛛窝', cost: 5, health: 460}
  : kind === 'self_protecting_statue' ? {name: '石墩', card: '石墩出动', cost: 6, health: 692}
  : kind === 'splitting_cat' ? {name: '大猫', card: '小猫', cost: 4, health: 402}
  : kind === 'slingshot' ? {name: '弹弓', cost: 5, health: 732}
  : kind === 'biting_flies' ? {name: '苍蝇', cost: 3, health: 122}
  : kind === 'one_book' ? {name: '妖怪书', card: '妖怪们的妖怪书', cost: 3, health: 516}
  : kind === 'three_books' ? {name: '妖怪书', card: '三本妖怪书', cost: 7, health: 516}
  : kind === 'fire_breathing_dragon' ? {name: '白龙', cost: 6, health: 664}
  : kind === 'self_protecting_crab' ? {name: '火螃蟹', cost: 5, health: 758}
  : kind === 'firework_shooter' ? {name: '烟花盒', cost: 3, health: 507}
  : kind === 'accelerating_bottle' ? {name: '瓶子', cost: 5, health: 364}
  : {name: '巨怪', cost: 5, health: 1014};
Object.assign(config, {test_deck: Array(5).fill(kind), mana_initial: 10,
  mana_regen_interval: 1e12, player_attack_range: 1});
config.test_card_levels[kind] = 18;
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
  const card = initial.private.hand.find(c => c.kind === kind);
  assert(card);
  assert.equal(card.display_name, kind === 'six_spiders' ? '小蜘蛛群' : (expected.card ?? expected.name));
  assert.equal(card.category, 'summon');
  assert.equal(card.cost, expected.cost);
  const self = initial.players.find(p => p.id === 1);
  const enemy = initial.players.find(p => p.id === 2);
  const x = ['self_protecting_crab','firework_shooter'].includes(kind) ? self.position.x + Math.sign(enemy.position.x - self.position.x) * 55 : self.position.x + 20;
  a.socket.send(JSON.stringify({type: 'cast_card', card_id: card.id, x, y: self.position.y}));
  const getUnit = frames => frames.flatMap(f => f.units ?? []).find(u => u.name === expected.name);
  const first = await until(() => getUnit(a.frames), 'caster did not receive summoned unit');
  const second = await until(() => getUnit(b.frames), 'peer did not receive summoned unit');
  assert.equal(first.id, second.id);
  assert.equal(first.health, expected.health);
  assert.equal(second.health, expected.health);
  assert.equal(first.team, second.team);
  assert(!('hand' in b.frames.at(-1).players.find(p => p.id === 1)));
  if (kind === 'centaur_archer') {
    const arrow = frames => frames.some(f => f.projectiles.some(p => p.visual === 'centaur_arrow'));
    await until(() => arrow(a.frames), 'caster did not receive centaur arrow');
    await until(() => arrow(b.frames), 'peer did not receive centaur arrow');
  }
  if (kind === 'six_spiders') {
    const six = frames => frames.map(f => (f.units ?? []).filter(u => u.name === expected.name))
      .find(units => units.length === 6);
    const own = await until(() => six(a.frames), 'caster did not receive all six spiders');
    const peer = await until(() => six(b.frames), 'peer did not receive all six spiders');
    assert.deepEqual(own.map(u => u.id).sort((x,y) => x-y), peer.map(u => u.id).sort((x,y) => x-y));
  }
  if (kind === 'three_books') {
    const three = frames => frames.map(f => (f.units ?? []).filter(u => u.name === expected.name))
      .find(units => units.length === 3);
    const own = await until(() => three(a.frames), 'caster did not receive all three books');
    const peer = await until(() => three(b.frames), 'peer did not receive all three books');
    assert.deepEqual(own.map(u => u.id).sort((x,y) => x-y), peer.map(u => u.id).sort((x,y) => x-y));
  }
  if (kind === 'self_protecting_statue') {
    const pair = frames => frames.map(f => (f.units ?? []).filter(u => u.name === expected.name))
      .find(units => units.length === 2);
    const own = await until(() => pair(a.frames), 'caster did not receive both statues');
    const peer = await until(() => pair(b.frames), 'peer did not receive both statues');
    assert.deepEqual(own.map(u => u.id).sort((x,y) => x-y), peer.map(u => u.id).sort((x,y) => x-y));
  }
  if (kind === 'biting_flies') {
    const three = frames => frames.map(f => (f.units ?? []).filter(u => u.name === expected.name))
      .find(units => units.length === 3);
    const own = await until(() => three(a.frames), 'caster did not receive all three pixies');
    const peer = await until(() => three(b.frames), 'peer did not receive all three pixies');
    assert.deepEqual(own.map(u => u.id).sort((x,y) => x-y), peer.map(u => u.id).sort((x,y) => x-y));
    assert(own.every(u => u.height === 'air'));
  }
  if (kind === 'spider_maker') {
    const child = frames => frames.flatMap(f => f.units ?? []).find(u => u.name === '巢穴蜘蛛');
    const own = await until(() => child(a.frames), 'caster did not receive nest spider');
    const peer = await until(() => child(b.frames), 'peer did not receive nest spider');
    assert.equal(own.id, peer.id);
    assert.equal(own.max_health, 252);
  }
  if (kind === 'slingshot') {
    for (const client of [a,b]) await until(() => client.frames.some(f => f.visual_effects?.some(v => v.kind === 'sling_shot')), 'sling visual event missing');
  }
  if (kind === 'self_protecting_crab') {
    for (const peer of [a,b]) await until(()=>peer.frames.some(f=>f.visual_effects?.some(v=>v.kind==='fire_crab_flame')), 'flame event not received');
  }
  if (kind === 'firework_shooter') {
    for (const peer of [a,b]) await until(()=>peer.frames.some(f=>f.projectiles.some(p=>p.visual==='box_firework')), 'normal firework not received');
  }
  console.log(`PASS: two clients receive authoritative ${kind} and private decks remain isolated`);
} finally {
  for (const socket of sockets) socket.close();
  server.kill();
  await rm(dir, {recursive: true, force: true});
}
