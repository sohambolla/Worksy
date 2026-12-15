# Worksy — Modern Employee Attendance System

> **Legacy.** The Windows Electron desktop app and the React Native mobile app (`mobile/`) in this
> branch are retired as of December 2026. Worksy is now a native Linux app written in Rust, on the
> [`rust-rewrite`](https://github.com/sohambolla/Worksy/tree/rust-rewrite) branch
> (`worksy-rs/`; install and data migration: `worksy-rs/packaging/INSTALL.md`).
> The code here is kept for reference only.

A mobile-first employee attendance tracking system built with **React Native**, **Expo**, **TypeScript**, and **React Navigation**.

## Project Architecture

```
/Worksy
  ├── /mobile       # Primary Employee Mobile App (React Native + Expo)
  ├── /backend      # Node.js API Server & Location Verification Engine
  ├── /admin-web    # Web Admin Console (Management & Reports)
  ├── /shared       # Shared DTOs, Enums, and TypeScript Types
  └── /docs         # API Specs and System Architecture Documentation
```

## Quick Start (Mobile - Development Mode)

```bash
cd mobile
npm start
```

Scan the printed QR code using the **Expo Go** app on your physical Android or iOS device.

---

## Generating Standalone APK for Android Devices

To generate a downloadable `.apk` file that can be installed on any physical Android device:

### Option 1: Cloud Build with EAS (Recommended & Easiest)

1. Open terminal inside the `mobile/` directory.
2. Run the EAS APK build command:
   ```bash
   cd mobile
   npx eas-cli build -p android --profile preview
   ```
3. If prompted, log into your free Expo account (`npx eas-cli login`).
4. EAS Build will generate a standalone **`.apk` download link and QR code**.
5. Open the link on any Android device to download and install the APK!

---

### Option 2: Local Gradle Build (Requires local Android SDK & JDK)

1. Generate native Android folder:
   ```bash
   cd mobile
   npx expo prebuild
   ```
2. Build the release APK locally:
   ```bash
   cd android
   ./gradlew assembleRelease
   ```
3. The generated APK will be located at:
   `mobile/android/app/build/outputs/apk/release/app-release.apk`
