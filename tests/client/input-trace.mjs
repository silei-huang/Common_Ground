import assert from 'node:assert/strict';
// The implementation deliberately keeps the trace in memory and accepts only caller-supplied metadata.
globalThis.localStorage = {getItem: key => key === 'cg-input-trace' ? '1' : null};
globalThis.window = new EventTarget();
const {inputTrace} = await import('../../client/src/input-trace.ts');
for (let i=0;i<4104;i++) inputTrace('test', {index:i});
const result=JSON.parse(window.cgInputTrace.export());
assert.equal(result.version,1);assert.equal(result.entries.length,4096);assert.equal(result.entries[0].index,8);assert.equal(result.entries.at(-1).index,4103);
window.cgInputTrace.clear();assert.equal(JSON.parse(window.cgInputTrace.export()).entries.length,0);
inputTrace('after_clear', {index: 1});assert.equal(JSON.parse(window.cgInputTrace.export()).entries[0].index,1);
console.log('PASS opt-in input trace bounded buffer and clear');
