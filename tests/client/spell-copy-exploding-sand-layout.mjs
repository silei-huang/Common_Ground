import assert from 'node:assert/strict';import {readFile} from 'node:fs/promises';import {computeLayout,contains} from '../../client/src/layout.ts';import {CALIBRATION,toScreen,toLogic} from '../../client/src/projection.ts';import {Interaction} from '../../client/src/interaction.ts';import {shadeAngles} from '../../client/src/hud.ts';
const cfg=JSON.parse(await readFile('client/public/layout.json','utf8')),world={width:200,height:160},close=(a,b)=>assert(Math.abs(a-b)<1e-6,`${a} != ${b}`);
for(const [mode,w,h] of [['mobile',1280,588],['desktop',1067,800]]){const l=computeLayout(w,h,mode,cfg,world,CALIBRATION);assert(l.field.y+l.field.height<=l.cancel.y);assert(l.timer.y<l.field.y);for(const point of [{x:0,y:0},{x:100,y:80},{x:200,y:160}]){let v=toLogic(toScreen(point,l.projection),l.projection);close(v.x,point.x);close(v.y,point.y);}}
for(const [w,h] of [[320,240],[1920,1080],[844,390],[800,1200]]){const l=computeLayout(w,h,'mobile',cfg,world,CALIBRATION);for(const r of l.cards){assert(r.x>=-1e-9&&r.x+r.width<=w+1e-9);assert(r.y>=-1e-9&&r.y+r.height<=h+1e-9);}assert(l.field.y>=0&&l.field.y+l.field.height<=h);}
for(const p of [0,.25,.5,.75,1]){const [a,b]=shadeAngles(p);close(b-a,2*Math.PI*(1-p));}
const l=computeLayout(1280,588,'mobile',cfg,world,CALIBRATION),i=new Interaction(),slot={type:'cast_card',card_id:42},slots=[null,null,slot,null,null,null,null],r=l.cards[2],start={x:r.x+r.width/2,y:r.y+r.height/2},field={x:800,y:200};assert.equal(i.begin(1,start,l,slots),'drag');i.update(1,field);i.update(1,start);assert.equal(i.end(1,start,l),null);assert.equal(i.begin(2,start,l,slots),'drag');i.update(2,field);i.update(2,start);i.update(2,field);assert.deepEqual(i.end(2,field,l),slot);assert.equal(i.end(2,field,l),null);assert.equal(i.begin(3,start,l,slots),'drag');i.cancel(3);assert.equal(i.end(3,field,l),null);assert(contains(l.cancel,start));console.log('PASS: layout, shared projection, sector angles, drag cancel and single release');
const {worldToView,viewToWorld,facingToView}=await import('../../client/src/viewpoint.ts');
for(const point of [{x:5,y:20},{x:130,y:100},{x:180,y:140}]){assert.deepEqual(viewToWorld(worldToView(point,200,2),200,2),point);assert.deepEqual(worldToView(point,200,1),point);}
close(Math.cos(facingToView(.7,2)),-Math.cos(.7));close(Math.sin(facingToView(.7,2)),Math.sin(.7));
const cross=(a,b,c)=>(b.x-a.x)*(c.y-a.y)-(b.y-a.y)*(c.x-a.x);const path=[{x:30,y:25},{x:42,y:27},{x:38,y:50}];assert.equal(Math.sign(cross(...path)),-Math.sign(cross(...path.map(p=>worldToView(p,200,2)))));
const {isBattlePoint}=await import('../../client/src/interaction.ts');
{
 const {canRequestAutoCard}=await import('../../client/src/interaction.ts');
 const owner={health:100,effects:{block_cast:false}},p={mana:5,casting:true},card={kind:'exploding_sand',cost:3,available:false};
 assert(canRequestAutoCard(card,p,owner));
 assert(!canRequestAutoCard(card,{...p,mana:2},owner));
 assert(!canRequestAutoCard(card,p,{...owner,effects:{block_cast:true}}));
 assert(!canRequestAutoCard({...card,kind:'spell_copy',effect_kind:null},p,owner));
}
{
 const isolated=new Interaction();
 assert.equal(isolated.begin(10,start,l,slots),'drag');assert.equal(isolated.doubleTap(99,start,l,900),null);assert.equal(isolated.doubleTap(10,start,l,1000),null);isolated.end(10,start,l);
 assert.equal(isolated.begin(11,start,l,slots),'drag');assert.equal(isolated.doubleTap(98,start,l,1100),null);assert.deepEqual(isolated.doubleTap(11,start,l,1200),slot);isolated.cancel(11);
 const click=new Interaction();
 assert.equal(click.begin(1,start,l,slots),'drag');assert.equal(click.doubleTap(1,start,l,1000),null);click.end(1,start,l);
 assert.equal(click.begin(2,start,l,slots),'drag');assert.deepEqual(click.doubleTap(2,start,l,1200),slot);click.cancel(2);
 assert.equal(click.begin(3,start,l,slots),'drag');assert.equal(click.doubleTap(3,start,l,1250),null);click.end(3,start,l);
 assert.equal(click.begin(4,start,l,slots),'drag');click.update(4,field);assert.equal(click.doubleTap(4,start,l,1300),null);click.end(4,start,l);
 assert.equal(click.begin(5,start,l,slots),'drag');assert.equal(click.doubleTap(5,start,l,1400),null);click.end(5,start,l);
 assert.equal(click.begin(6,field,l,slots),'move');
 assert.equal(click.begin(7,start,l,slots),'drag');assert.equal(click.doubleTap(7,start,l,1500),null);click.end(7,start,l);
}
for(const [mode,w,h] of [['mobile',844,390],['mobile',1280,588],['desktop',1067,800],['desktop',1920,1080]]){
 const layout=computeLayout(w,h,mode,cfg,world,CALIBRATION);
 for(let x=0;x<=200;x+=10)for(let y=0;y<=160;y+=10){const point=toScreen({x,y},layout.projection);assert(isBattlePoint(layout,point),`${mode} ${w}x${h}: ${x},${y}`);assert(!contains(layout.cancel,point));assert(!layout.cards.some(r=>contains(r,point)));}
 for(const player of [1,2]){const target={x:player===1?75:125,y:70},view=worldToView(target,200,player),screen=toScreen(view,layout.projection);const inverse=viewToWorld(toLogic(screen,layout.projection),200,player);close(inverse.x,target.x);close(inverse.y,target.y);const input=new Interaction(),card=layout.cards[2],start={x:card.x+card.width/2,y:card.y+card.height/2};assert.equal(input.begin(4,start,layout,slots),'drag');assert.deepEqual(input.end(4,screen,layout),slot);}
}
const {StageNotice}=await import('../../client/src/notice.ts');let notice=new StageNotice();assert.equal(notice.accept(false),false);assert.equal(notice.accept(true),true);assert.equal(notice.accept(true),false);assert.equal(notice.accept(false),false);assert.equal(notice.accept(true),false);notice=new StageNotice();assert.equal(notice.accept(true),false);assert.equal(notice.accept(true),false);

const {noticeY}=await import('../../client/src/notice.ts');for(const [mode,w,h] of [['mobile',844,390],['mobile',1280,588],['desktop',1067,800],['mobile',320,240],['desktop',1920,1080]]){const l=computeLayout(w,h,mode,cfg,world,CALIBRATION);assert(noticeY(h,cfg.manaNotice.y,l.timer.y,l.scale)-l.timer.y>=Math.max(24,22*l.scale));}

// A viewport resize during a captured drag must not silently cancel the cast.
for(const mode of ['mobile','desktop']){
 const before=computeLayout(844,390,mode,cfg,world,CALIBRATION),after=computeLayout(846,390,mode,cfg,world,CALIBRATION);
 const source=before.cards[2],origin={x:source.x+source.width/2,y:source.y+source.height/2};
 const drag=new Interaction();assert.equal(drag.begin(9,origin,before,slots),'drag');
 const target=toScreen({x:100,y:80},after.projection);drag.update(9,target);
 assert.deepEqual(drag.end(9,target,after),slot);
}
// A dragged movement card uses the same pointer lifecycle and emits at most once.
{
 const input=new Interaction(),card=l.cards[0],start={x:card.x+card.width/2,y:card.y+card.height/2},move={type:'move',card_id:0};
 assert.equal(input.begin(31,start,l,[move,null,null,null,null,null,null]),'drag');
 assert.deepEqual(input.end(31,field,l),move);
 assert.equal(input.end(31,field,l),null);
 assert.equal(input.begin(32,start,l,[move,null,null,null,null,null,null]),'drag');
 assert.equal(input.end(32,start,l),null);
 assert.equal(input.begin(33,start,l,[null,null,null,null,null,null,null]),'none');
}

// A newer received hand must not change the identity represented by the last rendered slots.
const {visibleSelections}=await import('../../client/src/interaction.ts');
const shown={move_cards:1,companion:null,companion_ready:false,hand:[{id:100}]};
const newer={...shown,hand:[{id:101}]};
const shownSlots=visibleSelections(shown);assert.equal(shownSlots[2].card_id,100);assert.equal(visibleSelections(newer)[2].card_id,101);
const frameInput=new Interaction();assert.equal(frameInput.begin(1,start,l,[null,null,shownSlots[2],null,null,null,null]),'drag');assert.equal(frameInput.end(1,field,l).card_id,100);
