# Worksy System Architecture & Design Specification

## Overview
Worksy is designed as a secure, real-time employee mobile attendance application. It enforces location integrity via GPS geofencing, device hardware verification, server-side timestamping, and mobile-native workflows.

## Mobile Application Stack
- **Framework**: React Native with Expo (SDK 52+)
- **Language**: TypeScript
- **Navigation**: React Navigation (Bottom Tabs + Native Stack)
- **Icons**: `@expo/vector-icons`
- **Location APIs**: `expo-location` (Foreground GPS, accuracy assessment, geofence radius calculation)
- **Target Platforms**: Android & iOS (via Expo Go & EAS Development Builds)

## Data Flow (Check-in Workflow)
1. Employee initiates Check-In from Mobile App.
2. App captures high-accuracy GPS coordinates (`latitude`, `longitude`, `accuracy`).
3. App calculates client-side geofence boundary distance against assigned site coordinates.
4. Payload (Coords, Device ID, Timestamp, optional Selfie base64) is posted to Backend.
5. Backend verifies geofence compliance server-side and issues immutable Attendance Record.
6. Mobile UI updates immediately to "On Duty" with real-time shift timer.
