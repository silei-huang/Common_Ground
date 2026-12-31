import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import {CardDictionary} from '../../client/src/card-dictionary.ts';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp,readFile,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';
const dir=await mkdtemp(join(tmpdir(),'cg-card-wire-renew-'));
const cfg=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8')));
Object.assign(cfg,{test_deck:['exploding_sand','exploding_sand','exploding_sand','exploding_sand','speed_increasing_spell'],mana_initial:10,mana_regen_interval:1e12,player_attack_range:1});
const file=join(dir,'battle.json');await writeFile(file,JSON.stringify(cfg));
const port = process.env.CG_TEST_LEASED_PORT ? Number(process.env.CG_TEST_LEASED_PORT) : await new Promise(resolve=>{const s=net.createServer().listen(0,'127.0.0.1',()=>{const p=s.address().port;s.close(()=>resolve(p));});});
const server=spawn('server/target/debug/common-ground-server',[],{env:{...process.env,CG_SERVER_PORT:String(port),CG_BATTLE_CONFIG:file},stdio:['ignore','pipe','pipe']}),sockets=[];
async function until(f,label){for(let i=0;i<400;i++){const v=f();if(v)return v;await delay(20);}throw Error('timeout: '+label);}
async function connect(){const ws=new WebSocket(`ws://127.0.0.1:${port}`),messages=[],cards=new CardDictionary();sockets.push(ws);ws.onmessage=e=>{let m=JSON.parse(e.data);if(m.type==='snapshot')m=cards.restore(m);messages.push(m);if(m.type==='snapshot')ws.send(JSON.stringify({type:'ack',seq:m.seq,token:m.ack_token}));};await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j});ws.send(JSON.stringify({type:'card_format',format:'ids-v1'}));return{ws,messages};}
const snap=(client,p)=>client.messages.find(m=>m.type==='snapshot'&&p(m));
try {
 await raceWithTimeout(new Promise((r,j)=>{server.stdout.once('data',r);server.once('exit',c=>j(Error('server '+c)));}), 5000, ()=>{throw Error('startup');});
 const a=await connect(),b=await connect();
 const initial=await until(()=>snap(a,s=>s.private?.hand.some(c=>c.kind==='exploding_sand')),'ready');
 const peer=await until(()=>snap(b,s=>s.players.length===2),'peer');
 const victim=initial.players.find(p=>p.id!==1);assert(victim);
 const card=initial.private.hand.find(c=>c.kind==='exploding_sand');assert.equal(card.cost,2);
 a.ws.send(JSON.stringify({type:'cast_card',card_id:card.id,x:victim.position.x,y:victim.position.y}));
 await until(()=>snap(a,s=>s.area_visuals.some(v=>v.visual==='exploding_sand')),'warning');
 const hit=await until(()=>snap(a,s=>s.visual_effects.some(v=>v.kind==='sand_impact')),'impact');
 const other=await until(()=>snap(b,s=>s.visual_effects.some(v=>v.kind==='sand_impact')),'peer impact');
 assert.equal(hit.players.find(p=>p.id===victim.id).health,victim.health-152);
 assert.equal(other.visual_effects.find(v=>v.kind==='sand_impact').id,hit.visual_effects.find(v=>v.kind==='sand_impact').id);
 assert.equal(peer.private.hand.length,4);
 const beforeRenew=await until(()=>a.messages.findLast(m=>m.type==='snapshot'&&m.tick>=hit.tick&&m.private?.hand.some(c=>c.kind==='speed_increasing_spell')),'renew in hand');
 const renew=beforeRenew.private.hand.find(c=>c.kind==='speed_increasing_spell');assert.equal(renew.cost,4);
 a.ws.send(JSON.stringify({type:'cast_card',card_id:renew.id,x:10,y:80}));
 const discounted=await until(()=>a.messages.findLast(m=>m.type==='snapshot'&&m.tick>beforeRenew.tick&&m.private?.hand.filter(c=>c.kind==='exploding_sand').every(c=>c.cost===1)),'discounted hand');
 assert(discounted.private.hand.some(c=>c.kind==='exploding_sand'));
 const after=await until(()=>snap(b,s=>s.tick>=discounted.tick),'peer after renew');
 assert(!JSON.stringify(after).includes('successful_uses'));
 console.log('PASS ids-v1: two clients see authoritative sand damage and private renewal discount');
} finally {for(const ws of sockets)ws.close();server.kill();await rm(dir,{recursive:true,force:true});}
