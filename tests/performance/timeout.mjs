import { mkdirSync as cgEnsureOutput } from 'node:fs';
cgEnsureOutput('artifacts/network-performance', {recursive:true});
import {spawn} from '../support/process.mjs';
import {mkdtemp,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import net from 'node:net';
import assert from 'node:assert/strict';
import {setTimeout as sleep} from 'node:timers/promises';
const dir=await mkdtemp(join(tmpdir(),'cg-timeout-'));
const holder=net.createServer();await new Promise(r=>holder.listen(0,'127.0.0.1',r));const port=holder.address().port;await new Promise(r=>holder.close(r));
const config=join(dir,'network.json');await writeFile(config,JSON.stringify({per_player_queue:256,total_queue:512,snapshot_window:8,ack_timeout_ms:1000}));
const server=spawn('server/target/release/common-ground-server',[],{env:{...process.env,CG_NETWORK_CONFIG:config,CG_SERVER_PORT:String(port)},stdio:'ignore'});
let slow,normal;
try{await sleep(500);async function connect(ack){const ws=new WebSocket(`ws://127.0.0.1:${port}`);const state={ws,frames:0,lastTick:0,closed:false};ws.onclose=()=>state.closed=true;ws.onmessage=e=>{const m=JSON.parse(e.data);if(m.type==='snapshot'){state.frames++;state.lastTick=m.tick;if(ack)ws.send(JSON.stringify({type:'ack',seq:m.seq,token:m.ack_token}));}};await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j});return state;}
slow=await connect(false);normal=await connect(true);await sleep(2500);assert(slow.closed,'stalled connection did not close');assert(slow.frames<=8,'window exceeded');assert(normal.frames>60,'normal connection stalled');assert(!normal.closed,'normal connection closed');const before=normal.lastTick;await sleep(400);assert(normal.lastTick>before,'battle did not advance');const report={configuration:{ack_timeout_ms:1000,snapshot_window:8},stalled:{closed:slow.closed,received_frames:slow.frames},normal:{closed:normal.closed,received_frames:normal.frames,tick_advanced:normal.lastTick-before},scope:'isolated local server; controlled ACK timeout, not real IP packet loss'};await writeFile('artifacts/network-performance/timeout.json',JSON.stringify(report,null,2));console.log(JSON.stringify(report));
}finally{slow?.ws.close();normal?.ws.close();server.kill('SIGTERM');await rm(dir,{recursive:true,force:true});}
