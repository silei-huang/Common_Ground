import assert from 'node:assert/strict';import {normalizeControllerAddress,browserControllerAddress,browserBattleAddress,battleConnectionMessage,BattleAddressError,requireAuthorizationBattleAddress} from '../../client/src/controller-address.ts';
for(const [value,expected] of [['localhost:9605','http://localhost:9605'],['ws://localhost:9605','http://localhost:9605'],['wss://example.com:9605','https://example.com:9605'],['192.168.1.8:9605','http://192.168.1.8:9605'],['https://example.com','https://example.com']])assert.equal(normalizeControllerAddress(value),expected);
for(const value of ['','ftp://example.com','http://user:pass@example.com','http://example.com/path','http://example.com/?x=1'])assert.throws(()=>normalizeControllerAddress(value));
assert.throws(()=>browserControllerAddress('localhost:9605','https:'),/HTTPS/);console.log('PASS Controller normalization and browser-local localhost semantics');

assert.equal(browserBattleAddress('wss://battle.example.test/battle','https:'),'wss://battle.example.test/battle');assert.equal(browserBattleAddress('ws://localhost:9602/battle','http:'),'ws://localhost:9602/battle');assert.throws(()=>browserBattleAddress('ws://example.test/battle','https:'),/WSS/);assert.throws(()=>browserBattleAddress('wss://name:secret@example.test/battle','https:'),/无效/);console.log('PASS Battle WSS validation and mixed-content diagnostics');
assert.match(battleConnectionMessage(new BattleAddressError('HTTPS 页面需要可信 WSS 战斗地址')),/WSS/);assert.match(battleConnectionMessage(new Error('network')),/取消准备/);
assert.doesNotThrow(()=>requireAuthorizationBattleAddress('wss://old.example/battle','wss://old.example/battle'));
assert.throws(()=>requireAuthorizationBattleAddress('wss://old.example/battle','wss://new.example/battle'),/重新申请授权/);
assert.doesNotThrow(()=>requireAuthorizationBattleAddress('wss://old.example/battle'));
