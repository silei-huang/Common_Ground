import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp,readFile,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';
import {isSnapshot} from '../../client/src/snapshot.ts';

const dir=await mkdtemp(join(tmpdir(),'cg-card-order-strengthener-integration-'));
const cfg=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8')));
Object.assign(cfg,{player_attack_range:1,player_max_health:100000,mana_initial:10,mana_regen_interval:1e12,battle_seed:42});
const config=join(dir,'battle.json');await writeFile(config,JSON.stringify(cfg));
const cards=['disarming','circling_birds','biting_cat','random_lightning','flying_broomstick','exploding_sand','speed_increasing_spell','strengthen_liquid'];
const deck=echo=>({cards:cards.map(kind=>({kind,level:18})),companions:[{kind:'resource_painter',level:18}],echo});
const loadouts=join(dir,'loadouts.json');await writeFile(loadouts,JSON.stringify([deck('card_order_strengthener'),deck(null)]));
const port = process.env.CG_TEST_LEASED_PORT ? Number(process.env.CG_TEST_LEASED_PORT) : await new Promise(resolve=>{const s=net.createServer().listen(0,'127.0.0.1',()=>{const n=s.address().port;s.close(()=>resolve(n));});});
const server=spawn('server/target/debug/common-ground-server',[],{env:{...process.env,CG_SERVER_PORT:String(port),CG_BATTLE_CONFIG:config,CG_PLAYER_LOADOUTS:loadouts},stdio:['ignore','pipe','pipe']});
let stderr='';server.stderr.on('data',chunk=>{stderr+=chunk;});
const sockets=[];
async function until(f,label){for(let i=0;i<500;i++){const x=f();if(x)return x;await delay(20);}throw Error(label);}
async function connect(){const ws=new WebSocket(`ws://127.0.0.1:${port}`),frames=[];sockets.push(ws);ws.onmessage=e=>{const m=JSON.parse(e.data);if(m.type==='snapshot'){assert(isSnapshot(m),'client must accept the authoritative frame');frames.push(m);ws.send(JSON.stringify({type:'ack',seq:m.seq,token:m.ack_token}));}};await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j});return{ws,frames};}
try{
 await raceWithTimeout(new Promise((r,j)=>{server.stdout.once('data',r);server.once('exit',c=>j(Error(`server ${c}: ${stderr}`)));}), 5000, ()=>{throw Error('startup timeout');});
 const owner=await connect(),peer=await connect();
 const initial=await until(()=>owner.frames.find(f=>f.private?.echo==='card_order_strengthener'),'CardOrderStrengthener initial snapshot');
 await until(()=>peer.frames.find(f=>f.private),'peer initial snapshot');
 assert.deepEqual(initial.private.card_order_strengthener_sequence,[]);
 const card=initial.private.hand.find(c=>['disarming','circling_birds','biting_cat','random_lightning','exploding_sand','strengthen_liquid'].includes(c.kind)&&c.available);
 assert(card,'fixture requires a playable card');
 owner.ws.send(JSON.stringify({type:'auto_cast_card',card_id:card.id}));
 await until(()=>owner.frames.find(f=>f.private?.card_order_strengthener_sequence?.length===1),'paid cast did not update private melody');
 const frame=owner.frames.find(f=>f.private?.card_order_strengthener_sequence?.length===1);
 assert.deepEqual(frame.private.card_order_strengthener_sequence,[card.cost]);
 assert(peer.frames.every(f=>!Object.hasOwn(f.private??{},'card_order_strengthener_sequence')),'enemy received private melody');
 console.log('PASS: CardOrderStrengthener loadout, client snapshot validation, paid sequence and opposing-client privacy');
}finally{for(const ws of sockets)ws.close();server.kill();await rm(dir,{recursive:true,force:true});}
