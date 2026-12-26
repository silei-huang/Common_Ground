import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';

// A regular public file replaces the original platform-dependent symlink.
// Keep the checked-in runtime defaults aligned with the compile-time defaults.
const source = JSON.parse(await readFile('client/src/projection.json', 'utf8'));
const publicConfig = JSON.parse(await readFile('client/public/projection.json', 'utf8'));
assert.deepEqual(publicConfig, source, 'public and source projection defaults must agree');
console.log('PASS projection defaults match');
