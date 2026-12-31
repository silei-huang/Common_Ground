import {CardDictionary} from '../../client/src/card-dictionary.ts';import {gunzipSync} from 'node:zlib';
import assert from 'node:assert/strict';import {createPrivateKey,createPublicKey,sign,createHash,randomBytes} from 'node:crypto';import {spawn,execFileSync} from 'node:child_process';import {mkdtemp,writeFile,readFile,rm} from 'node:fs/promises';import {tmpdir} from 'node:os';import {join} from 'node:path';import net from 'node:net';import {setTimeout as delay} from 'node:timers/promises';import {registrationMessage,applicationMessage,revocationMessage} from '../../client/src/authorization-codec.ts';
const python=process.env.CG_TEST_PYTHON??'controller/.venv/bin/python',dir=await mkdtemp(join(tmpdir(),'cg-room-e2e-'));const children=[],sockets=[];const file=n=>join(dir,n);let logs='';
async function freePort(){return await new Promise(r=>{const s=net.createServer().listen(0,'127.0.0.1',()=>{const p=s.address().port;s.close(()=>r(p));})})}
function start(program,args,env){const p=spawn(program,args,{env:{...process.env,...env},stdio:['ignore','pipe','pipe']});p.stderr.on('data',d=>logs+=d);children.push(p);return p;}
async function ready(url){for(let i=0;i<100;i++){try{await fetch(url);return}catch{await delay(50)}}throw Error('startup timeout: '+logs)}
async function api(port,path,{method='GET',token,body}={}){const r=await fetch(`http://127.0.0.1:${port}${path}`,{method,headers:{...(token?{Authorization:'Bearer '+token}:{}),...(body?{'Content-Type':'application/json'}:{})},...(body?{body:JSON.stringify(body)}:{})});const text=await r.text();let data;try{data=JSON.parse(text)}catch{data=text}return {status:r.status,data}}
const key=n=>createPrivateKey({key:Buffer.concat([Buffer.from('302e020100300506032b657004220420','hex'),Buffer.alloc(32,n)]),format:'der',type:'pkcs8'}),a=key(1),b=key(2),keyA2=key(3),keyB2=key(4),pub=k=>createPublicKey(k).export({type:'spki',format:'der'}).subarray(-32),ap=pub(a),bp=pub(b),ap2=pub(keyA2),bp2=pub(keyB2),sig=(k,m)=>[...sign(null,m,k)];
const secrets={management:'a'.repeat(64),battle:'b'.repeat(64),access:'c'.repeat(64),controller:'d'.repeat(64),admin:'e'.repeat(64)};for(const [n,v]of Object.entries(secrets))await writeFile(file(n),v,{mode:0o600});await writeFile(file('b-private'),Buffer.alloc(32,2),{mode:0o600});await writeFile(file('b2-private'),Buffer.alloc(32,4),{mode:0o600});
const regmsg=registrationMessage({pairId:'pair',serverId:'S1',version:1,a:ap,b:bp});await writeFile(file('registration'),JSON.stringify({pair_id:'pair',server_id:'S1',version:1,a_public:[...ap],b_public:[...bp],a_signature:sig(a,regmsg),b_signature:sig(b,regmsg)}),{mode:0o600});execFileSync('server/target/debug/common-ground-server',['auth-init','S1',file('ledger')]);execFileSync('server/target/debug/common-ground-server',['auth-approve','S1',file('ledger'),file('registration')]);const reg2=registrationMessage({pairId:'pair-2',serverId:'S1',version:1,a:ap2,b:bp2});await writeFile(file('registration2'),JSON.stringify({pair_id:'pair-2',server_id:'S1',version:1,a_public:[...ap2],b_public:[...bp2],a_signature:sig(keyA2,reg2),b_signature:sig(keyB2,reg2)}),{mode:0o600});execFileSync('server/target/debug/common-ground-server',['auth-approve','S1',file('ledger'),file('registration2')]);
const ports=await Promise.all([freePort(),freePort(),freePort(),freePort(),freePort()]);const [serverPort,sgPort,controllerPort,cgPort,managementPort]=ports;
const server=start('server/target/debug/common-ground-server',[],{CG_SERVER_MODE:'managed',CG_MANAGED_SERVER_ID:'S1',CG_MANAGED_ADMIN_SOCKET:file('admin.sock'),CG_MANAGED_AUTH_LEDGER:file('ledger'),CG_MANAGED_MANAGEMENT_SECRET_FILE:file('management'),CG_MANAGED_BATTLE_SECRET_FILE:file('battle'),CG_MANAGED_BIND:`127.0.0.1:${serverPort}`,CG_MANAGED_CAPACITY:'2'});
const sg=start(python,['gateway/server_gateway.py'],{CG_GATEWAY_SERVER_HOST:'127.0.0.1',CG_GATEWAY_SERVER_PORT:String(serverPort),CG_GATEWAY_BIND_PORT:String(sgPort),CG_GATEWAY_MANAGEMENT_PORT:String(managementPort),CG_GATEWAY_MANAGEMENT_SECRET_FILE:file('management'),CG_GATEWAY_BATTLE_SECRET_FILE:file('battle'),CG_GATEWAY_MANAGEMENT_ACCESS_FILE:file('access')});
await writeFile(file('controller-state'),JSON.stringify({schema:1,disabled:{}}),{mode:0o600});await writeFile(file('controller.json'),JSON.stringify({controller_gateway_secret_file:file('controller'),controller_admin_secret_file:file('admin'),controller_state_file:file('controller-state'),revocation_retry_seconds:1,servers:{S1:{management_url:`ws://127.0.0.1:${managementPort}/management`,management_access_file:file('access'),battle_url:`ws://127.0.0.1:${sgPort}/battle`}},pairs:{pair:{a_public:ap.toString('hex'),b_private_file:file('b-private'),server_id:'S1',enabled:true},'pair-2':{a_public:ap2.toString('hex'),b_private_file:file('b2-private'),server_id:'S1',enabled:true}}}),{mode:0o600});
let controller=start(python,['controller/main.py'],{CG_CONTROLLER_CONFIG:file('controller.json'),CG_CONTROLLER_BIND_PORT:String(controllerPort)});const cg=start(python,['gateway/controller_gateway.py'],{CG_CONTROLLER_GATEWAY_SECRET_FILE:file('controller'),CG_CONTROLLER_GATEWAY_UPSTREAM:`http://127.0.0.1:${controllerPort}`,CG_CONTROLLER_GATEWAY_PORT:String(cgPort)});
const kinds=['disarming','spell_copy','circling_birds','biting_cat','random_lightning','flying_broomstick','exploding_sand','speed_increasing_spell'],otherKinds=['area_heal','explosive_firework','hiding_fog','healing_drip','small_shield','randomized_book','card_stealer','big_shield'];const loadout=(reverse=false)=>({cards:(reverse?otherKinds:kinds).map(kind=>({kind,level:18})),companions:[{kind:reverse?'spell_copier':'resource_painter',level:18}],echo:null});
async function signedChallenge(challenge){const now=Math.floor(Date.now()/1000),nonce=randomBytes(32),hash=Buffer.from(challenge.config_hash);const x={server_id:challenge.server_id,room_id:challenge.room_id,request_id:challenge.request_id,player_slot:challenge.player_slot,pair_id:challenge.pair_id,config_hash:challenge.config_hash,nonce:[...nonce],issued_at:now,expires_at:now+60};x.a_signature=sig(a,applicationMessage({serverId:x.server_id,roomId:x.room_id,requestId:x.request_id,slot:x.player_slot,pairId:x.pair_id,configHash:hash,nonce,issuedAt:BigInt(now),expiresAt:BigInt(now+60)}));return x;}
async function status(room,token){return (await api(cgPort,`/rooms/${room}/`,{token}));}
async function poll(room,token,fn){for(let i=0;i<100;i++){const r=await api(cgPort,`/rooms/${room}`,{token});if(r.status===200&&fn(r.data))return r.data;await delay(50)}throw Error('status timeout');}
try{
 await ready(`http://127.0.0.1:${cgPort}/nope`);
 let created;for(let i=0;i<100;i++){created=await api(cgPort,'/rooms',{method:'POST',body:{}});if(created.status===200)break;await delay(50)}
 assert.equal(created.status,200,JSON.stringify(created));const p=created.data;assert(p.room_id&&!p.server_id);
 const request=(suffix,token,body={})=>api(cgPort,`/rooms/${p.room_id}/${suffix}`,{method:'POST',token,body});
 assert.equal((await request('intent',p.token,{server_id:'S1',pair_id:'missing'})).status,200);
 assert.equal((await request('intent',p.token,{server_id:'S1',pair_id:'pair'})).status,200);
 await delay(150);let before=await poll(p.room_id,p.token,()=>true);assert.equal(before.queue_length,2);assert.equal(before.processing,false);
 const q=(await request('join',null)).data;assert.equal(q.player_slot,2);
 const hash=createHash('sha256').update(await readFile('server/config/battle.json')).digest('hex');
 assert.equal((await request('prepare',p.token,{loadout:loadout(),software_version:"0.2.0",definitions_hash:hash})).status,200);
 assert.equal((await request('prepare',q.token,{loadout:loadout(true),software_version:"0.2.0",definitions_hash:hash})).status,200);
 let challenge=(await poll(p.room_id,p.token,r=>r.challenge)).challenge;
 assert.equal(challenge.pair_id,'missing');assert.equal((await request('sign',p.token,await signedChallenge(challenge))).status,400);
 challenge=(await poll(p.room_id,p.token,r=>r.challenge&&r.challenge.pair_id==='pair')).challenge;
 assert.equal((await api(cgPort,`/rooms/${p.room_id}/sign`,{method:'POST',token:q.token,body:await signedChallenge(challenge)})).status,409);
 const oldApplication=await signedChallenge(challenge);assert.equal((await request('sign',p.token,oldApplication)).status,200);
 assert.equal((await api(cgPort,`/rooms/${p.room_id}/entry`,{token:p.token})).status,409);
 assert.equal((await request('confirm',p.token)).status,200);
 assert.equal((await api(cgPort,`/rooms/${p.room_id}/entry`,{token:p.token})).status,409);
 assert.equal((await request('reject',q.token)).status,200);
 assert.equal((await request('intent',p.token,{server_id:'S1',pair_id:'pair'})).status,200);
 challenge=(await poll(p.room_id,p.token,r=>r.challenge)).challenge;
 assert.equal((await request('sign',p.token,await signedChallenge(challenge))).status,200);
 assert.equal((await request('confirm',p.token)).status,200);
 assert.equal((await request('confirm',q.token)).status,200);
 const e1=(await api(cgPort,`/rooms/${p.room_id}/entry`,{token:p.token})).data,e2=(await api(cgPort,`/rooms/${p.room_id}/entry`,{token:q.token})).data;
 assert.notEqual(e1.ticket,e2.ticket);assert.equal((await request('leave',q.token)).status,200);
 assert.equal((await api(cgPort,`/rooms/${p.room_id}/entry`,{token:p.token})).status,409);
 const replacement=(await request('join',null)).data;assert.equal(replacement.player_slot,2);
 assert.equal((await request('prepare',p.token,{loadout:loadout(),software_version:"0.2.0",definitions_hash:hash})).status,200);
 assert.equal((await request('prepare',replacement.token,{loadout:loadout(true),software_version:"0.2.0",definitions_hash:hash})).status,200);
 assert.equal((await request('intent',p.token,{server_id:'S1',pair_id:'pair'})).status,200);
 challenge=(await poll(p.room_id,p.token,r=>r.challenge)).challenge;
 assert.equal((await request('sign',p.token,oldApplication)).status,400);
 assert.equal((await request('intent',p.token,{server_id:'S1',pair_id:'pair'})).status,200);
 challenge=(await poll(p.room_id,p.token,r=>r.challenge)).challenge;
 assert.equal((await request('sign',p.token,await signedChallenge(challenge))).status,200);
 await request('confirm',p.token);await request('confirm',replacement.token);
 const a1=(await api(cgPort,`/rooms/${p.room_id}/entry`,{token:p.token})).data,a2=(await api(cgPort,`/rooms/${p.room_id}/entry`,{token:replacement.token})).data;
 assert.notEqual(a1.battle_id,e1.battle_id);assert.notEqual(a1.ticket,a2.ticket);
 const connect=async e=>{const ws=new WebSocket(e.battle_url);sockets.push(ws);ws.frames=[];ws.onmessage=ev=>{const m=JSON.parse(ev.data);if(m.type==='snapshot'){ws.frames.push(m);ws.send(JSON.stringify({type:'ack',seq:m.seq,token:m.ack_token}));}};await new Promise((resolve,reject)=>{ws.onopen=resolve;ws.onerror=reject});ws.send(JSON.stringify({type:'join_battle',battle_id:e.battle_id,player_slot:e.player_slot,ticket:e.ticket}));return ws;};
 const ws1=await connect(a1);await delay(150);assert(ws1.frames.length&&ws1.frames.every(f=>f.tick===0));const ws2=await connect(a2);for(let i=0;i<50&&!ws2.frames.some(f=>f.tick>0);i++)await delay(50);assert(ws2.frames.some(f=>f.tick>0));assert.equal(ws1.readyState,WebSocket.OPEN);assert.equal(ws2.readyState,WebSocket.OPEN);ws1.send(JSON.stringify({type:'move',x:70,y:60}));ws2.send(JSON.stringify({type:'move',x:130,y:60}));for(let i=0;i<100&&(!ws1.frames.some(f=>f.players.some(p=>p.id===2&&p.target.x===130))||!ws2.frames.some(f=>f.players.some(p=>p.id===1&&p.target.x===70)));i++)await delay(50);assert(ws1.frames.some(f=>f.players.some(p=>p.id===2&&p.target.x===130)));assert(ws2.frames.some(f=>f.players.some(p=>p.id===1&&p.target.x===70)));
 const other=(await api(cgPort,'/rooms',{method:'POST',body:{automatic:true}})).data;
 const orq=(suffix,token,body={})=>api(cgPort,`/rooms/${other.room_id}/${suffix}`,{method:'POST',token,body});
 const guest=(await orq('join',null)).data;
 await orq('prepare',other.token,{loadout:loadout(),software_version:"0.2.0",definitions_hash:hash});await orq('prepare',guest.token,{loadout:loadout(true),software_version:"0.2.0",definitions_hash:hash});
 await orq('intent',other.token,{server_id:'S1',pair_id:'pair'});
 const oc=(await poll(other.room_id,other.token,r=>r.challenge)).challenge;
 assert.equal((await orq('sign',other.token,await signedChallenge(oc))).status,200);
 let oe1=(await api(cgPort,`/rooms/${other.room_id}/entry`,{token:other.token})).data,oe2=(await api(cgPort,`/rooms/${other.room_id}/entry`,{token:guest.token})).data;
 const partial=await connect(oe1);await delay(150);assert(partial.frames.length&&partial.frames.every(frame=>frame.tick===0));
 assert.equal((await orq('unprepare',guest.token)).status,200);assert.equal((await api(cgPort,`/rooms/${other.room_id}/entry`,{token:other.token})).status,409);
 const stale=new WebSocket(oe2.battle_url);sockets.push(stale);await new Promise((resolve,reject)=>{stale.onopen=resolve;stale.onerror=reject});const staleClosed=new Promise((resolve,reject)=>{stale.onclose=resolve;setTimeout(()=>reject(Error('stale ticket remained connected')),3000).unref();});stale.send(JSON.stringify({type:'join_battle',battle_id:oe2.battle_id,player_slot:oe2.player_slot,ticket:oe2.ticket}));await staleClosed;
 await orq('prepare',guest.token,{loadout:loadout(true),software_version:"0.2.0",definitions_hash:hash});const newChallenge=(await poll(other.room_id,other.token,r=>r.challenge)).challenge;
 assert.notEqual(newChallenge.request_id,oc.request_id);assert.equal((await orq('sign',other.token,await signedChallenge(newChallenge))).status,200);
 const previousBattle=oe1.battle_id;oe1=(await api(cgPort,`/rooms/${other.room_id}/entry`,{token:other.token})).data;oe2=(await api(cgPort,`/rooms/${other.room_id}/entry`,{token:guest.token})).data;assert.notEqual(oe1.battle_id,previousBattle);
 assert.notEqual(oe1.battle_id,a1.battle_id);const ow1=await connect(oe1),ow2=await connect(oe2);for(let i=0;i<100&&!ow1.frames.some(f=>f.tick>0);i++)await delay(50);assert(ow1.frames.some(f=>f.tick>0));
 ow1.send(JSON.stringify({type:'move',x:90,y:70}));for(let i=0;i<100&&!ow2.frames.some(f=>f.players.some(p=>p.id===1&&p.target.x===90));i++)await delay(50);
 assert(ow2.frames.some(f=>f.players.some(p=>p.id===1&&p.target.x===90)));assert(ws2.frames.every(f=>f.players.every(p=>p.id!==1||p.target.x!==90)));
 console.log('PASS legacy confirmation and automatic entry, queue before full, reservation cancellation, replacement and battle isolation');
}finally{for(const ws of sockets)ws.close();for(const child of children){child.kill('SIGCONT');child.kill();}await rm(dir,{recursive:true,force:true});}
