import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp,readFile,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';
const dir=await mkdtemp(join(tmpdir(),'cg-damage-increaser-integration-'));
const cfg=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8')));
Object.assign(cfg,{test_deck:Array(8).fill('disarming'),test_companions:['damage_increaser'],companion_initial_cooldown:.05,player_attack_range:1});
cfg.test_card_levels.damage_increaser=18;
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
 assert.equal(snap.private.companion.kind,'damage_increaser');assert.equal(snap.private.companion.level,18);
 const self=snap.players.find(p=>p.id===1), enemy=snap.players.find(p=>p.id===2);
 a.ws.send(JSON.stringify({type:'cast_companion',card_id:snap.private.companion.id,x:self.position.x+10,y:self.position.y}));
 const find=frames=>frames.flatMap(f=>f.units??[]).find(u=>u.name==='增伤者');
 const u1=await until(()=>find(a.frames),'caster did not see DamageIncreaser');const u2=await until(()=>find(b.frames),'peer did not see DamageIncreaser');
 assert.equal(u1.id,u2.id);assert.equal(u1.max_health,758);assert.equal(u2.max_health,758);
 for(const c of [a,b])await until(()=>c.frames.some(f=>f.players.find(p=>p.id===2)?.effects.move_speed_multiplier===0.5),'entry transform missing');
 const card=snap.private.hand.find(c=>c.kind==='disarming');assert(card);
 a.ws.send(JSON.stringify({type:'cast_card',card_id:card.id,x:enemy.position.x,y:enemy.position.y}));
 for(const c of [a,b])await until(()=>c.frames.some(f=>f.projectiles?.some(p=>p.visual==='damage_increaser_bolt')),'queued transform projectile missing');
 console.log('PASS: both clients see DamageIncreaser, entry transform and queued spell projectile');
}finally{for(const ws of sockets)ws.close();server.kill();await rm(dir,{recursive:true,force:true});}
