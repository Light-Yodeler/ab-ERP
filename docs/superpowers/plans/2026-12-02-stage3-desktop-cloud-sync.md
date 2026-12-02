# Stage 3: Desktop Cloud Sync, 1-Click Migration & Release v2.0.0 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Connect Anda ERP Desktop's Invoice tab to `invoice-cloud` (Cloudflare D1) via `invoice_core::cloud_client::InvoiceCloudClient` with in-memory Cloud session handling, 1-click idempotent local-to-cloud migration, decoupled Cloud Business Profile/Assets (`2A`) and Cloud Users/PIN management (`1A`), updated Living Docs, and a verified macOS `v2.0.0` `.app` release build.

**Architecture:** `src-tauri/src/invoice_cloud_sync.rs` provides pure Cloud session & local-migration helpers wired into `AppState.cloud_session` (`Mutex<CloudSessionState>`). When `invCloudEnabled == "0"` (default), all Desktop Invoice commands execute against local SQLite identically to v1.9.0; when `invCloudEnabled == "1"`, all Invoice CRUD, Hold, Catalog, Bank, Settings, and Cloud Asset commands delegate to `InvoiceCloudClient` while SVG/PDF rendering and system printing remain local via `invoice-core`, and all non-invoice ERP modules stay 100% local/offline.

**Tech Stack:** Rust (`src-tauri` + `invoice-core` `reqwest`/`rustls-tls` + `rusqlite`), Tauri v2, HTML5/CSS/vanilla JS (`src/`), Living Docs (`check_docs.py`).

**Spec:** [2026-12-02-invoice-cloud-android-design.md](file:///Volumes/SSD%20120GB/Project/anda-erp/docs/superpowers/specs/2026-12-02-invoice-cloud-android-design.md)

---

## Global Constraints

- Cloud session token lives **only in memory** inside `AppState.cloud_session` (`Mutex<CloudSessionState>`); never write the Bearer token into SQLite `settings`.
- Non-invoice ERP modules and tables (`units`, `transactions`, `room_reservations`, `import_logs`, `training_certificates`, `departments`, `program_types`, `certificate_sequences`) MUST remain 100% local/offline and untouched by Cloud Sync or Migration.
- **Decision `1A` (Decoupled Users/PIN):** After 1-click initial migration copies local `users` into D1, Cloud `users` CRUD and PIN changes are managed independently in the Cloud Accounts panel (Desktop `Pengaturan -> Daftar Akun Pengguna` stays strictly local for offline ERP modules).
- **Decision `2A` (Decoupled Business Profile & Assets in Mode Cloud):** When `invCloudEnabled == "1"`, Desktop Invoice Settings edits Cloud `businessName`, `businessAddress`, `contactNumber` and Cloud `logo` / `signature` (`<= 512_000` bytes PNG/JPEG) directly in D1 without touching local `cert_assets/` (Certificates) or local `Pengaturan Profil Usaha` (`npwpd`, Tax Recap, Form 1).
- **Strict offline refusal in Mode Cloud:** When `invCloudEnabled == "1"` and the Worker is unreachable or returns a transport error, return a clear Indonesian error message and NEVER fall back to writing into local SQLite `invoices`.
- **Resilient parallel desktop login:** When `invCloudEnabled == "1"`, `auth_login` automatically attempts `POST /api/auth/login` using the entered `username` + `pin`; if offline or the Cloud PIN differs, `auth_login` still succeeds locally for offline ERP modules with `cloud_session` remaining disconnected (prompting Cloud Login inside the Invoice tab).
- Zero regressions across all existing 34 desktop tests, `invoice-core`, `invoice-android`, and `invoice-cloud`.

## Review Focus

1. **Mode Cloud offline refusal:** When `invCloudEnabled == "1"` and the Worker is unreachable, `create_invoice` returns a network error and inserts `0` rows into local SQLite `invoices` -> pinned in Task 2 (`tests/cloud_sync_tests.rs`).
2. **Desktop login resilience:** When `invCloudEnabled == "1"` and Cloud is offline or rejects with `401` (different Cloud PIN), `auth_login` still logs the user into Desktop offline ERP modules cleanly with `cloud_connected = false` -> pinned in Task 2 (`tests/cloud_sync_tests.rs`).
3. **Asset & profile isolation (Decision `2A`):** Uploading/clearing Cloud logo/signature or updating Cloud business profile in Mode Cloud NEVER alters local `cert_assets/` or local `settings["businessName"]`/`settings["npwpd"]`, and rejects `> 512_000` bytes or invalid images locally before any HTTP request -> pinned in Task 2 (`tests/cloud_sync_tests.rs`).
4. **Migration scope isolation:** `build_local_migration_payload` exports only invoice tables, `users`, invoice/business `settings`, and `cert_assets` (warning & skipping assets `> 512_000` B without aborting), and NEVER touches `transactions`, `room_reservations`, or `training_certificates` -> pinned in Task 1 (`tests/cloud_sync_tests.rs`).
5. **Automatic `401` Cloud session cleanup:** When any Cloud call in Mode Cloud receives HTTP `401`, `AppState.cloud_session` is cleared immediately so the UI shows the Cloud Login banner without logging the user out of Desktop -> pinned in Task 2 (`tests/cloud_sync_tests.rs`).

---

## File Structure Map

| Path | Role |
|---|---|
| `src-tauri/src/db.rs` | Add `export_all_local_invoices_with_items`, `export_all_invoice_sequences`, `export_all_users_with_hashes` |
| `src-tauri/src/invoice_cloud_sync.rs` | `CloudSessionState`, `InvoiceCloudStatus`, `LocalMigrationSummary`, `build_local_migration_summary`, `build_local_migration_payload`, `validate_cloud_image_file`, `build_render_data_with_cloud` |
| `src-tauri/src/commands.rs` | Cloud Mode delegation for all 17 Invoice commands, parallel `auth_login`/`auth_logout`, and 13 new Cloud/Migration/Asset/Users commands (via testable `*_inner(&AppState, ...)` helpers) |
| `src-tauri/src/lib.rs` | Register `cloud_session` in `AppState`, `pub mod invoice_cloud_sync;`, and all new IPC commands |
| `src-tauri/Cargo.toml` | Bump version `1.9.0` -> `2.0.0`, add `[[test]] name = "cloud_sync_tests"` |
| `src-tauri/tauri.conf.json` & `package.json` | Bump version `1.9.0` -> `2.0.0` |
| `tests/cloud_sync_tests.rs` | Integration tests covering migration payload isolation, Mode Cloud delegation, offline refusal, resilient login, `401` cleanup, Decision `2A` asset/profile isolation, and Decision `1A` Cloud users |
| `src/index.html`, `src/style.css`, `src/app.js` | Desktop Cloud status banner/pill, Cloud Login modal, Mode Cloud decoupled Profile & Assets (`2A`), Cloud Sync & 1-Click Migration panel, Cloud Users/PIN panel (`1A`), and browser dev-mock updates |
| `README.md`, `docs/FEATURES.md`, `docs/ARCHITECTURE.md`, `CHANGELOG.md` | Living Docs updated for `v2.0.0` (`invoice-core`, `invoice-cloud`, `invoice-android`, Desktop Cloud Sync + 1-Click Migration) |

---

### Task 1: Add Local Migration Export Helpers & `src-tauri/src/invoice_cloud_sync.rs`

**Files:**
- Modify: `src-tauri/src/db.rs` (add 3 migration export helpers near end of invoice section)
- Create: `src-tauri/src/invoice_cloud_sync.rs`
- Modify: `src-tauri/src/lib.rs` (expose `pub mod invoice_cloud_sync;`)
- Modify: `src-tauri/Cargo.toml` (register `[[test]] name = "cloud_sync_tests"`)
- Create: `tests/cloud_sync_tests.rs`

**Interfaces:**
- Consumes: `invoice_core::models::{CloudSettingsResponse, CloudUserProfile, MigrationAssetRow, MigrationPayload, MigrationReport, MigrationSequenceRow, MigrationUserRow, InvoiceRenderData, InvoicePreviewInput}`, `invoice_core::renderer::default_logo_data_uri`.
- Produces:
  - `db.rs`:
    - `export_all_local_invoices_with_items(conn: &Connection) -> Result<Vec<MigrationInvoiceRow>, String>`
    - `export_all_invoice_sequences(conn: &Connection) -> Result<Vec<MigrationSequenceRow>, String>`
    - `export_all_users_with_hashes(conn: &Connection) -> Result<Vec<MigrationUserRow>, String>`
  - `invoice_cloud_sync.rs`:
    - `CloudSessionState { pub token: Option<String>, pub user: Option<CloudUserProfile>, pub cached_settings: Option<CloudSettingsResponse> }`
    - `InvoiceCloudStatus { pub cloud_enabled: bool, pub cloud_url: String, pub cloud_connected: bool, pub cloud_user: Option<CloudUserProfile> }`
    - `LocalMigrationSummary { pub invoices_count: usize, pub holds_count: usize, pub catalog_items_count: usize, pub bank_accounts_count: usize, pub sequences_count: usize, pub users_count: usize, pub asset_warnings: Vec<String> }`
    - `is_cloud_enabled(settings: &HashMap<String, String>) -> bool`
    - `cloud_url_from_settings(settings: &HashMap<String, String>) -> String`
    - `validate_cloud_image_file(path: &Path) -> Result<(&'static str, String), String>` (`<= 512_000` B + PNG/JPEG magic bytes)
    - `build_local_migration_summary(conn: &Connection, cert_assets_dir: &Path) -> Result<LocalMigrationSummary, String>`
    - `build_local_migration_payload(conn: &Connection, cert_assets_dir: &Path, overwrite_settings: bool, overwrite_assets: bool) -> Result<(MigrationPayload, Vec<String>), String>`
    - `build_render_data_with_cloud(input: &InvoicePreviewInput, cloud_settings: &CloudSettingsResponse) -> InvoiceRenderData`

- [ ] **Step 1: Write failing test in `tests/cloud_sync_tests.rs` (`test_migration_summary_and_payload_isolation`)**

Seed an isolated temp SQLite DB with: 1 transaction, 1 room reservation, 1 training certificate, 2 invoices (1 room + 1 restaurant with items), 1 hold, 1 catalog item, 1 bank account, custom logo PNG (`<= 512_000` B), and an oversized `600_000`-byte signature file. Assert:
1. `build_local_migration_summary` reports exact counts and emits 1 oversized warning for `signature`.
2. `build_local_migration_payload` includes invoices, sequences, holds, catalog items, banks, users (with `pin_hash` & `salt`), invoice/business settings (`businessName`, `inv*`), and the valid `logo` asset while skipping the oversized `signature` with a warning—and serialized JSON contains ZERO `transactions`, `room_reservations`, `training_certificates`, or `npwpd`.
3. `validate_cloud_image_file` rejects non-PNG/JPEG text files and `> 512_000` B files.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --manifest-path src-tauri/Cargo.toml --test cloud_sync_tests`
Expected: FAIL because `invoice_cloud_sync` and export helpers do not exist yet.

- [ ] **Step 3: Implement `db.rs` export helpers, `src-tauri/src/invoice_cloud_sync.rs`, and wire `pub mod invoice_cloud_sync;` in `lib.rs`**

Ensure `build_render_data_with_cloud` uses `InvoiceRenderData::from_preview_input_with_assets` with `default_logo_data_uri()` fallback when `cloud_settings.logo_data_uri` is empty, and `CloudSettingsResponse::to_settings_map()`.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test --manifest-path src-tauri/Cargo.toml --test cloud_sync_tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/Cargo.toml src-tauri/src/db.rs src-tauri/src/invoice_cloud_sync.rs src-tauri/src/lib.rs tests/cloud_sync_tests.rs
git commit -m "feat(desktop): add invoice_cloud_sync helpers and local migration payload builder"
```

---

### Task 2: Wire Desktop Mode Cloud Delegation, Auto-Login, Migration & Asset/User Commands

**Files:**
- Modify: `src-tauri/src/commands.rs` (`AppState.cloud_session`, `auth_login`, `auth_logout`, all 17 Invoice commands, plus 13 new Cloud/Migration/Asset/User commands)
- Modify: `src-tauri/src/lib.rs` (initialize `cloud_session` & register the 13 new IPC commands)
- Modify: `tests/cloud_sync_tests.rs` (add mock `TcpListener` tests for all 5 Review Focus items)

**Interfaces:**
- Consumes: Task 1 `invoice_cloud_sync` + `invoice_core::cloud_client::InvoiceCloudClient`.
- Produces Tauri IPC commands in `commands.rs` & `lib.rs`:
  - `get_invoice_cloud_status` -> `InvoiceCloudStatus`
  - `configure_invoice_cloud(cloud_enabled: bool, cloud_url: String)` (`admin`) -> `InvoiceCloudStatus`
  - `test_invoice_cloud_connection(cloud_url: String)` -> `CloudHealthResponse`
  - `invoice_cloud_login(username: String, pin: String)` -> `InvoiceCloudStatus`
  - `invoice_cloud_logout()` -> `InvoiceCloudStatus`
  - `get_local_invoice_migration_summary()` (`admin`) -> `LocalMigrationSummary`
  - `migrate_local_invoices_to_cloud(cloud_url: String, username: String, pin: String, overwrite_settings: bool, overwrite_assets: bool)` (`admin`) -> `MigrationReport` (authenticates cleanly against `cloud_url` if not yet connected in memory, sends `POST /api/migration/import`, updates in-memory `cloud_session` on success)
  - `update_invoice_cloud_settings(payload: UpdateInvoiceSettingsInput)` (`admin`) -> `CloudSettingsResponse`
  - `upload_invoice_cloud_asset(kind: String)` (`admin`, opens `rfd::FileDialog`, validates PNG/JPEG + `<= 512_000` B locally via `validate_cloud_image_file`, calls `client.upload_asset`) -> `CloudSettingsResponse`
  - `clear_invoice_cloud_asset(kind: String)` (`admin`) -> `CloudSettingsResponse`
  - `invoice_cloud_list_users()` (`admin`) -> `Vec<CloudUserProfile>`
  - `invoice_cloud_create_user(payload: CreateUserInput)` (`admin`) -> `CloudUserProfile`
  - `invoice_cloud_delete_user(id: i64)` (`admin`) -> `()`
  - `invoice_cloud_change_pin(target_user_id: Option<i64>, current_pin: Option<String>, new_pin: String)` (authenticated) -> `()`
  - Note: Also expose `get_invoice_cloud_settings()` or have `get_invoice_settings()` return `InvoiceSettingsPayload` while `get_invoice_cloud_settings()` returns full `CloudSettingsResponse` (including `business_name`, `business_address`, `contact_number` for Decision `2A` UI!).

- [ ] **Step 1: Add failing mock `TcpListener` tests to `tests/cloud_sync_tests.rs`**

Cover all 5 Review Focus items using `AppState` inner helpers (`*_inner(&AppState, ...)`):
1. **Offline refusal (`Review Focus #1`):** With `invCloudEnabled = "1"` and closed port, `create_invoice_inner` returns a network error and local SQLite `invoices` table stays empty (`0` rows).
2. **Resilient desktop login (`Review Focus #2`):** With `invCloudEnabled = "1"` and Cloud returning `401` (or unreachable), `auth_login_inner` succeeds locally (`UserProfile` returned) while `get_invoice_cloud_status_inner` reports `cloud_connected == false`.
3. **Decision `2A` Asset & Profile isolation (`Review Focus #3`):** In Mode Cloud, `update_invoice_cloud_settings_inner` and `upload_invoice_cloud_asset_file_inner` send updates ONLY to HTTP `/api/settings` and `/api/settings/assets/:kind`, leaving local SQLite `settings["businessName"]` / `settings["npwpd"]` and local `cert_assets/` completely unchanged; `> 512_000` B files fail locally with `0` HTTP requests.
4. **Automatic `401` session clear (`Review Focus #5`):** When Cloud returns `401` on `get_invoices_inner`, `AppState.cloud_session` is cleared so `get_invoice_cloud_status_inner` reports `cloud_connected == false`.
5. **Mode Local fallback + `migrate_local_invoices_to_cloud_inner`:** When `invCloudEnabled == "0"`, `create_invoice_inner` writes locally; `migrate_local_invoices_to_cloud_inner` logs in, uploads `MigrationPayload`, and returns `MigrationReport`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --manifest-path src-tauri/Cargo.toml --test cloud_sync_tests`
Expected: FAIL because Cloud delegation & inner helpers do not exist yet in `commands.rs`.

- [ ] **Step 3: Implement Cloud Mode delegation and Cloud/Migration/Asset/User commands in `src-tauri/src/commands.rs` and register in `lib.rs`**

Ensure:
- `auth_login` stores local `current_user`, then if `is_cloud_enabled(&settings)` tries `InvoiceCloudClient::login(&username, &pin)` and populates `cloud_session` on success (ignoring cloud failure so offline ERP works).
- `auth_logout` clears both `current_user` and `cloud_session`.
- `preview_invoice_svg`, `export_invoice_pdf`, and `print_invoice` work cleanly in Mode Cloud using `build_render_data_with_cloud` + cached/fetched `CloudSettingsResponse`.
- Every existing `#[tauri::command]` stays intact for `invCloudEnabled == "0"`.

- [ ] **Step 4: Run all Rust tests**

Run: `cargo test --manifest-path src-tauri/Cargo.toml`
Expected: PASS (all existing `34` tests + all `cloud_sync_tests` green).

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/commands.rs src-tauri/src/lib.rs tests/cloud_sync_tests.rs
git commit -m "feat(desktop): wire Cloud Mode delegation, auto-login, migration, and isolated Cloud settings"
```

---

### Task 3: Add Desktop Cloud Sync, 1-Click Migration & Decoupled Settings/Users UI (`src/`)

**Files:**
- Modify: `src/index.html` (Invoice header Cloud badge/buttons, Cloud Login banner & dialog, Cloud Business Profile & Cloud Asset buttons in `#dialog-inv-settings`, `#dialog-inv-cloud-sync`, `#dialog-inv-cloud-users`)
- Modify: `src/style.css` (concise Cloud status pills, banner, and migration summary card styles matching existing `#view-invoices` design tokens)
- Modify: `src/app.js` (Cloud state sync, login banner/modal, decoupled Cloud settings/assets `2A`, 1-click migration modal, Cloud Users & Change PIN modal `1A`, and browser dev-mock handlers for new commands)

**Interfaces:**
- Consumes: All existing Invoice IPC commands + new Desktop Cloud commands from Task 2.
- Produces: Seamless dual-mode Desktop Invoice tab (Local SQLite when `invCloudEnabled == "0"`, Cloudflare D1 when `invCloudEnabled == "1"`).

- [ ] **Step 1: Add UI markup in `src/index.html` and styles in `src/style.css`**

Read `antislop-ui` & `antislop-human` if updating visual components. Add cleanly to `#view-invoices` & `#dialog-inv-settings`:
1. Header badge in `#view-invoices`: `Lokal (Offline)` vs `Cloud Terhubung` / `Cloud Belum Login`, plus buttons (for `admin`: **Sinkron Cloud & Migrasi**; for authenticated users when Cloud active: **Akun Cloud**).
2. Inline Cloud Re-Login banner inside `#view-invoices` (`hidden` unless `cloud_enabled && !cloud_connected`) with **Login Cloud Invoice** button opening `#dialog-inv-cloud-login`.
3. Inside `#dialog-inv-settings`: a `#inv-cfg-cloud-profile-section` (shown when `cloud_enabled`) with Cloud `businessName`, `businessAddress`, `contactNumber`, and note clarifying Cloud Invoice profile & logo/TTD are isolated from local Certificate/Tax settings (`2A`). Logo/TTD upload & clear buttons call `upload_invoice_cloud_asset` / `clear_invoice_cloud_asset` when `cloud_enabled` (and stay on `upload_certificate_asset` / `clear_certificate_asset` when local).
4. `#dialog-inv-cloud-sync` (admin): URL input (`https://...workers.dev`), **Uji Koneksi**, toggle **Aktifkan Mode Cloud Invoice**, local data summary card (`X invoice, Y hold, Z katalog, W rekening, N akun` + any `asset_warnings`), Cloud login inputs (or reuse active session), checkboxes `overwrite_settings` / `overwrite_assets`, **Migrasi Data Lokal ke Cloud (1-Klik)** button, and structured result box (`inserted`, `skipped`, `warnings`).
5. `#dialog-inv-cloud-users`: **Ubah PIN Cloud Saya** form (for all roles) + admin-only Cloud Users list & create-user form (`1A`).

- [ ] **Step 2: Wire JS controllers in `src/app.js`**

Update `state` (`invCloudStatus`), startup/login refresh (`refreshInvCloudStatus()`), central `isCloudUnauthorizedError()` / re-check on error so `401` reveals the Cloud Login banner immediately, Mode Cloud branching in `#dialog-inv-settings` (`get_invoice_cloud_settings` + `update_invoice_cloud_settings` vs local `get_invoice_settings` + `update_invoice_settings`), handlers for `#dialog-inv-cloud-sync` & `#dialog-inv-cloud-users`, and mock handlers in `!window.__TAURI__`. Use existing `appSuccess`/`appError`/`appAlert` dialogs (never browser `alert`/`confirm`).

- [ ] **Step 3: Verify JS syntax & headless Chrome DOM check**

Run: `node --check src/app.js`
Expected: exit code `0`, zero syntax errors.

- [ ] **Step 4: Commit**

```bash
git add src/index.html src/style.css src/app.js
git commit -m "feat(desktop-ui): add Cloud Mode sync, 1-click migration, and Cloud settings/users dialogs"
```

---

### Task 4: Bump Version to `2.0.0`, Update Living Docs & Verify macOS `.app` Release Build

**Files:**
- Modify: `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json` (version `1.9.0` -> `2.0.0`)
- Modify: `README.md`, `docs/FEATURES.md`, `docs/ARCHITECTURE.md`, `CHANGELOG.md`

**Interfaces:**
- Consumes: Final code across `invoice-core`, `invoice-cloud`, `invoice-android`, and `src-tauri` / `src`.
- Produces: Synchronized `v2.0.0` documentation, passing `check_docs.py`, and compiled macOS `Anda ERP.app` release bundle.

- [ ] **Step 1: Bump version to `2.0.0` and update Living Docs (`README.md`, `docs/FEATURES.md`, `docs/ARCHITECTURE.md`, `CHANGELOG.md`)**

Read `~/.gemini/config/skills/living-docs/SKILL.md` first. Update:
- `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`: `"2.0.0"`
- `CHANGELOG.md`: convert `[Unreleased]` + Stage 1/2/3 features into `## [2.0.0] - 2026-12-02`
- `README.md`: update v2.0.0 overview, multi-project structure table (`invoice-core/`, `invoice-cloud/`, `invoice-android/`), and updated test counts
- `docs/FEATURES.md`: update `FEAT-11` with Mode Cloud (Cloudflare D1), Android companion app (`invoice-android`), 1-click migration, and decoupled Cloud profile/users rules (`1A`/`2A`)
- `docs/ARCHITECTURE.md`: add `invoice-core/`, `invoice-cloud/`, `invoice-android/`, Cloud sync flow, and all 14 new desktop IPC commands

- [ ] **Step 2: Run full verification suite across all 4 workspaces + Living Docs**

Run:
```bash
cargo test --manifest-path invoice-core/Cargo.toml && \
cargo test --manifest-path invoice-android/src-tauri/Cargo.toml && \
cargo test --manifest-path src-tauri/Cargo.toml && \
npm --prefix invoice-cloud test && \
npm --prefix invoice-cloud run typecheck && \
node --check src/app.js && \
node --check invoice-android/src/app.js && \
python3 ~/.gemini/config/skills/living-docs/scripts/check_docs.py --root .
```
Expected: PASS (`0` errors, `0` failures, `check_docs.py` `0 error(s), 0 warning(s)`).

- [ ] **Step 3: Build macOS release bundle (`npm run build`) and verify `Anda ERP.app`**

Run `npm run build` and verify `src-tauri/target/release/bundle/macos/Anda ERP.app` builds cleanly at `v2.0.0`. (Wait for user confirmation if they want `/Applications/Anda ERP.app` overwritten right away, or install it cleanly if already requested — note: we can ask or clarify in our final summary!)

- [ ] **Step 4: Commit**

```bash
git add package.json src-tauri/Cargo.toml src-tauri/Cargo.lock src-tauri/tauri.conf.json README.md docs/FEATURES.md docs/ARCHITECTURE.md CHANGELOG.md
git commit -m "chore(release): release Anda ERP v2.0.0 with Cloud Invoice Sync and Android app"
```

---

## Self-Review Results (Verified Against Spec)

- **Spec Coverage:** Completes Stage 3 from Spec §2.4–§2.5, §3.3 (Decisions `1A` & `2A`), §5.6, and §6 (Stage 3).
- **Type & Interface Consistency:** All 14 new desktop IPC commands, `CloudSettingsResponse`, `UpdateInvoiceSettingsInput`, `MigrationPayload`, and `MigrationReport` align 1:1 with `invoice-core` and `invoice-cloud`.
- **Review Focus Pinned:** Every Review Focus item (offline refusal, resilient desktop login, Decision `2A` asset/profile isolation, migration scope isolation, `401` session clear) has dedicated tests in `tests/cloud_sync_tests.rs`.
