import {mkdtemp,readFile,rm} from 'node:fs/promises';import {join} from 'node:path';import {tmpdir} from 'node:os';import assert from 'node:assert/strict';import net from 'node:net';import {spawn} from '../support/process.mjs';import {setTimeout as delay} from 'node:timers/promises';import {chromium} from '../browser-dependency.mjs';
const timingDir=await mkdtemp(join(tmpdir(),'cg-layout-timing-')),timingFile=join(timingDir,'startup.jsonl');const listener=net.createServer();await new Promise(r=>listener.listen(0,'127.0.0.1',r));const port=listener.address().port;await new Promise(r=>listener.close(r));const web=spawn('./cg-web',['start','--port',String(port)],{stdio:['ignore','pipe','pipe'],env:{...process.env,CG_STARTUP_TIMING_FILE:timingFile}});let browser;
let startupLog='';
for(const stream of [web.stdout,web.stderr]){
    stream.on('data',chunk=>{
        startupLog=(startupLog+chunk).slice(-12000);
    });
}
try{const deadline=Date.now()+30000;
let ready=false;
while(Date.now()<deadline){
    if(web.exitCode!==null){
        throw new Error('web exited before readiness: '+startupLog);
    }
    try{
        const response=await fetch(
            `http://127.0.0.1:${port}/`,
            {signal:AbortSignal.timeout(1000)}
        );
        if(response.ok){ready=true;break;}
    }catch{}
    await delay(100);
}
if(!ready){const timing=await readFile(timingFile,'utf8').catch(()=>'(no startup events)');throw new Error('web readiness timeout; exit='+web.exitCode+' signal='+web.signalCode+'; events='+timing+'; log='+startupLog);}
browser=await chromium.launch({...(process.env.CG_CHROME_PATH ? {executablePath:process.env.CG_CHROME_PATH} : {channel:'chrome'}),headless:true});const ctx=await browser.newContext({viewport:{width:844,height:390},isMobile:true,hasTouch:true});const page=await ctx.newPage();await page.goto(`http://127.0.0.1:${port}/`);await page.getByLabel('显示模式').selectOption('mobile');const rows=page.locator('.launcher-card-slots');assert.equal(await rows.count(),2);const first=rows.nth(0).locator('.equipped-summary-card'),second=rows.nth(1).locator('.equipped-summary-card');assert.equal(await first.count(),8);assert.equal(await second.count(),3);const companions=await second.evaluateAll(nodes=>nodes.map(n=>n.getBoundingClientRect().y));assert(companions.every(y=>Math.abs(y-companions[0])<1));const cards=await first.evaluateAll(nodes=>nodes.map(n=>{const r=n.getBoundingClientRect(),c=n.querySelector('canvas')?.getBoundingClientRect();return{x:r.x,y:r.y,w:c?.width,h:c?.height};}));assert(cards.every(c=>Math.abs(c.y-cards[0].y)<1));assert(cards.every(c=>!c.w||Math.abs(c.h/c.w-118/105)<.04));const columns=await page.locator('.launcher-columns').evaluate(el=>getComputedStyle(el).gridTemplateColumns.split(' ').length);assert.equal(columns,2);const scroll=await page.locator('.launcher-page').evaluate(el=>({height:el.clientHeight,scroll:el.scrollHeight}));assert(scroll.scroll<=scroll.height+2,JSON.stringify(scroll));await page.getByRole('button',{name:'设置',exact:true}).click();assert(await page.getByRole('dialog',{name:'设置'}).isVisible());await page.getByRole('button',{name:'关闭',exact:true}).click();await first.first().click();assert(await page.locator('.deck-overlay').isVisible());await page.keyboard.press('Escape').catch(()=>{});await page.reload();assert.equal(await page.getByLabel('显示模式').inputValue(),'mobile');for(const [width,height] of [[667,375],[932,430]]){await page.setViewportSize({width,height});const dims=await page.locator('.launcher-page').evaluate(el=>({height:el.clientHeight,scroll:el.scrollHeight}));assert(dims.scroll<=dims.height+2,JSON.stringify({width,height,...dims}));}await page.setViewportSize({width:390,height:844});assert.equal(await page.evaluate(()=>getComputedStyle(document.body,'::after').content.includes('横屏')),true);await page.setViewportSize({width:844,height:390});await page.goto(`http://127.0.0.1:${port}/?legacy=1`);await page.locator('#layout-mode').waitFor();await page.waitForFunction(()=>document.querySelector('#layout-mode')?.value==='mobile');await page.locator('#layout-mode').selectOption('desktop');await page.goto(`http://127.0.0.1:${port}/`);assert.equal(await page.getByLabel('显示模式').inputValue(),'desktop');assert.equal(await page.evaluate(()=>document.documentElement.dataset.displayMode),'desktop');console.log('PASS shared display mode, mobile landscape rows, card ratio, editor, rotation and persistence');await ctx.close();}finally{await browser?.close();web.kill('SIGTERM');await rm(timingDir,{recursive:true,force:true});}
