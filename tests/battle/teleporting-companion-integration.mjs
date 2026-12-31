import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp,readFile,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';
const dir=await mkdtemp(join(tmpdir(),'cg-teleporting-companion-integration-'));
const cfg=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8')));
Object.assign(cfg,{test_companions:['teleporting_companion'],companion_initial_cooldown:.05,player_attack_range:1});
cfg.test_card_levels.teleporting_companion=18;
const file=join(dir,'battle.json');await writeFile(file,JSON.stringify(cfg));
const port = process.env.CG_TEST_LEASED_PORT ? Number(process.env.CG_TEST_LEASED_PORT) : await new Promise(resolve=>{const s=net.createServer().listen(0,'127.0.0.1',()=>{const n=s.address().port;s.close(()=>resolve(n));});});
const server=spawn('server/target/debug/common-ground-server',[],{env:{...process.env,CG_SERVER_PORT:String(port),CG_BATTLE_CONFIG:file},stdio:['ignore','pipe','pipe']});
const sockets=[];
async function until(f,label){for(let i=0;i<400;i++){const x=f();if(x)return x;await delay(20);}throw Error(label);}
async function connect(){const ws=new WebSocket(`ws://127.0.0.1:${port}`),frames=[];sockets.push(ws);ws.onmessage=e=>{const m=JSON.parse(e.data);if(m.type==='snapshot'){frames.push(m);ws.send(JSON.stringify({type:'ack',seq:m.seq,token:m.ack_token}));}};await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j});return{ws,frames};}
try{
 await raceWithTimeout(new Promise((r,j)=>{server.stdout.once('data',r);server.once('exit',c=>j(Error(`server ${c}`)));}), 5000, ()=>{throw Error('startup timeout');});
 const a=await connect(),b=await connect();
 const snap=await until(()=>a.frames.find(f=>f.private?.companion_ready),'companion ready');
 assert.equal(snap.private.companion.kind,'teleporting_companion');assert.equal(snap.private.companion.level,18);
 const owner=snap.players.find(p=>p.id===1);
 a.ws.send(JSON.stringify({type:'cast_companion',card_id:snap.private.companion.id,x:owner.position.x+25,y:owner.position.y}));
 const find=frames=>frames.flatMap(f=>f.units??[]).find(u=>u.name==='teleporting_companion');
 const u1=await until(()=>find(a.frames),'caster did not see TeleportingCompanion');const u2=await until(()=>find(b.frames),'peer did not see TeleportingCompanion');
 assert.equal(u1.id,u2.id);assert.equal(u1.max_health,632);assert.equal(u2.max_health,632);
 a.ws.send(JSON.stringify({type:'move',x:owner.position.x-20,y:owner.position.y}));
 const ready=await until(()=>a.frames.find(f=>f.private?.temporary_apparition),'partner did not enable phantom movement');
 const from=ready.players.find(p=>p.id===1).position;
 a.ws.send(JSON.stringify({type:'move',x:from.x,y:Math.min(snap.height,from.y+20)}));
 const ghost=frames=>frames.flatMap(f=>f.projectiles??[]).find(p=>p.visual==='teleport_afterimage');
 const g1=await until(()=>ghost(a.frames),'caster did not see afterimage');const g2=await until(()=>ghost(b.frames),'peer did not see afterimage');
 assert.equal(g1.placement_radius,4);assert.equal(g2.placement_radius,4);
 assert.equal(g1.id,g2.id);
 console.log('PASS: both clients see TeleportingCompanion, temporary movement and the same afterimage');
}finally{for(const ws of sockets)ws.close();server.kill();await rm(dir,{recursive:true,force:true});}
