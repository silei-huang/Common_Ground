import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {computeLayout} from '../../client/src/layout.ts';
import {CALIBRATION} from '../../client/src/projection.ts';
import {drawCastPreview} from '../../client/src/preview.ts';
import {drawAreaVisuals} from '../../client/src/render.ts';
const config=JSON.parse(await readFile('client/public/layout.json','utf8'));
for(const [width,height,mode] of [[1280,588,'desktop'],[844,390,'mobile']]) {
  const p=computeLayout(width,height,mode,config,{width:200,height:160},CALIBRATION).projection;
  const calls=[];
  const ctx=new Proxy({}, {get:(o,k)=>k in o?o[k]:(...args)=>calls.push([k,...args]),set:(o,k,v)=>(o[k]=v,true)});
  drawCastPreview(ctx,p,{kind:'direction',directionHalfAngle:Math.PI/3,directionRadius:40},{x:40,y:80},{x:100,y:80},8,4);
  assert(calls.filter(c=>c[0]==='lineTo').length>=32,'sector preview must contain projected arc');
  for(const side of [1,2]) {
    calls.length=0;
    drawAreaVisuals(ctx,p,side,[{visual:'heat_channel',center:{x:40,y:80},source:{x:80,y:80},radius:40,progress:.5}]);
    assert(calls.filter(c=>c[0]==='lineTo').length>=32,'both clients draw the channel');
    const oldSector=JSON.stringify(calls.filter(c=>c[0]==='lineTo'));
    calls.length=0;
    drawAreaVisuals(ctx,p,side,[{visual:'heat_channel',center:{x:40,y:80},source:{x:80,y:80},radius:40,progress:.5,half_angle:.6}]);
    assert.notEqual(JSON.stringify(calls.filter(c=>c[0]==='lineTo')),oldSector,'authoritative half-angle must change projected geometry');
    calls.length=0;
    drawAreaVisuals(ctx,p,side,[{visual:'heat_buff',center:{x:40,y:80},source:null,radius:5,progress:.5}]);
    assert(calls.some(c=>c[0]==='ellipse'),'buff is visible');
  }
}
console.log('PASS attack_adding_cone: logical sector preview and channel/buff drawing at desktop/mobile sizes and both views');
