# سنبلة (Sonbola)

Bakery manager for Windows: inventory, recipes and product costing, purchases and supplier payables, production with
per-production baker pay, payroll, expenses, oven diesel log, manual daily sales, dashboard and cash-view P&L reports.
Sales and cash-drawer shifts happen on an Android POS tablet that syncs with the PC over the bakery Wi-Fi.
Arabic (RTL) UI.

Stack: Tauri v2 · React 19 + TypeScript · Mantine 9 · SQLite (rusqlite, bundled).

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
crate's build script output is cached per target, not per app); `cargo clean -p tauri --target aarch64-linux-android`
before switching apps fixes it.

Pushing a `v*` tag runs `.github/workflows/release.yml`, which creates a draft GitHub release with the Windows
installers (online and offline WebView2) and the signed `Sonbola-POS_<version>.apk` and `Sonbola-Manager_<version>.apk`.
The three apps must carry the same version (`apps/*/tauri.conf.json`); the workflow stops otherwise.

The APKs are signed with one release key whose secrets must exist in the repository (`ANDROID_KEYSTORE_BASE64`,
`ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`). Keep an offline backup of the key: without it, installed apps cannot
be updated in place. Local release builds sign when `apps/<app>/gen/android/keystore.properties` exists (git-ignored).

The APKs are installed by hand (allow installs from unknown sources). The Android apps draw with the system WebView;
on devices without Google Play, update "Android System WebView" by sideloading its APK if the layout looks broken.

## Data

All data lives in one SQLite file, `sonbola.db`, in the app data directory
(macOS: `~/Library/Application Support/com.sonbola.app/`). Back it up by copying the file while the app is closed.
Schema migrations are in `crates/core/migrations/` and run on startup (`PRAGMA user_version`).

## Layout

- `crates/core/` — schema, migrations and business rules (costing, production, purchases, shifts, reports…),
  unit-tested; no Tauri dependency.
- `apps/desktop/` — the Tauri desktop app; `src/commands.rs` has one Tauri command per service function.
- `apps/desktop/src/server.rs` — LAN API for the Android devices (port 47123); `tray.rs` — tray icon and window
  lifecycle; `windows/hooks.nsh` — installer hooks adding the Windows Firewall rule.
- `src/api/` — typed command wrappers and Arabic labels; `src/pages/` — screens.
- `src/lib/costing.ts` mirrors the Rust `unit_costs` formula for live previews; keep them in sync.

## First run, demo data and backups

- On first launch the app asks for the bakery name and currency. The **إضافة بيانات تجريبية** switch loads a week of
  purchases, production, shifts, sales, expenses and diesel logs so you can explore; **الإعدادات → مسح البيانات التجريبية**
  removes it (and anything added since) and keeps the name/currency.
- **الإعدادات → النسخ الاحتياطي**: *تصدير* writes all data to one `.sonbola` file (a SQLite snapshot); *استيراد*
  replaces the current data with a chosen file (also offered on the first-run screen). Before every import the current data is
  saved to `backups/before-import-<time>.sonbola` in the app data folder.

## Devices and the tray

- **الإعدادات → الأجهزة → ربط جهاز** shows a QR code and a one-time 6-digit code (valid 10 minutes) for the POS
  tablet or the manager phone; the same card lists devices with their last sync and revokes them.
- Closing the window keeps Sonbola running in the tray, so devices keep syncing; quit from the tray icon. Installed
  builds start with Windows by default (hidden in the tray); **الإعدادات → التشغيل** turns that off.
- The installer adds a Windows Firewall rule allowing the app on the local subnet; the uninstaller removes it.

## Management PIN, product units and production entry

- **الإعدادات → رمز دخول الإدارة** locks the app with a 4–8 digit PIN, asked at start and whenever the window is opened
  from the tray; the manager phone app uses the same PIN. Activating it shows a one-time **recovery code**; since the app
  is offline, that code is the only way to reset a forgotten PIN («نسيت الرمز؟» on the PIN prompt), and each reset issues
  a new code. The PIN and code are stored as salted hashes; this is a screen lock, not encryption of the database file.
  Clearing demo data keeps the PIN.
- **Product units**: each product has a unit of measure (حبة, كغ, غ, لتر, مل, عبوة, صينية), chosen in the product form.
  The recipe yield, price, cost, stock, low-stock level, production, POS quantity, adjustments and reports are all in that
  unit. Count units (حبة, عبوة, صينية) take whole numbers; weight and volume units take up to 3 decimals (e.g. 0.75 كغ at
  the POS tablet). The unit is locked once the product has a production, sale or stock adjustment.
- **الإنتاج** can be entered in the product's unit, in batches, or as kg of dough. Dough weight is converted to the
  product's unit through the recipe (full dough weight, or the weight of one chosen ingredient such as flour); the history
  shows both.
