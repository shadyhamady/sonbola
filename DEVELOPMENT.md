# Developing Sonbola

Stack: Tauri v2 · React 19 + TypeScript · Mantine 9 · SQLite (rusqlite, bundled). Three Tauri apps share one
frontend and one Rust core:

- **desktop** (`apps/desktop`): the Windows management app; holds the only database and serves the devices on the LAN.
- **pos** (`apps/pos`): the Android POS tablet app; sells offline and syncs through `crates/client`.
- **manager** (`apps/manager`): the Android manager phone app.

## Develop

Prerequisites: Node 22, pnpm, Rust (stable), Xcode command-line tools on macOS. The Android apps also need JDK 17,
the Android SDK + NDK (`ANDROID_HOME`, `NDK_HOME`) and the Rust Android targets.

The repo has several Tauri apps; `pnpm desktop …`, `pnpm pos …` and `pnpm manager …` pick one (they set
`TAURI_APP_PATH`).

```sh
pnpm install
pnpm desktop dev      # Windows/macOS management app (also serves the devices on port 47123)
pnpm pos android dev  # POS tablet app on an emulator or USB device (pair manually with 10.0.2.2 on the emulator)
pnpm manager android dev  # manager phone app, same pairing
pnpm test             # frontend unit tests (vitest)
cargo test           # backend, sync and POS view tests (Cargo workspace at the repo root)
```

## Build

```sh
pnpm desktop build                       # macOS: target/release/bundle/{macos,dmg}
pnpm pos android build --apk             # POS APK; signed when apps/pos/gen/android/keystore.properties exists
pnpm manager android build --apk         # manager APK; same, under apps/manager/gen/android
```

Building the second Android app after the first can leave it without the generated `TauriActivity.kt` (the `tauri`
crate's build script output is cached per target, not per app). Give each app its own absolute `CARGO_TARGET_DIR`, or
run `cargo clean -p tauri --target aarch64-linux-android` before switching apps.

## Release

Pushing a `v*` tag runs `.github/workflows/release.yml`, which creates a draft GitHub release with the Windows
installers (online and offline WebView2) and the signed `Sonbola-POS_<version>.apk` and `Sonbola-Manager_<version>.apk`.
The three apps must carry the same version (`apps/*/tauri.conf.json`, plus the Cargo and `package.json` versions); the
workflow stops otherwise.

The APKs are signed with one release key whose secrets must exist in the repository (`ANDROID_KEYSTORE_BASE64`,
`ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`). Keep an offline backup of the key: without it, installed apps cannot
be updated in place. Local release builds sign when `apps/<app>/gen/android/keystore.properties` exists (git-ignored).

## Data

All data lives in one SQLite file, `sonbola.db`, in the app data directory
(Windows: `%APPDATA%\com.sonbola.app\`, macOS: `~/Library/Application Support/com.sonbola.app/`).
Schema migrations are in `crates/core/migrations/` and run on startup (`PRAGMA user_version`); released migrations
are never renumbered.

The management PIN and its recovery code are stored as salted hashes; the PIN is a screen lock, not encryption of the
database file.

## Devices and sync

- Plain HTTP on port 47123 with a per-device token (SHA-256 hashed on the PC); pairing by QR code or a one-time 6-digit
  code (10 minutes, 5 attempts). The PC advertises `_sonbola._tcp.local.` over mDNS.
- Devices queue operations in a local outbox (`crates/client`) and send them by uuid; the PC applies each once
  (`sync_ops`). Importing a backup or clearing demo data rotates `db_epoch`, which devices detect.
- The installer adds a Windows Firewall rule for the app on the local subnet (`apps/desktop/windows/hooks.nsh`); the
  uninstaller removes it.

## Layout

- `crates/core/` — schema, migrations, business rules (costing, production, purchases, shifts, reports…), the LAN
  protocol and sync; unit-tested, no Tauri dependency.
- `crates/client/` — device side: pairing, local cache, outbox, discovery, sync loop.
- `apps/desktop/` — the desktop app; `src/commands.rs` has one Tauri command per service function, `src/server.rs` the
  LAN API, `src/tray.rs` the tray icon and window lifecycle.
- `apps/pos/`, `apps/manager/` — the Android apps; `apps/pos/src/view.rs` replays queued operations over the last
  snapshot.
- `src/api/` — typed command wrappers and Arabic labels; `src/pages/` — desktop screens; `src/pos/`, `src/manager/`,
  `src/device/` — device screens.
- `src/lib/costing.ts` mirrors the Rust `unit_costs` formula for live previews; keep them in sync.
