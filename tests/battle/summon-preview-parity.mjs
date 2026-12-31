import {raceWithTimeout} from '../support/race-timeout.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp,readFile,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';import {join} from 'node:path';import net from 'node:net';
import {setTimeout as delay} from 'node:timers/promises';
import {flatBattleFixture} from '../support/battle-config.mjs';
import {summonPlacementPreview} from '../../client/src/summon-preview.ts';
const dir=await mkdtemp(join(tmpdir(),'cg-preview-parity-'));
const source=JSON.parse(await readFile('server/config/battle.json','utf8'));
async function scenario(kind,name,count,companion=false){
 const cfg=flatBattleFixture(structuredClone(source));Object.assign(cfg,{test_deck:Array(8).fill(companion?'test_instant':kind),mana_initial:10,player_attack_range:1,player_max_health:100000});cfg.test_card_levels[kind]=18;if(companion){cfg.test_companions=[kind];cfg.companion_initial_cooldown=.05;}
 if(kind==='self_protecting_statue')cfg.card_definitions[kind].parameters.move_speed=0;
 const path=join(dir,kind+'.json');await writeFile(path,JSON.stringify(cfg));
 const port = process.env.CG_TEST_LEASED_PORT ? Number(process.env.CG_TEST_LEASED_PORT) : await new Promise(r=>{const s=net.createServer().listen(0,'127.0.0.1',()=>{const p=s.address().port;s.close(()=>r(p));});});
 const server=spawn('server/target/debug/common-ground-server',[],{env:{...process.env,CG_SERVER_PORT:String(port),CG_BATTLE_CONFIG:path},stdio:['ignore','pipe','pipe']}),sockets=[];
 try{
  await raceWithTimeout(new Promise((r,j)=>{server.stdout.once('data',r);server.once('exit',c=>j(Error('server exit '+c)));}), 5000, ()=>{throw Error('server timeout')});
  async function connect(){const ws=new WebSocket(`ws://127.0.0.1:${port}`),frames=[];sockets.push(ws);ws.onmessage=e=>{const m=JSON.parse(e.data);if(m.type==='snapshot'){frames.push(m);ws.send(JSON.stringify({type:'ack',seq:m.seq,token:m.ack_token}));}};await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j});return {ws,frames};}
  const a=await connect(),b=await connect();
  async function until(f){for(let n=0;n<350;n++){const v=f();if(v)return v;await delay(20)}throw Error('timeout '+kind)}
  const frame=await until(()=>a.frames.find(f=>f.tick>0&&(companion?f.private?.companion_ready&&f.private?.companion?.kind===kind:f.private?.hand?.some(c=>c.kind===kind&&c.available))));
  const owner=frame.players.find(p=>p.id===1),definition=cfg.card_definitions[kind],target={x:160,y:80};
  const prediction=summonPlacementPreview({card:{kind,id:1,level:18,cost:0},definition,detail:{parameters:definition.parameters,levels:definition.levels},origin:owner.position,target,facing:owner.facing,team:'a',width:frame.width,height:frame.height,sourceRadius:owner.hit_radius});
  assert.equal(prediction.footprints.length,count);
  a.ws.send(JSON.stringify({type:companion?'cast_companion':'cast_card',card_id:companion?frame.private.companion.id:frame.private.hand.find(c=>c.kind===kind).id,...target}));
  const actual=await until(()=>a.frames.map(f=>f.units?.filter(u=>(companion ? (u.name===name+' · 大哥'||u.name===name+' · 小弟') : u.name===name)&&u.team==='a')??[]).find(units=>units.length===count));
  for(const body of prediction.footprints){const idx=actual.findIndex(u=>Math.hypot(u.position.x-body.center.x,u.position.y-body.center.y)<0.2&&Math.abs(u.hit_radius-body.radius)<1e-8);assert(idx>=0,`${kind}: missing ${JSON.stringify(body)} in ${JSON.stringify(actual.map(u=>({position:u.position,radius:u.hit_radius})))}`);actual.splice(idx,1);}
  console.log(`PASS ${kind}: ${count} authoritative spawn footprints equal predicted coordinates and radii`);
 }finally{for(const ws of sockets)ws.close();server.kill('SIGTERM');await new Promise(r=>server.exitCode!==null?r():server.once('exit',r));}
}
try{await scenario('biting_flies','苍蝇',3);await scenario('six_spiders','蜘蛛',6);await scenario('self_protecting_statue','墩子',2);await scenario('three_fighters','三兄弟',3,true);}finally{await rm(dir,{recursive:true,force:true});}
