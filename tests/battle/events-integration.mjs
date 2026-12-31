import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp,readFile,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';import {join} from 'node:path';import net from 'node:net';import {setTimeout as delay} from 'node:timers/promises';
const dir=await mkdtemp(join(tmpdir(),'cg-events-integration-'));const cfg=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8')));
Object.assign(cfg,{test_deck:['explosive_firework','explosive_firework','explosive_firework','explosive_firework','explosive_firework'],mana_initial:10,mana_regen_interval:1e12,player_attack_range:1,player_max_health:10000});
const file=join(dir,'battle.json');await writeFile(file,JSON.stringify(cfg));
const port = process.env.CG_TEST_LEASED_PORT ? Number(process.env.CG_TEST_LEASED_PORT) : await new Promise(resolve=>{const s=net.createServer().listen(0,'127.0.0.1',()=>{const p=s.address().port;s.close(()=>resolve(p));});});
const server=spawn('server/target/debug/common-ground-server',[],{env:{...process.env,CG_SERVER_PORT:String(port),CG_BATTLE_CONFIG:file},stdio:['ignore','pipe','pipe']}),sockets=[];
async function until(f,label){for(let i=0;i<700;i++){const v=f();if(v)return v;await delay(20)}throw Error('timeout: '+label)}
async function connect(){const ws=new WebSocket(`ws://127.0.0.1:${port}`),messages=[];sockets.push(ws);ws.onmessage=e=>{const m=JSON.parse(e.data);messages.push(m);if(m.type==='snapshot')ws.send(JSON.stringify({type:'ack',seq:m.seq,token:m.ack_token}));};await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j});return{ws,messages}}
const snap=(c,p)=>c.messages.find(m=>m.type==='snapshot'&&p(m));
try{await raceWithTimeout(new Promise((r,j)=>{server.stdout.once('data',r);server.once('exit',c=>j(Error('server '+c)))}), 5000, ()=>{throw Error('startup')});const a=await connect(),b=await connect();a.ws.send(JSON.stringify({type:'snapshot_rate',hz:15}));b.ws.send(JSON.stringify({type:'snapshot_rate',hz:30}));const start=await until(()=>snap(a,s=>s.private?.hand.some(c=>c.kind==='explosive_firework')),'ready');const enemy=start.players.find(p=>p.id===2),card=start.private.hand[0];a.ws.send(JSON.stringify({type:'cast_card',card_id:card.id,x:enemy.position.x,y:enemy.position.y}));for(const c of [a,b]){await until(()=>snap(c,s=>s.projectiles.some(p=>p.visual==='explosive_firework')),'flight');const hit=await until(()=>snap(c,s=>s.players.find(p=>p.id===2).health===8801),'eight hits');assert.equal(hit.visual_effects.filter(v=>v.kind==='damage'&&v.amount===109).length,7);assert.equal(hit.visual_effects.filter(v=>v.kind==='damage'&&v.amount===436).length,1);}console.log('PASS: 15/30 Hz clients see firework flight and eight authoritative damage events');}finally{for(const ws of sockets)ws.close();server.kill();await rm(dir,{recursive:true,force:true});}
