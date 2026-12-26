import assert from 'node:assert/strict';
import {diagnostics} from '../../client/src/diagnostics.ts';
const originalSet=globalThis.setInterval,originalClear=globalThis.clearInterval;let report;
globalThis.setInterval=callback=>{report=callback;return 1;};globalThis.clearInterval=()=>{};
try{const element={textContent:''},d=diagnostics(element);const a=d.queued(),b=d.queued(),start=d.processing(a);d.processed(start);report();assert.match(element.textContent,/接收队列 当前\/峰值 1\/2/);const second=d.processing(b);d.processed(second);report();assert.match(element.textContent,/接收队列 当前\/峰值 0\/1/);d.dispose();console.log('PASS client receive queue diagnostics and interval reset');}finally{globalThis.setInterval=originalSet;globalThis.clearInterval=originalClear;}
