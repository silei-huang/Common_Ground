import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp,readFile,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';
const dir=await mkdtemp(join(tmpdir(),'cg-five-cost-animal-strengthener-integration-'));
const cfg=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8')));
cfg.player_attack_range=1;cfg.player_attack_damage=43;cfg.battle_seed=7;cfg.mana_initial=20;cfg.mana_max=20;cfg.mana_regen_interval=1e12;
const config=join(dir,'battle.json');await writeFile(config,JSON.stringify(cfg));
const a=['protective_bird','crystal_ball','troll','spell_copy','biting_cat','random_lightning','flying_broomstick','speed_increasing_spell'];
const b=['area_heal','explosive_firework','hiding_fog','healing_drip','small_shield','randomized_book','card_stealer','big_shield'];
const deck=(cards,echo)=>({cards:cards.map(kind=>({kind,level:18})),companions:[{kind:'resource_painter',level:18}],echo});
const loadouts=join(dir,'loadouts.json');await writeFile(loadouts,JSON.stringify([deck(a,'five_cost_animal_strengthener'),deck(b,null)]));
const port = process.env.CG_TEST_LEASED_PORT ? Number(process.env.CG_TEST_LEASED_PORT) : await new Promise(resolve=>{const s=net.createServer().listen(0,'127.0.0.1',()=>{const n=s.address().port;s.close(()=>resolve(n));});});
const server=spawn('server/target/debug/common-ground-server',[],{env:{...process.env,CG_SERVER_PORT:String(port),CG_BATTLE_CONFIG:config,CG_PLAYER_LOADOUTS:loadouts},stdio:['ignore','pipe','pipe']});
let stderr='';server.stderr.on('data',chunk=>stderr+=chunk);
const sockets=[];
async function until(f,label){for(let i=0;i<500;i++){const x=f();if(x)return x;await delay(20);}throw Error(label);}
async function connect(){const ws=new WebSocket(`ws://127.0.0.1:${port}`),frames=[];sockets.push(ws);ws.onmessage=e=>{const m=JSON.parse(e.data);if(m.type==='snapshot'){frames.push(m);ws.send(JSON.stringify({type:'ack',seq:m.seq,token:m.ack_token}));}};await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j});return{ws,frames};}
try{
 await raceWithTimeout(new Promise((r,j)=>{server.stdout.once('data',r);server.once('exit',c=>j(Error(`server ${c}: ${stderr}`)));}), 5000, ()=>{throw Error('startup timeout');});
 const first=await connect(),second=await connect();
 const a0=await until(()=>first.frames.find(f=>f.private),'first snapshot');
 assert.equal(a0.private.echo,'five_cost_animal_strengthener');
 assert(['knight','bishop','castle'].includes(a0.private.five_cost_animal_strengthener_preview));
 assert.deepEqual(a0.private.five_cost_animal_strengthener_pieces,[]);
 const enemy=await until(()=>second.frames.find(f=>f.private),'enemy snapshot');
 assert.notEqual(enemy.private.echo,'five_cost_animal_strengthener');
 assert(enemy.players.every(p=>p.five_cost_animal_strengthener_pieces===undefined&&p.five_cost_animal_strengthener_preview===undefined));
 const findCard=kind=>a0.private.hand.find(c=>c.kind===kind);
 const center=a0.players.find(p=>p.id===1).position;
 for(const kind of ['random_lightning']){const card=findCard(kind);assert(card,kind);first.ws.send(JSON.stringify({type:'cast_card',card_id:card.id,x:center.x,y:center.y}));}
 await until(()=>first.frames.find(f=>f.private.five_cost_animal_strengthener_pieces?.length>=1),'FiveCostAnimalStrengthener charge missing');
 await until(()=>first.frames.at(-1)?.private?.casting===false,'first cast did not finish');
 const troll=findCard('troll');assert(troll);
 first.ws.send(JSON.stringify({type:'cast_card',card_id:troll.id,x:center.x+20,y:center.y}));
 try{await until(()=>first.frames.find(f=>f.private.five_cost_animal_strengthener_pieces?.length===0&&f.units?.some(u=>u.name==='巨怪')),'summon did not consume FiveCostAnimalStrengthener batch');}catch(e){const f=first.frames.at(-1);throw Error(`${e.message}: ${JSON.stringify({mana:f?.private?.mana,casting:f?.private?.casting,pieces:f?.private?.five_cost_animal_strengthener_pieces,hand:f?.private?.hand?.map(c=>c.kind),units:f?.units?.map(u=>u.name)})}`);}
 for(const c of [first,second])await until(()=>c.frames.find(f=>f.units?.some(u=>u.name==='巨怪')),'summon missing from client');
 console.log('PASS: FiveCostAnimalStrengthener loadout, private preview, charge, summon consumption and both clients');
}finally{for(const ws of sockets)ws.close();server.kill();await rm(dir,{recursive:true,force:true});}
