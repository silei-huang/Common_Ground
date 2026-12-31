import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';
const port = process.env.CG_TEST_LEASED_PORT ? Number(process.env.CG_TEST_LEASED_PORT) : await new Promise((resolve,reject)=>{const s=net.createServer();s.on('error',reject);s.listen(0,'127.0.0.1',()=>{const n=s.address().port;s.close(()=>resolve(n));});});
const server=spawn('server/target/debug/common-ground-server',[],{env:{...process.env,CG_SERVER_PORT:String(port)},stdio:['ignore','pipe','inherit']});
const sockets=[];
async function until(fn,label){for(let i=0;i<500;i++){const value=fn();if(value)return value;await delay(20);}throw Error(`timeout: ${label}`);}
async function connect(){const ws=new WebSocket(`ws://127.0.0.1:${port}`),messages=[];ws.onmessage=e=>{const m=JSON.parse(e.data);messages.push(m);if(m.type==='snapshot')ws.send(JSON.stringify({type:'ack',seq:m.seq,token:m.ack_token}));};await new Promise((resolve,reject)=>{ws.onopen=resolve;ws.onerror=reject;});sockets.push(ws);return {ws,messages};}
try {
 await until(()=>server.stdout.readableLength>0||server.exitCode!==null,'startup');if(server.exitCode!==null)throw Error('server exited');
 const a=await connect(),b=await connect();const wa=await until(()=>a.messages.find(m=>m.type==='welcome'),'welcome');
 a.ws.send(JSON.stringify({type:'move',x:95,y:80}));
 const snapshot=await until(()=>a.messages.find(m=>m.type==='snapshot'&&m.projectiles?.length),'projectile snapshot');
 const shot=snapshot.projectiles[0];assert.deepEqual(Object.keys(shot).sort(),['id','position','team','visual']);
 assert(Number.isFinite(shot.position.x));assert(['a','b'].includes(shot.team));
 const tick=snapshot.tick;await until(()=>a.messages.find(m=>m.type==='snapshot'&&m.tick>tick&&!m.projectiles.some(p=>p.id===shot.id)),'projectile removal');
 const bs=await until(()=>b.messages.find(m=>m.type==='snapshot'&&m.private),'second private');assert(bs.private.hand.every(c=>Math.floor(c.id/100)!==wa.player_id));
 assert(!('private_players' in snapshot));
 console.log('PASS: projectile appears and disappears in public snapshots; private hands remain isolated');
}finally{for(const s of sockets)s.close();server.kill('SIGTERM');}
