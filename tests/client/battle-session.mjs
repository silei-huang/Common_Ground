import assert from 'node:assert/strict';
import {battleSessionKey, readBattleSession, saveBattleSession, resumeBattle} from '../../client/src/battle-session.ts';

const storage = new Map();
globalThis.sessionStorage = {
  setItem: (key, value) => storage.set(key, value),
  getItem: key => storage.get(key) ?? null,
};
globalThis.location = {protocol: 'https:'};
const entry = {battle_id: 'battle-1', player_slot: 2, ticket: 'initial', battle_url: 'wss://example.invalid/battle'};
const token = 'a'.repeat(64), rotated = 'b'.repeat(64);
assert.throws(() => saveBattleSession(entry, 'bad'));
saveBattleSession(entry, token);
assert.deepEqual(readBattleSession(), {battle_id: entry.battle_id, player_slot: 2, battle_url: entry.battle_url, resume_token: token});

storage.set(battleSessionKey, '{broken');
assert.equal(readBattleSession(), null);
saveBattleSession(entry, token);
class FakeSocket {
  constructor(url) { this.url = url; this.sent = []; queueMicrotask(() => this.onopen()); }
  send(value) { this.sent.push(JSON.parse(value)); }
  close() { this.closed = true; }
  receive(value) { this.onmessage({data: JSON.stringify(value)}); }
}
globalThis.WebSocket = FakeSocket;
let socket;
const pending = resumeBattle(readBattleSession(), value => { socket = value; });
await Promise.resolve();
assert.equal(socket.sent[0].type, 'resume_battle');
assert.equal(socket.sent[0].ticket, token);
socket.receive({type: 'welcome', player_id: 2, resume_token: rotated, self_target: true});
socket.receive({type: 'snapshot', seq: 5, ack_token: 'c'.repeat(32), tick: 1});
assert.equal(await pending, socket);
assert.equal(readBattleSession().resume_token, rotated);
assert.equal(socket.__cgSelfTarget, true);
assert.equal(JSON.parse(socket.__cgBufferedFrame).seq, 5);
assert.deepEqual(socket.sent[1], {type: 'ack', seq: 5, token: 'c'.repeat(32)});
console.log('PASS: isolated battle-session extraction preserves resume and ACK behavior');
