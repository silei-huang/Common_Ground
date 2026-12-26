import assert from 'node:assert/strict';import {CardDictionary} from '../../client/src/card-dictionary.ts';
const card=(id,kind='test_stop',category='spell')=>({id,kind,level:1,cost:3,display_name:kind,category,target_mode:'point',preview_type:'point',preview_radius:null,preview_width:null,available:category!=='companion'});const s={type:'snapshot',seq:0,ack_token:'0123456789abcdef0123456789abcdef',tick:0,elapsed:0,mana_accelerated:false,result:null,width:200,height:160,players:[{id:1,position:{x:1,y:2},target:{x:3,y:4},facing:0,hit_radius:5,health:100,max_health:100,effects:{block_move:false,block_cast:false,block_attack:false,control_immune:false}}],projectiles:[],visual_effects:[],cast_visuals:[],private:{mana:10,mana_max:10,companion_full:55,move_regen_progress:0,move_regen_interval:1,move_active:false,move_window_active:false,move_window_duration:.9,move_window_remaining:0,move_cards:30,hand:[card(1),card(2),card(3),card(4)],preview:card(5),companion:card(6,'ball_striker','companion'),companion_count:1,companion_ready:false,companion_remaining:1,casting:false,cast_queue_rejections:0}};const orig=[...s.private.hand,s.private.preview,s.private.companion];const regs=orig.map(c=>{const x={...c};delete x.available;return x});const p={...s.private,hand:s.private.hand.map(c=>c.id),preview:s.private.preview.id,companion:s.private.companion.id,card_format:'ids-v1',card_owner:1,card_mana_min:0};const first={...s,private:{...p,card_registrations:regs}},dict=new CardDictionary();const decoded=dict.restore(first);for(let i=0;i<4;i++)assert.deepEqual(decoded.private.hand[i],s.private.hand[i]);assert.deepEqual(decoded.private.preview,s.private.preview);assert.deepEqual(decoded.private.companion,s.private.companion);
const id=p.hand[0],changed=dict.restore({...s,private:{...p,card_overrides:{[id]:{cost:1}}}});assert.equal(changed.private.hand[0].cost,1);const reset=dict.restore({...s,private:p});assert.equal(reset.private.hand[0].cost,s.private.hand[0].cost);assert.throws(()=>dict.restore({...s,private:{...p,hand:[999999,...p.hand.slice(1)]}}),/unknown/);assert.throws(()=>dict.restore({...s,private:{...p,card_registrations:[{...regs[0],kind:'wrong'}]}}),/conflicting/);assert.equal(dict.restore({...s,private:p}).private.hand[0].kind,s.private.hand[0].kind);assert.throws(()=>new CardDictionary().restore({...s,private:p}),/unknown/);const fresh=new CardDictionary();const other=structuredClone(first);other.private.card_registrations[0].kind='another_battle';assert.equal(fresh.restore(other).private.hand[0].kind,'another_battle');console.log('PASS exact card restoration, absolute overrides, unknown ID, transactional failure and connection scope');
// Availability is an absolute result of the current snapshot, including server exceptions.
for (const scenario of [
 {mana:0,casting:false,dead:false,blocked:false,expected:false},
 {mana:10,casting:true,dead:false,blocked:false,expected:false},
 {mana:10,casting:false,dead:true,blocked:false,expected:false},
 {mana:10,casting:false,dead:false,blocked:true,expected:false},
 {mana:10,casting:false,dead:false,blocked:false,expected:true},
]) {
 const x=structuredClone(first);x.private.mana=scenario.mana;x.private.casting=scenario.casting;
 const owner=x.players.find(v=>v.id===1);owner.health=scenario.dead?0:100;owner.effects.block_cast=scenario.blocked;
 const got=new CardDictionary().restore(x).private.hand[0].available;assert.equal(got,scenario.expected);
 x.private.card_exceptions=1;assert.equal(new CardDictionary().restore(x).private.hand[0].available,!scenario.expected);
}
console.log('PASS availability prediction: mana, casting, death, control and authoritative exception');
// Effect registrations and instance registrations are committed atomically.
const flash=structuredClone(regs[0]);flash.kind='spell_copy';flash.effect_kind=null;flash.effect_level=null;flash.display_name='复制·无';flash.spell_copier_copyable=false;
const cast={...p,hand:[flash.id,...p.hand.slice(1)],card_registrations:[flash,...regs.slice(1)],card_effect_registrations:[{kind:'disarming',metadata:{display_name:'复制·除武',target_mode:'point',friendly_target_range:null,preview_type:'strip',preview_radius:null,preview_width:20,spell_copier_copyable:true}}],card_overrides:{[flash.id]:{effect_kind:'disarming',effect_level:18,effect_ref:'disarming'}}};
const ed=new CardDictionary(),castOut=ed.restore({...s,private:cast});assert.equal(castOut.private.hand[0].display_name,'复制·除武');assert.equal(castOut.private.hand[0].spell_copier_copyable,true);
const later=structuredClone(cast);delete later.card_registrations;delete later.card_effect_registrations;assert.equal(ed.restore({...s,private:later}).private.hand[0].effect_level,18);
assert.throws(()=>new CardDictionary().restore({...s,private:later}),/unknown/);
const bad=structuredClone(cast);bad.card_effect_registrations[0].metadata.display_name='wrong';assert.throws(()=>ed.restore({...s,private:bad}),/conflicting/);assert.equal(ed.restore({...s,private:later}).private.hand[0].display_name,'复制·除武');
console.log('PASS effect registration, lost intermediate snapshots, conflict and connection reset');
// Dynamic effect identity also carries the active card's authoritative aim constraints.
const aimDict=new CardDictionary();
const constrained=structuredClone(cast);
constrained.card_effect_registrations=[{kind:'group_teleport',metadata:{display_name:'复制·群体传送',target_mode:'point',max_cast_distance:150,cast_half_only:true,friendly_target_range:null,preview_type:'circle',preview_radius:25,preview_width:null,spell_copier_copyable:false}}];
constrained.card_overrides[flash.id]={effect_kind:'group_teleport',effect_level:18,effect_ref:'group_teleport'};
let aim=aimDict.restore({...s,private:constrained}).private.hand[0];
assert.equal(aim.max_cast_distance,150);assert.equal(aim.cast_half_only,true);
const switched=structuredClone(cast);delete switched.card_registrations;
switched.card_effect_registrations[0].metadata.max_cast_distance=null;switched.card_effect_registrations[0].metadata.cast_half_only=false;
aim=aimDict.restore({...s,private:switched}).private.hand[0];
assert.equal(aim.max_cast_distance,null);assert.equal(aim.cast_half_only,false);
console.log('PASS effect-specific cast limits restore and clear across dynamic identity changes');
// An absolute instance override survives skipped snapshots without leaking to peers.
const red=dict.restore({...s,private:{...p,card_overrides:{[id]:{red_upgraded:true}}}});
assert.equal(red.private.hand[0].red_upgraded,true);
assert.equal(red.private.hand[1].red_upgraded,undefined);
assert.throws(()=>dict.restore({...s,private:{...p,card_overrides:{[id]:{red_upgraded:'yes'}}}}),/invalid/);
console.log('PASS compact red upgrade override and validation');
