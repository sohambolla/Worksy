const { app, BrowserWindow, dialog } = require('electron');
const { randomBytes } = require('node:crypto');
const { spawn } = require('node:child_process');
const http = require('node:http');
const { createServer } = require('node:net');
const fs = require('node:fs');
const path = require('node:path');
const { pathToFileURL } = require('node:url');

const isDevelopment = !app.isPackaged || process.argv.includes('--dev');
let devServerProcess;
let backendProcess;
let backendLogStream;
let backendLogPath;
let startupLogPath;
let backendBaseUrl;
let backendReady = false;
let appQuitting = false;
let backendCrashDialogOpen = false;
let mainWindow;

const delay = (milliseconds) => new Promise((resolve) => setTimeout(resolve, milliseconds));
const BACKEND_STARTUP_TIMEOUT_MS = 90_000;
const BACKEND_HEALTH_POLL_MS = 500;
const ANSI_ESCAPE_PATTERN = /\x1B(?:[@-Z\\-_]|\[[0-?]*[ -/]*[@-~])/g;

function writeStartupLog(message) {
  if (!startupLogPath) return;
  try {
    fs.appendFileSync(startupLogPath, `[${new Date().toISOString()}] ${message}\n`);
  } catch {
    // Startup diagnostics must not prevent the desktop app from opening.
  }
}

if (app.isPackaged) {
  app.setName('Worksy');
  const userDataPath = process.env.WORKSY_USER_DATA_DIR
    || path.join(app.getPath('appData'), 'Worksy');
  fs.mkdirSync(userDataPath, { recursive: true });
  startupLogPath = path.join(userDataPath, 'logs', 'startup.log');
  fs.mkdirSync(path.dirname(startupLogPath), { recursive: true });
  fs.writeFileSync(startupLogPath, `[${new Date().toISOString()}] Launching packaged Worksy.\n`);
  app.setPath('userData', userDataPath);
  writeStartupLog(`Packaged runtime; user data: ${userDataPath}`);
}

async function waitForDevServer(url) {
  for (let attempt = 0; attempt < 60; attempt += 1) {
    try {
      const response = await fetch(url);
      if (response.ok) return;
    } catch {
      // Vite is still starting.
    }
    await delay(500);
  }
  throw new Error('The Worksy web server did not start on port 3000.');
}

async function findAvailablePort() {
  const server = createServer();
  await new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(0, '127.0.0.1', resolve);
  });
  const { port } = server.address();
  await new Promise((resolve, reject) => server.close((error) => error ? reject(error) : resolve()));
  return port;
}

function rotateDatabaseBackups(databasePath) {
  if (!fs.existsSync(databasePath) || fs.statSync(databasePath).size === 0) return;

  const backupDirectory = path.join(path.dirname(databasePath), 'backups');
  fs.mkdirSync(backupDirectory, { recursive: true });
  const timestamp = new Date().toISOString().replace(/[:.]/g, '-');
  const backupPath = path.join(backupDirectory, `worksy-${timestamp}.sqlite`);
  fs.copyFileSync(databasePath, backupPath);

  const backups = fs.readdirSync(backupDirectory)
    .filter((name) => /^worksy-.*\.sqlite$/.test(name))
    .sort()
    .reverse();
  for (const oldBackup of backups.slice(10)) {
    fs.rmSync(path.join(backupDirectory, oldBackup), { force: true });
  }
}

function getBackendLogTail() {
  try {
    return fs.readFileSync(backendLogPath, 'utf8')
      .replace(ANSI_ESCAPE_PATTERN, '')
      .replace(/\r/g, '')
      .slice(-4000)
      .trim();
  } catch {
    return '';
  }
}

function checkBackendHealth(healthUrl) {
  return new Promise((resolve) => {
    const request = http.get(healthUrl, { timeout: 2000 }, (response) => {
      let body = '';
      response.setEncoding('utf8');
      response.on('data', (chunk) => { body += chunk; });
      response.on('end', () => {
        try {
          resolve(response.statusCode === 200 && JSON.parse(body).status === 'ok');
        } catch {
          resolve(false);
        }
      });
    });

    request.on('timeout', () => request.destroy());
    request.on('error', () => resolve(false));
  });
}

async function waitForBackend(child, healthUrl) {
  const deadline = Date.now() + BACKEND_STARTUP_TIMEOUT_MS;
  while (Date.now() < deadline) {
    if (child.spawnError) throw child.spawnError;
    if (child.exitCode !== null) {
      throw new Error(`The bundled Worksy backend exited with code ${child.exitCode}.`);
    }
    if (await checkBackendHealth(healthUrl)) return;
    await delay(BACKEND_HEALTH_POLL_MS);
  }
  throw new Error(`The bundled Worksy backend did not become healthy within ${BACKEND_STARTUP_TIMEOUT_MS / 1000} seconds.`);
}

function showBackendCrash(code, signal) {
  if (appQuitting || backendCrashDialogOpen) return;
  backendCrashDialogOpen = true;
  const options = {
    type: 'error',
    title: 'Worksy service stopped',
    message: 'Worksy’s local service stopped unexpectedly.',
    detail: `Exit code: ${code ?? 'unknown'}${signal ? ` (${signal})` : ''}\n\nA diagnostic log is available at:\n${backendLogPath}`,
    buttons: ['Restart Worksy', 'Close Worksy'],
    defaultId: 0,
    cancelId: 1,
  };
  const prompt = mainWindow && !mainWindow.isDestroyed()
    ? dialog.showMessageBox(mainWindow, options)
    : dialog.showMessageBox(options);

  prompt.then(({ response }) => {
    if (response === 0) app.relaunch();
    app.quit();
  });
}

async function startBundledBackend() {
  const resourcesPath = process.resourcesPath;
  const nodePath = path.join(resourcesPath, 'node', 'node.exe');
  const backendDirectory = path.join(resourcesPath, 'backend');
  const backendEntry = path.join(backendDirectory, 'dist', 'main.js');
  if (!fs.existsSync(nodePath)) throw new Error('The bundled Node.js runtime is missing. Reinstall Worksy.');
  if (!fs.existsSync(backendEntry)) throw new Error('The bundled Worksy backend is missing. Reinstall Worksy.');

  const userDataPath = app.getPath('userData');
  fs.mkdirSync(userDataPath, { recursive: true });
  const databasePath = path.join(userDataPath, 'worksy.sqlite');
  rotateDatabaseBackups(databasePath);

  const port = await findAvailablePort();
  backendBaseUrl = `http://127.0.0.1:${port}`;
  const logsDirectory = path.join(userDataPath, 'logs');
  fs.mkdirSync(logsDirectory, { recursive: true });
  backendLogPath = path.join(logsDirectory, 'backend.log');
  backendLogStream = fs.createWriteStream(backendLogPath, { flags: 'a' });

  backendProcess = spawn(nodePath, [backendEntry], {
    cwd: backendDirectory,
    windowsHide: true,
    stdio: ['ignore', 'pipe', 'pipe', 'ipc'],
    env: {
      ...process.env,
      NODE_ENV: 'development',
      PORT: String(port),
      DB_TYPE: 'sqljs',
      DB_PATH: databasePath,
      JWT_SECRET: randomBytes(32).toString('hex'),
      INITIAL_ADMIN_PASSWORD: 'admin',
      NODE_PATH: path.join(resourcesPath, 'backend-dependencies'),
      WORKSY_DESKTOP: 'true',
    },
  });
  writeStartupLog(`Starting bundled backend on ${backendBaseUrl}.`);
  backendProcess.stdout.pipe(backendLogStream);
  backendProcess.stderr.pipe(backendLogStream);
  backendProcess.on('error', (error) => { backendProcess.spawnError = error; });
  backendProcess.on('exit', (code, signal) => {
    const wasReady = backendReady;
    backendReady = false;
    backendLogStream?.end();
    if (wasReady) showBackendCrash(code, signal);
  });

  try {
    await waitForBackend(backendProcess, `${backendBaseUrl}/api/health`);
  } catch (error) {
    const logTail = getBackendLogTail();
    const detail = error instanceof Error ? error.message : String(error);
    throw new Error(`${detail}${logTail ? `\n\nBackend log:\n${logTail}` : ''}`);
  }

  backendReady = true;
  writeStartupLog(`Bundled backend healthy at ${backendBaseUrl}`);
  return backendBaseUrl;
}

function createWindow(apiBaseUrl) {
  mainWindow = new BrowserWindow({
    width: 1480,
    height: 960,
    minWidth: 1024,
    minHeight: 700,
    autoHideMenuBar: true,
    backgroundColor: '#0a0e17',
    show: false,
    webPreferences: {
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
    },
  });

  mainWindow.once('ready-to-show', () => mainWindow.show());
  mainWindow.on('closed', () => { mainWindow = undefined; });

  if (isDevelopment) return mainWindow.loadURL('http://127.0.0.1:3000');

  const indexPath = path.join(app.getAppPath(), 'dist', 'index.html');
  return mainWindow.loadFile(indexPath, { query: { apiBase: apiBaseUrl } });
}

const gotSingleInstanceLock = app.requestSingleInstanceLock();
writeStartupLog(`Single-instance lock acquired: ${gotSingleInstanceLock}`);
if (!gotSingleInstanceLock) {
  app.quit();
} else {
  app.on('second-instance', () => {
    if (mainWindow) {
      if (mainWindow.isMinimized()) mainWindow.restore();
      mainWindow.focus();
    }
  });

  app.whenReady().then(async () => {
    writeStartupLog('Electron app is ready.');
    if (isDevelopment) {
      const appPath = app.getAppPath();
      const vitePath = path.join(appPath, 'node_modules', 'vite', 'bin', 'vite.js');
      const nodePath = process.env.npm_node_execpath || (process.platform === 'win32' ? 'node.exe' : 'node');
      devServerProcess = spawn(nodePath, [vitePath, '--host', '127.0.0.1', '--port', '3000', '--strictPort'], {
        cwd: appPath,
        stdio: 'inherit',
        windowsHide: true,
      });
      await waitForDevServer('http://127.0.0.1:3000');
      await createWindow();
    } else {
      const apiBaseUrl = await startBundledBackend();
      await createWindow(apiBaseUrl);
      writeStartupLog('Desktop window loaded.');
    }

    app.on('activate', () => {
      if (BrowserWindow.getAllWindows().length === 0) createWindow(backendBaseUrl);
    });
  }).catch((error) => {
    writeStartupLog(`Startup failed: ${error?.stack || error}`);
    dialog.showErrorBox('Worksy could not start', error.message || String(error));
    app.quit();
  });
}

app.on('before-quit', (event) => {
  if (devServerProcess && !devServerProcess.killed) devServerProcess.kill();
  if (appQuitting) return;

  if (backendProcess && backendProcess.exitCode === null) {
    event.preventDefault();
    appQuitting = true;
    const child = backendProcess;
    let finished = false;
    const finishQuit = () => {
      if (finished) return;
      finished = true;
      app.quit();
    };
    const timeout = setTimeout(() => {
      if (child.exitCode === null) child.kill();
      finishQuit();
    }, 8000);
    timeout.unref();
    child.once('exit', () => {
      clearTimeout(timeout);
      finishQuit();
    });
    if (child.connected) child.send('WORKSY_DESKTOP_SHUTDOWN');
    else child.kill();
    return;
  }

  appQuitting = true;
});

app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') app.quit();
});
