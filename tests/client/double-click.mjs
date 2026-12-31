import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from '../support/process.mjs';
import {readFile,mkdtemp,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';
import {chromium} from '../browser-dependency.mjs';
import {computeLayout} from '../../client/src/layout.ts';
import {CALIBRATION} from '../../client/src/projection.ts';
const port=()=>new Promise(resolve=>{const server=net.createServer().listen(0,'127.0.0.1',()=>{const n=server.address().port;server.close(()=>resolve(n));});});
const sp=await port(),vp=await port();
const zero=process.env.CG_M68_ZERO==='1',queue=process.env.CG_M68_QUEUE==='1',dir=await mkdtemp(join(tmpdir(),'cg-double-click-'));let battleConfig;
if(zero){const c=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8')));c.mana_initial=0;c.mana_regen_interval=1e12;c.test_deck=['random_lightning','random_lightning','random_lightning','random_lightning','random_lightning'];battleConfig=join(dir,'battle.json');await writeFile(battleConfig,JSON.stringify(c));}
if(queue){const c=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8')));c.mana_initial=10;c.player_max_health=2000;c.player_attack_range=1;c.battle_seed=7;c.test_deck=['disarming','exploding_sand','disarming','exploding_sand','exploding_sand'];battleConfig=join(dir,'battle.json');await writeFile(battleConfig,JSON.stringify(c));}
const env={...process.env,CG_SERVER_PORT:String(sp),...(battleConfig?{CG_BATTLE_CONFIG:battleConfig}:{})};
const game=spawn('server/target/debug/common-ground-server',[],{env,stdio:'ignore'});
const vite=spawn('client/node_modules/.bin/vite',['--config','client/vite.config.js','--host','127.0.0.1','--port',String(vp),'client'],{env,stdio:'ignore'});let browser;
try {
 for(let n=0;n<150;n++){try{await fetch(`http://127.0.0.1:${vp}/`);break;}catch{await delay(50);}}
 browser=await chromium.launch({...(process.env.CG_CHROME_PATH ? {executablePath:process.env.CG_CHROME_PATH} : {channel:'chrome'}),headless:true});
 const context=await browser.newContext({viewport:{width:844,height:390},isMobile:true,hasTouch:true});const page=await context.newPage();
 await page.addInitScript(()=>{window.__m68Frames=[];window.__m68Sent=[];const Original=window.WebSocket;window.WebSocket=class extends Original{constructor(...args){super(...args);this.addEventListener('message',async e=>{try{const text=typeof e.data==='string'?e.data:await new Response(new Blob([e.data]).stream().pipeThrough(new DecompressionStream('gzip'))).text();const frame=JSON.parse(text);if(frame.type==='snapshot')window.__m68Frames.push(frame);}catch{}});}send(data){if(typeof data==='string'){const m=JSON.parse(data);window.__m68Sent.push(m);if(m.type==='card_format')return;}super.send(data);}};});
 await page.goto(`http://127.0.0.1:${vp}/?legacy=1`);
 if(queue){
  await page.waitForFunction(()=>{const h=window.__m68Frames.at(-1)?.private?.hand;return h?.some(c=>c.kind==='disarming'&&c.available)&&h?.some(c=>c.kind==='exploding_sand');},null,{timeout:15000});
  const config=JSON.parse(await readFile('client/public/layout.json','utf8')),layout=computeLayout(844,390,'mobile',config,{width:200,height:160},CALIBRATION),cdp=await context.newCDPSession(page);
  async function tap(index){const r=layout.cards[index+2],x=r.x+r.width/2,y=r.y+r.height/2;for(let i=0;i<2;i++){await cdp.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{x,y,id:1}]});await cdp.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});await delay(50);}}
  const first=await page.evaluate(()=>{const h=window.__m68Frames.at(-1).private.hand,i=h.findIndex(c=>c.kind==='disarming');return {i,id:h[i].id};});await tap(first.i);
  await page.waitForFunction(id=>window.__m68Frames.some(f=>f.private.casting&&f.private.hand.every(c=>c.id!==id)),first.id,{timeout:5000});
  const second=await page.evaluate(()=>{const f=window.__m68Frames.findLast(f=>f.private.casting),i=f.private.hand.findIndex(c=>c.kind==='exploding_sand');return {i,id:f.private.hand[i].id,available:f.private.hand[i].available};});assert.equal(second.available,false);
  await tap(second.i);await page.waitForFunction(id=>window.__m68Sent.some(m=>m.type==='auto_cast_card'&&m.card_id===id),second.id,{timeout:5000});
  await page.waitForFunction(id=>window.__m68Frames.some(f=>f.private.hand.every(c=>c.id!==id)),second.id,{timeout:5000});
  assert.equal(await page.evaluate(id=>window.__m68Sent.filter(m=>m.type==='auto_cast_card'&&m.card_id===id).length,second.id),1);
  console.log('PASS mobile auto card queues during disarm windup and rotates once');
 } else {
 await page.waitForFunction(zero=>window.__m68Frames.some(f=>f.private?.hand?.some(c=>zero?!c.available:c.available)),zero,{timeout:15000});
 const before=await page.evaluate(zero=>{const f=window.__m68Frames.at(-1),index=f.private.hand.findIndex(c=>zero?!c.available:c.available);return {index,card:f.private.hand[index],mana:f.private.mana};},zero);
 const cfg=JSON.parse(await readFile('client/public/layout.json','utf8'));
 const layout=computeLayout(844,390,'mobile',cfg,{width:200,height:160},CALIBRATION),r=layout.cards[before.index+2],x=r.x+r.width/2,y=r.y+r.height/2;
 const cdp=await context.newCDPSession(page);
 for(let i=0;i<2;i++){const start=cdp.send('Input.dispatchTouchEvent',{type:'touchStart',touchPoints:[{x,y,id:1}]});const end=cdp.send('Input.dispatchTouchEvent',{type:'touchEnd',touchPoints:[]});await Promise.all([start,end]);}
 if(zero){await delay(350);assert.equal(await page.evaluate(()=>window.__m68Sent.filter(m=>m.type==='auto_cast_card').length),0);assert(await page.evaluate(id=>window.__m68Frames.at(-1).private.hand.some(c=>c.id===id),before.card.id));console.log('PASS insufficient mana double tap sends no cast and retains hand');}
 else {
 try{
    await page.waitForFunction(
        id=>window.__m68Sent.some(
            m=>m.type==='auto_cast_card'&&m.card_id===id
        ),
        before.card.id,{timeout:5000}
    );
}catch(error){
    console.error('double-click diagnostic',JSON.stringify(
        await page.evaluate(()=>({
            sent:window.__m68Sent.filter(m=>m.type!=='ack').slice(-20),
            hand:window.__m68Frames.at(-1)?.private?.hand,
            viewport:[innerWidth,innerHeight],
            canvas:[...document.querySelectorAll('canvas')].map(c=>({
                x:c.getBoundingClientRect().x,
                y:c.getBoundingClientRect().y,
                w:c.clientWidth,h:c.clientHeight
            }))
        }))
    ),JSON.stringify({before,x,y}));
    throw error;
}
 await page.waitForFunction(id=>window.__m68Frames.some(f=>f.private.hand.every(c=>c.id!==id)),before.card.id,{timeout:5000});
 const requests=await page.evaluate(id=>window.__m68Sent.filter(m=>m.type==='auto_cast_card'&&m.card_id===id).length,before.card.id);
 assert.equal(requests,1);console.log(`PASS mobile touch double tap sent once and server rotated ${before.card.kind}`);
 }
 }
 await context.close();
} finally {await browser?.close();vite.kill('SIGTERM');game.kill('SIGTERM');await rm(dir,{recursive:true,force:true});}
