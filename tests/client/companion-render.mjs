import assert from 'node:assert/strict';import {readFile} from 'node:fs/promises';import {drawProgressMask,shadeAngles,drawHud,cooldownProgress} from '../../client/src/hud.ts';import {computeLayout} from '../../client/src/layout.ts';import {CALIBRATION} from '../../client/src/projection.ts';import {drawHitCircle,drawUnitBody,drawHealth,drawFacing,drawMoveTarget} from '../../client/src/render.ts';import {drawCastPreview} from '../../client/src/preview.ts';
assert(Math.abs(cooldownProgress(5,55)-10/11)<1e-12);assert.equal(cooldownProgress(10,40),.75);assert.equal(cooldownProgress(0,0),1);
const cfg=JSON.parse(await readFile('client/public/layout.json','utf8')),calls=[];const ctx=new Proxy({},{get:(o,k)=>k in o?o[k]:(...args)=>calls.push([k,...args]),set:(o,k,v)=>(o[k]=v,true)}),l=computeLayout(1280,588,'mobile',cfg,{width:200,height:160},CALIBRATION),p=l.projection,r=l.cards[2];for(const progress of [0,.25,.5,.75,1]){calls.length=0;drawProgressMask(ctx,r,progress,cfg.colors.overlay);if(progress===1)assert.equal(calls.length,0);else assert(calls.some(c=>c[0]==='clip'));if(progress>0&&progress<1){const arc=calls.find(c=>c[0]==='arc');assert(arc);const [start,end]=shadeAngles(progress);assert.equal(arc[4],start);assert.equal(arc[5],end);}}
const u={id:1,position:{x:50,y:80},target:{x:80,y:80},facing:0,hit_radius:5,health:80,max_health:100,effects:{block_move:false,block_cast:false,block_attack:false,control_immune:false}};drawHitCircle(ctx,p,u,true,cfg);drawUnitBody(ctx,p,u,true,cfg);drawHealth(ctx,p,u,true,cfg);drawFacing(ctx,p,u,true,cfg);for(const remaining of [null,1,.5,0])drawMoveTarget(ctx,p,u.target,3,remaining,cfg);for(const kind of ['point','circle','direction','path','polygon','none','strip'])drawCastPreview(ctx,p,{kind,vertices:[{x:1,y:1},{x:2,y:2},{x:3,y:1}]},u.position,u.target,8,4);
const own={mana:5,mana_max:10,move_cards:0,move_regen_progress:.5,move_regen_interval:1,hand:[{id:1,kind:'test',display_name:'test',cost:2}],preview:null,companion:{id:2,kind:'ball_striker',display_name:'ball_striker'},companion_ready:false,companion_remaining:5,companion_full:55};drawHud(ctx,l,own,cfg,true);assert(calls.some(c=>c[0]==='ellipse'));console.log('PASS: independent drawing, angular masks, targets and preview types');
const {healthColor}=await import('../../client/src/render.ts');assert.equal(healthColor('self',cfg),cfg.colors.healthSelf);assert.equal(healthColor('ally',cfg),cfg.colors.healthAlly);assert.equal(healthColor('enemy',cfg),cfg.colors.healthEnemy);
const {drawDownedStatus}=await import('../../client/src/render.ts');
for(const [mode,w,h] of [['desktop',1067,800],['mobile',844,390]])for(const knockdowns of [1,2,3]){
 const projection=computeLayout(w,h,mode,cfg,{width:240,height:160},CALIBRATION).projection,events=[];
 const c=new Proxy({}, {get:(o,k)=>k in o?o[k]:(...args)=>{if(k==='fillText')events.push({text:args[0],x:args[1],y:args[2],align:o.textAlign,font:o.font});},set:(o,k,v)=>(o[k]=v,true)});
 drawDownedStatus(c,projection,{...u,downed:true,knockdowns},cfg);
 const pos=(await import('../../client/src/projection.ts')).toScreen(u.position,projection);
 assert.deepEqual(events,[{text:knockdowns===3?'观战':'倒地',x:pos.x,y:pos.y+25,align:'center',font:`${cfg.hudFont}px sans-serif`}]);
 events.length=0;drawDownedStatus(c,projection,{...u,downed:false,knockdowns},cfg);assert.equal(events.length,0);
}
for(const [relationship,color] of [['self',cfg.colors.healthSelf],['ally',cfg.colors.healthAlly],['enemy',cfg.colors.healthEnemy]]){calls.length=0;const ops=[];const cc=new Proxy({}, {get:(o,k)=>k in o?o[k]:(...a)=>{if(k==='fillText')ops.push([a[0],o.fillStyle]);},set:(o,k,v)=>(o[k]=v,true)});drawHealth(cc,p,u,relationship,cfg);assert(ops.some(o=>o[0]==='80'&&o[1]===color));assert(ops.some(o=>o[0]===(relationship==='self'?'我':'玩家 1')&&o[1]===cfg.colors.text));}
const {drawMana,drawCompanion}=await import('../../client/src/hud.ts');
for(const mana of [2.1,2.9]){const ops=[];const c=new Proxy({},{get:(o,k)=>k in o?o[k]:(...a)=>ops.push([k,...a]),set:(o,k,v)=>(o[k]=v,true)});drawMana(c,l,{...own,mana},cfg);const fills=ops.filter(x=>x[0]==='fillRect');assert(Math.abs(fills[1][3]-l.mana.width*mana/10)<1e-7);assert.equal(ops.filter(x=>x[0]==='lineTo').length,9);}
calls.length=0;drawCompanion(ctx,l.cards[1],{...own,companion:null},cfg);assert.equal(calls.length,0);
const {drawNext,drawHand,drawMoveCard}=await import('../../client/src/hud.ts');
for(const [mode,w,h] of [['desktop',1067,800],['mobile',1280,588]]){
 const layout=computeLayout(w,h,mode,cfg,{width:200,height:160},CALIBRATION),slot=layout.cards[2];
 const enhanced={id:11,kind:'test',display_name:'test',category:'spell',cost:2,available:true,expensive_spell_caster_bonus:true,level:18};
 calls.length=0;drawHud(ctx,layout,{...own,mana:0,echo:'expensive_spell_caster',echo_cast_count:2,hand:[enhanced]},cfg);
 assert(calls.some(c=>c[0]==='fillText'&&c[1]==='放大法术的 2/3'));
 assert(calls.some(c=>c[0]==='fillText'&&c[1]==='2'));
 const marker=calls.findIndex(c=>c[0]==='arc'&&c[1]===slot.x+slot.width-7&&c[2]===slot.y+7&&c[3]===4);
 assert(marker>calls.findIndex(c=>c[0]==='clip'),'echo marker must remain visible after cost mask');
 assert(!calls.some(c=>c[0]==='fillText'&&String(c[1]).includes('Lv')));
 calls.length=0;drawHud(ctx,layout,{...own,echo:'cheap_spell_caster',hand:[{...enhanced,expensive_spell_caster_bonus:false}]},cfg);
 assert(!calls.some(c=>c[0]==='fillText'&&String(c[1]).startsWith('大敏')));
 assert(!calls.some(c=>c[0]==='arc'&&c[1]===slot.x+slot.width-7&&c[2]===slot.y+7&&c[3]===4));
}
const flash={id:77,kind:'spell_copy',display_name:'复制·除武',effect_kind:'disarming',level:18,effect_level:20,cost:4};
calls.length=0;drawNext(ctx,l.cards[6],{...own,preview:flash},cfg);assert(calls.some(c=>c[0]==='fillText'&&c[1]==='除武'));assert(calls.some(c=>c[0]==='fillText'&&c[1]==='4'));assert(calls.some(c=>c[0]==='fillText'&&c[1]==='下一张'));assert(!calls.some(c=>c[0]==='fillText'&&(String(c[1]).includes('Lv')||String(c[1]).includes('复制'))));
calls.length=0;drawHand(ctx,l.cards[2],{...own,hand:[flash]},0,cfg,false,true);assert.equal(calls.length,0);
calls.length=0;drawMoveCard(ctx,l.cards[0],{...own,move_cards:29},cfg);assert(calls.some(c=>c[0]==='fillText'&&c[1]==='×29'));assert(!calls.some(c=>c[0]==='fillText'&&c[1]==='移动'));
for(const [mode,w,h] of [['desktop',1067,800],['mobile',1280,588]]){
 const layout=computeLayout(w,h,mode,cfg,{width:200,height:160},CALIBRATION);calls.length=0;
 const data={...own,move_cards:29,companion_count:3,hand:[flash],preview:flash};drawHud(ctx,layout,data,cfg,false,flash.id);
 assert(!calls.some(c=>c[0]==='fillText'&&c[1]==='除武'&&c[2]===layout.cards[2].x+layout.cards[2].width/2));
 assert(calls.some(c=>c[0]==='fillText'&&c[1]==='下一张'));assert(calls.some(c=>c[0]==='fillText'&&c[1]==='×29'));
}
// Back companions are drawn left of the current top card, in back-to-front order.
calls.length=0;drawCompanion(ctx,l.cards[1],{...own,companion_count:3,companion_remaining:0},cfg);
const companionCards=calls.filter(c=>c[0]==='strokeRect');assert.equal(companionCards.length,3);assert(companionCards[0][1]<companionCards[1][1]&&companionCards[1][1]<companionCards[2][1]);assert.equal(companionCards[2][1],l.cards[1].x);
const {Interaction}=await import('../../client/src/interaction.ts');
const main=await readFile('client/src/main.ts','utf8');assert(!main.includes('drawDraggedCard'));
for(const [kind,preview_type] of [['test_instant','point'],['test_keep','circle'],['test_stop','path'],['disarming','strip'],['spell_copy','strip'],['future','polygon']]){
 const item={...flash,kind,preview_type,display_name:kind},interaction=new Interaction(),slot=l.cards[2],start={x:slot.x+slot.width/2,y:slot.y+slot.height/2};
 assert.equal(interaction.begin(5,start,l,[null,null,{type:'cast_card',card_id:item.id},null,null,null,null]),'drag');interaction.update(5,{x:600,y:200});calls.length=0;drawHand(ctx,slot,{...own,hand:[item]},0,cfg,false,interaction.drag?.selection.card_id===item.id);assert.equal(calls.length,0);
 assert.equal(interaction.end(5,start,l),null);calls.length=0;drawHand(ctx,slot,{...own,hand:[item]},0,cfg,false,interaction.drag?.selection.card_id===item.id);assert(calls.some(c=>c[0]==='fillText'&&c[1]===kind));
 assert.equal(interaction.begin(6,start,l,[null,null,{type:'cast_card',card_id:item.id},null,null,null,null]),'drag');assert(interaction.end(6,{x:800,y:200},l));
 // Rejected requests retain the authoritative card; accepted requests render its replacement.
 calls.length=0;drawHand(ctx,slot,{...own,hand:[item]},0,cfg,false);assert(calls.some(c=>c[0]==='fillText'&&c[1]===kind));
 calls.length=0;drawHand(ctx,slot,{...own,hand:[{...item,id:99,kind:'replacement',display_name:'replacement'}]},0,cfg,false);assert(calls.some(c=>c[0]==='fillText'&&c[1]==='replacement'));
}
const {drawAreaVisuals}=await import('../../client/src/render.ts');
for(const player of [1,2]){calls.length=0;drawAreaVisuals(ctx,p,player,[{visual:'biting_cat',center:{x:80,y:80},radius:30,progress:.5}]);const path=calls.filter(v=>v[0]==='moveTo'||v[0]==='lineTo');assert(path.length>2);const {toScreen}=await import('../../client/src/projection.ts');const start=toScreen({x:player===1?110:90,y:80},p);assert(Math.abs(path[0][1]-start.x)<1e-7&&Math.abs(path[0][2]-start.y)<1e-7);assert(path[1][2]<path[0][2]);}
for(const player of [1,2])for(const progress of [0,.5,1]){
 const strokes=[],operations=[];const state={};const c=new Proxy(state,{get:(o,k)=>k==='stroke'?()=>strokes.push(o.strokeStyle):k in o?o[k]:(...args)=>operations.push([k,...args]),set:(o,k,v)=>(o[k]=v,true)});
 drawAreaVisuals(c,p,player,[{visual:'biting_cat',center:{x:80,y:80},radius:30,progress}]);
 assert.equal(strokes[0],'#887a64');assert(operations.some(v=>v[0]==='ellipse'));
 assert.deepEqual(strokes,progress===0?['#887a64']:['#887a64','#ffd66b']);
}
const {drawCompanionVisual}=await import('../../client/src/render.ts');const {worldToView}=await import('../../client/src/viewpoint.ts');const {toScreen:screenPoint}=await import('../../client/src/projection.ts');
for(const [mode,w,h] of [['desktop',1067,800],['mobile',844,390],['mobile',320,240]])for(const viewer of [1,2])for(const kind of ['resource_painter','spell_copier']){
 const proj=computeLayout(w,h,mode,cfg,{width:200,height:160},CALIBRATION).projection,world={x:65,y:80},position=worldToView(world,200,viewer),expected=screenPoint(position,proj);calls.length=0;
 drawCompanionVisual(ctx,proj,{id:9,name:kind,position,team:'a',hit_radius:5,health:300,max_health:600,facing:0,copy_cooldown:7,copying:true},viewer===1,cfg);
 assert(calls.some(v=>v[0]==='ellipse'));assert(calls.some(v=>v[0]==='arc'&&Math.abs(v[1]-expected.x)<1e-8&&Math.abs(v[2]-expected.y)<1e-8));assert(calls.some(v=>v[0]==='fillRect'&&v[3]===cfg.healthWidth/2));assert(calls.some(v=>v[0]==='fillText'&&v[1]===(kind==='resource_painter'?'画家':'大敏')));assert(calls.some(v=>v[0]==='fillText'&&v[1]==='300'));assert(!calls.some(v=>v[0]==='fillText'&&String(v[1]).includes('/')));assert(calls.some(v=>v[0]==='strokeRect'));if(kind==='spell_copier')assert(calls.some(v=>v[0]==='fillText'&&v[1]==='复制前摇'));
}
const {drawCastRange}=await import('../../client/src/preview.ts');const {toLogic}=await import('../../client/src/projection.ts');
calls.length=0;drawCastRange(ctx,p,{x:70,y:80},100,100);for(const entry of calls.filter(v=>v[0]==='moveTo'||v[0]==='lineTo')){const q=toLogic({x:entry[1],y:entry[2]},p);assert(q.x<=100+1e-6,'dome range extends into enemy half');}
const {drawFieldBackground,drawRescueBeam}=await import('../../client/src/render.ts');calls.length=0;drawFieldBackground(ctx,p,'green');assert.equal(calls.filter(v=>v[0]==='lineTo').length,3);assert.equal(calls.filter(v=>v[0]==='fill').length,1);assert(!calls.some(v=>v[0]==='fillRect'));
calls.length=0;drawRescueBeam(ctx,p,{x:30,y:40},{x:60,y:80});assert(calls.some(v=>v[0]==='moveTo')&&calls.some(v=>v[0]==='lineTo')&&calls.some(v=>v[0]==='stroke'));
for(const viewer of [1,2])for(const radius of [30,60]){const source=worldToView({x:20,y:80},200,viewer);calls.length=0;drawCastRange(ctx,p,source,radius);const path=calls.filter(v=>v[0]==='moveTo'||v[0]==='lineTo');assert(path.length>0);for(const entry of path){const q=toLogic({x:entry[1],y:entry[2]},p);assert(q.x>=-1e-6&&q.x<=200+1e-6&&q.y>=-1e-6&&q.y<=160+1e-6);assert(Math.abs(Math.hypot(q.x-source.x,q.y-source.y)-radius)<1e-6);}}
const {drawAreaFills}=await import('../../client/src/render.ts');
for(const viewer of [1,2]){calls.length=0;drawAreaFills(ctx,p,viewer,[{visual:'biting_cat',center:{x:10,y:80},radius:30,progress:0}]);assert(calls.some(v=>v[0]==='clip'));assert.equal(calls.filter(v=>v[0]==='fill').length,1);assert(calls.findIndex(v=>v[0]==='clip')<calls.findIndex(v=>v[0]==='fill'));const {projectCircle,toScreenEllipse}=await import('../../client/src/projection.ts');const e=toScreenEllipse(projectCircle(viewer===1?10:190,80,30,p.calibration),p);const ellipse=calls.find(v=>v[0]==='ellipse');assert(Math.abs(ellipse[1]-e.x)<1e-7&&Math.abs(ellipse[2]-e.y)<1e-7);}
calls.length=0;drawAreaFills(ctx,p,1,[{visual:'other',center:{x:10,y:80},radius:30,progress:0}]);assert.equal(calls.length,0);
const source=await readFile('client/src/main.ts','utf8');const fills=source.search(/drawAreaFills\s*\(\s*ctx\s*,\s*p\s*,\s*viewSide\(\)/),arena=source.search(/drawArena\s*\(\s*ctx\s*,\s*p\s*,\s*snapshot/),cast=source.search(/drawCastVisuals\s*\(\s*ctx\s*,\s*p\s*,\s*viewSide\(\)/);assert(fills>=0&&arena>=0&&cast>=0);assert(fills<arena);assert(fills<cast);
// Health digits and entity level share the observer-relative health color.
{
 const {drawCompanionVisual}=await import('../../client/src/render.ts');
 for(const [ownTeam,color] of [[true,cfg.colors.healthAlly],[false,cfg.colors.healthEnemy]]){
  const ops=[];const c=new Proxy({}, {get:(o,k)=>k in o?o[k]:(...args)=>{if(k==='fillText')ops.push({text:args[0],color:o.fillStyle,x:args[1],y:args[2]});},set:(o,k,v)=>(o[k]=v,true)});
  drawCompanionVisual(c,p,{id:45,name:'resource_painter',level:18,position:{x:50,y:80},team:ownTeam?'a':'b',hit_radius:5,health:123,max_health:200,facing:0},ownTeam,cfg);
  assert(ops.some(o=>o.text==='123'&&o.color===color));assert(ops.some(o=>o.text==='18'&&o.color===cfg.colors.text));assert(ops.some(o=>o.text==='画家'&&o.color===cfg.colors.text));
  ops.length=0;drawCompanionVisual(c,p,{id:46,name:'big_shield',level:17,position:{x:50,y:80},team:ownTeam?'a':'b',hit_radius:20,health:888,max_health:1000,facing:0},ownTeam,cfg);
  const hp=ops.find(o=>o.text==='888');assert(hp&&hp.color===color);assert(hp.y<screenPoint({x:50,y:80},p).y-cfg.healthOffset,'dome health must be above its projected footprint');
 }
}
{
 const {drawTeammate,spell_copierReady}=await import('../../client/src/hud.ts');calls.length=0;
 const spell_copier={id:20,owner:3,name:'spell_copier',team:'a',position:{x:0,y:0},hit_radius:1,health:10,max_health:10,facing:0,copy_cooldown:0,copying:false};
 assert(spell_copierReady([spell_copier],3));assert(!spell_copierReady([spell_copier],1));assert(!spell_copierReady([{...spell_copier,copy_cooldown:2}],3));assert(!spell_copierReady([{...spell_copier,owner:undefined}],3));
 const pair=[{...spell_copier,owner:1,copy_cooldown:2},{...spell_copier,id:21,owner:3}];
 assert(!spell_copierReady(pair,1));assert(spell_copierReady(pair,3));
 const markerCard={id:1,kind:'disarming',category:'spell',available:true,display_name:'除武',cost:3,level:18,spell_copier_copyable:true};
 calls.length=0;drawTeammate(ctx,l,{...own,player_id:3,mana:10,mana_max:10,casting:false,hand:[markerCard]},cfg,false,spell_copierReady(pair,3));
 assert(calls.some(c=>c[0]==='arc'&&c[1]===l.cards[2].x+l.cards[2].width/2&&c[2]===l.cards[2].y-5&&c[3]===3),'ready teammate must draw the copy indicator');
 calls.length=0;drawTeammate(ctx,l,{...own,player_id:1,mana:10,mana_max:10,casting:false,hand:[markerCard]},cfg,false,spell_copierReady(pair,1));
 assert(!calls.some(c=>c[0]==='arc'&&c[1]===l.cards[2].x+l.cards[2].width/2&&c[2]===l.cards[2].y-5&&c[3]===3),'other player cooldown must suppress its indicator');
 const card={id:1,kind:'disarming',category:'spell',available:true,display_name:'除武',cost:3,level:18};
 drawTeammate(ctx,l,{...own,player_id:3,mana:4.4,mana_max:10,echo:'expensive_spell_caster',echo_cast_count:2,hand:[card,{...card,id:2,display_name:'B'},{...card,id:3,display_name:'C'},{...card,id:4,display_name:'D'}],preview:{...card,id:5,display_name:'E'},companion:{...card,id:6,kind:'ball_striker',display_name:'ball_striker',category:'companion'},companion_count:3,move_cards:0,move_regen_progress:.5,move_regen_interval:1,companion_remaining:5,companion_full:55},cfg);
 assert(calls.some(c=>c[0]==='scale'&&c[1]===0.5));
 assert(calls.some(c=>c[0]==='fillText'&&String(c[1]).includes('放大法术的 2/3')));
 assert(calls.some(c=>c[0]==='fillText'&&String(c[1]).includes('除武')));
 for(const name of ['B','C','D','E','下一张','ball_striker','×0'])assert(calls.some(c=>c[0]==='fillText'&&c[1]===name),name);
 assert(calls.filter(c=>c[0]==='clip').length>=2,'move recovery and companion cooldown masks');
 calls.length=0;
 drawTeammate(ctx,l,{...own,player_id:3,mana:10,mana_max:10,casting:false,hand:[card,card,card,card]},cfg,true);
 const blockedFills=calls.filter(c=>c[0]==='fillRect').length;
 calls.length=0;
 drawTeammate(ctx,l,{...own,player_id:3,mana:10,mana_max:10,casting:false,hand:[card,card,card,card]},cfg,false);
 assert.equal(blockedFills-calls.filter(c=>c[0]==='fillRect').length,4,'cast restriction adds one mask to each teammate hand card');
}
for(const [mode,w,h] of [['desktop',1067,800],['mobile',844,390]])for(const player of [1,2]){
 const projection=computeLayout(w,h,mode,cfg,{width:200,height:160},CALIBRATION).projection;
 calls.length=0;drawAreaVisuals(ctx,projection,player,[{visual:'inflate_control',center:{x:80,y:80},radius:8,progress:0}]);
 assert(calls.some(c=>c[0]==='ellipse'));assert.equal(ctx.strokeStyle,'#efa8f3');
}
console.log('PASS: inflate control indicator draws on both desktop and mobile viewpoints');
for(const player of [1,2]){
 calls.length=0;drawAreaVisuals(ctx,p,player,[{visual:'swell_area',center:{x:70,y:80},radius:30,progress:0}]);
 assert(calls.some(c=>c[0]==='ellipse'));assert.equal(ctx.strokeStyle,'#c08be9');
}
console.log('PASS: swelling area renders for both viewpoints');
for(const player of [1,2]){
 calls.length=0;drawAreaVisuals(ctx,p,player,[{visual:'weather_area',center:{x:100,y:80},radius:25,progress:0}]);
 assert(calls.some(c=>c[0]==='ellipse'));assert.equal(ctx.strokeStyle,'#aabed1');
}
console.log('PASS: weather area renders for both viewpoints');
for(const player of [1,2]){
 calls.length=0;drawAreaVisuals(ctx,p,player,[{visual:'snow_area',center:{x:100,y:80},radius:47,progress:0}]);
 assert(calls.some(c=>c[0]==='ellipse'));assert.equal(ctx.strokeStyle,'#cdeeff');
}
console.log('PASS: snow area renders for both viewpoints');
for(const [width,height,mode] of [[1280,720,'desktop'],[844,390,'mobile']]) for(const player of [1,2]){
 const view=computeLayout(width,height,mode,cfg,{width:200,height:160},CALIBRATION);
 calls.length=0;drawAreaVisuals(ctx,view.projection,player,[{visual:'freeze_area',center:{x:100,y:80},radius:25,progress:.5}]);
 assert(calls.some(c=>c[0]==='ellipse'));assert.equal(ctx.strokeStyle,'#cdeeff');
}
console.log('PASS: freeze zones render in both perspectives and layouts');
for(const player of [1,2]){
 calls.length=0;drawAreaVisuals(ctx,p,player,[{visual:'nest_poison',center:{x:100,y:80},radius:15,progress:.5}]);
 assert(calls.some(c=>c[0]==='ellipse'));
}
console.log('PASS: nest poison renders in both perspectives');
for(const [width,height,mode] of [[1280,720,'desktop'],[844,390,'mobile']])for(const player of [1,2]){
 const projection=computeLayout(width,height,mode,cfg,{width:200,height:160},CALIBRATION).projection;
 calls.length=0;drawAreaVisuals(ctx,projection,player,[{visual:'linked_damage_channel',source:{x:40,y:80},center:{x:100,y:80},radius:5,progress:0}]);
 assert(calls.some(c=>c[0]==='ellipse'));assert(calls.some(c=>c[0]==='lineTo'));assert.equal(ctx.strokeStyle,'#ef606b');
}
console.log('PASS: linked_damage channel renders in both layouts and perspectives');
for(const [width,height,mode] of [[1280,720,'desktop'],[844,390,'mobile']]){
 const view=computeLayout(width,height,mode,cfg,{width:200,height:160},CALIBRATION);
 for(const x of [45,155]){
  const unit={id:5,name:'苍蝇',position:{x,y:80},height:'air',team:'a',hit_radius:5,health:122,max_health:122,facing:0};
  calls.length=0;drawCompanionVisual(ctx,view.projection,unit,true,cfg);
  assert(calls.some(c=>c[0]==='arc'&&c[3]===8),'air unit has ground marker');
  assert(calls.some(c=>c[0]==='fillText'&&c[1]==='苍蝇'));
 }
}
console.log('PASS: airborne summons render in desktop and mobile projections');
// Red enhancement belongs to the card instance and remains visible over the cost mask.
const redCard={id:555,kind:'test',display_name:'test',category:'spell',cost:2,available:true,level:18};
calls.length=0;drawHud(ctx,l,{...own,hand:[redCard]},cfg);const strokesBefore=calls.filter(c=>c[0]==='strokeRect').length;
calls.length=0;drawHud(ctx,l,{...own,hand:[{...redCard,red_upgraded:true}]},cfg);
assert.equal(calls.filter(c=>c[0]==='strokeRect').length,strokesBefore+1);
console.log('PASS red enhanced card marker');
// An unresolved dynamic card uses its configured display name, not a built-in alias.
const {drawCardFace}=await import('../../client/src/hud.ts');
calls.length=0;
drawCardFace(ctx,l.cards[0],{...redCard,kind:'spell_copy',display_name:'候选展示',effect_kind:null},1,cfg);
assert(calls.some(c=>c[0]==='fillText'&&c[1]==='候选展示'));
console.log('PASS dynamic card fallback uses the configured name');
