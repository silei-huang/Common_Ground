import assert from 'node:assert/strict';
import {CALIBRATION,H,INVERSE_H,projectPoint,unprojectPoint,projectCircle,makeProjection,toScreen,toLogic,toScreenEllipse,pathCorners} from '../../client/src/projection.ts';
const near=(a,b,t=1e-6)=>assert(Math.abs(a-b)<=t,`${a} != ${b} (tol ${t})`);
const cases=[[0,0,.040383,0],[200,0,.959617,0],[0,160,0,.352390],[200,160,1,.352390],[100,80,.5,.168781]];
for(const [x,y,u,v] of cases){const p=projectPoint(x,y);near(p.x,u,1e-6);near(p.y,v,1e-6);const q=unprojectPoint(p.x,p.y);near(q.x,x,1e-9);near(q.y,y,1e-9);const w=H[6]*x+H[7]*y+H[8];near((H[0]*x+H[1]*y+H[2])/w,p.x,1e-12);near((H[3]*x+H[4]*y+H[5])/w,p.y,1e-12);const d=INVERSE_H[6]*p.x+INVERSE_H[7]*p.y+INVERSE_H[8];near((INVERSE_H[0]*p.x+INVERSE_H[1]*p.y+INVERSE_H[2])/d,x,1e-9);}
const ellipseCases=[[100,80,5,.5,.168809,.023948,.010993,0],[20,20,5,.128554,.040930,.023239,.010320,-1.293],[180,140,5,.895657,.305024,.024759,.011707,1.517],[100,80,28,.5,.169687,.134123,.061572,0]];
for(const [x,y,r,ex,ey,ea,eb,angle] of ellipseCases){const e=projectCircle(x,y,r);near(e.x,ex,1e-6);near(e.y,ey,1e-6);near(e.a,ea,1e-6);near(e.b,eb,1e-6);assert(e.a>=e.b);near(Math.sin(e.rotation-angle*Math.PI/180),0,0.00004);
 for(let i=0;i<180;i++){const theta=i*2*Math.PI/180;const p=projectPoint(x+r*Math.cos(theta),y+r*Math.sin(theta));const dx=p.x-e.x,dy=p.y-e.y,c=Math.cos(e.rotation),s=Math.sin(e.rotation);near(((dx*c+dy*s)/e.a)**2+((-dx*s+dy*c)/e.b)**2,1,1e-8);}}
assert(projectCircle(100,150,5).a>projectCircle(100,10,5).a);assert.notEqual(projectCircle(100,80,5).y,projectPoint(100,80).y);
const z=projectCircle(20,30,0);assert.equal(z.a,0);assert.equal(z.b,0);near(z.x,projectPoint(20,30).x);
assert(projectCircle(20,20,1e-6).a>0);assert.throws(()=>projectCircle(1,1,-1));assert.throws(()=>projectCircle(NaN,0,2));assert.throws(()=>projectCircle(0,1/CALIBRATION.perspective,1));assert.throws(()=>projectPoint(0,1/CALIBRATION.perspective));assert.throws(()=>unprojectPoint(0,-CALIBRATION.vertical/CALIBRATION.perspective));
for(const dims of [[1000,500],[300,800],[800,640]]){const p=makeProjection(200,160,...dims);for(const point of [{x:0,y:0},{x:200,y:160},{x:57.2,y:123.4},{x:-5,y:165}]){const s=toScreen(point,p),back=toLogic(s,p);near(back.x,point.x,1e-9);near(back.y,point.y,1e-9);for(const dpr of [1,1.5,2,3]){const canvas={x:s.x*dpr,y:s.y*dpr};const restored=toLogic({x:canvas.x/dpr,y:canvas.y/dpr},p);near(restored.x,point.x,1e-9);near(restored.y,point.y,1e-9);}}const e=projectCircle(20,20,5),display=toScreenEllipse(e,p);near(display.a/e.a,p.scale);near(display.b/e.b,p.scale);}
const p1=makeProjection(200,160,500,400),p2=makeProjection(200,160,900,300),point={x:50,y:90};near(toLogic(toScreen(point,p2),p2).x,point.x);assert.notEqual(toScreen(point,p1).x,toScreen(point,p2).x);
const alternate={...CALIBRATION,horizontal:CALIBRATION.horizontal*0.8,centerX:90};const p3=makeProjection(200,160,500,400,alternate);const s3=toScreen(point,p3);assert.notEqual(s3.x,toScreen(point,p1).x);near(toLogic(s3,p3).x,point.x,1e-9);near(toLogic(s3,p3).y,point.y,1e-9);assert.notEqual(projectCircle(20,20,5,alternate).a,projectCircle(20,20,5).a);
assert.deepEqual(pathCorners({x:0,y:0},{x:10,y:0},4),[{x:0,y:2},{x:10,y:2},{x:10,y:-2},{x:0,y:-2}]);assert.deepEqual(pathCorners({x:0,y:0},{x:0,y:0},4),[]);assert.throws(()=>makeProjection(200,160,0,100));
console.log('PASS: calibrated homography, inverse, analytic ellipses, viewport/DPR and paths');
const {clippedForwardStrip}=await import('../../client/src/projection.ts');
for(const source of [{x:0,y:0},{x:50,y:80},{x:200,y:160},{x:100,y:0}])for(let i=0;i<32;i++){
 const angle=i*Math.PI/16,target={x:source.x+Math.cos(angle),y:source.y+Math.sin(angle)};
 for(const v of clippedForwardStrip(source,target,20,200,160))assert(v.x>=-1e-8&&v.x<=200+1e-8&&v.y>=-1e-8&&v.y<=160+1e-8);
}
assert(clippedForwardStrip({x:50,y:80},{x:70,y:90},20,200,160).length>=3);
const {constrainCast}=await import('../../client/src/projection.ts');
for(const [origin,target,radius,expected] of [[{x:50,y:80},{x:65,y:80},30,{x:65,y:80}],[{x:50,y:80},{x:80,y:80},30,{x:80,y:80}],[{x:75,y:80},{x:180,y:80},30,{x:105,y:80}],[{x:50,y:80},{x:110,y:80},60,{x:110,y:80}],[{x:150,y:80},{x:30,y:80},30,{x:120,y:80}],[{x:190,y:80},{x:300,y:80},60,{x:200,y:80}]])assert.deepEqual(constrainCast(origin,target,radius,200,160),expected);

const {constrainHalfCast}=await import('../../client/src/projection.ts');
for(const [origin,target] of [[{x:50,y:80},{x:190,y:150}],[{x:150,y:80},{x:10,y:150}]]){const point=constrainHalfCast(origin,target,100,200,160);assert(Math.hypot(point.x-origin.x,point.y-origin.y)<=100+1e-9);assert(origin.x<100?point.x<=100:point.x>=100);}

const {clipScreenToBattlefield}=await import('../../client/src/projection.ts');
for(const field of [p1,makeProjection(250,180,800,500,{horizontal:0.004,vertical:0.0015379712244119731,perspective:0.0005034352067371539,centerX:125})]){
 const topLeft=toScreen({x:0,y:0},field),bottomRight=toScreen({x:field.worldWidth,y:field.worldHeight},field);
 const clipped=clipScreenToBattlefield({x:topLeft.x-500,y:bottomRight.y+500},field),world=toLogic(clipped,field);
 near(world.x,0,1e-8);near(world.y,field.worldHeight,1e-8);
 const inside=toScreen({x:field.worldWidth/2,y:field.worldHeight/2},field);assert.deepEqual(clipScreenToBattlefield(inside,field),inside);
}
console.log('PASS screen-space vertical-then-horizontal battlefield clipping');

const finiteWind=clippedForwardStrip({x:30,y:80},{x:60,y:80},40,240,160,150);assert.equal(Math.min(...finiteWind.map(p=>p.x)),30);assert.equal(Math.max(...finiteWind.map(p=>p.x)),180);assert.equal(Math.max(...finiteWind.map(p=>p.y))-Math.min(...finiteWind.map(p=>p.y)),40);
const clippedWind=clippedForwardStrip({x:140,y:80},{x:160,y:80},40,160,160,150);assert.equal(Math.max(...clippedWind.map(p=>p.x)),160);
console.log('PASS finite blowing_wind preview length, width and field clipping');
