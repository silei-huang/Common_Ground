import assert from 'node:assert/strict';import {spawn,execFileSync,consoleText} from '../support/process.mjs';import {mkdir,mkdtemp,readFile,readdir,rm} from 'node:fs/promises';import {tmpdir} from 'node:os';import {join} from 'node:path';import net from 'node:net';import {setTimeout as delay} from 'node:timers/promises';import {chromium} from '../browser-dependency.mjs';
const home=await mkdtemp(join(tmpdir(),'cg-cold-browser-')),env={...process.env,HOME:home,...(process.platform==='win32'?{USERPROFILE:home}:{})},children=[];let browser,logs='';
const server=join(home,'.common-ground/server'),ctrl=join(home,'.common-ground/controller'),launch=join(home,'.common-ground/launcher');
const run=(prog,args)=>execFileSync(prog==='cg-auth'?'./controller/.venv/bin/python':'./'+prog,prog==='cg-auth'?['management/cg_cli.py','launcher',...args]:args,{cwd:process.cwd(),env,stdio:['ignore','pipe','pipe'],encoding:'utf8'});
const port=async()=>new Promise(resolve=>{const s=net.createServer().listen(0,'127.0.0.1',()=>{const n=s.address().port;s.close(()=>resolve(n));});});
const start=(cmd,args,extra={})=>{const p=spawn(cmd,args,{cwd:process.cwd(),env:{...env,...extra},stdio:['ignore','pipe','pipe']});p.stdout.on('data',d=>logs+=d);p.stderr.on('data',d=>logs+=d);children.push(p);return p;};
const ready=async url=>{for(let i=0;i<200;i++){try{await fetch(url);return;}catch{await delay(50);}}throw Error('service startup timeout: '+logs);};
try{
 const [sp,sg,cp,cg,vp,mp]=await Promise.all(Array.from({length:6},port));
 run('cg-server',['setup','--server-port',String(sp),'--gateway-port',String(sg),'--management-gateway-port',String(mp),'--battle-url',`ws://127.0.0.1:${sg}/battle`,'--management-url',`ws://127.0.0.1:${mp}/management`]);
 run('cg-controller',['setup','--server-link',join(server,'controller-link.private.json'),'--controller-port',String(cp),'--gateway-port',String(cg)]);
 async function makePair(n,approve){
  const before=new Set((await readdir(launch).catch(()=>[])).filter(x=>x.startsWith('draft-'))),req=join(home,`request${n}.json`),response=join(home,`response${n}.json`),reg=join(home,`reg${n}.json`);
  run('cg-auth',['request','--input',join(server,'server-info.json'),'--output',req,'--yes']);
  const draft=(await readdir(launch)).find(x=>x.startsWith('draft-')&&!before.has(x));
  run('cg-controller',['authorize','--input',req,'--output',response,'--yes']);
  const prev=new Set((await readdir(launch)).filter(x=>x.startsWith('authorization-')));
  run('cg-auth',['complete','--input',response,'--draft',join(launch,draft),'--output',reg,'--yes']);
  const pkg=(await readdir(launch)).find(x=>x.startsWith('authorization-')&&!prev.has(x));
  if(approve)run('cg-server',['authorize','--input',reg,'--yes']);
  return join(launch,pkg);
 }
 const unapproved=await makePair(1,false),approved=await makePair(2,true);
 start('./cg-server',['start']);start('./cg-controller',['start']);
 start(process.execPath,['client/node_modules/vite/bin/vite.js','client','--config','client/vite.config.js','--host','127.0.0.1','--port',String(vp)],{CG_CONTROLLER_GATEWAY_URL:`http://127.0.0.1:${cg}`});
 await ready(`http://127.0.0.1:${cg}/nope`);await ready(`http://127.0.0.1:${vp}/`);
 for(const command of ['cg-server','cg-controller']){
  let rejected=false;try{run(command,['start']);}catch(error){rejected=true;assert.match(consoleText(error.stderr),/端口已有程序监听/);}assert(rejected,`${command} allowed duplicate startup`);
  const report=JSON.parse(run(command,['inspect','--json']).toString());assert.equal(report.configuration,'ready');assert(report.listening.every(Boolean));
 }
 browser=await chromium.launch({...(process.env.CG_CHROME_PATH ? {executablePath:process.env.CG_CHROME_PATH} : {channel:'chrome'}),headless:true});
 const c1=await browser.newContext({viewport:{width:1280,height:800}}),c2=await browser.newContext({viewport:{width:420,height:850}});const p1=await c1.newPage(),p2=await c2.newPage();
 for(const p of [p1,p2]){p.on('pageerror',e=>{logs+='\nPAGEERROR '+e.message;});await p.addInitScript(()=>{window.__cgSent=[];window.__cgRecv=0;window.__cgFrames=[];window.__cgBodies=[];const originalFetch=window.fetch;window.fetch=(url,options)=>{if(options?.body)window.__cgBodies.push(String(options.body));return originalFetch(url,options);};const Original=window.WebSocket;window.WebSocket=class extends Original{constructor(...args){super(...args);this.addEventListener('message',async e=>{window.__cgRecv++;try{const raw=typeof e.data==='string'?e.data:await new Response(new Blob([e.data]).stream().pipeThrough(new DecompressionStream('gzip'))).text();const frame=JSON.parse(raw);if(frame.type==='snapshot')window.__cgFrames.push(frame);}catch{}});}send(data){window.__cgSent.push(typeof data==='string'?data:'binary');super.send(data);}};localStorage.setItem('cg-decks-v1',JSON.stringify({selected:0,decks:[{cards:['disarming','spell_copy','circling_birds','biting_cat','random_lightning','flying_broomstick','exploding_sand','speed_increasing_spell'].map(kind=>({kind,level:18})),companions:['resource_painter','spell_copier','ball_striker'].map(kind=>({kind,level:18}))}]}));});await p.goto(`http://127.0.0.1:${vp}/`);}
 const l1=p1,l2=p2;await l1.getByRole('button',{name:'设置',exact:true}).click();
 await l1.locator('input[type=file]').setInputFiles({name:'old.json',mimeType:'application/json',buffer:Buffer.from('{"schema":0}')});await l1.getByText('授权文件格式过旧或无效',{exact:false}).waitFor();
 await l1.locator('input[type=file]').setInputFiles({name:'legacy.pk8',mimeType:'application/octet-stream',buffer:Buffer.from('old')});await l1.getByText('这是旧版私钥文件',{exact:false}).waitFor();
 assert.equal(await l1.locator('input[type=file]').inputValue(),'');await l1.getByRole('button',{name:'关闭',exact:true}).click();
 await l1.getByRole('button',{name:'创建房间',exact:true}).click();await p1.waitForFunction(()=>document.querySelector('input[placeholder="房间 ID"]')?.value.length===32);const id=await l1.locator('input[placeholder="房间 ID"]').inputValue();assert.equal(id.length,32);
 await l1.getByRole('button',{name:'设置',exact:true}).click();await l1.locator('input[type=file]').setInputFiles(unapproved);await l1.getByText('已读取服务器授权配置').waitFor();await l1.getByRole('button',{name:'关闭',exact:true}).click();await delay(150);
 await l2.locator('input[placeholder="房间 ID"]').fill(id);await l2.getByRole('button',{name:'加入房间',exact:true}).click();
 await l1.getByRole('button',{name:'准备',exact:true}).click();await l2.getByRole('button',{name:'准备',exact:true}).click();
 await l1.getByText('这项服务器授权未能通过验证',{exact:false}).waitFor({timeout:15000});assert(logs.includes('package_not_enabled'),'missing internal rejection reason');
 await l1.getByRole('button',{name:'重试',exact:true}).waitFor();await l1.getByRole('button',{name:'重试',exact:true}).click();await l1.getByText('这项服务器授权未能通过验证',{exact:false}).waitFor({timeout:15000});
 for(const page of [p1,p2])assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'room content overflows viewport');
 await l1.getByRole('button',{name:'设置',exact:true}).click();await l1.locator('input[type=file]').setInputFiles(approved);await l1.getByText('已读取服务器授权配置').waitFor();await l1.getByRole('button',{name:'关闭',exact:true}).click();
 await p1.waitForFunction(()=>document.querySelector('#status')?.textContent?.includes('玩家 1'),{timeout:15000});await p2.waitForFunction(()=>document.querySelector('#status')?.textContent?.includes('玩家 2'),{timeout:15000});
 assert.equal(await p1.getByText('正式房间',{exact:true}).count(),0);assert.equal(await p2.getByRole('button',{name:'卡组编辑'}).count(),0);const privateKey=JSON.parse(await readFile(approved,'utf8')).private_pkcs8;assert.equal(await p1.evaluate(secret=>JSON.stringify(window.__cgBodies).includes(secret)||JSON.stringify(localStorage).includes(secret),privateKey),false);const box=await p1.locator('canvas').boundingBox();for(const x of [.3,.5,.7]){for(const y of [.2,.35,.5]){await p1.mouse.click(box.x+box.width*x,box.y+box.height*y);if(await p1.evaluate(()=>window.__cgSent.some(x=>x.includes('\"type\":\"move\"'))))break;}}assert(await p1.evaluate(()=>window.__cgSent.some(x=>x.includes('\"type\":\"move\"'))));const move=await p1.evaluate(()=>JSON.parse(window.__cgSent.findLast(x=>x.includes('\"type\":\"move\"'))));const expected={x:Math.max(0,Math.min(100,move.x)),y:Math.max(0,Math.min(160,move.y))};try{await p2.waitForFunction(m=>window.__cgFrames.some(frame=>frame.players.some(player=>player.id===1&&Math.abs(player.target.x-m.x)<1e-8&&Math.abs(player.target.y-m.y)<1e-8)),expected,{timeout:10000});}catch(error){console.error('move diagnostic',move,expected,await p2.evaluate(()=>({count:window.__cgFrames.length,last:window.__cgFrames.at(-1)?.players})));throw error;}
 const approvedPair=JSON.parse(await readFile(approved,'utf8')).pair_id;let approvedB;for(const name of await readdir(join(ctrl,'packages'))){const candidate=join(ctrl,'packages',name);if(JSON.parse(await readFile(candidate,'utf8')).pair_id===approvedPair)approvedB=candidate;}assert(approvedB);const oldCount=await p2.evaluate(()=>window.__cgRecv);run('cg-controller',['revoke','--input',approvedB,'--yes']);await p2.waitForFunction(n=>window.__cgRecv>n,oldCount,{timeout:10000});
 console.log('PASS cold setup, real three-party wizard, unapproved retry, one A package, two browser battle connections and non-disruptive revocation');
}catch(e){console.error('DIAGNOSTICS',logs);throw e;}finally{if(browser)await browser.close();for(const p of children)p.kill('SIGTERM');await Promise.all(children.map(p=>new Promise(resolve=>{if(p.exitCode!==null)return resolve();p.once('exit',resolve);setTimeout(resolve,3000);})));await rm(home,{recursive:true,force:true});}
