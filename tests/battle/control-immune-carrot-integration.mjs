import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp,readFile,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';
const dir=await mkdtemp(join(tmpdir(),'cg-control-immune-carrot-integration-'));
const cfg=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8')));
cfg.test_deck=Array(8).fill('control_immune_carrot');cfg.test_card_levels.control_immune_carrot=18;cfg.player_attack_range=200;
cfg.player_attack_period=4;cfg.player_attack_windup=2;
const file=join(dir,'battle.json');await writeFile(file,JSON.stringify(cfg));
const port = process.env.CG_TEST_LEASED_PORT ? Number(process.env.CG_TEST_LEASED_PORT) : await new Promise(resolve=>{const s=net.createServer().listen(0,'127.0.0.1',()=>{const n=s.address().port;s.close(()=>resolve(n));});});
const server=spawn('server/target/debug/common-ground-server',[],{env:{...process.env,CG_SERVER_PORT:String(port),CG_BATTLE_CONFIG:file},stdio:['ignore','pipe','pipe']});
const sockets=[];
async function until(f,label){for(let i=0;i<500;i++){const x=f();if(x)return x;await delay(20);}throw Error(label);}
async function connect(){const ws=new WebSocket(`ws://127.0.0.1:${port}`),frames=[];sockets.push(ws);ws.onmessage=e=>{const m=JSON.parse(e.data);if(m.type==='snapshot'){frames.push(m);ws.send(JSON.stringify({type:'ack',seq:m.seq,token:m.ack_token}));}};await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j});return{ws,frames};}
try{
 await raceWithTimeout(new Promise((r,j)=>{server.stdout.once('data',r);server.once('exit',c=>j(Error(`server ${c}`)));}), 5000, ()=>{throw Error('startup timeout');});
 const a=await connect(),b=await connect();
 const start=await until(()=>a.frames.find(f=>f.private?.hand.some(c=>c.kind==='control_immune_carrot')),'control_immune_carrot card missing');
 const card=start.private.hand.find(c=>c.kind==='control_immune_carrot');const player=start.players.find(p=>p.id===1);
 a.ws.send(JSON.stringify({type:'cast_card',card_id:card.id,x:player.position.x,y:player.position.y}));
 for(const client of [a,b]) await until(()=>client.frames.find(f=>f.players.find(p=>p.id===1)?.control_immune_carrot_count===1),'control_immune_carrot markers not synchronized');
 for(const client of [a,b]) await until(()=>client.frames.find(f=>f.visual_effects.some(e=>e.kind==='control_immune_carrot_attack')),'control_immune_carrot attack not synchronized');
 console.log('PASS: both clients receive control_immune_carrot attachment and attack event');
}finally{for(const ws of sockets)ws.close();server.kill();await rm(dir,{recursive:true,force:true});}
