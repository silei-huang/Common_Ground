import {mkdtempSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';

// The performance build owns a new directory; never empty a shared fixed path.
const output = mkdtempSync(join(tmpdir(), 'cg-render-performance-'));
export default {
  root: resolve('client'),
  build: {
    outDir: output,
    emptyOutDir: true,
    rollupOptions: {input: resolve('client/test-pages/render-performance.html')},
  },
};
