import {mkdir, realpath} from 'node:fs/promises';
import {resolve, relative, dirname, join} from 'node:path';

// Resolve through existing symlinks without creating a directory first.
async function realTarget(path) {
  try { return await realpath(path); }
  catch (error) {
    if (error.code !== 'ENOENT') throw error;
    const parent = dirname(path);
    if (parent === path) throw error;
    return join(await realTarget(parent), relative(parent, path));
  }
}
export async function auditOutput(path, protectedDir, {create = false} = {}) {
  const output = await realTarget(resolve(path));
  const evidenceDirs = [protectedDir, 'docs/network-packet-audit-samples',
    'docs/card-dictionary-study', 'docs/m51-card-wire-samples'];
  for (const dir of evidenceDirs) {
    const evidence = await realTarget(resolve(dir));
    const within = relative(evidence, output);
    if (within === '' || (within !== '..' && !within.startsWith('../') && !within.startsWith('..\\'))) {
      throw Error(`audit output must not overwrite historical evidence: ${output}`);
    }
  }
  if (create) await mkdir(output, {recursive: true, mode: 0o700});
  return output;
}
