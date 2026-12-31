import {protectPrivate} from '../support/private-fixture.mjs';
import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {createPrivateKey,createPublicKey,createHash,sign,randomBytes} from 'node:crypto';
import {spawn,execFileSync} from '../support/process.mjs';
import {mkdtemp,writeFile,readFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';
import {registrationMessage,applicationMessage,controllerMessage} from '../../client/src/authorization-codec.ts';
import {isSnapshot} from '../../client/src/snapshot.ts';
import {computeLayout} from '../../client/src/layout.ts';
import {toScreen,validateCalibration} from '../../client/src/projection.ts';
import {worldToView} from '../../client/src/viewpoint.ts';
import {teammateHudRect} from '../../client/src/hud.ts';

const dir=await mkdtemp(join(tmpdir(),'cg-duo-'));protectPrivate(dir);
const rescueScenario=process.env.CG_M64_RESCUE==='1',terminalScenario=process.env.CG_M64_TERMINAL==='1',autoScenario=process.env.CG_M68_DUO_AUTO==='1';let battleConfig;
if(rescueScenario||terminalScenario||autoScenario){const cfg=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8')));cfg.battle_seed=7;if(rescueScenario||terminalScenario)cfg.player_attack_range=1;cfg.mana_initial=10;if(rescueScenario){cfg.player_max_health=100;cfg.duo.rescue_seconds=process.env.CG_M66_INTERRUPT==='1'?4:2;}if(terminalScenario){cfg.duo.sudden_death_start=2;cfg.sudden_death_initial_ratio=2;}if(autoScenario){cfg.companion_initial_cooldown=.2;cfg.companion_next_cooldown=.2;}battleConfig=join(dir,'battle.json');await writeFile(battleConfig,JSON.stringify(cfg));}
const bin='server/target/debug/common-ground-server', ledger=join(dir,'ledger.json');
const manage='a'.repeat(64),battle='b'.repeat(64),mf=join(dir,'manage'),bf=join(dir,'battle');
await writeFile(mf,manage,{mode:0o600});await writeFile(bf,battle,{mode:0o600});protectPrivate(mf,bf);
const key=()=>createPrivateKey({key:Buffer.concat([Buffer.from('302e020100300506032b657004220420','hex'),randomBytes(32)]),format:'der',type:'pkcs8'});
const pub=k=>createPublicKey(k).export({type:'spki',format:'der'}).subarray(-32),sig=(k,m)=>[...sign(null,m,k)];
const pairs=Array.from({length:4},(_,i)=>({id:`pair-${i}`,a:key(),b:key()}));
execFileSync(bin,['auth-init','S1',ledger]);
for(const p of pairs){const ap=pub(p.a),bp=pub(p.b),message=registrationMessage({pairId:p.id,serverId:'S1',version:1,a:ap,b:bp});const f=join(dir,`${p.id}.json`);await writeFile(f,JSON.stringify({pair_id:p.id,server_id:'S1',a_public:[...ap],b_public:[...bp],version:1,a_signature:sig(p.a,message),b_signature:sig(p.b,message)}),{mode:0o600});execFileSync(bin,['auth-approve','S1',ledger,f]);}
const port=await new Promise(r=>{const s=net.createServer().listen(0,'127.0.0.1',()=>{const p=s.address().port;s.close(()=>r(p));});});
const adminPort=await new Promise(r=>{const s=net.createServer().listen(0,'127.0.0.1',()=>{const p=s.address().port;s.close(()=>r(p));});});
const adminEnv=process.platform==='win32'?{CG_MANAGED_ADMIN_TCP_PORT:String(adminPort),CG_MANAGED_ADMIN_INSTANCE:randomBytes(16).toString('hex'),CG_MANAGED_ADMIN_CREDENTIAL:randomBytes(32).toString('hex')}:{ };
const child=spawn(bin,[],{env:{...process.env,...adminEnv,...(battleConfig?{CG_BATTLE_CONFIG:battleConfig}:{}),CG_SERVER_MODE:'managed',CG_MANAGED_SERVER_ID:'S1',CG_MANAGED_ADMIN_SOCKET:join(dir,'admin.sock'),CG_MANAGED_AUTH_LEDGER:ledger,CG_MANAGED_MANAGEMENT_SECRET_FILE:mf,CG_MANAGED_BATTLE_SECRET_FILE:bf,CG_MANAGED_BIND:`127.0.0.1:${port}`,CG_MANAGED_CAPACITY:'3'},stdio:['ignore','pipe','pipe']});
let stderr='',browser;child.stderr.on('data',v=>stderr+=v);const sockets=[],extra=[];
async function freePort(){return await new Promise(r=>{const s=net.createServer().listen(0,'127.0.0.1',()=>{const p=s.address().port;s.close(()=>r(p));});});}
function launch(program,args,env){const p=spawn(program,args,{env:{...process.env,...env},stdio:['ignore','pipe','pipe']});p.stderr.on('data',v=>stderr+=v);extra.push(p);return p;}
async function api(port,path,token,body){const response=await fetch(`http://127.0.0.1:${port}${path}`,{method:body?'POST':'GET',headers:{...(token?{Authorization:'Bearer '+token}:{}),...(body?{'Content-Type':'application/json'}:{})},...(body?{body:JSON.stringify(body)}:{})});const raw=await response.text();assert(response.ok,`${path}: ${response.status} ${raw}`);return JSON.parse(raw);}
function packet(ws){return new Promise((resolve,reject)=>{const timer=setTimeout(()=>reject(Error('packet timeout')),5000);ws.addEventListener('message',e=>{clearTimeout(timer);resolve(JSON.parse(e.data));},{once:true});});}
async function connect(role,secret){const ws=new WebSocket(`ws://127.0.0.1:${port}`);sockets.push(ws);ws.frames=[];ws.addEventListener('message',e=>{const m=JSON.parse(e.data);if(m.type==='snapshot'){ws.frames.push(m);ws.send(JSON.stringify({type:'ack',seq:m.seq,token:m.ack_token}));}});await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j});ws.send(JSON.stringify({type:'gateway_auth',role,secret}));return ws;}
try{
 await raceWithTimeout(new Promise((r,j)=>{child.stdout.once('data',r);child.once('exit',c=>j(Error(`server exited ${c}: ${stderr}`)));}), 5000, ()=>{throw Error(`startup: ${stderr}`);});
 const loadouts=pairs.map((_,i)=>({cards:['disarming','spell_copy','circling_birds','biting_cat','random_lightning','flying_broomstick','exploding_sand','speed_increasing_spell'].map(kind=>({kind,level:18})),companions:[],echo:process.env.CG_M71_ECHO&&i===0?process.env.CG_M71_ECHO:process.env.CG_M71_TWINS==='1'&&i===0?'six_companion_carrier':i%2?'cheap_spell_caster':'expensive_spell_caster'}));
 const now=Math.floor(Date.now()/1000),apps=pairs.map((p,i)=>{const hash=createHash('sha256').update(JSON.stringify(loadouts[i])).digest(),nonce=randomBytes(32);const fields={serverId:'S1',roomId:'duo-room',requestId:'duo-request',slot:i+1,pairId:p.id,configHash:hash,nonce,issuedAt:BigInt(now),expiresAt:BigInt(now+60)};const message=applicationMessage(fields),asig=sig(p.a,message);return {server_id:'S1',room_id:'duo-room',request_id:'duo-request',player_slot:i+1,pair_id:p.id,config_hash:[...hash],nonce:[...nonce],issued_at:now,expires_at:now+60,a_signature:asig,b_signature:sig(p.b,controllerMessage(message,Buffer.from(asig)))};});
 const control=await connect('management',manage),reply=packet(control);control.send(JSON.stringify({type:'admit_duo',loadouts,applications:apps}));const admission=await reply;assert.equal(admission.type,'battle_admitted',JSON.stringify(admission));assert.equal(admission.tickets.length,4);
 const clients=[];for(let i=0;i<4;i++){const ws=await connect('battle',battle),p=packet(ws);ws.send(JSON.stringify({type:'join_battle',battle_id:admission.battle_id,player_slot:i+1,ticket:admission.tickets[i]}));const welcome=await p;assert.equal(welcome.player_id,i+1);clients.push(ws);}
 await delay(300);for(let i=0;i<4;i++){const frame=clients[i].frames.find(x=>x.tick>0);assert(frame,`slot ${i+1} did not receive advancing frame`);assert.equal(frame.mode,'duo');assert.equal(frame.players.length,4);assert(frame.private);assert(isSnapshot(frame),'client rejected real duo snapshot');const ally=(i+2)%4;assert.equal(frame.teammate.player_id,ally+1);assert.equal(frame.teammate.hand.length,4);assert.equal(frame.teammate.echo,loadouts[ally].echo);assert(frame.teammate.preview===null||typeof frame.teammate.preview.id==='number');}
 if(process.env.CG_M71_ECHO==='healer'){
  const own=clients[0].frames.find(f=>f.private?.echo==='healer');
  const ally=clients[2].frames.find(f=>f.teammate?.echo==='healer');
  const opponent=clients[1].frames.find(f=>f.private&&f.teammate);
  assert(Number.isSafeInteger(own.private.healer_attacks));
  assert(Number.isSafeInteger(ally.teammate.healer_attacks));
  assert.equal(opponent.private.healer_attacks,undefined);assert.equal(opponent.teammate.healer_attacks,undefined);
 }
 if(autoScenario){const own=clients[0].frames.at(-1).private.hand.map(c=>c.id),foreign=clients[1].frames.at(-1).private.hand[0].id;assert(!own.includes(foreign));clients[0].send(JSON.stringify({type:'auto_cast_card',card_id:foreign}));await delay(250);assert.deepEqual(clients[0].frames.at(-1).private.hand.map(c=>c.id),own,'foreign instance must not rotate own hand');}
 const replay=await connect('battle',battle),p=packet(replay);replay.send(JSON.stringify({type:'join_battle',battle_id:admission.battle_id,player_slot:1,ticket:admission.tickets[0]}));assert.equal((await p).message,'unauthorized_or_invalid');
 const infoWs=await connect('management',manage),infoReply=packet(infoWs);infoWs.send(JSON.stringify({type:'server_info'}));const info=await infoReply;
 const [sgPort,managementPort,controllerPort,cgPort]=await Promise.all([freePort(),freePort(),freePort(),freePort()]);
 const access='c'.repeat(64),gateway='d'.repeat(64),admin='e'.repeat(64);for(const [name,value] of [['access',access],['gateway',gateway],['admin',admin]])await writeFile(join(dir,name),value,{mode:0o600});protectPrivate(...['access','gateway','admin'].map(n=>join(dir,n)));
 const pairConfig={};for(const pair of pairs){const f=join(dir,`${pair.id}.key`);await writeFile(f,pair.b.export({type:'pkcs8',format:'der'}).subarray(-32),{mode:0o600});protectPrivate(f);pairConfig[pair.id]={a_public:pub(pair.a).toString('hex'),b_private_file:f,server_id:'S1',enabled:true};}
 await writeFile(join(dir,'controller-state'),JSON.stringify({schema:1,disabled:{}}),{mode:0o600});
 await writeFile(join(dir,'controller.json'),JSON.stringify({controller_gateway_secret_file:join(dir,'gateway'),controller_admin_secret_file:join(dir,'admin'),controller_state_file:join(dir,'controller-state'),servers:{S1:{management_url:`ws://127.0.0.1:${managementPort}/management`,management_access_file:join(dir,'access'),battle_url:`ws://127.0.0.1:${sgPort}/battle`}},pairs:pairConfig}),{mode:0o600});
 protectPrivate(join(dir,'controller-state'),join(dir,'controller.json'));
 const python=process.env.CG_TEST_PYTHON??'controller/.venv/bin/python';
 launch(python,['gateway/server_gateway.py'],{CG_GATEWAY_SERVER_HOST:'127.0.0.1',CG_GATEWAY_SERVER_PORT:String(port),CG_GATEWAY_BIND_PORT:String(sgPort),CG_GATEWAY_MANAGEMENT_PORT:String(managementPort),CG_GATEWAY_MANAGEMENT_SECRET_FILE:mf,CG_GATEWAY_BATTLE_SECRET_FILE:bf,CG_GATEWAY_MANAGEMENT_ACCESS_FILE:join(dir,'access')});
 launch(python,['controller/main.py'],{CG_CONTROLLER_CONFIG:join(dir,'controller.json'),CG_CONTROLLER_BIND_PORT:String(controllerPort)});
 launch(python,['gateway/controller_gateway.py'],{CG_CONTROLLER_GATEWAY_SECRET_FILE:join(dir,'gateway'),CG_CONTROLLER_GATEWAY_UPSTREAM:`http://127.0.0.1:${controllerPort}`,CG_CONTROLLER_GATEWAY_PORT:String(cgPort)});
 let ready=false;for(let i=0;i<100;i++){try{const probe=await fetch(`http://127.0.0.1:${cgPort}/rooms`,{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({server_id:'invalid'})});if(probe.status===400){ready=true;break;}}catch{}await delay(50);}assert(ready,stderr);
 const room=await api(cgPort,'/rooms',null,{mode:'duo',automatic:true}),members=[room];const initialSeats=await api(cgPort,`/rooms/${room.room_id}/seats`);assert.deepEqual(initialSeats.occupied,[true,false,false,false]);assert.equal(initialSeats.mode,'duo');for(let i=1;i<4;i++)members.push(await api(cgPort,`/rooms/${room.room_id}/join`,null,{}));assert.deepEqual((await api(cgPort,`/rooms/${room.room_id}/seats`)).occupied,[true,true,true,true]);
 for(let i=0;i<4;i++){await api(cgPort,`/rooms/${room.room_id}/intent`,members[i].token,{server_id:'S1',pair_id:pairs[i].id});await api(cgPort,`/rooms/${room.room_id}/prepare`,members[i].token,{loadout:loadouts[i],software_version:"0.2.0",definitions_hash:info.config_hash});}
 for(let i=0;i<4;i++){let state;for(let n=0;n<100;n++){state=await api(cgPort,`/rooms/${room.room_id}`,members[i].token);if(state.challenge)break;await delay(30);}assert(state.challenge,`missing challenge ${i}: ${JSON.stringify(state)} ${stderr}`);const c=state.challenge,nonce=randomBytes(32),issued=Math.floor(Date.now()/1000),msg=applicationMessage({serverId:c.server_id,roomId:c.room_id,requestId:c.request_id,slot:c.player_slot,pairId:c.pair_id,configHash:Buffer.from(c.config_hash),nonce,issuedAt:BigInt(issued),expiresAt:BigInt(issued+60)});await api(cgPort,`/rooms/${room.room_id}/sign`,members[i].token,{server_id:c.server_id,room_id:c.room_id,request_id:c.request_id,player_slot:c.player_slot,pair_id:c.pair_id,config_hash:c.config_hash,nonce:[...nonce],issued_at:issued,expires_at:issued+60,a_signature:sig(pairs[i].a,msg)});}
 const formal=[],entries=[];for(let i=0;i<4;i++){const e=await api(cgPort,`/rooms/${room.room_id}/entry`,members[i].token);entries.push(e);const ws=new WebSocket(e.battle_url);sockets.push(ws);ws.frames=[];ws.onmessage=ev=>{const frame=JSON.parse(ev.data);if(frame.type==='welcome')ws.resume=frame.resume_token;if(frame.type==='snapshot'){ws.frames.push(frame);ws.send(JSON.stringify({type:'ack',seq:frame.seq,token:frame.ack_token}));}};await new Promise((resolve,reject)=>{ws.onopen=resolve;ws.onerror=reject;});ws.send(JSON.stringify({type:'join_battle',battle_id:e.battle_id,player_slot:e.player_slot,ticket:e.ticket}));formal.push(ws);}
 await delay(300);for(const ws of formal)assert(ws.frames.some(f=>f.tick>0&&f.mode==='duo'&&isSnapshot(f)),'formal four-player snapshot missing');
 if(rescueScenario){
  let choice;for(const index of [0,2]){const card=formal[index].frames.at(-1).private.hand.find(c=>c.kind==='exploding_sand'||c.kind==='disarming');if(card){choice={index,card};break;}}assert(choice,'seeded fixture must expose a damaging spell');
  const target=choice.index===0?1:3,rescuer=target===1?3:1,y=target===1?50:120;
  formal[choice.index].send(JSON.stringify({type:'cast_card',card_id:choice.card.id,x:210,y}));
  let down;for(let n=0;n<120;n++){down=formal[rescuer].frames.at(-1)?.players.find(p=>p.id===target+1);if(down?.downed)break;await delay(50);}assert(down?.downed,'spell did not knock down target');
  const targetToken=formal[target].resume,rescuerToken=formal[rescuer].resume;formal[rescuer].send(JSON.stringify({type:'rescue',target_player:target+1}));await delay(250);
  for(const index of [target,rescuer]){const closed=new Promise(resolve=>formal[index].addEventListener('close',resolve,{once:true}));formal[index].close();await closed;}await delay(150);
  async function recover(index,token){const ws=new WebSocket(entries[index].battle_url);sockets.push(ws);ws.frames=[];ws.addEventListener('message',ev=>{const m=JSON.parse(ev.data);if(m.type==='snapshot'){ws.frames.push(m);ws.send(JSON.stringify({type:'ack',seq:m.seq,token:m.ack_token}));}});await new Promise((resolve,reject)=>{ws.onopen=resolve;ws.onerror=reject;});const reply=packet(ws);ws.send(JSON.stringify({type:'resume_battle',version:1,battle_id:entries[index].battle_id,player_slot:index+1,ticket:token}));const welcome=await reply;assert.equal(welcome.player_id,index+1);return ws;}
  const resumedRescuer=await recover(rescuer,rescuerToken);let revived;for(let n=0;n<100;n++){revived=resumedRescuer.frames.at(-1)?.players.find(p=>p.id===target+1);if(revived&&!revived.downed&&revived.knockdowns===1)break;await delay(50);}assert(revived&&!revived.downed&&revived.knockdowns===1,'rescue did not finish across disconnect');
  const resumedTarget=await recover(target,targetToken);for(let n=0;n<50&&!resumedTarget.frames.length;n++)await delay(20);assert(isSnapshot(resumedTarget.frames.at(-1)),'restored player did not receive private snapshot');
  console.log('PASS four-client real Gateway/Controller Battle: knockdown, rescue across disconnect and recovery');
 }
 if(!rescueScenario&&!terminalScenario){
 const destinations=[{x:115,y:50},{x:135,y:50},{x:115,y:120},{x:135,y:120}];
 for(let i=0;i<4;i++)formal[i].send(JSON.stringify({type:'move',...destinations[i]}));
 await delay(250);for(let i=0;i<4;i++){const frame=formal[i].frames.at(-1),self=frame.players.find(p=>p.id===i+1);assert.equal(self.target.x,destinations[i].x);assert.equal(self.target.y,destinations[i].y);assert.equal(self.team,i%2?'b':'a');}
 await delay(2500);const normalShots=formal[0].frames.flatMap(f=>f.projectiles).filter(p=>p.visual==='normal_blue'||p.visual==='normal_orange');assert(normalShots.some(p=>p.team==='a')&&normalShots.some(p=>p.team==='b'),'missing ordinary attacks');assert(normalShots.every(p=>p.visual===(p.team==='a'?'normal_blue':'normal_orange')),'attack visuals must follow team, including slots 3 and 4');
 let beforeCast,usable;for(let n=0;n<200;n++){beforeCast=formal[2].frames.at(-1);usable=beforeCast.private.hand.find(c=>c.available&&['disarming','exploding_sand','circling_birds','biting_cat','speed_increasing_spell','flying_broomstick','random_lightning'].includes(c.kind));if(usable)break;await delay(30);}assert(usable,'teammate fixture needs a usable spell');
 formal[2].send(JSON.stringify({type:'cast_card',card_id:usable.id,x:180,y:120}));
 let changed;for(let n=0;n<100;n++){changed=formal[2].frames.find(f=>f.tick>beforeCast.tick&&!f.private.hand.some(c=>c.id===usable.id));if(changed)break;await delay(30);}assert(changed,'teammate cast did not rotate');
 let observed;for(let n=0;n<100;n++){observed=formal[0].frames.find(f=>f.tick>=changed.tick&&f.teammate?.player_id===3&&!f.teammate.hand.some(c=>c.id===usable.id));if(observed)break;await delay(30);}assert(observed,'ally did not see teammate rotation');
 const authoritative=formal[2].frames.find(f=>f.tick===observed.tick);assert(authoritative,'matching teammate snapshot missing');const withoutPlacement=value=>Array.isArray(value)?value.map(withoutPlacement):value&&typeof value==='object'?Object.fromEntries(Object.entries(value).filter(([key])=>key!=='placement')):value;for(const field of ['hand','preview','companion','companion_count','companion_ready','companion_remaining','companion_full','move_cards','move_regen_progress','move_regen_interval','mana','mana_max','echo','echo_cast_count'])assert.deepEqual(observed.teammate[field],withoutPlacement(authoritative.private[field]),`teammate ${field}`);assert(!JSON.stringify(observed.teammate).includes('\"placement\"'),'teammate HUD must not receive private placement metadata');assert(!observed.teammate.card_notices?.length);assert(!observed.teammate.steal_notices?.length);
 const opponent=formal[1].frames.find(f=>f.tick===observed.tick);assert(opponent);assert.equal(opponent.teammate.player_id,4);assert(!JSON.stringify(opponent.teammate).includes('"player_id":3'),'opponent received wrong private teammate');
 const resumeToken=formal[3].resume;assert(resumeToken);const closed=new Promise(r=>formal[3].addEventListener('close',r,{once:true}));formal[3].close();await closed;const before=formal[0].frames.at(-1).tick;await delay(150);assert(formal[0].frames.at(-1).tick>before,'other clients stalled after disconnect');assert.deepEqual(formal[0].frames.at(-1).connected_slots,[true,true,true,false]);
 const resumed=new WebSocket(entries[3].battle_url);sockets.push(resumed);resumed.frames=[];resumed.addEventListener('message',ev=>{const frame=JSON.parse(ev.data);if(frame.type==='snapshot'){resumed.frames.push(frame);resumed.send(JSON.stringify({type:'ack',seq:frame.seq,token:frame.ack_token}));}});await new Promise((resolve,reject)=>{resumed.onopen=resolve;resumed.onerror=reject;});const resumedReply=packet(resumed);resumed.send(JSON.stringify({type:'resume_battle',version:1,battle_id:entries[3].battle_id,player_slot:4,ticket:resumeToken}));const resumedWelcome=await resumedReply;assert.equal(resumedWelcome.player_id,4);assert.notEqual(resumedWelcome.resume_token,resumeToken);for(let n=0;n<50&&!resumed.frames.length;n++)await delay(20);const restored=resumed.frames.at(-1);assert(restored&&isSnapshot(restored));assert.deepEqual(restored.connected_slots,[true,true,true,true]);assert.equal(restored.players.find(p=>p.id===4).target.x,destinations[3].x);
 const resumedClosed=new Promise(r=>resumed.addEventListener('close',r,{once:true}));resumed.close();await resumedClosed;await delay(150);
 const stale=new WebSocket(entries[3].battle_url);sockets.push(stale);await new Promise((resolve,reject)=>{stale.onopen=resolve;stale.onerror=reject;});const staleReply=packet(stale);stale.send(JSON.stringify({type:'resume_battle',version:1,battle_id:entries[3].battle_id,player_slot:4,ticket:resumeToken}));assert.equal((await staleReply).message,'unauthorized_or_invalid');
 const fresh=new WebSocket(entries[3].battle_url);sockets.push(fresh);await new Promise((resolve,reject)=>{fresh.onopen=resolve;fresh.onerror=reject;});const freshReply=packet(fresh);fresh.send(JSON.stringify({type:'resume_battle',version:1,battle_id:entries[3].battle_id,player_slot:4,ticket:resumedWelcome.resume_token}));assert.equal((await freshReply).player_id,4);
 }else if(terminalScenario){for(let n=0;n<100&&!formal.every(ws=>ws.frames.some(f=>f.result));n++)await delay(50);for(const ws of formal){assert.equal(ws.frames.find(f=>f.result)?.result.team,'a');ws.send(JSON.stringify({type:'leave_battle',version:1}));}}
 const vitePort=await freePort();launch(process.execPath,['client/node_modules/vite/bin/vite.js','client','--config','client/vite.config.js','--host','127.0.0.1','--port',String(vitePort)],{CG_CONTROLLER_GATEWAY_URL:`http://127.0.0.1:${cgPort}`,...(battleConfig?{CG_BATTLE_CONFIG:battleConfig}:{})});
 let viteReady=false;for(let i=0;i<100;i++){try{if((await fetch(`http://127.0.0.1:${vitePort}/`)).ok){viteReady=true;break;}}catch{}await delay(50);}assert(viteReady,stderr);
 const {chromium}=await import("../browser-dependency.mjs");browser=await chromium.launch({...(process.env.CG_CHROME_PATH ? {executablePath:process.env.CG_CHROME_PATH} : {channel:'chrome'}),headless:true,args:['--no-sandbox']});
 const browserPairs=[pairs[0],pairs[1],pairs[0],pairs[3]];
 const pages=[];for(let i=0;i<4;i++){
  const context=await browser.newContext({viewport:i===3&&process.env.CG_M64_DESKTOP_RESCUE!=='1'?{width:844,height:390}:{width:1280,height:800}}),page=await context.newPage();pages.push(page);
  const deck={...loadouts[i],companions:[{kind:'resource_painter',level:18},{kind:'spell_copier',level:18},{kind:'ball_striker',level:18}]};
  await page.addInitScript(({d,capture})=>{localStorage.setItem('cg-decks-v1',JSON.stringify({selected:0,decks:[d]}));window.__duoSent=[];window.__duoFrames=[];window.__rescueBeamCount=0;const stroke=CanvasRenderingContext2D.prototype.stroke;CanvasRenderingContext2D.prototype.stroke=function(...args){if(this.strokeStyle==='#ffe78b')window.__rescueBeamCount++;return stroke.apply(this,args);};const Original=window.WebSocket;window.WebSocket=class extends Original{constructor(...args){super(...args);window.__duoSocket=this;if(capture){let last=0;this.addEventListener('message',async e=>{if(performance.now()-last<80)return;last=performance.now();try{const raw=typeof e.data==='string'?e.data:await new Response(new Blob([e.data]).stream().pipeThrough(new DecompressionStream('gzip'))).text(),m=JSON.parse(raw);if(m.type==='snapshot'){window.__duoFrames.push(m);if(window.__duoFrames.length>150)window.__duoFrames.shift();}}catch{}});}}send(data){window.__duoSent.push(typeof data==='string'?data:'binary');if(capture&&typeof data==='string'){try{if(JSON.parse(data).type==='card_format')return;}catch{}}super.send(data);}};},{d:deck,capture:rescueScenario||autoScenario});
  const pair=browserPairs[i],f=join(dir,`player-${i}.json`);await writeFile(f,JSON.stringify({schema:1,server_id:'S1',server_url:`ws://127.0.0.1:${sgPort}/battle`,pair_id:pair.id,a_public:pub(pair.a).toString('hex'),private_pkcs8:pair.a.export({type:'pkcs8',format:'der'}).toString('base64')}),{mode:0o600});
  await page.goto(`http://127.0.0.1:${vitePort}/?launcher=1`);await page.getByRole('button',{name:'设置',exact:true}).click();await page.locator('input[type=file]').setInputFiles(f);await page.getByText('已读取服务器授权配置').waitFor({timeout:15000});await page.getByRole('button',{name:'关闭',exact:true}).click();
 }
 await pages[0].getByLabel('对战模式').selectOption('duo');await pages[0].getByRole('button',{name:'创建房间',exact:true}).click();await pages[0].waitForFunction(()=>document.querySelector('input[placeholder="房间 ID"]')?.value.length===32);const browserRoom=await pages[0].locator('input[placeholder="房间 ID"]').inputValue();
 for(let i=1;i<4;i++){await pages[i].locator('input[placeholder="房间 ID"]').fill(browserRoom);await pages[i].waitForFunction(()=>document.querySelector('[aria-label="加入席位"]')?.options.length===4);assert.equal(await pages[i].getByLabel('加入席位').isVisible(),i<3,'seat selector must be hidden when only one seat remains');await pages[i].getByRole('button',{name:'加入房间',exact:true}).click();await pages[i].getByText('已加入房间').waitFor();}
 for(const page of pages)await page.getByRole('button',{name:'准备',exact:true}).click();
 await Promise.all(pages.map(page=>page.waitForURL('**/battle',{timeout:30000})));
 if(autoScenario){
  const config=JSON.parse(await readFile('client/public/layout.json','utf8')),cal=validateCalibration(JSON.parse(await readFile('client/public/projection-duo.json','utf8')));
  for(const index of [0,3]){
   const page=pages[index];await page.waitForFunction(()=>window.__duoFrames.at(-1)?.private?.hand?.some(c=>c.available&&c.kind!=='flying_broomstick'),null,{timeout:15000});
   const frame=await page.evaluate(()=>window.__duoFrames.at(-1)),viewport=page.viewportSize(),mode=await page.evaluate(()=>document.documentElement.dataset.displayMode),layout=computeLayout(viewport.width,viewport.height,mode,config,frame,cal),cardIndex=frame.private.hand.findIndex(c=>c.available&&c.kind!=='flying_broomstick'),card=frame.private.hand[cardIndex],rect=layout.cards[cardIndex+2],x=rect.x+rect.width/2,y=rect.y+rect.height/2;
   const ally=teammateHudRect(layout),allyX=ally.x+ally.width/2,allyY=ally.y+ally.height/2;
   const beforeInterleave=await page.evaluate(()=>window.__duoSent.length);await page.mouse.click(x,y);await page.mouse.click(allyX,allyY);await page.mouse.click(x,y);
   assert(!(await page.evaluate(n=>window.__duoSent.slice(n),beforeInterleave)).some(s=>{try{return JSON.parse(s).type==='auto_cast_card'}catch{return false}}),'an intervening ally HUD click must not form a double tap');
   await page.mouse.click(allyX,allyY);
   if(index===3){const cdp=await page.context().newCDPSession(page);for(let i=0;i<2;i++){await cdp.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{x,y,id:1}]});await cdp.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});await delay(70);}}
   else {await page.mouse.click(x,y,{clickCount:2,delay:70});}
   await page.waitForFunction(id=>window.__duoSent.some(s=>{try{const m=JSON.parse(s);return m.type==='auto_cast_card'&&m.card_id===id}catch{return false}}),card.id,{timeout:5000});
   await page.waitForFunction(id=>window.__duoFrames.some(f=>f.private.hand.every(c=>c.id!==id)),card.id,{timeout:5000});
   assert.equal(await page.evaluate(id=>window.__duoSent.filter(s=>{try{const m=JSON.parse(s);return m.type==='auto_cast_card'&&m.card_id===id}catch{return false}}).length,card.id),1);
   const before=await page.evaluate(()=>window.__duoSent.length);await page.mouse.click(allyX,allyY,{clickCount:2,delay:70});
   assert(!(await page.evaluate(n=>window.__duoSent.slice(n),before)).some(s=>{try{return JSON.parse(s).type.startsWith('auto_cast')}catch{return false}}),'ally HUD must remain read-only');
  }
  for(const index of [0,3])for(const expected of ['resource_painter','spell_copier']){
   const page=pages[index];await page.waitForFunction(({kind,id})=>{const f=window.__duoFrames.at(-1),p=f?.private;return p?.companion_ready&&!p.casting&&!f.players.find(u=>u.id===id)?.effects.block_cast&&p.companion?.kind===kind},{kind:expected,id:index+1},{timeout:8000});
   const frame=await page.evaluate(()=>window.__duoFrames.at(-1)),viewport=page.viewportSize(),mode=await page.evaluate(()=>document.documentElement.dataset.displayMode),layout=computeLayout(viewport.width,viewport.height,mode,config,frame,cal),rect=layout.cards[1],id=frame.private.companion.id;
   const x=rect.x+rect.width/2,y=rect.y+rect.height/2;
   if(index===3){const cdp=await page.context().newCDPSession(page);for(let i=0;i<2;i++){await cdp.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{x,y,id:1}]});await cdp.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});await delay(70);}}
   else await page.mouse.click(x,y,{clickCount:2,delay:70});
   await page.waitForFunction(id=>window.__duoSent.some(s=>{try{const m=JSON.parse(s);return m.type==='auto_cast_companion'&&m.card_id===id}catch{return false}}),id,{timeout:5000});
   await page.waitForFunction(id=>window.__duoFrames.some(f=>f.private.companion?.id!==id),id,{timeout:5000});
   assert.equal(await page.evaluate(id=>window.__duoSent.filter(s=>{try{const m=JSON.parse(s);return m.type==='auto_cast_companion'&&m.card_id===id}catch{return false}}).length,id),1);
  }
  console.log('PASS duo desktop/mobile automatic hand and companion input, authority and read-only ally');
 }
 if(rescueScenario){
  for(const page of pages)await page.waitForFunction(()=>window.__duoFrames.some(f=>f.tick>0&&f.private?.hand?.length),null,{timeout:15000});
  for(const page of pages){const viewport=page.viewportSize(),mode=await page.evaluate(()=>document.documentElement.dataset.displayMode),frame=await page.evaluate(()=>window.__duoFrames.at(-1)),config=JSON.parse(await readFile('client/public/layout.json','utf8')),cal=validateCalibration(JSON.parse(await readFile('client/public/projection-duo.json','utf8'))),rect=teammateHudRect(computeLayout(viewport.width,viewport.height,mode,config,frame,cal)),before=await page.evaluate(()=>window.__duoSent.length);await page.mouse.click(rect.x+rect.width/2,rect.y+rect.height/2);await delay(50);const added=await page.evaluate(n=>window.__duoSent.slice(n),before);assert(!added.some(x=>{try{return ['move','cast_card','cast_companion'].includes(JSON.parse(x).type)}catch{return false}}),'read-only teammate HUD produced battle input');}
  let choice;for(const index of [0,2]){const card=await pages[index].evaluate(()=>window.__duoFrames.at(-1).private.hand.find(c=>c.kind==='exploding_sand'||c.kind==='disarming'));if(card){choice={index,card};break;}}assert(choice,'browser fixture needs a damaging spell');
  const target=choice.index===0?1:3,rescuer=target===1?3:1,y=target===1?50:120;
  await pages[choice.index].evaluate(({id,y})=>window.__duoSocket.send(JSON.stringify({type:'cast_card',card_id:id,x:210,y})),{id:choice.card.id,y});
  const button=pages[rescuer].locator('#rescue-teammate');await button.waitFor({state:'visible',timeout:12000});
  const layoutCfg=JSON.parse(await readFile('client/public/layout.json','utf8')),calibration=validateCalibration(JSON.parse(await readFile('client/public/projection-duo.json','utf8'))),viewport=pages[rescuer].viewportSize(),mode=await pages[rescuer].evaluate(()=>document.documentElement.dataset.displayMode),frame=await pages[rescuer].evaluate(()=>window.__duoFrames.at(-1)),victim=frame.players.find(p=>p.id===target+1),layout=computeLayout(viewport.width,viewport.height,mode,layoutCfg,frame,calibration),expected=toScreen(worldToView(victim.position,frame.width,2),layout.projection),box=await button.boundingBox();
  assert(Math.abs(box.x+box.width/2-expected.x)<3,'rescue button must follow projected teammate');assert(box.y+box.height<expected.y,'rescue button must be above teammate');
  const teamBar=teammateHudRect(layout);assert(box.x+box.width<=teamBar.x||box.x>=teamBar.x+teamBar.width||box.y+box.height<=teamBar.y||box.y>=teamBar.y+teamBar.height,'rescue button overlaps teammate HUD');
  if(process.env.CG_M66_SCREENSHOT)await pages[rescuer].screenshot({path:process.env.CG_M66_SCREENSHOT});
  const beforeMove=await pages[rescuer].evaluate(()=>window.__duoSent.filter(x=>{try{return JSON.parse(x).type==='move'}catch{return false}}).length);await button.click();await delay(100);assert.equal(await pages[rescuer].evaluate(()=>window.__duoSent.filter(x=>{try{return JSON.parse(x).type==='move'}catch{return false}}).length),beforeMove,'rescue click must not send movement');
  await pages[rescuer].waitForFunction(target=>window.__duoSent.some(x=>{try{const m=JSON.parse(x);return m.type==='rescue'&&m.target_player===target}catch{return false}}),target+1,{timeout:5000});
  await pages[rescuer].waitForFunction(()=>window.__rescueBeamCount>0,null,{timeout:5000});
  if(process.env.CG_M66_INTERRUPT==='1'){
   const page=pages[rescuer];await page.waitForFunction(id=>window.__duoFrames.at(-1)?.players.some(p=>p.id===id&&p.rescuing),rescuer+1,{timeout:5000});
   const card=await page.evaluate(()=>window.__duoFrames.at(-1).private.hand.find(c=>c.available));assert(card,'fixture needs an available card to interrupt rescue');
   await page.evaluate(id=>window.__duoSocket.send(JSON.stringify({type:'cast_card',card_id:id,x:200,y:90})),card.id);
   await page.waitForFunction(id=>window.__duoFrames.at(-1)?.players.some(p=>p.id===id&&!p.rescuing),rescuer+1,{timeout:5000});
   await delay(200);const stopped=await page.evaluate(()=>window.__rescueBeamCount);await delay(200);assert.equal(await page.evaluate(()=>window.__rescueBeamCount),stopped,'beam must stop after interrupted rescue');
   const interrupted=await page.evaluate(target=>{const f=window.__duoFrames.at(-1),p=f.players.find(p=>p.id===target),ring=parseFloat(document.querySelector('#battle-actions').style.getPropertyValue('--rescue-progress'));return {progress:p.rescue_progress,duration:f.rescue_duration,ring};},target+1);
   assert(interrupted.progress>0&&interrupted.progress<interrupted.duration,'interrupted rescue keeps its completed progress');
   assert(Math.abs(interrupted.ring-interrupted.progress/interrupted.duration*100)<.1,'ring must show authoritative saved rescue progress');
   await page.waitForFunction(()=>!document.querySelector('#rescue-teammate')?.disabled,null,{timeout:5000});
   await button.waitFor({state:'visible',timeout:5000});await button.click();await page.waitForFunction(id=>window.__duoFrames.at(-1)?.players.some(p=>p.id===id&&p.rescuing),rescuer+1,{timeout:5000});
   await page.waitForFunction(({target,progress})=>window.__duoFrames.at(-1)?.players.some(p=>p.id===target&&p.rescue_progress>progress),{target:target+1,progress:interrupted.progress},{timeout:5000});
   console.log('PASS authoritative cast interrupts rescue beam and a later rescue restarts');
  }
  await pages[rescuer].waitForFunction(target=>window.__duoFrames.some(f=>f.players.some(p=>p.id===target&&!p.downed&&p.knockdowns===1)),target+1,{timeout:10000});
  await delay(250);const beamsAfter=await pages[rescuer].evaluate(()=>window.__rescueBeamCount);await delay(250);assert.equal(await pages[rescuer].evaluate(()=>window.__rescueBeamCount),beamsAfter,'beam must stop after revival');
  console.log(`PASS browser rescue button through authoritative duo Battle (slot ${rescuer+1}, viewport ${viewport.width}x${viewport.height})`);
  if(process.env.CG_M64_SPECTATOR==='1'){
   for(const round of [2,3]){
    await pages[rescuer].waitForFunction(target=>{const p=window.__duoFrames.at(-1)?.players.find(p=>p.id===target);return p&&!p.downed&&!(p.protection_remaining>0)},target+1,{timeout:12000});
    let next;for(const index of [0,2]){const card=await pages[index].evaluate(()=>window.__duoFrames.at(-1).private.hand.find(c=>(c.kind==='exploding_sand'||c.kind==='disarming')&&c.available));if(card){next={index,card};break;}}assert(next,`missing damaging hand card for knockdown ${round}`);
    await pages[next.index].evaluate(({id,y})=>window.__duoSocket.send(JSON.stringify({type:'cast_card',card_id:id,x:210,y})),{id:next.card.id,y});
    await pages[rescuer].waitForFunction(({target,round})=>window.__duoFrames.at(-1)?.players.some(p=>p.id===target&&p.downed&&p.knockdowns===round),{target:target+1,round},{timeout:12000});
    if(round===2){await button.waitFor({state:'visible',timeout:3000});await button.click();await pages[rescuer].waitForFunction(target=>window.__duoFrames.at(-1)?.players.some(p=>p.id===target&&!p.downed&&p.knockdowns===2),target+1,{timeout:10000});}
    else{await button.waitFor({state:'hidden',timeout:3000});await pages[target].evaluate(()=>window.__duoSocket.send(JSON.stringify({type:'move',x:180,y:80})));const before=await pages[target].evaluate(id=>window.__duoFrames.at(-1).players.find(p=>p.id===id).position,target+1);await delay(300);const after=await pages[target].evaluate(id=>window.__duoFrames.at(-1).players.find(p=>p.id===id).position,target+1);assert.deepEqual(after,before);}
   }
   console.log('PASS third knockdown spectator status and rejected movement');
  }
 }else if(terminalScenario){
  await Promise.all(pages.map(page=>page.locator('#return-launcher').waitFor({state:'visible',timeout:10000})));
  for(const page of pages){
   const captures=await page.locator('#field').evaluate(canvas=>{let n=0;const old=canvas.setPointerCapture;canvas.setPointerCapture=()=>{n++};const r=canvas.getBoundingClientRect();for(let y=0;y<r.height;y+=24)for(let x=0;x<r.width;x+=24)canvas.dispatchEvent(new PointerEvent('pointerdown',{bubbles:true,pointerId:1,clientX:r.left+x,clientY:r.top+y}));canvas.setPointerCapture=old;return n;});
   assert.equal(captures,0,'terminal state must not start a new drag');
   assert(await page.locator('#rescue-teammate').isHidden(),'terminal state must hide rescue');
  }
  for(const page of pages)await page.locator('#return-launcher').click();
  for(const page of pages)await page.waitForFunction(id=>document.body.textContent?.includes(`房间 ${id.slice(0,8)}`),browserRoom,{timeout:15000});
  for(const page of pages)await page.getByRole('button',{name:'准备',exact:true}).waitFor({state:'visible',timeout:15000});
  for(const page of pages){const card=page.getByRole('button',{name:'基础卡槽位 1',exact:true});await card.waitFor({state:'visible'});assert(await card.isEnabled(),'deck slot remains disabled after return');await card.click();assert(await page.locator('.deck-overlay').isVisible(),'deck editor did not open after return');await page.getByRole('button',{name:'←',exact:true}).click();await page.getByRole('button',{name:'←',exact:true}).click();}
  for(const page of pages)await page.getByRole('button',{name:'准备',exact:true}).click();
  await Promise.all(pages.map(page=>page.waitForURL('**/battle',{timeout:30000})));
  await Promise.all(pages.map(page=>page.locator('#return-launcher').waitFor({state:'visible',timeout:10000})));
  console.log('PASS four-browser terminal, room return and second Battle');
 }else{
 for(let i=0;i<4;i++){
  await pages[i].waitForFunction(()=>window.__duoSent.some(x=>x.includes('"type":"ack"')),{timeout:10000});assert.equal(await pages[i].locator('#field').count(),1);
  const box=await pages[i].locator('#field').boundingBox();let sent=false;
  for(const y of [.25,.35,.45]){await pages[i].mouse.click(box.x+box.width*.4,box.y+box.height*y);await delay(40);if(await pages[i].evaluate(()=>window.__duoSent.some(x=>x.includes('"type":"move"')))){sent=true;break;}}
  assert(sent,`browser slot ${i+1} could not send movement`);
  const coords=await pages[i].evaluate(async slot=>{const {computeLayout}=await import('/src/layout.ts'),{toScreen}=await import('/src/projection.ts'),{effectiveDisplayMode,readDisplayMode}=await import('/src/display-mode.ts');const canvas=document.querySelector('#field'),rect=canvas.getBoundingClientRect(),cfg=await(await fetch('/layout.json')).json(),cal=await(await fetch('/projection-duo.json')).json(),mode=effectiveDisplayMode(readDisplayMode(),matchMedia('(pointer: coarse)').matches),l=computeLayout(rect.width,rect.height,mode,cfg,{width:250,height:180,mode:'duo'},cal),card=l.cards[2],point=toScreen({x:70,y:80},l.projection);return {cardX:rect.x+card.x+card.width/2,cardY:rect.y+card.y+card.height/2,x:rect.x+point.x,y:rect.y+point.y,worldX:slot%2===0?180:70};},i+1);
  await pages[i].mouse.move(coords.cardX,coords.cardY);await pages[i].mouse.down();await pages[i].mouse.move(coords.x,coords.y,{steps:5});await pages[i].mouse.up();
  const cast=await pages[i].evaluate(()=>window.__duoSent.map(s=>{try{return JSON.parse(s)}catch{return null}}).find(m=>m?.type==='cast_card'));assert(cast,`browser slot ${i+1} did not send card`);assert(Math.abs(cast.x-coords.worldX)<1e-4&&Math.abs(cast.y-80)<1e-4,`slot ${i+1} target projection mismatch: ${JSON.stringify(cast)}`);
 }
 await pages[3].evaluate(()=>window.__duoSocket.close());await pages[0].waitForFunction(()=>document.querySelector('#status')?.textContent?.includes('玩家 4 连接中断'),null,{timeout:10000});
 console.log('PASS real Server, Gateways, Controller and four headless browser clients: signed room and battle snapshots');
 }
}finally{for(const ws of sockets)ws.close();for(const p of extra)p.kill();child.kill();await browser?.close();await rm(dir,{recursive:true,force:true});}
// Undici may retain idle HTTP connections after all test services have exited.
// Reaching this point means assertions and fixture cleanup both completed.
process.exit(0);
