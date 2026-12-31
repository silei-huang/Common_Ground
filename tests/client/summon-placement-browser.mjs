import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from '../support/process.mjs';
import {mkdtemp,readFile,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';import {join} from 'node:path';import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';
import {chromium} from '../browser-dependency.mjs';
const free=()=>new Promise(resolve=>{const s=net.createServer().listen(0,'127.0.0.1',()=>{const p=s.address().port;s.close(()=>resolve(p));});});
const dir=await mkdtemp(join(tmpdir(),'cg-summon-preview-')),serverPort=await free(),webPort=await free();
const cfg=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8')));
Object.assign(cfg,{test_deck:Array(8).fill('self_protecting_crab'),mana_initial:10,mana_regen_interval:1e12,player_attack_range:1,player_max_health:10000});
cfg.test_card_levels.self_protecting_crab=18;
if(process.env.CG_TEST_CONFIG_MISMATCH==='1'){cfg.card_definitions.self_protecting_crab.max_cast_distance=42;cfg.card_definitions.self_protecting_crab.parameters.radius=11;}
const config=join(dir,'battle.json');await writeFile(config,JSON.stringify(cfg));
const env={...process.env,CG_SERVER_PORT:String(serverPort),CG_BATTLE_CONFIG:config};
const server=spawn('server/target/debug/common-ground-server',[],{env,stdio:['ignore','pipe','pipe']}),vite=spawn('client/node_modules/.bin/vite',['--config','client/vite.config.js','--host','127.0.0.1','--port',String(webPort),'client'],{env:process.env.CG_TEST_CONFIG_MISMATCH==='1'?{...process.env,CG_SERVER_PORT:String(serverPort)}:env,stdio:'ignore'});let browser;
try {
 await raceWithTimeout(new Promise((resolve,reject)=>{server.stdout.once('data',resolve);server.once('exit',code=>reject(Error(`server exit ${code}`)));}), 5000, ()=>{throw Error('server startup');});
 for(let i=0;i<100;i++){try{await fetch(`http://127.0.0.1:${webPort}/`);break;}catch{await delay(50);}}
 browser=await chromium.launch({...(process.env.CG_CHROME_PATH ? {executablePath:process.env.CG_CHROME_PATH} : {channel:'chrome'}),headless:true});const pages=[];
 for(const [mode,viewport] of [['desktop',{width:1440,height:900}],['mobile',{width:844,height:390}]]){
  const context=await browser.newContext({viewport,isMobile:mode==='mobile',hasTouch:mode==='mobile'}),page=await context.newPage();
  await page.addInitScript(mode=>{localStorage.setItem('cg-display-mode-v1',mode);window.__frames=[];window.__sent=[];window.__ellipses=[];window.__battleSocket=null;const orig=CanvasRenderingContext2D.prototype.ellipse;CanvasRenderingContext2D.prototype.ellipse=function(...a){window.__ellipses.push([...a,this.strokeStyle]);if(window.__ellipses.length>2000)window.__ellipses.splice(0,1000);return orig.apply(this,a)};const Original=window.WebSocket;window.WebSocket=class extends Original{constructor(...args){super(...args);window.__battleSocket=this;this.addEventListener('message',async e=>{try{const raw=typeof e.data==='string'?e.data:await new Response(new Blob([e.data]).stream().pipeThrough(new DecompressionStream('gzip'))).text(),m=JSON.parse(raw);if(m.type==='snapshot')window.__frames.push(m);}catch{}});}send(data){if(typeof data==='string')window.__sent.push(JSON.parse(data));return super.send(data);}};},mode);
  await page.goto(`http://127.0.0.1:${webPort}/?legacy=1`);pages.push({page,context,mode});
 }
 let rotationCheck;
 for(const [i,{page,context,mode}] of pages.entries()){
  await page.waitForFunction(mismatch=>window.__frames.some(f=>f.tick>0&&f.private?.card_format==='ids-v1'&&(mismatch?!f.private.card_shared:f.private.card_shared===true)&&f.private.hand?.length),process.env.CG_TEST_CONFIG_MISMATCH==='1',{timeout:12000});
  const v=await page.evaluate(async({mode,id,definition})=>{const snap=window.__frames.at(-1),canvas=document.querySelector('canvas'),r=canvas.getBoundingClientRect(),cfg=await(await fetch('/layout.json')).json(),cal=await(await fetch('/projection.json')).json(),{computeLayout}=await import('/src/layout.ts'),{toScreen,projectCircle,toScreenEllipse}=await import('/src/projection.ts'),{worldToView}=await import('/src/viewpoint.ts'),{summonPlacementPreview}=await import('/src/summon-preview.ts'),l=computeLayout(r.width,r.height,mode,cfg,snap,cal),own=snap.players.find(p=>p.id===id),target=id===1?{x:190,y:45}:{x:10,y:115},projected=toScreen(worldToView(target,snap.width,id),l.projection),slot=l.cards[2],plan=summonPlacementPreview({card:{kind:'self_protecting_crab',id:0,level:18,cost:0},definition,detail:{parameters:definition.parameters,levels:definition.levels},origin:own.position,target,facing:own.facing,team:own.team,width:snap.width,height:snap.height,sourceRadius:own.hit_radius}),body=plan.footprints[0],ellipse=toScreenEllipse(projectCircle(worldToView(body.center,snap.width,id).x,body.center.y,body.radius,l.projection.calibration),l.projection);window.__ellipses=[];return {from:{x:r.x+slot.x+slot.width/2,y:r.y+slot.y+slot.height/2},to:{x:r.x+projected.x,y:r.y+projected.y},expected:body.center,ellipse};},{mode,id:i+1,definition:cfg.card_definitions.self_protecting_crab});
  let cdp;
  if(mode==='mobile')cdp=await context.newCDPSession(page);
  async function startDrag(){if(mode==='desktop'){await page.mouse.move(v.from.x,v.from.y);await page.mouse.down();await page.mouse.move(v.to.x,v.to.y,{steps:8});}else{await cdp.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{...v.from,id:1}]});await cdp.send('Input.dispatchTouchEvent',{type:'touchMove',touchPoints:[{...v.to,id:1}]});}}
  await startDrag();await delay(120);
  if(mode==='desktop'){await page.mouse.move(v.from.x,v.from.y);await page.mouse.up();}else await cdp.send('Input.dispatchTouchEvent',{type:'touchCancel',touchPoints:[]});
  await page.evaluate(()=>{window.__ellipses=[];});await delay(120);
  assert.equal(await page.evaluate(()=>window.__sent.filter(m=>m.type==='cast_card').length),0,`${mode} cancellation sent a cast`);
  assert.equal(await page.evaluate(e=>window.__ellipses.some(a=>Math.abs(a[0]-e.x)<1&&Math.abs(a[1]-e.y)<1&&Math.abs(a[2]-e.a)<1&&Math.abs(a[3]-e.b)<1&&a.at(-1)==='#e8cf83'),v.ellipse),false,`${mode} cancellation left a stale footprint`);
  await startDrag();
  await delay(250);const drew=await page.evaluate(e=>window.__ellipses.some(a=>Math.abs(a[0]-e.x)<1&&Math.abs(a[1]-e.y)<1&&Math.abs(a[2]-e.a)<1&&Math.abs(a[3]-e.b)<1&&a.at(-1)==='#e8cf83'),v.ellipse);assert(drew,`${mode} did not draw projected physical footprint`);
  if(mode==='desktop')await page.mouse.up();else {await cdp.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});}
  await page.waitForFunction(()=>window.__sent.some(m=>m.type==='cast_card'),null,{timeout:5000});
  const result=await page.waitForFunction(({team,expected})=>{for(const f of window.__frames){const u=f.units?.find(u=>u.name==='螃蟹'&&u.team===team);if(u)return {position:u.position,expected};}return null;},{team:i===0?'a':'b',expected:v.expected},{timeout:5000});
  const actual=await result.jsonValue();assert(Math.hypot(actual.position.x-v.expected.x,actual.position.y-v.expected.y)<0.1,`${mode} preview ${JSON.stringify(v.expected)} != spawned ${JSON.stringify(actual.position)}`);
  if(mode==='desktop') rotationCheck=async()=>{
   const prior=await page.evaluate(()=>({id:window.__frames.at(-1).private.hand[0],count:window.__sent.filter(m=>m.type==='cast_card').length}));
   await startDrag();await delay(100);
   await page.evaluate(id=>window.__battleSocket.send(JSON.stringify({type:'auto_cast_card',card_id:id})),prior.id);
   await page.waitForFunction(id=>window.__frames.at(-1).private.hand.every(card=>card!==id),prior.id,{timeout:5000});
   await page.evaluate(()=>{window.__ellipses=[]});await delay(120);
   assert.equal(await page.evaluate(e=>window.__ellipses.some(a=>Math.abs(a[0]-e.x)<1&&Math.abs(a[1]-e.y)<1&&Math.abs(a[2]-e.a)<1&&Math.abs(a[3]-e.b)<1&&a.at(-1)==='#e8cf83'),v.ellipse),false,'card rotation must clear old preview');
   await page.mouse.up();await delay(100);
   assert.equal(await page.evaluate(()=>window.__sent.filter(m=>m.type==='cast_card').length),prior.count,'releasing a replaced card must not cast it');
  };
 }
 await rotationCheck();
 console.log(`PASS desktop mouse and simulated mobile touch: projected footprint and real authoritative spawn match (${process.env.CG_TEST_CONFIG_MISMATCH==='1'?'mismatched':'matching'} config)`);
} finally {await browser?.close();server.kill();vite.kill();await rm(dir,{recursive:true,force:true});}
