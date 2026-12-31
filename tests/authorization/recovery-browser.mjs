// Real local deployment supplied by authorization_flow.py; only fault injection is mocked.
import assert from 'node:assert/strict';
import { chromium } from '../browser-dependency.mjs';
import { setTimeout as delay } from 'node:timers/promises';
const [url] = process.argv.slice(2);
let code = '';
for await (const chunk of process.stdin) code += chunk;
code = code.trim();
const browser = await chromium.launch({headless:true, ...(process.env.CG_CHROME_PATH ? {executablePath:process.env.CG_CHROME_PATH} : process.env.CG_BUNDLED_CHROMIUM ? {} : {channel:'chrome'})});
try {
  const page = await browser.newPage();
  await page.goto(url);
  await page.getByRole('button',{name:'设置',exact:true}).click();
  const servers = page.getByLabel('申请目标服务器');
  await page.waitForFunction(() => document.querySelector('[aria-label="申请目标服务器"]').options.length > 0);
  const selected = await servers.inputValue();
  await page.route('**/online/servers', r => r.abort());
  await page.getByRole('button',{name:'刷新服务器',exact:true}).click();
  await page.getByText(/无法连接控制端/).waitFor();
  assert.equal(await servers.inputValue(), selected);
  await page.unroute('**/online/servers');
  await page.getByRole('button',{name:'关闭',exact:true}).click();
  await page.getByRole('button',{name:'创建房间',exact:true}).click();
  await page.getByText('房间已创建',{exact:true}).waitFor();
  let inFlight = 0, max = 0, polls = 0;
  await page.route(/\/rooms\/[0-9a-f]{32}$/, async r => {
    if(r.request().method() !== 'GET') return r.continue();
    inFlight++; max = Math.max(max,inFlight); polls++;
    try { await delay(2500); await r.continue(); } finally { inFlight--; }
  });
  await page.getByRole('button',{name:'设置',exact:true}).click();
  await page.route('**/online/begin', r => r.abort());
  await page.getByPlaceholder('一次性授权码').fill(code);
  await page.getByRole('button',{name:'激活授权码',exact:true}).click();
  await page.getByText(/无法连接控制端/).waitFor();
  await page.unroute('**/online/begin');
  const requests=[];
  page.on('request', r => { if(new URL(r.url()).pathname.startsWith('/online/')) requests.push(r); });
  await page.getByRole('button',{name:'激活授权码',exact:true}).click();
  await page.getByText('授权已保存并选择',{exact:true}).waitFor({timeout:30000});
  assert(requests.some(r=>r.url().endsWith('/online/complete')));
  for(const r of requests) assert.equal((await r.allHeaders()).authorization,undefined);
  await delay(5500);
  assert(polls>=2); assert.equal(max,1);
  console.log('PASS same-page network recovery, code redemption, room polling and header isolation');
} finally { await browser.close(); }
