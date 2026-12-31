import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp,readFile,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';
const dir=await mkdtemp(join(tmpdir(),'cg-bond-strengthener-integration-'));
const cfg=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8')));
cfg.player_attack_range=1;cfg.battle_seed=7;cfg.card_definitions.troll.parameters.spawn_windup=0;cfg.card_definitions.troll.parameters.visible_delay=0;cfg.card_definitions.troll.parameters.move_speed=0;
const config=join(dir,'battle.json');await writeFile(config,JSON.stringify(cfg));
const a=['troll','spell_copy','circling_birds','biting_cat','random_lightning','flying_broomstick','exploding_sand','speed_increasing_spell'];
const b=['area_heal','explosive_firework','hiding_fog','healing_drip','small_shield','randomized_book','card_stealer','big_shield'];
const deck=(cards,echo)=>({cards:cards.map(kind=>({kind,level:18})),companions:[{kind:'resource_painter',level:18}],echo});
const loadouts=join(dir,'loadouts.json');await writeFile(loadouts,JSON.stringify([deck(a,'bond_strengthener'),deck(b,null)]));
const port = process.env.CG_TEST_LEASED_PORT ? Number(process.env.CG_TEST_LEASED_PORT) : await new Promise(resolve=>{const s=net.createServer().listen(0,'127.0.0.1',()=>{const n=s.address().port;s.close(()=>resolve(n));});});
const server=spawn('server/target/debug/common-ground-server',[],{env:{...process.env,CG_SERVER_PORT:String(port),CG_BATTLE_CONFIG:config,CG_PLAYER_LOADOUTS:loadouts},stdio:['ignore','pipe','pipe']});
const sockets=[];
async function until(f,label){for(let i=0;i<500;i++){const x=f();if(x)return x;await delay(20);}throw Error(label);}
async function connect(){const ws=new WebSocket(`ws://127.0.0.1:${port}`),frames=[];sockets.push(ws);ws.onmessage=e=>{const m=JSON.parse(e.data);if(m.type==='snapshot'){frames.push(m);ws.send(JSON.stringify({type:'ack',seq:m.seq,token:m.ack_token}));}};await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j});return{ws,frames};}
try{
 await raceWithTimeout(new Promise((r,j)=>{server.stdout.once('data',r);server.once('exit',c=>j(Error(`server ${c}`)));}), 5000, ()=>{throw Error('startup timeout');});
 const first=await connect(),second=await connect();
 const a0=await until(()=>first.frames.find(f=>f.private),'first snapshot');
 assert.equal(a0.private.echo,'bond_strengthener');
 const card=a0.private.hand.find(c=>c.kind==='troll');assert(card);
 const me=a0.players.find(p=>p.id===1);
 first.ws.send(JSON.stringify({type:'cast_card',card_id:card.id,x:me.position.x+20,y:me.position.y}));
 for(const client of [first,second]) {
   await until(()=>client.frames.find(f=>f.units?.some(u=>u.name==='巨怪')),'ally troll missing');
   await until(()=>client.frames.find(f=>f.area_visuals?.some(v=>v.visual==='bond_strengthener_link'&&v.progress>=2/3-1e-6)),'authoritative BondStrengthener link and level missing');
 }
 console.log('PASS: both clients receive BondStrengthener link and authoritative layer progression');
}finally{for(const ws of sockets)ws.close();server.kill();await rm(dir,{recursive:true,force:true});}
