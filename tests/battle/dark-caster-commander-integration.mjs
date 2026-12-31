import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp,readFile,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';

const dir=await mkdtemp(join(tmpdir(),'cg-dark-caster-commander-integration-'));
const cfg=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8')));
Object.assign(cfg,{player_attack_range:250,player_attack_damage:1,player_max_health:100000,player_attack_period:.1,player_attack_fixed:.02,player_attack_windup:.02,mana_initial:10,battle_seed:42});
// One actual wizard hit starts a batch in this isolated networking fixture;
// the production threshold and 31-hit behavior are tested at Battle level.
cfg.dark_caster_commander.threshold=4;
const config=join(dir,'battle.json');await writeFile(config,JSON.stringify(cfg));
const a=['disarming','spell_copy','circling_birds','biting_cat','random_lightning','flying_broomstick','exploding_sand','speed_increasing_spell'];
const b=['area_heal','explosive_firework','hiding_fog','healing_drip','small_shield','randomized_book','card_stealer','big_shield'];
const deck=(cards,echo)=>({cards:cards.map(kind=>({kind,level:16})),companions:[{kind:'resource_painter',level:16}],echo});
const loadouts=join(dir,'loadouts.json');await writeFile(loadouts,JSON.stringify([deck(a,'dark_caster_commander'),deck(b,null)]));
const port = process.env.CG_TEST_LEASED_PORT ? Number(process.env.CG_TEST_LEASED_PORT) : await new Promise(resolve=>{const s=net.createServer().listen(0,'127.0.0.1',()=>{const n=s.address().port;s.close(()=>resolve(n));});});
const server=spawn('server/target/debug/common-ground-server',[],{env:{...process.env,CG_SERVER_PORT:String(port),CG_BATTLE_CONFIG:config,CG_PLAYER_LOADOUTS:loadouts},stdio:['ignore','pipe','pipe']});
const sockets=[];
async function until(f,label){for(let i=0;i<750;i++){const x=f();if(x)return x;await delay(20);}throw Error(label);}
async function connect(){const ws=new WebSocket(`ws://127.0.0.1:${port}`),frames=[];sockets.push(ws);ws.onmessage=e=>{const m=JSON.parse(e.data);if(m.type==='snapshot'){frames.push(m);ws.send(JSON.stringify({type:'ack',seq:m.seq,token:m.ack_token}));}};await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j});return{ws,frames};}
try {
 await raceWithTimeout(new Promise((r,j)=>{server.stdout.once('data',r);server.once('exit',c=>j(Error(`server ${c}`)));}), 5000, ()=>{throw Error('startup timeout');});
 const owner=await connect(),peer=await connect();
 const initial=await until(()=>owner.frames.find(f=>f.private?.echo==='dark_caster_commander'),'DarkCasterCommander private state missing');
 assert.equal(initial.private.dark_caster_commander_max,4);
 const card=initial.private.hand.find(c=>['disarming','circling_birds','biting_cat','random_lightning'].includes(c.kind));
 assert(card,`no damage card in initial hand: ${initial.private.hand.map(c=>c.kind).join(',')}`);
 console.log('fixture card:',card.kind);
 const enemy=initial.players.find(p=>p.id===2);
 owner.ws.send(JSON.stringify({type:'cast_card',card_id:card.id,x:enemy.position.x,y:enemy.position.y}));
 try { await until(()=>owner.frames.find(f=>(f.private?.dark_caster_commander_corruption??0)>0),'corruption did not increase'); }
 catch(error) { const last=owner.frames.at(-1); console.error('last snapshot',JSON.stringify({tick:last?.tick,players:last?.players?.map(p=>({id:p.id,health:p.health,position:p.position})),projectiles:last?.projectiles?.length,corruption:last?.private?.dark_caster_commander_corruption})); throw error; }
 const eater=frames=>frames.flatMap(f=>f.units??[]).find(u=>u.name==='黑衣人');
 const own=await until(()=>eater(owner.frames),'owner did not see Dark Caster');
 const other=await until(()=>eater(peer.frames),'peer did not see Dark Caster');
 assert.equal(own.id,other.id);
 assert.equal(own.level,16);
 assert.equal(own.max_health,359);
 assert(peer.frames.every(f=>f.private?.echo!=='dark_caster_commander'),'private echo leaked to opponent');
 console.log('PASS: DarkCasterCommander private corruption and shared Dark Caster snapshot');
} finally {for(const ws of sockets)ws.close();server.kill();await rm(dir,{recursive:true,force:true});}
