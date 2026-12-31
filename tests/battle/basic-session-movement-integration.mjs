import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';
const port = process.env.CG_TEST_LEASED_PORT ? Number(process.env.CG_TEST_LEASED_PORT) : await new Promise((resolve, reject) => { const probe = net.createServer(); probe.on('error', reject); probe.listen(0, '127.0.0.1', () => {const value = probe.address().port; probe.close(() => resolve(value));}); });
const server = spawn('server/target/debug/common-ground-server', [], {stdio:['ignore','pipe','inherit'], env:{...process.env, CG_SERVER_PORT:String(port)}});
const sockets = [];
function connect() { return new Promise((resolve,reject) => {const ws = new WebSocket(`ws://127.0.0.1:${port}`); const messages=[]; ws.addEventListener('message', e=>{const m=JSON.parse(e.data);messages.push(m);if(m.type==='error')console.log('server error',JSON.stringify(m));if(m.type==='snapshot'&&m.private?.cast_rejection_counts?.some(Boolean)) {const r=JSON.stringify(m.private.cast_rejection_counts);if(globalThis.__cgLastReject!==r){globalThis.__cgLastReject=r;console.log('cast rejection counts',r);}}if(m.type==='snapshot')ws.send(JSON.stringify({type:'ack',seq:m.seq,token:m.ack_token}));}); ws.addEventListener('open',()=>{sockets.push(ws); resolve({ws,messages});},{once:true}); ws.addEventListener('error',reject,{once:true});}); }
async function until(fn, label) {for(let i=0;i<250;i++){const value=fn(); if(value) return value; await delay(30);} throw new Error(`timeout: ${label}`);}
try {
 for(let i=0;i<100 && server.exitCode===null;i++){if(server.stdout.readableLength>0)break;await delay(30);}
 if(server.exitCode !== null) throw Error(`server exited ${server.exitCode}`);
 const a=await connect(), b=await connect();
 const wa=await until(()=>a.messages.find(m=>m.type==='welcome'),'welcome A'), wb=await until(()=>b.messages.find(m=>m.type==='welcome'),'welcome B');
 assert.notEqual(wa.player_id,wb.player_id);
 const third=await connect(); await until(()=>third.messages.find(m=>m.type==='error' && m.message==='server_full'),'full');
 const initial=await until(()=>b.messages.find(m=>m.type==='snapshot'),'initial'); const a0=initial.players.find(p=>p.id===wa.player_id), b0=initial.players.find(p=>p.id===wb.player_id);
 a.ws.send(JSON.stringify({type:'move',x:95,y:80})); b.ws.send(JSON.stringify({type:'move',x:105,y:80}));
 const moved=await until(()=>b.messages.find(m=>m.type==='snapshot' && m.players.find(p=>p.id===wa.player_id).position.x>a0.position.x && m.players.find(p=>p.id===wb.player_id).position.x<b0.position.x),'both moved');
 assert(moved.players.find(p=>p.id===wa.player_id).position.x<95);
 a.ws.send('not json'); a.ws.send('{"type":"move","x":1e999,"y":0}'); a.ws.send('{"type":"move","x":3,"y":4,"player_id":2}');
 const invalidTick = moved.tick; const afterInvalid = await until(()=>b.messages.find(m=>m.type==='snapshot' && m.tick>invalidTick+3),'invalid messages');
 assert.equal(afterInvalid.players.find(p=>p.id===wa.player_id).target.x, 95);
 a.ws.send(JSON.stringify({type:'move',x:10,y:10})); a.ws.send(JSON.stringify({type:'move',x:90,y:140}));
 await until(()=>b.messages.find(m=>m.type==='snapshot' && m.players.find(p=>p.id===wa.player_id).target.x===90),'ordered final command');
 const beforeClamp = b.messages.filter(m=>m.type==='snapshot').at(-1).tick;
 a.ws.send(JSON.stringify({type:'move',x:500,y:-20})); b.ws.send(JSON.stringify({type:'move',x:-10,y:500}));
 const clamped=await until(()=>b.messages.find(m=>m.type==='snapshot' && m.tick>beforeClamp && m.players.find(p=>p.id===wa.player_id).target.x===100 && m.players.find(p=>p.id===wb.player_id).target.x===100),'half-field clamp');
 const pa=clamped.players.find(p=>p.id===wa.player_id), pb=clamped.players.find(p=>p.id===wb.player_id);
 assert.deepEqual(pa.target,{x:100,y:0}); assert.deepEqual(pb.target,{x:100,y:160}); assert.equal(pa.hit_radius,5); assert(Number.isFinite(pa.facing)); assert.equal(pa.health,5755); assert.equal(pa.max_health,5755); assert.equal(pb.health,5755); assert.equal(pb.max_health,5755); assert.equal(pa.effects.block_move,false);
 const aSnapshot=await until(()=>a.messages.find(m=>m.type==='snapshot'&&m.private),'A private');
 const bSnapshot=await until(()=>b.messages.find(m=>m.type==='snapshot'&&m.private),'B private');
 assert.equal(aSnapshot.private.hand.length,4);assert.equal(bSnapshot.private.hand.length,4);
 assert(aSnapshot.private.hand.every(c=>Math.floor(c.id/100)===wa.player_id));assert(bSnapshot.private.hand.every(c=>Math.floor(c.id/100)===wb.player_id));
 assert(!('private_players' in aSnapshot));assert(!('private_players' in bSnapshot));
 const latest=a.messages.filter(m=>m.type==='snapshot').at(-1); const aCard=latest.private.hand.find(c=>c.available)?.id;assert(aCard!==undefined);const aTick=latest.tick;const manaBefore=latest.private.mana;
 a.ws.send(JSON.stringify({type:'cast_card',card_id:aCard,x:50,y:80}));
 const cast=await until(()=>a.messages.find(m=>m.type==='snapshot'&&m.tick>aTick&&m.private?.mana < manaBefore-1.5),'cast accepted');
 assert(!cast.private.hand.some(c=>c.id===aCard));
 const ready=await until(()=>a.messages.find(m=>m.type==='snapshot' && m.private?.companion_ready),'companion cooldown');
 const companionId=ready.private.companion.id;const owner=a.messages.filter(m=>m.type==='snapshot').at(-1).players.find(p=>p.id===wa.player_id);const companionTick=a.messages.filter(m=>m.type==='snapshot').at(-1).tick;
 a.ws.send(JSON.stringify({type:'cast_companion',card_id:companionId,x:owner.position.x>50?owner.position.x-25:owner.position.x+25,y:Math.max(10,Math.min(150,owner.position.y))}));
 const afterCompanion=await until(()=>a.messages.find(m=>m.type==='snapshot'&&m.tick>companionTick&&m.private?.companion?.id!==companionId),'companion use');
 assert.equal(afterCompanion.private.companion_full,46.5);assert(afterCompanion.private.companion_remaining>46.5-1 && afterCompanion.private.companion_remaining<=46.5);assert.equal(bSnapshot.private.companion.id,wa.player_id===1?290:190);
 const oldTick=b.messages.filter(m=>m.type==='snapshot').at(-1).tick; a.ws.close();
 await until(()=>b.messages.find(m=>m.type==='snapshot' && m.tick>oldTick+2),'tick after disconnect');
 console.log('PASS: two identities, capacity, authoritative simultaneous movement, ordered commands, invalid messages, disconnect and ongoing snapshots');
} finally {for(const ws of sockets) ws.close(); server.kill('SIGTERM');}
