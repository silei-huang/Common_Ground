import assert from 'node:assert/strict';
import {VisualEffects,drawCastVisuals} from '../../client/src/visual-effects.ts';
import {computeLayout} from '../../client/src/layout.ts';
import {CALIBRATION,clippedForwardStrip,toScreen,toLogic} from '../../client/src/projection.ts';
import {worldToView} from '../../client/src/viewpoint.ts';
import {readFile} from 'node:fs/promises';
const cfg=JSON.parse(await readFile('client/public/layout.json','utf8')),calls=[];
const c=new Proxy({},{get:(o,k)=>k in o?o[k]:(...args)=>calls.push([k,...args]),set:(o,k,v)=>(calls.push(['set',k,v]),o[k]=v,true)});
for(const [mode,w,h,dpr] of [['desktop',1067,800,1],['mobile',844,390,3],['mobile',1280,588,2],['mobile',320,240,2]])for(const player of [1,2])for(const angle of [0,Math.PI/4,Math.PI/2,Math.PI,Math.PI*1.7]){
 const p=computeLayout(w,h,mode,cfg,{width:200,height:160},CALIBRATION).projection;
 const cast={origin:{x:50,y:80},direction:{x:Math.cos(angle),y:Math.sin(angle)},width:20};calls.length=0;c.setTransform(dpr,0,0,dpr,0,0);drawCastVisuals(c,p,player,[cast],cfg.disarmEffect);
 const origin=worldToView(cast.origin,200,player),end=worldToView({x:cast.origin.x+cast.direction.x,y:cast.origin.y+cast.direction.y},200,player),poly=clippedForwardStrip(origin,end,cast.width,200,160),path=calls.filter(x=>x[0]==='moveTo'||x[0]==='lineTo');
 assert.equal(path.length,poly.length);assert(poly.length>=3);for(let i=0;i<poly.length;i++){assert(poly[i].x>=-1e-8&&poly[i].x<=200+1e-8&&poly[i].y>=-1e-8&&poly[i].y<=160+1e-8);const q=toScreen(poly[i],p);assert(Math.abs(path[i][1]-q.x)<1e-7&&Math.abs(path[i][2]-q.y)<1e-7);}
 assert.equal(calls.filter(x=>x[0]==='fill').length,1);assert.equal(calls.filter(x=>x[0]==='stroke').length,1);calls.length=0;drawCastVisuals(c,p,player,[],cfg.disarmEffect);assert(!calls.some(x=>x[0]==='fill'||x[0]==='stroke'));
 const effects=new VisualEffects(),base={direction:{x:0,y:0},width:0,tick:60};const events=[{...base,id:1,kind:'damage',amount:43,origin:{x:100,y:80}},{...base,id:2,kind:'damage',amount:300,origin:{x:100,y:80}},{...base,id:3,kind:'damage',amount:225,origin:{x:130,y:80}},{...base,id:4,kind:'heal',amount:20,origin:{x:130,y:80}}];
 effects.accept(events,0);effects.accept(events,50);calls.length=0;effects.draw(c,p,player,700,Math.min(w/1280,h/588));assert.deepEqual(effects.diagnostics(),{received:4,rendered:4,latestId:4,renderedId:4,pending:0,delayMs:700});
 const labels=calls.filter(x=>x[0]==='fillText');assert.deepEqual(labels.map(x=>x[1]),['-43','-300','-225','+20']);const q=toScreen(worldToView({x:100,y:80},200,player),p),r=toScreen(worldToView({x:130,y:80},200,player),p);assert.equal(labels[0][2],q.x);assert.equal(labels[2][2],r.x);assert.notEqual(labels[0][3],labels[1][3]);
 calls.length=0;effects.draw(c,p,player,1700,1);assert(!calls.some(x=>x[0]==='fillText'));effects.accept(events,1800);effects.draw(c,p,player,1800,1);assert(!calls.some(x=>x[0]==='fillText'));
 const mana=new VisualEffects();const manaEvent={...base,id:5,kind:'mana',amount:1,origin:{x:130,y:80}};mana.accept([manaEvent],0);mana.accept([manaEvent],100);calls.length=0;mana.draw(c,p,player,300,Math.min(w/1280,h/588));const manaLabel=calls.find(x=>x[0]==='fillText');assert.equal(manaLabel[1],'+1');assert.equal(manaLabel[2],r.x);assert.equal(mana.diagnostics().rendered,1);calls.length=0;mana.draw(c,p,player,1300,1);assert(!calls.some(x=>x[0]==='fillText'));
}
console.log('PASS: authoritative clipped cast indicators and distinct target numbers across mirrored high-DPR layouts');
for(const [mode,w,h] of [['desktop',1067,800],['mobile',844,390],['mobile',320,240]])for(const viewer of [1,2])for(const stage of [1,2,3]){
 const p=computeLayout(w,h,mode,cfg,{width:200,height:160},CALIBRATION).projection,fx=new VisualEffects(),event={id:stage,kind:'cat_impact',origin:{x:80,y:80},direction:{x:0,y:0},width:30,tick:1,amount:stage};fx.accept([event],0);fx.accept([event],20);calls.length=0;fx.draw(c,p,viewer,0,1);const n=stage===3?16:10;assert.equal(calls.filter(v=>v[0]==='lineTo').length,n);const start=calls.find(v=>v[0]==='moveTo'),startWorld=toLogic({x:start[1],y:start[2]},p),center=worldToView(event.origin,200,viewer);assert(Math.abs(Math.hypot(startWorld.x-center.x,startWorld.y-center.y)-30)<1e-6);assert.equal(fx.diagnostics().rendered,1);calls.length=0;fx.draw(c,p,viewer,100,1);assert.equal(calls.filter(v=>v[0]==='lineTo').length,n);const middle=calls.find(v=>v[0]==='moveTo'),middleWorld=toLogic({x:middle[1],y:middle[2]},p);assert(Math.abs(Math.hypot(middleWorld.x-center.x,middleWorld.y-center.y)-15)<1e-6);calls.length=0;fx.draw(c,p,viewer,200,1);assert.equal(calls.filter(v=>v[0]==='lineTo').length,0);
}
for(const [mode,w,h] of [['desktop',1067,800],['mobile',844,390]])for(const viewer of [1,2])for(const stacks of [0,5]){
 const p=computeLayout(w,h,mode,cfg,{width:200,height:160},CALIBRATION).projection,fx=new VisualEffects(),event={id:700,kind:'random_lightning',origin:{x:130,y:80},direction:{x:0,y:0},width:0,tick:1,amount:stacks};fx.accept([event],0);fx.accept([event],100);calls.length=0;fx.draw(c,p,viewer,0,1);const q=toScreen(worldToView(event.origin,200,viewer),p),first=calls.find(v=>v[0]==='moveTo');assert.equal(first[1],q.x-8);assert.equal(first[2],q.y-65);assert(calls.some(v=>v[0]==='stroke'));assert.equal(fx.diagnostics().rendered,1);calls.length=0;fx.draw(c,p,viewer,200,1);assert(!calls.some(v=>v[0]==='stroke'));
}
// A repeated low-frequency snapshot can contain several distinct identical hits.
for(const viewer of [1,2]){
 const p=computeLayout(844,390,'mobile',cfg,{width:200,height:160},CALIBRATION).projection,fx=new VisualEffects();
 const hits=Array.from({length:8},(_,i)=>({id:900+i,kind:'damage',amount:109,origin:{x:100,y:80},direction:{x:0,y:0},width:0,tick:100}));
 fx.accept(hits,0);fx.accept(hits,25);calls.length=0;fx.draw(c,p,viewer,100,1);
 assert.equal(calls.filter(x=>x[0]==='fillText'&&x[1]==='-109').length,8);
 assert.equal(fx.diagnostics().rendered,8);
 calls.length=0;fx.accept(hits,2000);fx.draw(c,p,viewer,2000,1);assert.equal(calls.filter(x=>x[0]==='fillText').length,0);
}
console.log('PASS: identical simultaneous damage events survive snapshot repetition without duplicates');
// Fire-crab geometry is received once and projected from the same world sector for both viewers.
for(const [mode,w,h] of [['desktop',1067,800],['mobile',844,390]])for(const viewer of [1,2]){
 const p=computeLayout(w,h,mode,cfg,{width:200,height:160},CALIBRATION).projection,fx=new VisualEffects();
 const event={id:950,kind:'fire_crab_flame',origin:{x:80,y:80},direction:{x:1,y:0},width:65,tick:1,amount:Math.PI/6};
 fx.accept([event],0);fx.accept([event],10);calls.length=0;fx.draw(c,p,viewer,0,1);
 assert.equal(calls.filter(v=>v[0]==='lineTo').length,13);assert.equal(calls.filter(v=>v[0]==='fill').length,1);assert.equal(fx.diagnostics().rendered,1);
 const first=calls.find(v=>v[0]==='lineTo'),world=toLogic({x:first[1],y:first[2]},p),expected=worldToView({x:80+65*Math.cos(Math.PI/6),y:80-65*Math.sin(Math.PI/6)},200,viewer);
 assert(Math.hypot(world.x-expected.x,world.y-expected.y)<1e-6);
 calls.length=0;fx.draw(c,p,viewer,350,1);assert(!calls.some(v=>v[0]==='fill'));
}
console.log('PASS: fire-crab sector draws for both mirrored views');
