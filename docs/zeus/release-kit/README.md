<div align="center">

# Zeus Browser

**A fast, quiet, Rust-powered desktop browser for Windows with built-in ad blocking and an editorial glass UI.**

[日本語 README はこちら (Japanese)](./README.ja.md) · [Download Latest (Windows x64)](https://github.com/Soph1yzzz/Zeus/releases/latest) · [Report an Issue](https://github.com/Soph1yzzz/Zeus/issues)

</div>

---

<!--
  Replace the placeholder below with your real 1920x1080 screenshot once captured:
  ![Zeus Browser Screenshot](./assets/zeus-hero.png)
-->

## Overview

**Zeus** is a Windows desktop browser built on a **Rust + Tauri v2 + WebView2 (Chromium Evergreen)** architecture, forked from [Zephium](https://github.com/zephium-browser/Zephium) and engineered with a custom native chrome, a built-in content blocker, and low-overhead web performance optimizations.

- **Native Rust Core**: Tab lifecycle, profile isolation, navigation authority, and content blocking run in Rust rather than Electron/Node.
- **Built-in Ad & Tracker Blocking**: Native filter lists plus site-specific adapters for major video and streaming platforms (YouTube, Twitch, ABEMA, TVer, Prime Video, Spotify), with instant per-site pause.
- **Editorial Oil & Quiet Glass UI**: A permanently visible, compact 76px top bar (tabs + omnibox + navigation) with Light (*Dawn Parchment*) and Dark (*Storm Slate*) themes, anchored Chrome-style omnibox predictions, and smooth fullscreen transitions.
- **Performance Focused**: Background YouTube in-tab prewarming, non-destructive long-conversation rendering optimization for ChatGPT Web, and idle-suspended helper surfaces.
- **Built-in Auto-Updater**: Signed in-app updates delivered via GitHub Releases (`latest.json` + minisign verification) with a one-click top-bar restart button.

---

## Installation (Windows 10 / 11 x64)

### 1. Download & Run the Installer
1. Open the [**Releases**](https://github.com/Soph1yzzz/Zeus/releases/latest) page.
2. Download **`Zeus_1.0.0_x64-setup.exe`** (per-user NSIS installer — no administrator privileges required).
3. Double-click the `.exe` to install. Zeus will appear in your Start menu and Installed Apps list, and can be uninstalled cleanly like any standard Windows application.

> **Prerequisite**: Microsoft Edge WebView2 Runtime (Evergreen), which is pre-installed on Windows 11 and most Windows 10 systems.

### 2. About the Windows SmartScreen Prompt
Because Zeus v1.0 is an independent developer release without a paid commercial Authenticode certificate, Windows Defender SmartScreen will display *"Windows protected your PC"* on first run:

1. Click **More info** (`詳細情報`).
2. Click **Run anyway** (`実行`).

### 3. Verify Installer Integrity (SHA-256)
Every release publishes the installer's SHA-256 checksum in the release notes. You can verify your download in PowerShell:

```powershell
Get-FileHash -Path "$env:USERPROFILE\Downloads\Zeus_1.0.0_x64-setup.exe" -Algorithm SHA256
```

---

## Architecture

```text
┌───────────────────────────────────────────────────────────┐
│  Zeus Native Chrome (Svelte 5 / TypeScript / Quiet Glass) │
│  - Top-only 76px tabs + anchored omnibox + update button  │
└───────────────────────────┬───────────────────────────────┘
                            │ Typed Tauri v2 IPC (Specta)
┌───────────────────────────▼───────────────────────────────┐
│  Rust Core (zephium-core / zephium-app / zephium-engine)  │
│  - Authoritative tab & profile state                      │
│  - Native blocker & site adapters (YouTube/Twitch/ABEMA…) │
│  - Signed updater (minisign) & per-user NSIS packaging    │
└───────────────────────────┬───────────────────────────────┘
                            │ Native Win32 / COM
┌───────────────────────────▼───────────────────────────────┐
│  Microsoft Edge WebView2 (Evergreen Chromium / Blink / V8)│
│  - Isolated per-profile browsing & DRM/A-V playback       │
└───────────────────────────────────────────────────────────┘
```

### Tech Stack
- **Core / Host**: Rust, Tauri v2, Win32 / COM (`windows-rs`, `webview2-com`)
- **UI**: Svelte 5 (Runes), TypeScript, Tailwind CSS, Lucide icons
- **Engine**: Microsoft Edge WebView2 (Evergreen Chromium)
- **Packaging & Updates**: NSIS (`currentUser`), `tauri-plugin-updater` (`minisign` signatures)

---

## Known Limitations (v1.0)
- **Windows x64 only** at this stage (macOS support is not part of the v1.0 distribution).
- **Google / YouTube WebView2 OAuth**: Some Google sign-in flows inside embedded WebView2 runtimes are restricted by Google's OAuth policy; Zeus does not spoof user-agents or bypass security boundaries.
- **Distribution-only Repository**: This repository hosts official releases, documentation, and issue tracking for Zeus.

---

## Feedback & Bug Reports

Found a bug or site compatibility issue? Please open an issue in [**Issues**](https://github.com/Soph1yzzz/Zeus/issues) with:
- Zeus version (visible in **Settings → About**)
- Windows version
- Target URL & reproduction steps

---

## Credits & License
- Author / Publisher: **Soph1yzzz**
- Built upon the open-source foundation of [Zephium](https://github.com/zephium-browser/Zephium). Third-party licenses and filter list notices are bundled with every installation.
