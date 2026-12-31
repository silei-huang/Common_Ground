import assert from 'node:assert/strict';
import net from 'node:net';
import {spawn} from '../support/process.mjs';
import {setTimeout as delay} from 'node:timers/promises';
import {chromium} from '../browser-dependency.mjs';

const port=await new Promise(resolve=>{const s=net.createServer().listen(0,'127.0.0.1',()=>{const p=s.address().port;s.close(()=>resolve(p));});});
const server=spawn('./cg-web',['start','--port',String(port)],{stdio:'ignore'});let browser;
try {
  for(let i=0;i<100;i++){try{await fetch(`http://127.0.0.1:${port}/`);break;}catch{await delay(50);}}
  browser=await chromium.launch({...(process.env.CG_CHROME_PATH ? {executablePath:process.env.CG_CHROME_PATH} : {channel:'chrome'}),headless:true});
  for(const mobile of [false,true]) {
    const ctx=await browser.newContext({viewport:mobile?{width:844,height:390}:{width:1440,height:900},isMobile:mobile,hasTouch:mobile});
    const page=await ctx.newPage();await page.goto(`http://127.0.0.1:${port}/`);
    const select=page.getByLabel('选择回响');const open=()=>page.getByRole('button',{name:'回响',exact:true}).click();await open();await select.selectOption('expensive_spell_caster');await page.reload();await open();assert.equal(await select.inputValue(),'expensive_spell_caster');
    await select.selectOption('cheap_spell_caster');await page.reload();await open();assert.equal(await select.inputValue(),'cheap_spell_caster');
    await select.selectOption('');await page.reload();await open();assert.equal(await select.inputValue(),'');await ctx.close();
  }
  console.log('PASS echo selection and persistence in desktop and simulated mobile browser');
} finally {await browser?.close();server.kill();}
