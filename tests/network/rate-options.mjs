import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';

const source = await readFile('client/src/main.ts', 'utf8');
// The Battle template contains nested template literals. Inspect the select's
// declared choices without trying to terminate the outer template at a backtick.
const select = source.match(/<select id="network-rate">\s*\$\{\s*\[([^\]]+)\]\s*\.map/);
assert(select, 'battle page rate choices');
const options = [...select[1].matchAll(/["']([\d.]+)["']/g)].map(x => Number(x[1]));
assert.deepEqual(options, [60, 30, 20, 15]);
assert.equal(60 / options[3], 4);
assert.match(source, /networkRate\.addEventListener\(\s*["']change["']\s*,\s*updateNetworkRate\s*\)/);
assert.match(source, /type\s*:\s*["']snapshot_rate["']\s*,\s*hz\s*:\s*Number\(\s*networkRate\.value\s*\)/);
console.log('PASS battle page rate UI includes 15 Hz minimum and sends runtime changes');
