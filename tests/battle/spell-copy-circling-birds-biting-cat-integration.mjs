import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';import {mkdtemp,readFile,writeFile,rm} from 'node:fs/promises';import {tmpdir} from 'node:os';import {join} from 'node:path';import net from 'node:net';import {setTimeout as delay} from 'node:timers/promises';
const dir=await mkdtemp(join(tmpdir(),'cg-spell-copy-circling-birds-biting-cat-integration-')),cfg=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8')));
Object.assign(cfg,{sudden_death_start:0,sudden_death_first:4,sudden_death_interval:100,sudden_death_initial_ratio:1,sudden_death_ratio_step:0});cfg.test_deck=['circling_birds','biting_cat','spell_copy','test_instant'];cfg.card_definitions.circling_birds.parameters.radius=12;cfg.mana_initial=20;cfg.mana_max=20;const config=join(dir,'battle.json');await writeFile(config,JSON.stringify(cfg));
const port = process.env.CG_TEST_LEASED_PORT ? Number(process.env.CG_TEST_LEASED_PORT) : await new Promise(resolve=>{const s=net.createServer().listen(0,'127.0.0.1',()=>{const n=s.address().port;s.close(()=>resolve(n));});});
const server=spawn('server/target/debug/common-ground-server',[],{env:{...process.env,CG_SERVER_PORT:String(port),CG_BATTLE_CONFIG:config},stdio:['ignore','pipe','pipe']});const sockets=[];
async function until(fn,label){for(let i=0;i<300;i++){const value=fn();if(value)return value;await delay(20);}throw Error('timeout: '+label);}
async function connect(){const ws=new WebSocket(`ws://127.0.0.1:${port}`),messages=[];sockets.push(ws);ws.onmessage=e=>{const m=JSON.parse(e.data);messages.push(m);if(m.type==='snapshot')ws.send(JSON.stringify({type:'ack',seq:m.seq,token:m.ack_token}));};await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j});return{ws,messages};}
try{
 await raceWithTimeout(new Promise((r,j)=>{server.stdout.once('data',r);server.once('exit',c=>j(Error('server exit '+c))); }), 5000, ()=>{throw Error('startup');});
 const a=await connect(),b=await connect(),snap=(c,p)=>c.messages.find(m=>m.type==='snapshot'&&p(m));
 const ia=await until(()=>snap(a,m=>m.private),'A'),ib=await until(()=>snap(b,m=>m.private),'B');const card=(s,k)=>s.private.hand.find(c=>c.kind===k);
 assert(card(ia,'circling_birds')&&card(ia,'biting_cat')&&card(ia,'spell_copy'));assert.equal(card(ia,'circling_birds').cost,2);assert.equal(card(ia,'biting_cat').cost,7);
 a.ws.send(JSON.stringify({type:'cast_card',card_id:card(ia,'circling_birds').id,x:50,y:80}));
 const aBird=await until(()=>snap(a,m=>m.projectiles.filter(v=>v.visual==='bird').length===6),'A six birds');const bBird=await until(()=>snap(b,m=>m.projectiles.filter(v=>v.visual==='bird').length===6),'B receives birds');assert.deepEqual(aBird.projectiles.filter(v=>v.visual==='bird').map(v=>v.id),bBird.projectiles.filter(v=>v.visual==='bird').map(v=>v.id));for(const bird of aBird.projectiles.filter(v=>v.visual==='bird'))assert(Math.abs(Math.hypot(bird.position.x-50,bird.position.y-80)-12)<1e-6);
 b.ws.send(JSON.stringify({type:'cast_card',card_id:card(ib,'circling_birds').id,x:150,y:80}));
 await until(()=>snap(a,m=>m.projectiles.filter(v=>v.visual==='bird').length===12),'both casts');
 a.ws.send(JSON.stringify({type:'cast_card',card_id:card(ia,'biting_cat').id,x:190,y:80}));
 const cat=await until(()=>snap(a,m=>m.area_visuals.some(v=>v.visual==='biting_cat')),'biting_cat');const peer=await until(()=>snap(b,m=>m.tick>=cat.tick&&m.area_visuals.some(v=>v.visual==='biting_cat')),'peer cat');assert.equal(peer.area_visuals[0].radius,30);assert.equal(cat.area_visuals[0].center.x,190);assert.equal(peer.area_visuals[0].center.x,190);assert(cat.private.mana>=11&&cat.private.mana<11.5);
 const copy=await until(()=>snap(a,m=>m.private.hand.some(c=>c.kind==='spell_copy'&&c.effect_kind==='biting_cat'&&c.available)),'copy cat');const f=card(copy,'spell_copy');assert.equal(f.cost,8);assert.equal(f.effect_level,18);
 a.ws.send(JSON.stringify({type:'cast_card',card_id:f.id,x:0,y:80}));
 const two=await until(()=>snap(a,m=>m.area_visuals.length>=2),'two independent cats');const twoPeer=await until(()=>snap(b,m=>m.area_visuals.length>=2),'peer two cats');assert(two.area_visuals.some(v=>v.center.x===0));assert(twoPeer.area_visuals.some(v=>v.center.x===0));
 b.ws.send(JSON.stringify({type:'cast_card',card_id:card(ib,'biting_cat').id,x:10,y:80}));await until(()=>snap(a,m=>m.area_visuals.some(v=>v.center.x===10)),'B long-range cat seen by A');await until(()=>snap(b,m=>m.area_visuals.some(v=>v.center.x===10)),'B long-range cat seen by B');
 const result=await until(()=>snap(a,m=>m.result),'terminal result');assert.deepEqual(result.result,{outcome:'winner',player_id:1});const after=await until(()=>snap(a,m=>m.tick>result.tick+5&&m.area_visuals.length>=2),'effects after result');assert(after.elapsed>result.elapsed);await until(()=>snap(b,m=>m.tick>=after.tick&&m.area_visuals.length>=2),'peer effects after result');
 const final=await until(()=>snap(a,m=>m.visual_effects.filter(e=>e.kind==='cat_impact').length>=9),'three cat impacts');const impacts=final.visual_effects.filter(e=>e.kind==='cat_impact');assert.deepEqual([1,2,3].map(stage=>impacts.filter(e=>e.amount===stage).length),[3,3,3]);const mirrored=await until(()=>snap(b,m=>m.tick>=final.tick&&m.visual_effects.filter(e=>e.kind==='cat_impact').length>=9),'peer impacts');assert.deepEqual(mirrored.visual_effects.filter(e=>e.kind==='cat_impact').map(e=>e.id),impacts.map(e=>e.id));
 console.log('PASS: both clients, independent birds, cat area states, spell_copy and post-result progression');
}finally{for(const ws of sockets)ws.close();server.kill();await rm(dir,{recursive:true,force:true});}
