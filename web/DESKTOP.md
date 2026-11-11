# Worksy self-contained Windows desktop app

The Windows installer includes the Electron desktop app, the compiled Worksy API, its production Node.js dependencies, and the Node.js runtime used to build it. A target PC does not need Node.js, npm, internet access, or a separately installed backend.

## Build the installer

From this directory, run:

```powershell
npm run desktop:build
```

The build runs both web and backend builds, stages production-only API dependencies and the Node.js runtime, then creates:

```text
release\Worksy-Setup.exe
```

The build machine needs access to the npm packages and Electron Builder downloads. The resulting installer can then be transferred and installed offline.

## First launch and sign-in

Worksy starts its local API in the background, waits for its health check, and then opens the sign-in page. The API binds to a dynamically selected loopback port, so it does not need a firewall rule and will not conflict with another service on port 5000. A new local database seeds the development account `admin` / `admin` and requires a password change after sign-in.

## Local data and upgrades

The database is stored at `%APPDATA%\Worksy\worksy.sqlite`. Before each backend start, Worksy copies an existing database into `%APPDATA%\Worksy\backups` and retains the 10 newest backups. TypeORM applies the existing SQL.js schema synchronization when the local API starts. Installing an update keeps this data; uninstalling Worksy does not remove it.

## Domain PC notes

The installer is per-user and unsigned. Windows or domain policy may show a warning or block installation; an organization-approved code-signing certificate or IT allow-list may be required. This test package starts with the existing development authentication behavior and should only be distributed to authorized testers.
