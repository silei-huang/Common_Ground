import assert from 'node:assert/strict';
import {execFileSync} from '../support/process.mjs';
import {mkdtemp,readFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join,resolve,extname,relative,isAbsolute} from 'node:path';
import https from 'node:https';
import {chromium} from '../browser-dependency.mjs';

const dir=await mkdtemp(join(tmpdir(),'cg-https-test-'));
let server,browser;
try {
 const key=join(dir,'key.pem'),cert=join(dir,'cert.pem');
 execFileSync('openssl',['req','-x509','-newkey','rsa:2048','-nodes','-keyout',key,'-out',cert,'-days','1','-subj','/CN=localhost'],{stdio:'ignore'});
 const root=resolve('client/dist');
 server=https.createServer({key:await readFile(key),cert:await readFile(cert)},async(req,res)=>{
  try {const pathname=new URL(req.url,'https://localhost').pathname;const path=resolve(root,'.'+(pathname==='/'?'/index.html':pathname));const rel=relative(root,path);if(!rel||rel.startsWith('..')||isAbsolute(rel))throw Error('path');const types={'.html':'text/html','.js':'text/javascript','.css':'text/css','.json':'application/json'};res.setHeader('Content-Type',types[extname(path)]??'application/octet-stream');res.end(await readFile(path));}catch{res.writeHead(404);res.end();}
 });
 await new Promise(r=>server.listen(0,'127.0.0.1',r));
 browser=await chromium.launch({...(process.env.CG_CHROME_PATH ? {executablePath:process.env.CG_CHROME_PATH} : {channel:'chrome'}),headless:true});
 const context=await browser.newContext({ignoreHTTPSErrors:true}),page=await context.newPage();let insecureRequests=0;
 page.on('request',req=>{if(req.url().startsWith('http://localhost:9605'))insecureRequests++;});
 await page.goto(`https://localhost:${server.address().port}/`);
 await page.getByLabel('控制端',{exact:true}).selectOption('custom');const address=page.getByLabel('控制端地址');await address.fill('http://localhost:9605');await address.dispatchEvent('change');
 assert(await page.getByText('安全网页可能禁止连接不安全的本地地址',{exact:false}).isVisible());assert.equal(insecureRequests,0);
 await context.close();console.log('PASS HTTPS page rejects insecure custom Controller without Web-host proxy');
} finally {if(browser)await browser.close();if(server)await new Promise(r=>server.close(r));await rm(dir,{recursive:true,force:true});}
