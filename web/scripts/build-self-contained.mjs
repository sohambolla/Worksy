import { spawnSync } from 'node:child_process';
import {
  copyFileSync,
  cpSync,
  existsSync,
  mkdirSync,
  renameSync,
  rmSync,
} from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const scriptDirectory = path.dirname(fileURLToPath(import.meta.url));
const webDirectory = path.resolve(scriptDirectory, '..');
const projectDirectory = path.resolve(webDirectory, '..');
const backendDirectory = path.join(projectDirectory, 'backend');
const stageDirectory = path.join(webDirectory, 'desktop-runtime');
const stagedBackendDirectory = path.join(stageDirectory, 'backend');

function run(command, args, cwd) {
  const result = spawnSync(command, args, {
    cwd,
    stdio: 'inherit',
    shell: process.platform === 'win32' && command.endsWith('.cmd'),
  });
  if (result.error) throw result.error;
  if (result.status !== 0) {
    throw new Error(`${path.basename(command)} failed with exit code ${result.status ?? 'unknown'}.`);
  }
}

function runNpm(args, cwd) {
  const npmCli = process.env.npm_execpath;
  if (npmCli) {
    run(process.execPath, [npmCli, ...args], cwd);
    return;
  }
  run(process.platform === 'win32' ? 'npm.cmd' : 'npm', args, cwd);
}

function removeBuildStage() {
  const resolvedStage = path.resolve(stageDirectory);
  const resolvedWeb = path.resolve(webDirectory);
  if (!resolvedStage.startsWith(`${resolvedWeb}${path.sep}`)) {
    throw new Error('Refusing to remove a staging path outside the web project.');
  }
  rmSync(resolvedStage, { recursive: true, force: true });
}

try {
  console.log('Building the Worksy web interface...');
  runNpm(['run', 'build'], webDirectory);

  console.log('Building the Worksy backend...');
  runNpm(['run', 'build'], backendDirectory);

  removeBuildStage();
  mkdirSync(stagedBackendDirectory, { recursive: true });
  cpSync(path.join(backendDirectory, 'dist'), path.join(stagedBackendDirectory, 'dist'), { recursive: true });
  copyFileSync(path.join(backendDirectory, 'package.json'), path.join(stagedBackendDirectory, 'package.json'));
  cpSync(path.join(backendDirectory, 'node_modules'), path.join(stagedBackendDirectory, 'node_modules'), { recursive: true });
  copyFileSync(process.execPath, path.join(stageDirectory, 'node.exe'));

  console.log('Pruning development-only packages from the installer stage...');
  runNpm([
    'prune',
    '--omit=dev',
    '--no-package-lock',
    '--offline',
    '--no-audit',
    '--no-fund',
    '--cache',
    path.join(stageDirectory, 'npm-cache'),
  ], stagedBackendDirectory);

  const stagedDependenciesDirectory = path.join(stageDirectory, 'backend-dependencies');
  renameSync(path.join(stagedBackendDirectory, 'node_modules'), stagedDependenciesDirectory);

  if (!existsSync(path.join(stageDirectory, 'node.exe'))
    || !existsSync(path.join(stagedBackendDirectory, 'dist', 'main.js'))
    || !existsSync(path.join(stagedDependenciesDirectory, 'sql.js'))
    || !existsSync(path.join(stagedDependenciesDirectory, 'typeorm'))) {
    throw new Error('The self-contained backend staging folder is incomplete.');
  }

  console.log('Packaging the offline Windows x64 installer...');
  const electronBuilderCli = path.join(webDirectory, 'node_modules', 'electron-builder', 'cli.js');
  run(process.execPath, [electronBuilderCli, '--win', 'nsis', '--x64'], webDirectory);
  console.log(`Installer created at ${path.join(webDirectory, 'release', 'Worksy-Setup.exe')}`);
} catch (error) {
  console.error(error instanceof Error ? error.message : String(error));
  process.exitCode = 1;
}
