import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from '../support/process.mjs';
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
  const code=await raceWithTimeout(new Promise(resolve=>child.once('exit',resolve)),3000,()=>{child.kill();throw Error('invalid configuration started server');});
  assert.notEqual(code,0,kind);assert.match(stderr,/invalid resource configuration/);
 }
 console.log('PASS: invalid level-specific card and companion values rejected on startup');
} finally {await rm(dir,{recursive:true,force:true});}
