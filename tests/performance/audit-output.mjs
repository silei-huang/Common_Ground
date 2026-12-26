import assert from 'node:assert/strict';
import {mkdtemp, mkdir, realpath, rm, symlink, writeFile, readFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join} from 'node:path';
import {auditOutput} from '../../docs/audit-output.mjs';
const temp = await mkdtemp(join(tmpdir(), 'cg-audit-output-'));
try {
  const evidence = join(temp, 'evidence');
  await mkdir(evidence);
  await writeFile(join(evidence, 'statistics.json'), 'historical');
  await assert.rejects(auditOutput(evidence, evidence));
  await assert.rejects(auditOutput(join(evidence, 'new'), evidence, {create: true}));
  const link = join(temp, 'alias');
  await symlink(evidence, link);
  await assert.rejects(auditOutput(join(link, 'nested'), evidence, {create: true}));
  await assert.rejects(auditOutput('docs/card-dictionary-study', evidence));
  const safe = await auditOutput(join(temp, 'isolated'), evidence, {create: true});
  assert.equal(safe, await realpath(join(temp, 'isolated')));
  assert.equal(await readFile(join(evidence, 'statistics.json'), 'utf8'), 'historical');
  console.log('PASS: audit outputs reject historical directories and symlink aliases');
} finally { await rm(temp, {recursive: true, force: true}); }
