// Local-only network harness: node tests/performance/network.mjs <network_hz> <mode> <seconds> <port>
import {spawn,execFileSync} from 'node:child_process';
import net from 'node:net';
import {setTimeout as sleep} from 'node:timers/promises';
const [hz='60',mode='normal',secondsArg='12',port='19551']=process.argv.slice(2);const seconds=Number(secondsArg);
if(!['60','30','20','15','12','10','7.5','6','5','4','3','2','1'].includes(hz)||!['normal','pause','flood','invalid','cast'].includes(mode)||seconds<3||seconds>1200||Number(port)<1024)throw Error('invalid bounded arguments');
const server=spawn('server/target/release/common-ground-server',[],{env:{...process.env,CG_SERVER_PORT:port},stdio:['ignore','pipe','pipe']});let logs='';server.stdout.on('data',d=>logs+=d);server.stderr.on('data',d=>logs+=d);
let ws,other,stopped=false;let snapshots=[],sizes=[],sent=0,failures=0,slowBytes=0,slowTicks=[],timer,sampler;const resources=[];
try{
 await sleep(350); if(server.exitCode!==null)throw Error('server exited '+logs);
 ws=new WebSocket(`ws://127.0.0.1:${port}`);await new Promise((resolve,reject)=>{ws.onopen=resolve;ws.onerror=reject});
 ws.send(JSON.stringify({type:'snapshot_rate',hz:Number(hz)}));
 ws.onmessage=e=>{const m=JSON.parse(e.data);if(m.type==='snapshot'){snapshots.push([performance.now(),m.tick]);sizes.push(Buffer.byteLength(e.data));ws.send(JSON.stringify({type:'ack',seq:m.seq,token:m.ack_token}));}};
 if(mode==='pause'){
   other=net.connect(Number(port),'127.0.0.1');await new Promise((r,j)=>{other.once('connect',r);other.once('error',j)});
   other.write('GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: c2FtcGxlIG5vbmNlIQ==\r\nSec-WebSocket-Version: 13\r\n\r\n');
   let buffer=Buffer.alloc(0),handshake=false;
   other.on('data',d=>{slowBytes+=d.length;buffer=Buffer.concat([buffer,d]);if(!handshake){const end=buffer.indexOf('\r\n\r\n');if(end<0)return;buffer=buffer.subarray(end+4);handshake=true;}while(buffer.length>=2){let len=buffer[1]&127,offset=2;if(len===126){if(buffer.length<4)return;len=buffer.readUInt16BE(2);offset=4;}else if(len===127){if(buffer.length<10)return;len=Number(buffer.readBigUInt64BE(2));offset=10;}if(buffer.length<offset+len)return;const payload=buffer.subarray(offset,offset+len);if((buffer[0]&15)===1){try{const m=JSON.parse(payload.toString());if(m.type==='snapshot'){slowTicks.push([performance.now(),m.tick,snapshots.at(-1)?.[1]??null]);const data=Buffer.from(JSON.stringify({type:'ack',seq:m.seq,token:m.ack_token})),mask=Buffer.from([1,2,3,4]),frame=Buffer.alloc(6+data.length);frame[0]=129;frame[1]=128|data.length;mask.copy(frame,2);for(let i=0;i<data.length;i++)frame[6+i]=data[i]^mask[i%4];other.write(frame);}}catch{}}buffer=buffer.subarray(offset+len);}});await sleep(500);other.pause();setTimeout(()=>other.resume(),Math.max(1000,seconds*700));
 }else{other=new WebSocket(`ws://127.0.0.1:${port}`);other.onmessage=e=>{const m=JSON.parse(e.data);if(m.type==='snapshot')other.send(JSON.stringify({type:'ack',seq:m.seq,token:m.ack_token}));};await new Promise((resolve,reject)=>{other.onopen=resolve;other.onerror=reject});}
 const start=performance.now(); let previous=0;
 const sample=()=>{try{resources.push({seconds:(performance.now()-start)/1000,ps:execFileSync('ps',['-p',String(server.pid),'-o','%cpu=,rss='],{encoding:'utf8'}).trim()});}catch{}};sample();sampler=setInterval(sample,30000);
 timer=setInterval(()=>{if(ws.readyState!==WebSocket.OPEN)return;const rate=(mode==='flood'||mode==='cast')?3000:mode==='invalid'?200:2;const n=Math.max(0,Math.min(100,Math.floor((performance.now()-start)*rate/1000)-previous));for(let i=0;i<n;i++){try{const message=mode==='invalid'?(sent%2?'not-json':JSON.stringify({type:'move',x:null,y:80})):mode==='cast'?JSON.stringify({type:'cast_card',card_id:999,x:50,y:80}):JSON.stringify({type:'move',x:sent%100,y:80});ws.send(message);sent++;previous++;}catch{failures++;}}},20);
 await sleep(seconds*1000);clearInterval(timer);stopped=true;await sleep(mode==='flood'?2000:100);
 const intervals=snapshots.slice(1).map((v,i)=>v[0]-snapshots[i][0]).sort((a,b)=>a-b),ticks=snapshots.map(v=>v[1]);const p=q=>intervals.length?intervals[Math.floor(q*(intervals.length-1))]:null;
 sample();clearInterval(sampler);console.log(JSON.stringify({networkHz:Number(hz),battleHz:60,mode,seconds,sent,failures,snapshots:snapshots.length,firstTick:ticks[0],lastTick:ticks.at(-1),recvHz:(snapshots.length-1)/((snapshots.at(-1)?.[0]-snapshots[0]?.[0])/1000),intervalP50:p(.5),intervalP95:p(.95),intervalP99:p(.99),intervalMax:intervals.at(-1),bytesMean:sizes.reduce((a,b)=>a+b,0)/sizes.length,slowBytes,slowTicks,resources,logs}));
}finally{if(timer)clearInterval(timer);if(sampler)clearInterval(sampler);try{ws?.close()}catch{}try{other?.destroy?.();other?.close?.()}catch{}server.kill('SIGTERM');await new Promise(r=>server.once('exit',r));}
