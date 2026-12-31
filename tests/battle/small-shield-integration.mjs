import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp,readFile,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';import {join} from 'node:path';import net from 'node:net';import {setTimeout as delay} from 'node:timers/promises';
const dir=await mkdtemp(join(tmpdir(),'cg-small-shield-integration-'));const cfg=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8')));
Object.assign(cfg,{test_deck:['small_shield','small_shield','small_shield','small_shield','small_shield'],mana_initial:10,mana_regen_interval:1e12,player_attack_range:1,player_max_health:10000});
const file=join(dir,'battle.json');await writeFile(file,JSON.stringify(cfg));
const port = process.env.CG_TEST_LEASED_PORT ? Number(process.env.CG_TEST_LEASED_PORT) : await new Promise(resolve=>{const s=net.createServer().listen(0,'127.0.0.1',()=>{const p=s.address().port;s.close(()=>resolve(p));});});
const server=spawn('server/target/debug/common-ground-server',[],{env:{...process.env,CG_SERVER_PORT:String(port),CG_BATTLE_CONFIG:file},stdio:['ignore','pipe','pipe']}),sockets=[];
async function until(f,label){for(let i=0;i<700;i++){const v=f();if(v)return v;await delay(20)}throw Error('timeout: '+label)}
async function connect(){const ws=new WebSocket(`ws://127.0.0.1:${port}`),messages=[];sockets.push(ws);ws.onmessage=e=>{const m=JSON.parse(e.data);messages.push(m);if(m.type==='snapshot')ws.send(JSON.stringify({type:'ack',seq:m.seq,token:m.ack_token}));};await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j});return{ws,messages}}
const snap=(c,p)=>c.messages.find(m=>m.type==='snapshot'&&p(m));
try{await raceWithTimeout(new Promise((r,j)=>{server.stdout.once('data',r);server.once('exit',c=>j(Error('server '+c)))}), 5000, ()=>{throw Error('startup')});const a=await connect(),b=await connect();const start=await until(()=>snap(a,s=>s.private?.hand.some(c=>c.kind==='small_shield')),'ready');const own=start.players.find(p=>p.id===1),card=start.private.hand[0];a.ws.send(JSON.stringify({type:'cast_card',card_id:card.id,x:own.position.x,y:own.position.y}));for(const c of [a,b]){await until(()=>snap(c,s=>s.players.find(p=>p.id===1).shield===413),'small_shield');}console.log('PASS: both clients see authoritative small_shield on the same player');}finally{for(const ws of sockets)ws.close();server.kill();await rm(dir,{recursive:true,force:true});}
