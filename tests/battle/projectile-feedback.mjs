import assert from 'node:assert/strict';import {ProjectileFeedback} from '../../client/src/projectile-feedback.ts';
const shot=(id,x=0)=>({id,position:{x,y:80},team:'a',visual:'mana_orb'});
const f=new ProjectileFeedback();f.observe([shot(1)]);f.observe([shot(1,2)]);f.observe([]);assert.deepEqual(f.take([]),[shot(1,2)]);assert.deepEqual(f.take([]),[]);f.observe([shot(1)]);assert.deepEqual(f.take([]),[]);
f.observe([shot(2)]);assert.deepEqual(f.take([shot(2,3)]),[shot(2,3)]);assert.deepEqual(f.take([shot(2,4)]),[shot(2,4)]);
const bounded=new ProjectileFeedback();bounded.observe(Array.from({length:300},(_,i)=>shot(i)));const kept=bounded.take([]);assert.equal(kept.length,256);assert.deepEqual(kept.map(s=>s.id),Array.from({length:256},(_,i)=>i+44));assert.equal(bounded.take([]).length,0);
console.log('PASS: bounded projectile visuals survive delayed first frame without duplicate rendering');
const {drawProjectile}=await import('../../client/src/render.ts');const {computeLayout}=await import('../../client/src/layout.ts');const {CALIBRATION,toScreen}=await import('../../client/src/projection.ts');const {worldToView}=await import('../../client/src/viewpoint.ts');const {readFile}=await import('node:fs/promises');const cfg=JSON.parse(await readFile('client/public/layout.json','utf8'));
for(const [mode,w,h] of [['desktop',1067,800],['mobile',844,390],['mobile',320,240]])for(const viewer of [1,2]){
 const pending=new ProjectileFeedback(),source=shot(5,65);pending.observe([source]);pending.observe([]);const ops=[],ctx=new Proxy({},{get:(o,k)=>k in o?o[k]:(...a)=>ops.push([k,...a]),set:(o,k,v)=>(o[k]=v,true)}),proj=computeLayout(w,h,mode,cfg,{width:200,height:160},CALIBRATION).projection;
 for(const p of pending.take([]))drawProjectile(ctx,proj,{...p,position:worldToView(p.position,200,viewer)},cfg);const q=toScreen(worldToView(source.position,200,viewer),proj),arc=ops.find(v=>v[0]==='arc');assert(arc);assert(Math.abs(arc[1]-q.x)<1e-7&&Math.abs(arc[2]-q.y)<1e-7);assert.equal(pending.take([]).length,0);
}
