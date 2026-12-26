import assert from 'node:assert/strict';
import {validateLoadout} from '../../client/src/loadout.ts';
const defs=Object.fromEntries(Array.from({length:8},(_,i)=>['s'+i,{category:'spell',minimum_level:1,levels:{'18':{}}}]));defs.p={category:'companion',minimum_level:1,levels:{'18':{}}};
const good={cards:Array.from({length:8},(_,i)=>({kind:'s'+i,level:18})),companions:[{kind:'p',level:18}],echo:null};
assert.deepEqual(validateLoadout({...good,echo:'normal_attack_striker'},defs),[]);
assert.deepEqual(validateLoadout({...good,echo:'healer'},defs),[]);
assert.deepEqual(validateLoadout(good,defs),[]);assert(validateLoadout({...good,cards:good.cards.slice(1)},defs).length);const duplicate=structuredClone(good);duplicate.cards[1].kind='s0';assert(validateLoadout(duplicate,defs).some(x=>x.includes('重复')));const bad=structuredClone(good);bad.cards[0].level=17;assert(validateLoadout(bad,defs).some(x=>x.includes('等级')));console.log('PASS local loadout validation');
