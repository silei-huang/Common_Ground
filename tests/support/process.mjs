// Test-side adaptation only: production services and protocols are unchanged.
import {spawn as rawSpawn, spawnSync, execFileSync as rawExecFileSync} from 'node:child_process';
import {dirname, resolve} from 'node:path';
import {existsSync} from 'node:fs';

// Match human-readable diagnostics when a legacy Windows stream cannot encode them.
export const consoleText = value => String(value).replace(/\\u([0-9a-f]{4})/gi, (_,hex) => String.fromCharCode(parseInt(hex,16)));

export function adaptCommand(command, args = [], platform = process.platform, env = process.env) {
  if (platform !== 'win32' || typeof command !== 'string') return [command, args];
  const normalized = command.replaceAll('\\', '/');
  const cli = normalized.match(/^\.\/(cg(?:-server|-controller|-web|-public)?|play)$/);
  const python = env.CG_TEST_PYTHON;
  if (cli) {
    if (!python) throw new Error('CG_TEST_PYTHON is required for Windows CLI tests');
    return [python, [resolve('management/windows_entry.py'), cli[1], ...args]];
  }
  if (normalized === 'client/node_modules/.bin/vite') {
    return [process.execPath, [resolve('client/node_modules/vite/bin/vite.js'), ...args]];
  }
  if (normalized === 'npm') {
    const npm = resolve(dirname(process.execPath), 'node_modules/npm/bin/npm-cli.js');
    if (!existsSync(npm)) throw new Error('npm CLI is not installed alongside Node.js');
    return [process.execPath, [npm, ...args]];
  }
  if (normalized === 'server/target/debug/common-ground-server' || normalized === 'server/target/release/common-ground-server') {
    return [resolve(normalized + '.exe'), args];
  }
  if (normalized === 'controller/.venv/bin/python' || normalized === './controller/.venv/bin/python' || normalized === 'python3') {
    if (!python) throw new Error('CG_TEST_PYTHON is required for Windows Python tests');
    return [python, args];
  }
  return [command, args];
}

export function spawn(command, args = [], options = {}) {
  const [program, actual] = adaptCommand(command, args, process.platform, options.env ?? process.env);
  const child = rawSpawn(program, actual, options);
  if (process.platform === 'win32') {
    const original = child.kill.bind(child);
    child.kill = (signal = 'SIGTERM') => {
      if (child.exitCode !== null || child.signalCode !== null) return false;
      if (!child.pid) return original(signal);
      const killed = spawnSync('taskkill', ['/PID', String(child.pid), '/T', '/F'], {stdio:'ignore', windowsHide:true});
      return killed.status === 0 || original(signal);
    };
  }
  return child;
}

export function execFileSync(command, args = [], options = {}) {
  const [program, actual] = adaptCommand(command, args, process.platform, options.env ?? process.env);
  return rawExecFileSync(program, actual, options);
}
