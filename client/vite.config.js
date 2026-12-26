import { defineConfig } from 'vite';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import {testCardDefinitions} from './test-card-definitions.js';
import {cardDescriptions} from './src/card-descriptions.js';
const projectVersion = JSON.parse(readFileSync(new URL('./package.json', import.meta.url), 'utf8')).version;
let commit = process.env.CG_BUILD_COMMIT ?? '';
if (process.env.CG_BUILD_COMMIT === undefined) try { commit = execFileSync('git', ['rev-parse', '--short=12', 'HEAD'], {cwd:fileURLToPath(new URL('..', import.meta.url)), encoding:'utf8', stdio:['ignore','pipe','ignore']}).trim(); } catch {}
const buildVersion = /^[0-9a-f]{12,64}$/.test(commit) ? `${projectVersion}+g${commit}` : projectVersion;
const port = process.env.CG_SERVER_PORT ?? '9601';
if (!/^\d+$/.test(port) || Number(port) < 1 || Number(port) > 65535) throw new Error('CG_SERVER_PORT must be a valid TCP port');
const virtual = 'virtual:cg-card-definitions', resolved = '\0' + virtual;
export default defineConfig({
 define: { __CG_PROJECT_VERSION__: JSON.stringify(buildVersion), __CG_SOFTWARE_VERSION__: JSON.stringify(projectVersion) },
 plugins:[{name:'cg-card-definitions',resolveId(id){if(id===virtual)return resolved;},load(id){
  if(id!==resolved)return;
  const path=process.env.CG_BATTLE_CONFIG ? resolve(process.env.CG_BATTLE_CONFIG) : fileURLToPath(new URL('../server/config/battle.json',import.meta.url)),raw=readFileSync(path);
  const hash=createHash('sha256').update(raw).digest('hex'),config=JSON.parse(raw.toString()),all=config.card_definitions;
  const fields=['display_name','quality','category','base_cost','target_mode','effect_id','max_cast_distance','target_range','current_half_only','friendly_target_range','preview_type','preview_radius','preview_width','minimum_level'];
  const definitions=Object.fromEntries(Object.entries(all).map(([kind,def])=>{
   const display=Object.fromEntries(fields.filter(k=>Object.hasOwn(def,k)).map(k=>[k,def[k]]));
   display.levels=Object.fromEntries(Object.keys(def.levels??{}).map(level=>[level,true]));
   if(def.parameters?.base_level!==undefined)display.parameters={base_level:def.parameters.base_level};
   return [kind,display];
  }));
  for(const [kind,definition] of Object.entries(testCardDefinitions(config)))if(!Object.hasOwn(definitions,kind))definitions[kind]=definition;
  this.addWatchFile(path);
  const details=Object.fromEntries(Object.entries(all).map(([kind,def])=>[kind,{description:def.description??cardDescriptions[kind]??null,parameters:def.parameters??{},levels:def.levels??{}}]));
  return `export const configHash=${JSON.stringify(hash)};export const definitions=${JSON.stringify(definitions)};export const details=${JSON.stringify(details)};export const placementOverrides=${JSON.stringify(config.duo?.card_level_overrides??{})};export const bookStats=${JSON.stringify({health:config.wizard?.player_max_health??config.player_max_health,attack:config.wizard?.player_attack_damage??config.player_attack_damage})};`;
 }}],
 server:{port:5173,strictPort:true,proxy:{'/ws':{target:`ws://127.0.0.1:${port}`,ws:true},'/rooms':{target:process.env.CG_CONTROLLER_GATEWAY_URL ?? 'http://127.0.0.1:9605'},'/authorization':{target:process.env.CG_CONTROLLER_GATEWAY_URL ?? 'http://127.0.0.1:9605'},'/online':{target:process.env.CG_CONTROLLER_GATEWAY_URL ?? 'http://127.0.0.1:9605'}}}
});
