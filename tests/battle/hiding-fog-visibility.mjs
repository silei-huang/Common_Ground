import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp,readFile,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';import {join} from 'node:path';import net from 'node:net';import {setTimeout as delay} from 'node:timers/promises';
const dir=await mkdtemp(join(tmpdir(),'cg-mist-')),cfg=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8')));
Object.assign(cfg,{test_deck:Array(5).fill('hiding_fog'),mana_initial:10,player_attack_range:1,player_max_health:10000});
const file=join(dir,'battle.json');await writeFile(file,JSON.stringify(cfg));
const port = process.env.CG_TEST_LEASED_PORT ? Number(process.env.CG_TEST_LEASED_PORT) : await new Promise(resolve=>{const s=net.createServer().listen(0,'127.0.0.1',()=>{const p=s.address().port;s.close(()=>resolve(p));});});
const server=spawn('server/target/debug/common-ground-server',[],{env:{...process.env,CG_SERVER_PORT:String(port),CG_BATTLE_CONFIG:file},stdio:['ignore','pipe','pipe']}),sockets=[];
async function until(f,label){for(let i=0;i<400;i++){const v=f();if(v)return v;await delay(20)}throw Error('timeout: '+label)}
async function connect(){const ws=new WebSocket(`ws://127.0.0.1:${port}`),messages=[];sockets.push(ws);ws.onmessage=e=>{const m=JSON.parse(e.data);if(m.type==='snapshot'){messages.push(m);ws.send(JSON.stringify({type:'ack',seq:m.seq,token:m.ack_token}));}};await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j});return{ws,messages}}
try{await raceWithTimeout(new Promise((r,j)=>{server.stdout.once('data',r);server.once('exit',c=>j(Error('server '+c)))}), 5000, ()=>{throw Error('startup')});const a=await connect(),b=await connect();const initial=await until(()=>a.messages.find(s=>s.private?.hand.some(c=>c.kind==='hiding_fog')),'initial');const own=initial.players.find(p=>p.id===1);a.ws.send(JSON.stringify({type:'cast_card',card_id:initial.private.hand[0].id,x:own.position.x,y:own.position.y}));const hidden=await until(()=>a.messages.find(s=>s.players.some(p=>p.id===1&&p.effects.invisible)),'own invisible');const enemy=await until(()=>b.messages.find(s=>s.tick>=hidden.tick&&!s.players.some(p=>p.id===1)),'opponent filtered');assert(enemy.players.some(p=>p.id===2));assert(!JSON.stringify(enemy.players).includes('"id":1'));console.log('PASS hiding_fog snapshot exposes ally and omits invisible enemy over both WebSockets');}finally{for(const ws of sockets)ws.close();server.kill();await rm(dir,{recursive:true,force:true});}
