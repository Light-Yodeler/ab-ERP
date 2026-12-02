# Stage 2: invoice-android (Tauri v2 Rust Android App) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the standalone mobile-first Tauri v2 Android `.apk` (`Anda Invoice`, `com.andabungalows.invoice`) sharing `invoice-core` for bit-identical A4 SVG/PDF rendering, synced with `invoice-cloud` Cloudflare D1, with 1-tap Android Share Sheet (WhatsApp) and Downloads PDF export.

**Architecture:** `invoice-android/` is a dedicated Tauri v2 mobile project consuming `invoice-core` (`InvoiceCloudClient` + SVG/PDF renderer + bundled fonts/logo) without any desktop-only crates (`rusqlite`, `rfd`, `calamine`, `umya-spreadsheet`). The zero-bundler frontend (`HTML5`/`CSS`/`vanilla JS`) delivers a 5-tab mobile UI with local `invoice-core` SVG preview and `localStorage` draft auto-save, while a minimal Kotlin Android plugin (`SharePdfPlugin.kt`) handles `FileProvider` `ACTION_SEND` sharing and `MediaStore.Downloads` Scoped Storage saving.

**Tech Stack:** Rust (edition 2021), Tauri v2 (`tauri-cli` 2.12.4), `invoice-core` (`svg2pdf`, `resvg`, `reqwest` + `rustls-tls`), Kotlin (Android SDK 34/36, NDK `28.2.13676358`, Android Studio JBR), HTML5/CSS/vanilla JS.

**Spec:** [2026-12-02-invoice-cloud-android-design.md](file:///Volumes/SSD%20120GB/Project/anda-erp/docs/superpowers/specs/2026-12-02-invoice-cloud-android-design.md)

---

## Global Constraints

- Product name `Anda Invoice`, package/application identifier `com.andabungalows.invoice`, target Android `aarch64` `.apk`.
- Verified Mac toolchain environment: `ANDROID_HOME="$HOME/Library/Android/sdk"`, `NDK_HOME="$HOME/Library/Android/sdk/ndk/28.2.13676358"`, `JAVA_HOME="/Applications/Android Studio.app/Contents/jbr/Contents/Home"` (check Gradle compatibility during Task 5; only select/install JDK 17/21 if Gradle rejects Android Studio's JBR).
- Zero `openssl-sys` or `native-tls` (`invoice-core` uses `rustls-tls`), and zero desktop-only crates (`rusqlite`, `rfd`, `calamine`, `umya-spreadsheet`, `rayon`) in `invoice-android/src-tauri/Cargo.toml`.
- Local asset pre-validation before cloud upload: PNG (`89 50 4E 47 0D 0A 1A 0A`) or JPEG (`FF D8 FF`) magic bytes and decoded binary size `<= 512_000` bytes (`500 KB`).
- Configurable Cloudflare Worker URL (`https://...workers.dev` or localhost for local tests) stored in `cloud_config.json` inside `app_config_dir`; session token persists across app restarts and clears automatically on `401` or logout.
- Strict offline refusal: when the cloud server is unreachable or returns a transport error, surface the Indonesian error message and never store invoices locally silently (preventing duplicate sequence numbers).
- Mobile UI ergonomics: touch targets `>= 44x44 px`, `env(safe-area-inset-top)` / `env(safe-area-inset-bottom)` padding, zero horizontal overflow at `360px` viewport width, WCAG AA contrast, antislop hygiene.

## Review Focus

1. **Immediate `401` session cleanup:** A revoked/expired Bearer token on app restart (`restore_session`) or any authenticated API call clears the persisted token in `cloud_config.json` and returns a clean `401`/session-expired response so the UI routes to Login -> pinned in Task 1 & Task 2 (`state.rs`, `commands_tests.rs`).
2. **Pre-upload asset validation:** Uploading an oversized (`> 512_000` bytes) or non-PNG/JPEG file from Android Settings fails locally with a clear Indonesian message before hitting the Worker -> pinned in Task 2 (`commands_tests.rs`).
3. **Default logo fallback in Android SVG/PDF:** When D1 returns `logo_data_uri: ""` (no custom logo uploaded yet), `InvoiceRenderData` uses `invoice_core::renderer::default_logo_data_uri()` so Android A4 SVG and PDF outputs always include the default Anda logo -> pinned in Task 1 & Task 2.
4. **PDF filename sanitization:** Slashes and path-traversal characters in `invoice_no` (`INV/ABR-RM/XII/2026/001`) and `bill_to` (`PT / Bali .. Tour`) are sanitized in `build_pdf_filename` before writing to cache/`FileProvider`/`MediaStore` -> pinned in Task 1 (`pdf_bridge.rs`).
5. **Android `.apk` packaging & native plugin wiring:** Release `aarch64` `.apk` builds cleanly against `invoice-core` and packages `AndroidManifest.xml`, `res/xml/file_paths.xml`, `SharePdfPlugin`, and `lib/arm64-v8a/lib*.so` -> pinned in Task 5.

---

## File Structure Map

| Path | Role |
|---|---|
| `invoice-core/src/cloud_client.rs` | Add `last_http_status() -> Option<u16>` (`Arc<AtomicU16>`) so callers detect HTTP `401` reliably |
| `invoice-android/package.json` | `@tauri-apps/cli` script wrapper (`dev`, `android:dev`, `android:build`) |
| `invoice-android/src-tauri/Cargo.toml` | Mobile Tauri v2 crate depending on `invoice-core` (`tauri` v2, `serde`, `serde_json`, `base64`, `chrono`) |
| `invoice-android/src-tauri/build.rs` | `tauri_build::build()` |
| `invoice-android/src-tauri/tauri.conf.json` | `Anda Invoice`, `com.andabungalows.invoice`, `frontendDist: "../src"`, CSP, icons |
| `invoice-android/src-tauri/capabilities/default.json` | Tauri v2 core capabilities + `share-pdf:default` permission |
| `invoice-android/src-tauri/icons/*` | Copied from `src-tauri/icons/` (including `android/` mipmap icons) |
| `invoice-android/src-tauri/src/state.rs` | `PersistedCloudConfig` (`server_url`, `token`), `AndroidAppState` (thread-safe `cloud_config.json`, `InvoiceCloudClient`, cached `CloudSettingsResponse`) |
| `invoice-android/src-tauri/src/pdf_bridge.rs` | `build_pdf_filename`, `validate_image_upload` (`<= 512_000` B + PNG/JPEG magic bytes), local SVG/PDF rendering via `invoice-core`, host fallback + Android `PluginHandle` bridge (`sharePdf`, `savePdfToDownloads`) |
| `invoice-android/src-tauri/src/commands.rs` | Thin Tauri IPC commands for config, auth, users, invoices, holds, catalog, banks, settings, assets, SVG preview, `save_invoice_pdf`, and `share_invoice_pdf` |
| `invoice-android/src-tauri/src/lib.rs` | `#[cfg_attr(mobile, tauri::mobile_entry_point)] run()` registering `AndroidAppState`, Android `share-pdf` plugin, and all IPC commands |
| `invoice-android/src-tauri/src/main.rs` | Desktop/host runner calling `anda_invoice_lib::run()` |
| `invoice-android/src-tauri/tests/commands_tests.rs` | Mock `TcpListener` integration tests verifying auth restore, `401` token clear, asset rejection, SVG/PDF generation with default logo, and all cloud endpoints |
| `invoice-android/src/index.html` | Mobile-first UI (Login + Server URL modal + 5 bottom tabs + full-screen SVG/PDF sheet) |
| `invoice-android/src/style.css` | Mobile responsive CSS (`>= 44px` tap targets, safe-area insets, light/dark parity, zero horizontal overflow) |
| `invoice-android/src/app.js` | Mobile frontend controller, `localStorage` draft auto-save, live preview, catalog/bank pickers, WhatsApp share action |
| `invoice-android/src-tauri/gen/android/...` | Generated via `tauri android init`; adds `SharePdfPlugin.kt`, `file_paths.xml`, `FileProvider` manifest entry, and plugin registration in `MainActivity.kt` |
| `invoice-android/README.md` | Android build, `.apk` sideloading, and troubleshooting guide |

---

### Task 1: Scaffold `invoice-android/` Crate, `state.rs`, `pdf_bridge.rs`, and `last_http_status`

**Files:**
- Modify: `invoice-core/src/cloud_client.rs` (add `last_status: Arc<AtomicU16>` & `pub fn last_http_status(&self) -> Option<u16>`)
- Create: `invoice-android/.gitignore`
- Create: `invoice-android/package.json`
- Create: `invoice-android/src-tauri/Cargo.toml`
- Create: `invoice-android/src-tauri/build.rs`
- Create: `invoice-android/src-tauri/tauri.conf.json`
- Create: `invoice-android/src-tauri/capabilities/default.json`
- Create: `invoice-android/src-tauri/icons/*` (copied from `src-tauri/icons/`)
- Create: `invoice-android/src-tauri/src/{lib,main,state,pdf_bridge}.rs`
- Create: `invoice-android/src/index.html` (minimal placeholder for `tauri_build`)

**Interfaces:**
- Consumes: `invoice_core::{models, calculator, renderer, cloud_client::InvoiceCloudClient}`.
- Produces:
  - `invoice_core::cloud_client::InvoiceCloudClient::last_http_status(&self) -> Option<u16>`
  - `state.rs`: `PersistedCloudConfig { pub server_url: String, pub token: Option<String> }`, `AndroidAppState::new(config_dir: PathBuf, cache_dir: PathBuf) -> Result<Self, String>`, `AndroidAppState::client(&self) -> Result<InvoiceCloudClient, String>`, `AndroidAppState::save_server_url(&self, url: &str) -> Result<String, String>`, `AndroidAppState::save_session_token(&self, token: Option<String>) -> Result<(), String>`, `AndroidAppState::clear_session_if_unauthorized(&self, client: &InvoiceCloudClient)`
  - `pdf_bridge.rs`: `build_pdf_filename(invoice_no: &str, bill_to: &str) -> String`, `validate_image_upload(data_base64: &str) -> Result<(&'static str, String), String>`, `build_render_data(input: &InvoicePreviewInput, settings: &CloudSettingsResponse) -> InvoiceRenderData`, `render_pdf_to_temp_file(cache_dir: &Path, input: &InvoicePreviewInput, settings: &CloudSettingsResponse) -> Result<(PathBuf, String), String>`

- [ ] **Step 1: Add `last_http_status(&self) -> Option<u16>` to `InvoiceCloudClient` in `invoice-core/src/cloud_client.rs`**

Track `last_status: Arc<AtomicU16>` inside `execute()` (reset to `0` before sending; store `status.as_u16()` on HTTP response) and assert `Some(409)` in `invoice-core/tests/cloud_client_tests.rs`.

- [ ] **Step 2: Scaffold `invoice-android/` configs, icons, and minimal `src/index.html`**

Create `invoice-android/.gitignore` (`node_modules/`, `src-tauri/target/`, `src-tauri/gen/android/app/build/`, `src-tauri/gen/android/.gradle/`), `invoice-android/package.json`, `invoice-android/src-tauri/Cargo.toml` (crate name `anda_invoice_lib`, `crate-type = ["staticlib", "cdylib", "rlib"]`, NO desktop-only crates), `build.rs`, `tauri.conf.json` (`Anda Invoice`, `com.andabungalows.invoice`, `withGlobalTauri: true`), `capabilities/default.json`, and copy `src-tauri/icons/` into `invoice-android/src-tauri/icons/`.

- [ ] **Step 3: Write failing unit tests inside `invoice-android/src-tauri/src/state.rs` & `pdf_bridge.rs`**

Test:
1. `PersistedCloudConfig` round-trip save/load in `tempdir`, clearing persisted token when `clear_session_if_unauthorized` sees `401`.
2. `build_pdf_filename("INV/ABR-RM/XII/2026/001", "../PT Bali / Tour")` strips slashes/traversal and returns `"Invoice_INV_ABR-RM_XII_2026_001_PT_Bali_Tour.pdf"`.
3. `validate_image_upload` rejects `> 512_000` bytes and non-PNG/JPEG headers, and detects valid PNG & JPEG MIME types.
4. `build_render_data` falls back to `default_logo_data_uri()` when `CloudSettingsResponse.logo_data_uri` is empty, and `render_pdf_to_temp_file` writes a valid `%PDF-` file.

- [ ] **Step 4: Run test to verify it fails**

Run: `cargo test --manifest-path invoice-android/src-tauri/Cargo.toml`
Expected: FAIL because `state.rs` / `pdf_bridge.rs` / `lib.rs` do not exist yet.

- [ ] **Step 5: Implement `state.rs`, `pdf_bridge.rs`, minimal `lib.rs`, and `main.rs`**

Implement clean config persistence, `Arc<AtomicU16>`-aware `401` token cleanup, `#[cfg(target_os = "android")]` stubbed/ready `SharePdfPlugin` handle integration (implemented in Task 4), and host `#[cfg(not(target_os = "android"))]` file save fallback for desktop `cargo test`.

- [ ] **Step 6: Run tests to verify pass**

Run: `cargo test --manifest-path invoice-core/Cargo.toml && cargo test --manifest-path invoice-android/src-tauri/Cargo.toml`
Expected: PASS (`0` failures across both crates, zero OpenSSL in `invoice-android/src-tauri/Cargo.lock`).

- [ ] **Step 7: Commit**

```bash
git add invoice-core/ invoice-android/
git commit -m "feat(invoice-android): scaffold Tauri v2 crate, config state, and PDF bridge"
```

---

### Task 2: Implement `commands.rs`, `lib.rs` IPC Handlers & Cloud Integration Tests

**Files:**
- Create: `invoice-android/src-tauri/src/commands.rs`
- Modify: `invoice-android/src-tauri/src/lib.rs`
- Create: `invoice-android/src-tauri/tests/commands_tests.rs`

**Interfaces:**
- Consumes: `state.rs` and `pdf_bridge.rs` from Task 1; `invoice_core` models & `InvoiceCloudClient`.
- Produces Tauri commands registered in `lib.rs`:
  - Config & Auth: `get_cloud_config`, `set_cloud_server_url`, `test_cloud_connection`, `restore_cloud_session`, `cloud_login`, `cloud_logout`, `cloud_change_pin`, `cloud_list_users`, `cloud_create_user`, `cloud_delete_user`
  - Invoices: `get_invoices`, `get_invoice_detail`, `get_invoice_years`, `get_next_invoice_no`, `create_invoice`, `update_invoice`, `set_invoice_status`, `delete_invoice`
  - Holds/Catalog/Banks: `get_invoice_holds`, `save_invoice_hold`, `delete_invoice_hold`, `get_invoice_catalog_items`, `save_invoice_catalog_item`, `delete_invoice_catalog_item`, `get_invoice_bank_accounts`, `save_invoice_bank_account`, `delete_invoice_bank_account`
  - Settings & Assets: `get_invoice_settings`, `update_invoice_settings`, `upload_invoice_asset`, `clear_invoice_asset`
  - Local SVG/PDF & Android Share: `preview_invoice_svg`, `save_invoice_pdf`, `share_invoice_pdf`

- [ ] **Step 1: Write failing integration test `invoice-android/src-tauri/tests/commands_tests.rs`**

Using a mock `TcpListener` HTTP server + `AndroidAppState` in `tempdir`:
1. `restore_cloud_session` with a persisted token clears `cloud_config.json` token when the server returns `401`.
2. `cloud_login` persists the token, `get_invoice_settings` caches `CloudSettingsResponse`, and `preview_invoice_svg` renders an A4 SVG containing the default embedded logo even when cloud `logo_data_uri` is `""`.
3. `upload_invoice_asset` rejects `> 512_000` bytes or plain text claiming PNG locally without hitting the mock server (`0` HTTP requests sent).
4. `create_invoice` forwards payloads to `POST /api/invoices`, returns `InvoiceRow`, and surfaces unreachable-server errors cleanly without creating any local files.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --manifest-path invoice-android/src-tauri/Cargo.toml --test commands_tests`
Expected: FAIL because `commands.rs` does not exist yet.

- [ ] **Step 3: Implement `commands.rs` and wire all commands in `lib.rs`**

Extract pure inner helper functions (accepting `&AndroidAppState`) so both `#[tauri::command]` wrappers and `commands_tests.rs` share the exact same tested code path. Cache `CloudSettingsResponse` in `AndroidAppState` after `get_invoice_settings` / `update_invoice_settings` / `upload_invoice_asset` / `clear_invoice_asset` so `preview_invoice_svg`, `save_invoice_pdf`, and `share_invoice_pdf` render with current business profile & assets. Automatically call `clear_session_if_unauthorized` whenever any cloud command fails with `401`.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test --manifest-path invoice-android/src-tauri/Cargo.toml`
Expected: PASS (all unit tests + `commands_tests` green).

- [ ] **Step 5: Commit**

```bash
git add invoice-android/src-tauri/
git commit -m "feat(invoice-android): implement Tauri cloud/PDF commands and integration tests"
```

---

### Task 3: Build Mobile-First 5-Tab Frontend (`invoice-android/src/`)

**Files:**
- Modify: `invoice-android/src/index.html`
- Create: `invoice-android/src/style.css`
- Create: `invoice-android/src/app.js`

**Interfaces:**
- Consumes: All Tauri IPC commands from Task 2 via `window.__TAURI__.core.invoke`.
- Produces: Complete mobile UI matching Spec §5.5 (`Login` + Server URL setup, 5 bottom tabs: `Buat`, `Hold`, `Arsip`, `Katalog`, `Pengaturan`, full-screen A4 SVG preview modal, `Simpan PDF`, `Bagikan PDF (WhatsApp)`, `localStorage` draft persistence, and `admin` vs `staff` role visibility).

- [ ] **Step 1: Design & write `invoice-android/src/index.html`**

Include mobile viewport meta (`width=device-width, initial-scale=1.0, viewport-fit=cover`), Login screen (username, PIN, collapsible/modal Server URL `https://...workers.dev` + **Uji Koneksi**), sticky compact app header (`businessName`, `Cloud Online` pill, active user & role, Logout), `<main>` views for the 5 tabs (`#tab-create`, `#tab-holds`, `#tab-archive`, `#tab-catalog`, `#tab-settings`), fixed 5-button bottom navigation bar, inline confirmation dialog (no browser `alert`/`confirm`), and full-screen SVG Preview + PDF action sheet (`Bagikan ke WhatsApp / App`, `Simpan PDF`).

- [ ] **Step 2: Write `invoice-android/src/style.css`**

Follow Anda ERP warm hospitality palette (`#C67D24` amber accent, clean slate surfaces, light/dark support), `>= 44x44 px` touch targets, `16px` minimum input font-size (prevents mobile WebView auto-zoom), safe-area padding (`env(safe-area-inset-top)` / `env(safe-area-inset-bottom)`), stacked item cards on narrow phones (`360px` width, zero horizontal scroll), and responsive SVG preview scaling (`width: 100%; height: auto`).

- [ ] **Step 3: Implement `invoice-android/src/app.js`**

Wire:
1. Startup: `get_cloud_config` -> if `token` present, call `restore_cloud_session`; on `401` route to Login with notice. Include browser-preview mock fallback (`!window.__TAURI__`) so UI can also be inspected in a browser if needed.
2. **Buat tab:** Room/Resto toggle, `Otomatis` invoice no, Check-in/Check-out auto-nights calculation or Event Date, catalog autocomplete/picker + manual edit (up to 25 items), discount (`none`/`percent`/`amount`), optional Tax/PB1 (`invDefaultTaxRate`), DP + `Tandai Lunas` button, saved Bank Account picker, 3 signature modes (`digital`/`wet`/`none`), `localStorage` auto-save draft per `(server_url, username)` with unsaved indicator, `Tahan (Hold)`, `Simpan`, and `Pratinjau & PDF`.
3. **Hold tab:** List holds -> `Lanjutkan` (loads into `Buat` tab & removes hold or updates) and `Hapus`.
4. **Arsip tab:** Debounced search (`invoice_no`/`bill_to`), type/status/year filters, pagination, status summary chips, detail bottom-sheet with `Pratinjau & Bagikan PDF`, `Simpan PDF`, `Edit`, `Duplikat ke Baru`, and `admin`-only `Void/Aktifkan` & `Hapus`.
5. **Katalog tab:** Segmented switch `Item Kamar & Resto` / `Rekening Bank` (add, edit, set default bank, delete).
6. **Pengaturan tab:** All roles see account info, `Ubah PIN`, Theme toggle, Server URL status; `admin` additionally manages Cloud Business Profile (`businessName`, `businessAddress`, `contactNumber`), Default Invoice Settings, Cloud Logo & Signature upload (`<input type="file" accept="image/png,image/jpeg">` -> base64 + client 500 KB check -> `upload_invoice_asset`), and Cloud Users CRUD (`cloud_list_users`, `cloud_create_user`, `cloud_delete_user`).
7. **Session expiry handling:** Central `invokeCloud(cmd, args)` wrapper checks for `401` / session-expired errors and smoothly returns the user to the Login screen while preserving any unsaved form draft in `localStorage`.

- [ ] **Step 4: Verify JS syntax & host build check**

Run: `node --check invoice-android/src/app.js && cargo test --manifest-path invoice-android/src-tauri/Cargo.toml`
Expected: PASS (`0` syntax errors, all Rust tests green).

- [ ] **Step 5: Commit**

```bash
git add invoice-android/src/
git commit -m "feat(invoice-android): add mobile-first 5-tab UI, SVG preview, and Cloud sync controller"
```

---

### Task 4: Initialize Android Project (`tauri android init`) & Kotlin Share/Downloads Bridge

**Files:**
- Create: `invoice-android/src-tauri/gen/android/...` (generated via `tauri android init`)
- Create: `invoice-android/src-tauri/gen/android/app/src/main/java/com/andabungalows/invoice/SharePdfPlugin.kt`
- Create: `invoice-android/src-tauri/gen/android/app/src/main/res/xml/file_paths.xml`
- Modify: `invoice-android/src-tauri/gen/android/app/src/main/AndroidManifest.xml`
- Modify: `invoice-android/src-tauri/gen/android/app/src/main/java/com/andabungalows/invoice/MainActivity.kt`
- Modify: `invoice-android/src-tauri/src/pdf_bridge.rs` & `invoice-android/src-tauri/src/lib.rs` (register & invoke `SharePdfPlugin` under `#[cfg(target_os = "android")]`)

**Interfaces:**
- Consumes: `render_pdf_to_temp_file` & `build_pdf_filename` from `pdf_bridge.rs`.
- Produces Android Tauri v2 plugin `"share-pdf"` (`app.tauri.plugin.Plugin`):
  - `@Command fun sharePdf(invoke: Invoke)` expecting `{ path: String, title: String }` -> generates content URI via `FileProvider.getUriForFile(activity, "${activity.packageName}.fileprovider", File(path))` and launches `Intent.createChooser(Intent(Intent.ACTION_SEND).setType("application/pdf")...)` with `FLAG_GRANT_READ_URI_PERMISSION`.
  - `@Command fun savePdfToDownloads(invoke: Invoke)` expecting `{ path: String, fileName: String }` -> on API >= 29 writes via `MediaStore.Downloads` (`IS_PENDING` -> copy bytes -> clear `IS_PENDING`, returning saved display location `"Downloads/{fileName}"`), and on API < 29 copies to `Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)` (or app external files fallback).

- [ ] **Step 1: Run `tauri android init` with verified Android SDK/NDK/JAVA_HOME**

```bash
cd invoice-android && \
ANDROID_HOME="$HOME/Library/Android/sdk" \
NDK_HOME="$HOME/Library/Android/sdk/ndk/28.2.13676358" \
JAVA_HOME="/Applications/Android Studio.app/Contents/jbr/Contents/Home" \
npx tauri android init
```
Inspect generated `gen/android/` files (`build.gradle.kts`, `AndroidManifest.xml`, `MainActivity.kt`, `.gitignore` so Gradle caches/APKs aren't committed).

- [ ] **Step 2: Add `res/xml/file_paths.xml` and configure `FileProvider` + `INTERNET` permission in `AndroidManifest.xml`**

Ensure `AndroidManifest.xml` keeps `uses-permission android:name="android.permission.INTERNET"` and registers `<provider android:name="androidx.core.content.FileProvider" android:authorities="${applicationId}.fileprovider" android:exported="false" android:grantUriPermissions="true">` pointing to `@xml/file_paths` (`<cache-path name="shared_invoices" path="shared_invoices/" />`).

- [ ] **Step 3: Implement `SharePdfPlugin.kt` and wire it in `MainActivity.kt` + `pdf_bridge.rs` / `lib.rs`**

In `MainActivity.kt` (`override fun onCreate` / `registerPlugin` or via Tauri v2 `tauri::plugin::Builder` `handle.register_android_plugin("com.andabungalows.invoice", "SharePdfPlugin")`), register `"share-pdf"` cleanly under `#[cfg(target_os = "android")]` in `lib.rs` and invoke `sharePdf` / `savePdfToDownloads` via `PluginHandle<R>` in `pdf_bridge.rs`. Keep `#[cfg(not(target_os = "android"))]` stubs intact so host `cargo test` stays green.

- [ ] **Step 4: Run host Rust tests + Kotlin/Gradle compile check (`assembleRelease` or `compileReleaseKotlin`)**

Run `cargo test --manifest-path invoice-android/src-tauri/Cargo.toml` AND verify Rust `aarch64-linux-android` library check (`cargo check --manifest-path invoice-android/src-tauri/Cargo.toml --target aarch64-linux-android`).

- [ ] **Step 5: Commit**

```bash
git add invoice-android/
git commit -m "feat(invoice-android): initialize Tauri Android project and SharePdf/Downloads Kotlin bridge"
```

---

### Task 5: Build Release Android `.apk`, Verify Binary/Packaging & Write Sideload Guide

**Files:**
- Create: `invoice-android/README.md`
- Verify: `invoice-android/src-tauri/gen/android/app/build/outputs/apk/universal/release/*.apk` (or `arm64-v8a` release/debug-signed APK)

- [ ] **Step 1: Build Android `.apk` with `tauri android build`**

```bash
cd invoice-android && \
ANDROID_HOME="$HOME/Library/Android/sdk" \
NDK_HOME="$HOME/Library/Android/sdk/ndk/28.2.13676358" \
JAVA_HOME="/Applications/Android Studio.app/Contents/jbr/Contents/Home" \
npx tauri android build --apk --target aarch64
```
*(Note: if Gradle rejects JDK 25 from Android Studio JBR, install/use OpenJDK 17 or 21 via Homebrew before retrying; if release APK needs signing to be installable directly on staff phones, configure a local keystore in `invoice-android/src-tauri/gen/android/keystore.properties` or build `--apk` + sign with `apksigner` and exclude `.jks` / `keystore.properties` in `.gitignore` so secrets are never committed!)*

- [ ] **Step 2: Inspect the built `.apk` archive (`unzip -l`)**

Verify the `.apk` contains:
- `AndroidManifest.xml`
- `res/xml/file_paths.xml`
- `lib/arm64-v8a/libanda_invoice_lib.so` (and confirm `strings` on `.so` includes `INV/ABR-RM` / `INV/ABR-RST`)
- `classes*.dex` (containing `SharePdfPlugin`)
- `assets/` (containing `index.html`, `style.css`, `app.js`)

- [ ] **Step 3: Write `invoice-android/README.md` and run full multi-crate verification**

Document how to build, install `.apk` onto Android phones (via USB `adb install` or direct `.apk` file transfer), configure the Cloudflare Worker URL on first launch, and troubleshoot `FileProvider`/signing.

Run full Stage 1 + Stage 2 verification:
```bash
cargo test --manifest-path invoice-core/Cargo.toml && \
cargo test --manifest-path invoice-android/src-tauri/Cargo.toml && \
cargo test --manifest-path src-tauri/Cargo.toml && \
npm --prefix invoice-cloud test && \
npm --prefix invoice-cloud run typecheck && \
node --check invoice-android/src/app.js && \
node --check src/app.js
```
Expected: ALL tests & checks PASS (`0` errors, `0` failures).

- [ ] **Step 4: Commit**

```bash
git add invoice-android/README.md invoice-android/.gitignore
git commit -m "docs(invoice-android): add Android APK build and sideload guide"
```

---

## Self-Review Results (Verified Against Spec)

- **Spec Coverage:** Covers Stage 2 from Spec §2.3, §3.1–§3.2, §5.1, §5.5, and §6 (Stage 2). Stage 3 (Anda ERP Desktop Cloud Mode + 1-Click Migration UI + Living Docs update) remains cleanly scoped for the final Stage 3 plan.
- **Type & Interface Consistency:** All Tauri commands in `invoice-android/src-tauri/src/commands.rs` map 1:1 to `InvoiceCloudClient` methods in `invoice-core/src/cloud_client.rs` and `invoice-android/src/app.js` IPC calls.
- **Review Focus Pinned:** Every item in Review Focus (`401` token cleanup, `500 KB` + magic-byte pre-check, default logo fallback, filename sanitization, `.apk` packaging verification) is pinned to explicit tests/checks in Tasks 1, 2, and 5.
