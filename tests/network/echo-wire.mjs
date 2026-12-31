import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp,readFile,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';
import {gunzipSync} from 'node:zlib';
import {CardDictionary} from '../../client/src/card-dictionary.ts';

const dir=await mkdtemp(join(tmpdir(),'cg-echo-wire-'));
const cfg=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8')));
Object.assign(cfg,{mana_initial:10,mana_regen_interval:0.01,player_attack_range:1,player_max_health:10000,battle_seed:42});
const cards=[];
for(let i=0;i<8;i++){
 const kind=`echo_wire_${i}`;
 cfg.card_definitions[kind]={...cfg.card_definitions.exploding_sand,kind,minimum_level:3,base_cost:4,windup:0,target_range:null,friendly_target_range:null,current_half_only:false,forbid_mounted:false};
 cards.push({kind,level:3});
}
const other=['disarming','spell_copy','circling_birds','biting_cat','random_lightning','flying_broomstick','exploding_sand','speed_increasing_spell'].map(kind=>({kind,level:18}));
const config=join(dir,'battle.json'),loadouts=join(dir,'loadouts.json');
await writeFile(config,JSON.stringify(cfg));
await writeFile(loadouts,JSON.stringify([{cards,companions:[],echo:'expensive_spell_caster'},{cards:other,companions:[],echo:'cheap_spell_caster'}]));
const port = process.env.CG_TEST_LEASED_PORT ? Number(process.env.CG_TEST_LEASED_PORT) : await new Promise(resolve=>{const s=net.createServer().listen(0,'127.0.0.1',()=>{const p=s.address().port;s.close(()=>resolve(p));});});
const server=spawn('server/target/debug/common-ground-server',[],{env:{...process.env,CG_SERVER_PORT:String(port),CG_BATTLE_CONFIG:config,CG_PLAYER_LOADOUTS:loadouts},stdio:['ignore','pipe','pipe']});
const sockets=[];let errors='';server.stderr.on('data',d=>errors+=d);
async function until(fn,label){for(let i=0;i<300;i++){const result=fn();if(result)return result;await delay(20);}throw Error(`timeout: ${label}; ${errors}`);}
async function connect(compact){
 const ws=new WebSocket(`ws://127.0.0.1:${port}`),frames=[],dict=new CardDictionary();sockets.push(ws);ws.binaryType='arraybuffer';
 ws.onmessage=e=>{let msg=JSON.parse(typeof e.data==='string'?e.data:gunzipSync(Buffer.from(e.data)).toString());if(msg.type==='snapshot'){if(msg.private?.card_format==='ids-v1')msg=dict.restore(msg);frames.push(msg);ws.send(JSON.stringify({type:'ack',seq:msg.seq,token:msg.ack_token}));}};
 await new Promise((resolve,reject)=>{ws.onopen=resolve;ws.onerror=reject;});
 if(compact){ws.send(JSON.stringify({type:'snapshot_encoding',encoding:'gzip'}));ws.send(JSON.stringify({type:'card_format',format:'ids-v1'}));}
 ws.send(JSON.stringify({type:'snapshot_rate',hz:60}));return {ws,frames};
}
try {
 await raceWithTimeout(new Promise((resolve,reject)=>{server.stdout.once('data',resolve);server.once('exit',code=>reject(Error(`server exit ${code}: ${errors}`)));}), 5000, ()=>{throw Error(`server startup: ${errors}`);});
 const a=await connect(true),b=await connect(false);
 const initial=await until(()=>a.frames.at(-1)?.private?.hand?.length&&a.frames.at(-1),'initial');
 await until(()=>b.frames.at(-1)?.private?.hand?.length,'opponent');
 assert.equal(initial.private.echo,'expensive_spell_caster');assert.equal(b.frames.at(-1).private.echo,'cheap_spell_caster');
 for(const expected of [1,2,0]){
  const before=a.frames.at(-1),card=before.private.hand.find(c=>c.available);
  assert(card);a.ws.send(JSON.stringify({type:'cast_card',card_id:card.id,x:50,y:80}));
  await until(()=>a.frames.find(f=>f.tick>before.tick&&f.private.echo_cast_count===expected&&(expected!==0||f.private.hand.some(c=>c.expensive_spell_caster_bonus))),'accepted spell');
 }
 const final=a.frames.at(-1),enhanced=final.private.hand.filter(c=>c.expensive_spell_caster_bonus);
 assert.equal(enhanced.length,1);assert.equal(enhanced[0].cost,2);assert.equal(enhanced[0].level,3);
 assert(b.frames.every(f=>f.private.echo==='cheap_spell_caster'&&f.private.hand.every(c=>!c.kind.startsWith('echo_wire_'))));
 assert(a.frames.every(f=>f.private.echo==='expensive_spell_caster'&&f.private.hand.every(c=>c.kind.startsWith('echo_wire_'))));
 console.log('PASS compressed dictionary: three accepted spells, authoritative echo cost and marker, private isolation');
} finally {for(const ws of sockets)ws.close();server.kill();await rm(dir,{recursive:true,force:true});}
