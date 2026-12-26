/** Flatten a canonical grouped config for legacy test fixtures that override root fields.
 * Runtime configurations remain grouped; this helper never changes the source object.
 */
export function flatBattleFixture(config) {
  const result = {...config};
  for (const group of ['arena', 'wizard', 'resources', 'rules', 'echoes']) {
    const values = result[group];
    if (values === undefined) continue;
    if (!values || typeof values !== 'object' || Array.isArray(values)) {
      throw new Error(`invalid fixture config group: ${group}`);
    }
    delete result[group];
    for (const [key, value] of Object.entries(values)) {
      if (Object.hasOwn(result, key)) throw new Error(`duplicate fixture config field: ${key}`);
      result[key] = value;
    }
  }
  return result;
}
