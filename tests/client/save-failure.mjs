import assert from 'node:assert/strict';
import {chromium} from '../browser-dependency.mjs';
const browser=await chromium.launch({...(process.env.CG_CHROME_PATH ? {executablePath:process.env.CG_CHROME_PATH} : {channel:'chrome'}),headless:true});
try {
 const page=await browser.newPage({viewport:{width:1536,height:706}});
 await page.addInitScript(()=>localStorage.setItem('cg-decks-v1',JSON.stringify({selected:0,decks:[{cards:['disarming','spell_copy','circling_birds','biting_cat','random_lightning','flying_broomstick','exploding_sand','speed_increasing_spell'].map(kind=>({kind,level:18})),companions:['resource_painter','spell_copier','ball_striker'].map(kind=>({kind,level:18}))}]})));
 await page.goto('http://127.0.0.1:5173/');
 await page.locator('.launcher-book').click();
 const original=await page.evaluate(()=>localStorage.getItem('cg-decks-v1'));
 await page.evaluate(()=>{Storage.prototype.setItem=function(){throw new DOMException('quota','QuotaExceededError');};});
 await page.getByRole('button',{name:'基础卡 →'}).click();
 await page.locator('[data-zone=equipped][data-kind=disarming]').click();
 const select=page.locator('.deck-detail select');
 await select.selectOption(await select.locator('option').first().getAttribute('value'));
 assert.equal(await page.locator('.deck-error-inline').textContent(),'保存失败，请检查本地存储');
 await page.locator('.deck-detail-close').click();
 await page.getByRole('button',{name:'←'}).click();
 await page.getByRole('button',{name:'←'}).click();
 assert.equal(await page.locator('.deck-overlay').isVisible(),true);
 assert.equal(await page.locator('.deck-error').first().textContent(),'保存失败，请检查本地存储');
 assert.equal(await page.evaluate(()=>localStorage.getItem('cg-decks-v1')),original);
 console.log('PASS failed storage keeps editor open and reports unsaved detail');
} finally {await browser.close();}
