/** Built-in development cards. Numeric values come from the same server config. */
export function testCardDefinitions(config) {
 const common={quality:null,target_mode:'point',max_cast_distance:null,friendly_target_range:null,preview_radius:null,preview_width:null,minimum_level:1,levels:{}};
 return Object.fromEntries([
  ['test_instant','spell',config.test_instant_cost,'point'],
  ['test_stop','spell',config.test_stop_cost,'path'],
  ['test_keep','spell',config.test_keep_cost,'circle'],
 ].map(([kind,category,base_cost,preview_type])=>[kind,{...common,display_name:kind,category,base_cost,preview_type}]));
}
