import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp,readFile,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';
const dir=await mkdtemp(join(tmpdir(),'cg-mana-'));
const cfg=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8'))); Object.assign(cfg,{late_1v1_seconds:3,mana_initial:0,mana_max:100,player_attack_range:1});
const path=join(dir,'battle.json');await writeFile(path,JSON.stringify(cfg));
const port = process.env.CG_TEST_LEASED_PORT ? Number(process.env.CG_TEST_LEASED_PORT) : await new Promise((resolve,reject)=>{const p=net.createServer();p.on('error',reject);p.listen(0,'127.0.0.1',()=>{const n=p.address().port;p.close(()=>resolve(n));});});
const server=spawn('server/target/debug/common-ground-server',[],{env:{...process.env,CG_SERVER_PORT:String(port),CG_BATTLE_CONFIG:path},stdio:['ignore','pipe','pipe']});
const sockets=[];
try {
 for(let i=0;i<100;i++){try{await new Promise((resolve,reject)=>{const s=net.connect(port,'127.0.0.1',()=>{s.end();resolve();});s.on('error',reject);});break;}catch{await delay(50);}}
 const histories=await Promise.all([1,2].map(()=>new Promise((resolve,reject)=>{const ws=new WebSocket(`ws://127.0.0.1:${port}`),history=[];sockets.push(ws);ws.addEventListener('error',reject);ws.addEventListener('message',e=>{const m=JSON.parse(e.data);if(m.type==='snapshot'){ws.send(JSON.stringify({type:'ack',seq:m.seq,token:m.ack_token}));if(history.length===0||m.elapsed-history.at(-1).elapsed>=.24)history.push({elapsed:m.elapsed,mana:m.private.mana,real:performance.now(),stage:m.mana_accelerated});if(m.elapsed>=6)resolve(history);}});} )));
 for(const history of histories){const near=t=>history.reduce((a,b)=>Math.abs(b.elapsed-t)<Math.abs(a.elapsed-t)?b:a);const [a,b,c]=[near(.5),near(2.5),near(6)];const normal=(b.mana-a.mana)/(b.elapsed-a.elapsed),late=(c.mana-b.mana-(3-b.elapsed)/2.4)/(c.elapsed-3);assert(Math.abs(normal-1/2.4)<1e-6);assert(Math.abs(late-1.5/2.4)<1e-5);assert(Math.abs((c.real-a.real)/1000-(c.elapsed-a.elapsed))<1.5);assert(!b.stage&&c.stage);console.log(`PASS player mana normal=${normal.toFixed(6)}/s accelerated=${late.toFixed(6)}/s simulated=${(c.elapsed-a.elapsed).toFixed(2)}s wall=${((c.real-a.real)/1000).toFixed(2)}s`);}
} finally {for(const s of sockets)s.close();server.kill();await rm(dir,{recursive:true,force:true});}
