import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp,readFile,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';
const dir=await mkdtemp(join(tmpdir(),'cg-spell-copier-integration-'));
const cfg=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8')));
Object.assign(cfg,{companion_initial_cooldown:.05,mana_initial:10,mana_regen_interval:1e12,player_attack_range:1,test_deck:['speed_increasing_spell','speed_increasing_spell','speed_increasing_spell','speed_increasing_spell','speed_increasing_spell'],test_companions:['spell_copier']});
const file=join(dir,'battle.json');await writeFile(file,JSON.stringify(cfg));
const port = process.env.CG_TEST_LEASED_PORT ? Number(process.env.CG_TEST_LEASED_PORT) : await new Promise(resolve=>{const s=net.createServer().listen(0,'127.0.0.1',()=>{const p=s.address().port;s.close(()=>resolve(p));});});
const server=spawn('server/target/debug/common-ground-server',[],{env:{...process.env,CG_SERVER_PORT:String(port),CG_BATTLE_CONFIG:file},stdio:['ignore','pipe','pipe']}),sockets=[];
async function until(f,label){for(let i=0;i<600;i++){const v=f();if(v)return v;await delay(20)}throw Error('timeout: '+label)}
async function connect(){const ws=new WebSocket(`ws://127.0.0.1:${port}`),messages=[];sockets.push(ws);ws.onmessage=e=>{const m=JSON.parse(e.data);messages.push(m);if(m.type==='snapshot')ws.send(JSON.stringify({type:'ack',seq:m.seq,token:m.ack_token}));};await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j});return{ws,messages}}
const snap=(client,p)=>client.messages.find(m=>m.type==='snapshot'&&p(m));
try{
 await raceWithTimeout(new Promise((r,j)=>{server.stdout.once('data',r);server.once('exit',c=>j(Error('server '+c)))}), 5000, ()=>{throw Error('startup')});
 const a=await connect(),b=await connect();const ready=await until(()=>snap(a,s=>s.private?.companion_ready),'companion ready');
 a.ws.send(JSON.stringify({type:'cast_companion',card_id:ready.private.companion.id,x:30,y:80}));
 const spawned=await until(()=>snap(a,s=>s.units?.some(u=>u.name==='spell_copier')),'companion spawned');
 const used=spawned.private.hand.find(c=>c.kind==='speed_increasing_spell');assert(used);
 a.ws.send(JSON.stringify({type:'cast_card',card_id:used.id,x:30,y:80}));
 const once=await until(()=>snap(a,s=>s.tick>spawned.tick&&s.private.hand.every(c=>c.cost===3)),'first discount');
 const twice=await until(()=>snap(a,s=>s.tick>once.tick&&s.private.hand.every(c=>c.cost===2)),'copy discount');
 assert(twice.units.some(u=>u.name==='spell_copier'));
 const peer=await until(()=>snap(b,s=>s.tick>=twice.tick&&s.units.some(u=>u.name==='spell_copier')),'peer');
 assert(peer.private.hand.every(c=>c.cost===4));
 assert(!JSON.stringify(peer).includes('successful_uses'));
 console.log('PASS: SpellCopier copy applies second discount only to owning client and remains visible to peer');
}finally{for(const ws of sockets)ws.close();server.kill();await rm(dir,{recursive:true,force:true});}
