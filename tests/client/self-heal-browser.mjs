import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from '../support/process.mjs';
import {mkdtemp,readFile,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';import {join} from 'node:path';import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';
import {chromium} from '../browser-dependency.mjs';
const free=()=>new Promise(resolve=>{const s=net.createServer().listen(0,'127.0.0.1',()=>{const p=s.address().port;s.close(()=>resolve(p));});});
const dir=await mkdtemp(join(tmpdir(),'cg-self-heal-browser-')),serverPort=await free(),webPort=await free();
const cfg=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8')));
Object.assign(cfg,{test_deck:['healing_drip','healing_drip','healing_drip','healing_drip','healing_drip'],mana_initial:10,mana_regen_interval:1e12,player_attack_range:1,player_max_health:10000});
const config=join(dir,'battle.json');await writeFile(config,JSON.stringify(cfg));
const env={...process.env,CG_SERVER_PORT:String(serverPort),CG_BATTLE_CONFIG:config};
const server=spawn(process.env.CG_TEST_SERVER_BINARY??'server/target/debug/common-ground-server',[],{env,stdio:['ignore','pipe','pipe']}),vite=spawn('client/node_modules/.bin/vite',['--config','client/vite.config.js','--host','127.0.0.1','--port',String(webPort),'client'],{env,stdio:'ignore'});let browser;
try {
 await raceWithTimeout(new Promise((resolve,reject)=>{server.stdout.once('data',resolve);server.once('exit',code=>reject(Error(`server exit ${code}`)));}), 5000, ()=>{throw Error('server startup');});
 for(let i=0;i<100;i++){try{await fetch(`http://127.0.0.1:${webPort}/`);break;}catch{await delay(50);}}
 browser=await chromium.launch({...(process.env.CG_CHROME_PATH ? {executablePath:process.env.CG_CHROME_PATH} : {channel:'chrome'}),headless:true});
 const pages=[];
 for(const [mode,viewport] of [['desktop',{width:1440,height:900}],['mobile',{width:844,height:390}]]){
  const context=await browser.newContext({viewport,isMobile:mode==='mobile',hasTouch:mode==='mobile'}),page=await context.newPage();
  await page.addInitScript(({mode,legacy})=>{localStorage.setItem('cg-display-mode-v1',mode);window.__cgFrames=[];window.__cgSent=[];const Original=window.WebSocket;window.WebSocket=class extends Original{constructor(...args){super(...args);if(legacy)Object.defineProperty(this,'onmessage',{set(fn){this.addEventListener('message',e=>{if(typeof e.data==='string'){try{const m=JSON.parse(e.data);if(m.type==='welcome'){delete m.self_target;fn.call(this,new MessageEvent('message',{data:JSON.stringify(m)}));return;}}catch{}}fn.call(this,e);});}});this.addEventListener('message',async e=>{try{const raw=typeof e.data==='string'?e.data:await new Response(new Blob([e.data]).stream().pipeThrough(new DecompressionStream('gzip'))).text(),m=JSON.parse(raw);if(m.type==='snapshot')window.__cgFrames.push(m);}catch{}});}send(data){if(typeof data==='string')window.__cgSent.push(data);return super.send(data);}};},{mode,legacy:!!process.env.CG_TEST_SPOOF_OLD_SERVER});
  await page.goto(`http://127.0.0.1:${webPort}/?legacy=1`);await page.waitForFunction(()=>window.__cgFrames.some(f=>f.tick>0),null,{timeout:10000}).catch(()=>{});pages.push({page,context,mode});
 }
 for(const [index,{page,mode}] of pages.entries()){
  await page.waitForFunction(()=>window.__cgFrames.some(f=>f.tick>0&&f.private?.hand?.length),null,{timeout:10000});
  const coords=await page.evaluate(async({mode,id})=>{const snap=window.__cgFrames.at(-1),canvas=document.querySelector('canvas'),r=canvas.getBoundingClientRect(),cfg=await(await fetch('/layout.json')).json(),cal=await(await fetch('/projection.json')).json(),{computeLayout}=await import('/src/layout.ts'),{toScreen}=await import('/src/projection.ts'),{worldToView}=await import('/src/viewpoint.ts'),l=computeLayout(r.width,r.height,mode,cfg,snap,cal),own=snap.players.find(p=>p.id===id),point=toScreen(worldToView(own.position,snap.width,id),l.projection),slot=l.cards[2];return{from:{x:r.x+slot.x+slot.width/2,y:r.y+slot.y+slot.height/2},to:{x:r.x+point.x,y:r.y+point.y}};},{mode,id:index+1});
  await page.mouse.move(coords.from.x,coords.from.y);await page.mouse.down();await page.mouse.move(coords.to.x,coords.to.y,{steps:8});await page.mouse.up();
  await page.waitForFunction(legacy=>window.__cgSent.some(x=>{try{const m=JSON.parse(x);return m.type==='cast_card'&&(legacy?m.target_self===undefined:m.target_self===true);}catch{return false;}}),!!(process.env.CG_TEST_OLD_SERVER||process.env.CG_TEST_SPOOF_OLD_SERVER),{timeout:5000});
  await page.waitForFunction(()=>window.__cgFrames.some(f=>f.area_visuals?.some(v=>v.visual==='healing_drip')),null,{timeout:5000});
 }
 console.log('PASS desktop and simulated mobile self-target drag through client, WebSocket and authoritative channel');
} finally {await browser?.close();server.kill();vite.kill();await rm(dir,{recursive:true,force:true});}
