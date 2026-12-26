import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {projectPoint,unprojectPoint,validateCalibration} from '../../client/src/projection.ts';
const c=validateCalibration(JSON.parse(await readFile(new URL('../../client/public/projection-duo.json',import.meta.url),'utf8')));
const a=3.97278,b=1.6,d=.00032958*b,scale=a*250/(1+d*90),top=393+b*(-90)/(1+d*90);
for(const x of [0,40,125,210,250])for(const y of [0,50,90,120,180]){
 const u=638+a*(x-125)/(1-d*(y-90)),v=393+b*(y-90)/(1-d*(y-90));
 const got=projectPoint(x,y,c);
 assert(Math.abs(got.x-(.5+(u-638)/scale))<1e-12);
 assert(Math.abs(got.y-(v-top)/scale)<1e-12);
 const inverse=unprojectPoint(got.x,got.y,c);assert(Math.hypot(x-inverse.x,y-inverse.y)<1e-9);
}
console.log('PASS duo candidate projection reproduces supplied video fit and inverts');
const {computeLayout}=await import('../../client/src/layout.ts');
const {teammateHudRect}=await import('../../client/src/hud.ts');
const {toScreen,toLogic}=await import('../../client/src/projection.ts');
const cfg=JSON.parse(await readFile(new URL('../../client/public/layout.json',import.meta.url),'utf8'));
for(const [mode,w,h] of [['desktop',1067,800],['mobile',1280,588],['mobile',812,375],['desktop',1920,1080]]){
 const l=computeLayout(w,h,mode,cfg,{width:250,height:180,mode:'duo'},c);
 const ally=teammateHudRect(l);
 assert(ally.y+ally.height<=l.field.y+1e-8,'duo HUD must not cover projected arena');
 for(const x of [0,125,250])for(const y of [0,90,180]){
  const p=toScreen({x,y},l.projection);assert(p.x>=l.field.x-1e-8&&p.x<=l.field.x+l.field.width+1e-8);assert(p.y>=l.field.y-1e-8&&p.y<=l.field.y+l.field.height+1e-8);assert(p.x>=-1e-8&&p.x<=w+1e-8);assert(p.y>=-1e-8&&p.y<=l.cancel.y+1e-8);const q=toLogic(p,l.projection);assert(Math.hypot(q.x-x,q.y-y)<1e-8);
 }
}
