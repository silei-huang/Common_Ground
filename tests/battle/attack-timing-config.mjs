import {raceWithTimeout} from '../support/race-timeout.mjs';
import {flatBattleFixture} from '../support/battle-config.mjs';
import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {mkdtemp,readFile,writeFile,rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import net from 'node:net';
const dir=await mkdtemp(join(tmpdir(),'cg-attack-timing-config-'));
const original=flatBattleFixture(JSON.parse(await readFile('server/config/battle.json','utf8')));
async function port(){return await new Promise(resolve=>{const s=net.createServer().listen(0,'127.0.0.1',()=>{const n=s.address().port;s.close(()=>resolve(n));});});}
async function check(name,config,valid){
 const path=join(dir,name+'.json');await writeFile(path,JSON.stringify(config));
 const p=spawn('server/target/debug/common-ground-server',[],{env:{...process.env,CG_BATTLE_CONFIG:path,CG_SERVER_PORT:String(await port())},stdio:['ignore','pipe','pipe']});
 let output='';p.stdout.on('data',x=>output+=x);p.stderr.on('data',x=>output+=x);
 try{await raceWithTimeout(new Promise((resolve,reject)=>{p.stdout.on('data',x=>{if(String(x).includes('listening'))valid?resolve():reject(Error('invalid config started'));});p.on('exit',code=>!valid&&code!==0?resolve():reject(Error(`unexpected exit ${code}: ${output}`)));}),5000,()=>{throw Error(`timeout: ${output}`)});if(!valid)assert.match(output,/invalid fixed attack cycle portion/);}
 finally{if(p.exitCode===null)p.kill();}
}
try{const legacy=structuredClone(original);delete legacy.player_attack_fixed;delete legacy.card_definitions.spell_copier.parameters.attack_fixed;await check('legacy',legacy,true);const invalid=structuredClone(original);invalid.player_attack_fixed=1;await check('invalid',invalid,false);const configured=structuredClone(original);configured.player_attack_fixed=0.2;configured.card_definitions.spell_copier.parameters.attack_fixed=0.3;await check('configured',configured,true);console.log('PASS attack fixed-cycle external config, legacy fallback and invalid rejection');}
finally{await rm(dir,{recursive:true,force:true});}
