import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp,readFile,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
const dir=await mkdtemp(join(tmpdir(),'cg-flying-broomstick-random-lightning-resource-painter-config-'));
try {
 for(const [kind,key] of [['random_lightning','damage5'],['flying_broomstick','damage'],['resource_painter','max_hp'],['spell_copier','max_hp']]) {
  const config=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8')));
  delete config.card_definitions[kind].levels['18'][key];
  const path=join(dir,`${kind}.json`);await writeFile(path,JSON.stringify(config));
  const child=spawn('server/target/debug/common-ground-server',[],{env:{...process.env,CG_BATTLE_CONFIG:path},stdio:['ignore','pipe','pipe']});
  let stderr='';child.stderr.on('data',d=>stderr+=d);
  const code=await Promise.race([new Promise(resolve=>child.once('exit',resolve)),new Promise((_,reject)=>setTimeout(()=>{child.kill();reject(Error('invalid configuration started server'));},3000).unref())]);
  assert.notEqual(code,0,kind);assert.match(stderr,/invalid resource configuration/);
 }
 console.log('PASS: invalid level-specific card and companion values rejected on startup');
} finally {await rm(dir,{recursive:true,force:true});}
