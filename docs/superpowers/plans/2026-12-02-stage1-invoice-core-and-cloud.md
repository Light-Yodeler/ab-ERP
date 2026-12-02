# Stage 1: invoice-core & invoice-cloud Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Extract a shared pure-Rust invoice library (`invoice-core/`) with an HTTPS client and build the permanent-free Cloudflare Workers + D1 REST backend (`invoice-cloud/`) covering auth, atomic numbering, invoices, holds, catalog, bank accounts, settings/assets, and idempotent migration.

**Architecture:** The 3-stage design spec (`docs/superpowers/specs/2026-12-02-invoice-cloud-android-design.md`) is split into three per-subsystem plans so each stage yields independently testable software: Stage 1 (`invoice-core` + `invoice-cloud`), Stage 2 (`invoice-android` Tauri v2 Android `.apk`), and Stage 3 (Anda ERP Desktop Cloud Mode + 1-click migration). Stage 1 isolates invoice validation, calculation, SVG/PDF rendering, and bundled assets in `invoice-core/` (keeping all 34 desktop tests green), adds a `rustls`-backed `InvoiceCloudClient`, and implements the TypeScript/Hono + D1 API in `invoice-cloud/` tested locally via `@cloudflare/vitest-pool-workers`.

**Tech Stack:** Rust (edition 2021, `serde`, `chrono`, `svg2pdf` 0.13, `resvg` 0.45, `base64` 0.22, `reqwest` 0.12 with `rustls-tls`), TypeScript, Hono, Cloudflare Workers + D1 (SQLite), Wrangler v4, Vitest + `@cloudflare/vitest-pool-workers`.

**Spec:** [2026-12-02-invoice-cloud-android-design.md](file:///Volumes/SSD%20120GB/Project/anda-erp/docs/superpowers/specs/2026-12-02-invoice-cloud-android-design.md)

---

## Global Constraints

- Cloudflare Workers + D1 Free Tier only (`*.workers.dev` HTTPS, no R2, no credit card, no auto-pause).
- Automatic invoice numbers: `INV/ABR-RM/{BULAN_ROMAWI}/{TAHUN}/{NNN}` (`room`) and `INV/ABR-RST/{BULAN_ROMAWI}/{TAHUN}/{NNN}` (`restaurant`), preserving sequence continuity past legacy `INV/KMR/...` and `INV/RST/...` rows.
- PIN hashing: `PBKDF2-HMAC-SHA512`, `10_000` iterations, `64`-byte output (`128` lowercase hex chars), `16`-byte random hex salt passed as UTF-8 bytes (bit-compatible with `src-tauri/src/auth.rs`).
- Session token: HMAC-SHA256 signed JWT using Worker secret `JWT_SECRET`, `30` days (`2_592_000` seconds) TTL, carrying `sub`, `role` (`admin` | `staff`), `tv` (`token_version`), `iat`, `exp`; validated against live `users.token_version` in D1 on every request.
- Cloud assets (`logo`, `signature`): PNG or JPEG verified via magic bytes, decoded binary size `<= 512_000` bytes (`500 KB`), stored as base64 in D1 `invoice_assets`.
- Rust HTTP client: `reqwest` with `default-features = false` and `features = ["blocking", "json", "rustls-tls"]` (no `native-tls` / OpenSSL) so Android cross-compilation succeeds.
- D1 timestamps: WITA (`UTC+8`) formatted as `YYYY-MM-DD HH:MM:SS`.
- Max `25` items per invoice; default tax rate `10.0`; non-invoice desktop ERP tables (`units`, `transactions`, `room_reservations`, `import_logs`, `training_certificates`, `departments`, `program_types`, `certificate_sequences`) untouched.

## Review Focus

1. **Cross-runtime PBKDF2 hash parity:** A PIN hashed by Rust `src-tauri/src/auth.rs` must verify in Worker Web Crypto `crypto.subtle` (and vice versa) -> pinned by exact Rust test vector in Task 4 (`test/auth.test.ts`).
2. **Immediate token invalidation:** Changing a user's PIN or deleting a user must reject previously issued `30`-day tokens with `401` on the next request -> pinned in Task 4 (`test/auth.test.ts`).
3. **Concurrent / duplicate invoice numbers:** Manual duplicate `invoice_no` (case-insensitive) must return `409` without incrementing `invoice_sequences`, and auto-numbering must continue past legacy `INV/KMR`/`INV/RST` numbers and retry up to 5 times on `UNIQUE` collision -> pinned in Task 5 (`test/invoices.test.ts`).
4. **Asset size & magic-byte enforcement:** Disguised non-PNG/JPEG uploads or assets `> 512_000` bytes must return `400`/`413` on `/api/settings/assets/:kind`, and oversized/invalid assets inside `/api/migration/import` must produce a warning and skip cleanly without aborting invoice/catalog migration -> pinned in Tasks 6 & 7 (`test/auxiliary.test.ts`, `test/migration.test.ts`).
5. **Migration idempotency:** Running `POST /api/migration/import` twice with the same desktop snapshot must insert `0` duplicates, preserve `MAX(last_seq)` in `invoice_sequences`, and not overwrite an existing cloud user's newer PIN by default -> pinned in Task 7 (`test/migration.test.ts`).

---

## File Structure Map

| Path | Role |
|---|---|
| `invoice-core/Cargo.toml` | Shared pure-Rust library manifest (`rustls-tls`, `svg2pdf`, `resvg`, `chrono`, `serde`) |
| `invoice-core/assets/` | Bundled `cert_logo_default.png` + 5 OFL `.ttf` fonts for self-contained desktop & Android builds |
| `invoice-core/src/lib.rs` | Public module exports (`models`, `calculator`, `renderer`, `cloud_client`) |
| `invoice-core/src/models.rs` | Shared DTOs: invoice inputs/rows, holds, catalog, banks, settings, auth, migration bundle |
| `invoice-core/src/calculator.rs` | Validation, `compute_invoice_totals`, `format_idr`, `format_qty`, `roman_month`, `format_invoice_no`, `parse_seq_and_year_from_invoice_no` |
| `invoice-core/src/renderer.rs` | `load_bundled_fontdb`, `default_logo_data_uri`, `InvoiceRenderData`, `render_invoice_svg`, `render_invoice_pdf_bytes` |
| `invoice-core/src/cloud_client.rs` | `InvoiceCloudClient` synchronous HTTP client over `reqwest` (`rustls-tls`) |
| `invoice-core/tests/cloud_client_tests.rs` | Mock HTTP `TcpListener` tests for `InvoiceCloudClient` auth, error mapping, and endpoints |
| `src-tauri/Cargo.toml` | Adds `invoice-core = { path = "../invoice-core" }` |
| `src-tauri/src/invoice.rs` | Thin desktop facade re-exporting `invoice-core` + local `cert_assets_dir` & `export_invoice_pdf` wrappers |
| `src-tauri/src/certificate.rs` | Delegates `load_certificate_fontdb()` to `invoice_core::renderer::load_bundled_fontdb()` |
| `src-tauri/src/db.rs` | Reuses `invoice_core::calculator::{format_invoice_no, parse_seq_and_year_from_invoice_no}` |
| `invoice-cloud/package.json` | Worker dependencies (`hono`, `wrangler`, `vitest`, `@cloudflare/vitest-pool-workers`, `typescript`) |
| `invoice-cloud/wrangler.jsonc` | Cloudflare Workers + D1 binding (`DB`) & migrations dir config |
| `invoice-cloud/vitest.config.ts` | Miniflare D1 test runner configuration |
| `invoice-cloud/migrations/0001_init.sql` | 9 D1 tables (`users`, `invoice_settings`, `invoice_assets`, `invoices`, `invoice_items`, `invoice_sequences`, `invoice_holds`, `invoice_catalog_items`, `invoice_bank_accounts`) + indexes |
| `invoice-cloud/src/types.ts` | Worker `Env`, `AuthUser`, DTOs, error helper |
| `invoice-cloud/src/time.ts` | `nowWita()` (`UTC+8` `YYYY-MM-DD HH:MM:SS`) & ISO date validation |
| `invoice-cloud/src/auth.ts` | Web Crypto PBKDF2-HMAC-SHA512, HMAC-SHA256 JWT, `ensureDefaultUsersSeeded`, `requireAuth`, `requireAdmin` |
| `invoice-cloud/src/sequence.ts` | `formatInvoiceNo`, `parseSeqAndYearFromInvoiceNo`, `computeNextInvoiceSequence`, `romanMonth` |
| `invoice-cloud/src/calculator.ts` | `computeInvoiceTotals` (1:1 parity with `invoice-core`) |
| `invoice-cloud/src/routes/auth.ts` | `/api/auth/*` routes |
| `invoice-cloud/src/routes/invoices.ts` | `/api/invoices/*` routes with atomic `DB.batch` + 5x collision retry |
| `invoice-cloud/src/routes/auxiliary.ts` | `/api/holds`, `/api/catalog`, `/api/banks`, `/api/settings`, `/api/settings/assets/:kind` |
| `invoice-cloud/src/routes/migration.ts` | `POST /api/migration/import` idempotent importer |
| `invoice-cloud/src/index.ts` | Hono app wiring, `/api/health`, JSON error handler |
| `invoice-cloud/test/*.test.ts` | Automated Worker + D1 tests (`health`, `auth`, `invoices`, `auxiliary`, `migration`) |
| `invoice-cloud/README.md` | Deployment guide for Cloudflare free tier (`*.workers.dev`) |

---

### Task 1: Extract `invoice-core` & Keep Desktop `src-tauri` 100% Green

**Files:**
- Create: `invoice-core/Cargo.toml`
- Create: `invoice-core/assets/*` (copied from `src-tauri/assets/cert_logo_default.png` and `src/assets/fonts/*.ttf`)
- Create: `invoice-core/src/lib.rs`, `invoice-core/src/models.rs`, `invoice-core/src/calculator.rs`, `invoice-core/src/renderer.rs`
- Modify: `src-tauri/Cargo.toml:29-52`
- Modify: `src-tauri/src/invoice.rs:1-1453`
- Modify: `src-tauri/src/certificate.rs:590-600`
- Modify: `src-tauri/src/db.rs:2763-2805`
- Test: `invoice-core/tests/calculator_and_render_tests.rs`, `tests/invoice_tests.rs`, `tests/certificate_tests.rs`

**Interfaces:**
- Produces in `invoice-core`:
  - `models`: `InvoiceItemInput`, `InvoiceItemRow`, `InvoiceInput`, `InvoicePreviewInput`, `InvoiceRow`, `PaginatedInvoices`, `InvoiceHoldRow`, `InvoiceHoldInput`, `InvoiceCatalogItemRow`, `InvoiceCatalogItemInput`, `InvoiceBankAccountRow`, `InvoiceBankAccountInput`, `InvoiceSettingsPayload`, `ComputedItem`, `ComputedInvoice`, `InvoiceRenderData`, `CloudUserProfile`, `LoginResponse`, `MigrationPayload`, `MigrationReport`, `CreateUserInput`, `ChangePinInput`, `UpdateInvoiceSettingsInput`
  - `calculator`: constants `DEFAULT_BANK_NAME`, `DEFAULT_BANK_ACCOUNT_NAME`, `DEFAULT_BANK_ACCOUNT_NUMBER`, `DEFAULT_PAYMENT_NOTE`, `DEFAULT_TAX_RATE`, `DEFAULT_SIGNER_NAME`, `DEFAULT_SIGNER_TITLE`, `DEFAULT_ISSUED_CITY`, `DEFAULT_SIGNATURE_MODE`, `MAX_INVOICE_ITEMS`; functions `normalize_signature_mode`, `roman_month`, `invoice_type_code`, `legacy_invoice_type_code`, `normalize_invoice_type_strict`, `parse_seq_and_year_from_invoice_no`, `format_invoice_no`, `compute_invoice_totals`, `compute_preview_lenient`, `format_idr`, `format_qty`, `format_display_date`
  - `renderer`: `load_bundled_fontdb() -> usvg::fontdb::Database`, `default_logo_data_uri() -> String`, `render_invoice_svg(data: &InvoiceRenderData) -> String`, `render_invoice_pdf_bytes(data: &InvoiceRenderData) -> Result<Vec<u8>, String>`

- [ ] **Step 1: Copy bundled fonts and default logo into `invoice-core/assets/` and write `invoice-core/Cargo.toml`**

```bash
mkdir -p invoice-core/assets/fonts invoice-core/src invoice-core/tests
cp src-tauri/assets/cert_logo_default.png invoice-core/assets/
cp src/assets/fonts/*.ttf invoice-core/assets/fonts/
```

`invoice-core/Cargo.toml` dependencies: `serde = { version = "1.0", features = ["derive"] }`, `serde_json = "1.0"`, `chrono = "0.4"`, `svg2pdf = "0.13"`, `resvg = { version = "0.45", default-features = false, features = ["text", "raster-images"] }`, `base64 = "0.22"`.

- [ ] **Step 2: Write failing unit/integration test `invoice-core/tests/calculator_and_render_tests.rs`**

Assert `format_invoice_no("room", 12, 2026, 7) == "INV/ABR-RM/XII/2026/007"`, `parse_seq_and_year_from_invoice_no("INV/KMR/XII/2026/005", "room") == Some((5, 2026))`, `compute_invoice_totals` room/restaurant rounding, and `render_invoice_pdf_bytes` starts with `b"%PDF-"` using `default_logo_data_uri()`.

- [ ] **Step 3: Run test to verify it fails**

Run: `cargo test --manifest-path invoice-core/Cargo.toml`
Expected: FAIL because `invoice-core/src/lib.rs` and modules do not exist yet.

- [ ] **Step 4: Move pure invoice types, calculator, numbering helpers, and SVG/PDF renderer into `invoice-core/src/`**

Move all non-filesystem code from `src-tauri/src/invoice.rs` and numbering helpers from `src-tauri/src/db.rs` (`invoice_type_code`, `legacy_invoice_type_code`, `normalize_invoice_type_strict`, `parse_seq_and_year_from_invoice_no`, `format_invoice_no`) into `invoice-core/src/{lib,models,calculator,renderer}.rs`. Add `invoice_core::renderer::load_bundled_fontdb()` loading the 5 TTF fonts via `include_bytes!("../assets/fonts/...")` and `default_logo_data_uri()` loading `../assets/cert_logo_default.png`.

- [ ] **Step 5: Rewire `src-tauri` to re-export & delegate to `invoice-core`**

Add `invoice-core = { path = "../invoice-core" }` to `src-tauri/Cargo.toml`. Keep `src-tauri/src/invoice.rs` as a thin desktop adapter (`pub use invoice_core::*;`, `from_preview_input_with_assets` / `InvoiceRenderData::from_preview_input`, `build_invoice_settings_payload`, `export_invoice_pdf`), update `src-tauri/src/certificate.rs::load_certificate_fontdb()` to call `invoice_core::renderer::load_bundled_fontdb()`, and update `src-tauri/src/db.rs` to call `invoice_core::calculator::*`.

- [ ] **Step 6: Run both `invoice-core` and `src-tauri` test suites**

Run: `cargo test --manifest-path invoice-core/Cargo.toml && cargo test --manifest-path src-tauri/Cargo.toml`
Expected: PASS (`invoice-core` tests pass AND all `34` desktop tests pass with `0` failures).

- [ ] **Step 7: Commit**

```bash
git add invoice-core src-tauri/Cargo.toml src-tauri/Cargo.lock src-tauri/src/invoice.rs src-tauri/src/certificate.rs src-tauri/src/db.rs
git commit -m "refactor(invoice): extract shared invoice-core library with bundled fonts and renderer"
```

---

### Task 2: Add `InvoiceCloudClient` (`reqwest` + `rustls-tls`) to `invoice-core`

**Files:**
- Modify: `invoice-core/Cargo.toml`
- Modify: `invoice-core/src/lib.rs`
- Modify: `invoice-core/src/models.rs`
- Create: `invoice-core/src/cloud_client.rs`
- Create: `invoice-core/tests/cloud_client_tests.rs`

**Interfaces:**
- Consumes: Task 1 DTOs in `invoice-core/src/models.rs`.
- Produces in `invoice-core/src/cloud_client.rs`:
  - `pub struct InvoiceCloudClient`
  - `pub fn new(base_url: impl Into<String>, token: Option<String>) -> Result<Self, String>` (normalizes trailing slash, enforces `http://localhost`/`127.0.0.1` for tests or `https://` for remote URLs)
  - `pub fn set_token(&mut self, token: Option<String>)` / `pub fn base_url(&self) -> &str`
  - Methods covering every API endpoint in Spec §5.4:
    `health(&self) -> Result<CloudHealthResponse, String>`,
    `login(&mut self, username: &str, pin: &str) -> Result<LoginResponse, String>`,
    `me(&self) -> Result<CloudUserProfile, String>`,
    `change_pin(&self, target_user_id: Option<i64>, current_pin: Option<&str>, new_pin: &str) -> Result<(), String>`,
    `list_users(&self) -> Result<Vec<CloudUserProfile>, String>`,
    `create_user(&self, input: &CreateUserInput) -> Result<CloudUserProfile, String>`,
    `delete_user(&self, id: i64) -> Result<(), String>`,
    `get_invoices(&self, invoice_type: Option<&str>, status: Option<&str>, year: Option<&str>, search: Option<&str>, page: usize, page_size: usize) -> Result<PaginatedInvoices, String>`,
    `get_invoice_detail(&self, id: i64) -> Result<InvoiceRow, String>`,
    `get_invoice_years(&self) -> Result<Vec<String>, String>`,
    `get_next_invoice_no(&self, invoice_type: &str, year: i32, month: u32) -> Result<String, String>`,
    `create_invoice(&self, payload: &InvoiceInput) -> Result<InvoiceRow, String>`,
    `update_invoice(&self, id: i64, payload: &InvoiceInput) -> Result<InvoiceRow, String>`,
    `set_invoice_status(&self, id: i64, status: &str) -> Result<InvoiceRow, String>`,
    `delete_invoice(&self, id: i64) -> Result<(), String>`,
    `get_holds(&self) -> Result<Vec<InvoiceHoldRow>, String>`,
    `save_hold(&self, payload: &InvoiceHoldInput) -> Result<InvoiceHoldRow, String>`,
    `delete_hold(&self, id: i64) -> Result<(), String>`,
    `get_catalog(&self, item_type: Option<&str>) -> Result<Vec<InvoiceCatalogItemRow>, String>`,
    `save_catalog_item(&self, payload: &InvoiceCatalogItemInput) -> Result<InvoiceCatalogItemRow, String>`,
    `delete_catalog_item(&self, id: i64) -> Result<(), String>`,
    `get_banks(&self) -> Result<Vec<InvoiceBankAccountRow>, String>`,
    `save_bank(&self, payload: &InvoiceBankAccountInput) -> Result<InvoiceBankAccountRow, String>`,
    `delete_bank(&self, id: i64) -> Result<(), String>`,
    `get_settings(&self) -> Result<CloudSettingsResponse, String>`,
    `update_settings(&self, payload: &UpdateInvoiceSettingsInput) -> Result<CloudSettingsResponse, String>`,
    `upload_asset(&self, kind: &str, mime_type: &str, data_base64: &str) -> Result<CloudSettingsResponse, String>`,
    `delete_asset(&self, kind: &str) -> Result<CloudSettingsResponse, String>`,
    `import_migration(&self, payload: &MigrationPayload) -> Result<MigrationReport, String>`

- [ ] **Step 1: Add `reqwest` (`rustls-tls`) to `invoice-core/Cargo.toml` and define missing Cloud DTOs in `models.rs`**

Add `reqwest = { version = "0.12", default-features = false, features = ["blocking", "json", "rustls-tls"] }` to `invoice-core/Cargo.toml`. Define `CloudHealthResponse`, `CloudUserProfile`, `LoginResponse`, `CreateUserInput`, `ChangePinInput`, `CloudSettingsResponse` (wrapping `InvoiceSettingsPayload` + `business_name`, `business_address`, `contact_number`), `UpdateInvoiceSettingsInput`, `MigrationUserRow`, `MigrationSequenceRow`, `MigrationAssetRow`, `MigrationPayload`, and `MigrationReport` in `invoice-core/src/models.rs`.

- [ ] **Step 2: Write failing integration test `invoice-core/tests/cloud_client_tests.rs`**

Spawn a lightweight `std::net::TcpListener` mock server asserting:
1. `InvoiceCloudClient::new("http://example.com", None)` rejects non-HTTPS non-localhost URLs.
2. `login("admin", "123456")` sends `POST /api/auth/login` with JSON `{ username, pin }`, stores the returned token internally, and attaches `Authorization: Bearer <token>` on subsequent `get_next_invoice_no("room", 2026, 12)`.
3. HTTP `409` `{ "error": "Nomor invoice sudah digunakan." }` surfaces cleanly as `Err("Nomor invoice sudah digunakan.")`, and connection failure produces a clear Indonesian network error message.

- [ ] **Step 3: Run test to verify it fails**

Run: `cargo test --manifest-path invoice-core/Cargo.toml --test cloud_client_tests`
Expected: FAIL because `cloud_client` does not exist yet.

- [ ] **Step 4: Implement `InvoiceCloudClient` in `invoice-core/src/cloud_client.rs`**

Use `reqwest::blocking::Client::builder().timeout(Duration::from_secs(20)).build()`, attach `Authorization: Bearer ...` when `token` is `Some`, parse `{ "error": "..." }` from non-2xx responses, and translate transport timeouts/connect failures into Indonesian user-friendly messages.

- [ ] **Step 5: Run tests to verify pass**

Run: `cargo test --manifest-path invoice-core/Cargo.toml`
Expected: PASS (all unit and `cloud_client_tests` green).

- [ ] **Step 6: Commit**

```bash
git add invoice-core/
git commit -m "feat(invoice-core): add rustls-backed InvoiceCloudClient and cloud DTOs"
```

---

### Task 3: Scaffold `invoice-cloud` (Cloudflare Workers + D1 Schema + Health Check)

**Files:**
- Create: `invoice-cloud/package.json`
- Create: `invoice-cloud/tsconfig.json`
- Create: `invoice-cloud/wrangler.jsonc`
- Create: `invoice-cloud/vitest.config.ts`
- Create: `invoice-cloud/migrations/0001_init.sql`
- Create: `invoice-cloud/src/types.ts`
- Create: `invoice-cloud/src/time.ts`
- Create: `invoice-cloud/src/index.ts`
- Test: `invoice-cloud/test/health.test.ts`

**Interfaces:**
- Produces:
  - D1 schema in `migrations/0001_init.sql` (all 9 tables & indexes from Spec §5.2).
  - `Env` interface (`DB: D1Database`, `JWT_SECRET: string`) and `AppError` (`status`, `message`) in `src/types.ts`.
  - `nowWita(): string` (`UTC+8`, `YYYY-MM-DD HH:MM:SS`) and `isValidIsoDate(raw: string): boolean` in `src/time.ts`.
  - Hono app export in `src/index.ts` with `GET /api/health` and global `onError` returning `{ error: string }`.

- [ ] **Step 1: Initialize `invoice-cloud/` config files (`package.json`, `tsconfig.json`, `wrangler.jsonc`, `vitest.config.ts`) and install npm devDependencies**

Include `hono` in dependencies and `wrangler`, `vitest`, `@cloudflare/vitest-pool-workers`, `@cloudflare/workers-types`, `typescript` in devDependencies. Configure `wrangler.jsonc` with `name: "anda-invoice-cloud"`, `compatibility_date: "2026-01-01"`, `compatibility_flags: ["nodejs_compat"]`, and D1 binding `DB` (`database_name: "anda-invoice-db"`, `migrations_dir: "migrations"`). Run `npm install` inside `invoice-cloud/`.

- [ ] **Step 2: Write `invoice-cloud/migrations/0001_init.sql`**

Create the 9 tables (`users` with `token_version INTEGER NOT NULL DEFAULT 1`, `invoice_settings`, `invoice_assets`, `invoices`, `invoice_items`, `invoice_sequences`, `invoice_holds`, `invoice_catalog_items`, `invoice_bank_accounts`) and indexes (`idx_inv_issue_date`, `idx_inv_type`, `idx_inv_status`, `idx_inv_bill_to`, `idx_inv_items_invoice`) matching Spec §5.2.

- [ ] **Step 3: Write failing test `invoice-cloud/test/health.test.ts`**

Test that `GET /api/health` returns `200` `{ ok: true, service: "anda-invoice-cloud" }`, confirms D1 tables from `0001_init.sql` exist, and verifies unknown routes return JSON `404` `{ error: "..." }`.

- [ ] **Step 4: Run test to verify it fails**

Run: `npm --prefix invoice-cloud test`
Expected: FAIL because `src/index.ts` and `src/time.ts` do not exist yet.

- [ ] **Step 5: Implement `src/types.ts`, `src/time.ts`, and `src/index.ts`**

Implement `nowWita()` by offsetting `Date.now()` by `+8 * 3600_000` and formatting `YYYY-MM-DD HH:MM:SS` in UTC components. Wire `GET /api/health` (`SELECT 1` on `env.DB`) and global JSON error handler in `src/index.ts`.

- [ ] **Step 6: Run test to verify pass**

Run: `npm --prefix invoice-cloud test`
Expected: PASS (`health.test.ts` green).

- [ ] **Step 7: Commit**

```bash
git add invoice-cloud/
git commit -m "feat(invoice-cloud): scaffold Cloudflare Worker, D1 schema, and health endpoint"
```

---

### Task 4: Implement Worker Auth (`PBKDF2-HMAC-SHA512` Parity + `HMAC-SHA256` Session + Users CRUD)

**Files:**
- Create: `invoice-cloud/src/auth.ts`
- Create: `invoice-cloud/src/routes/auth.ts`
- Modify: `invoice-cloud/src/index.ts`
- Test: `invoice-cloud/test/auth.test.ts`

**Interfaces:**
- Consumes: `Env`, `AppError` from `src/types.ts`; `nowWita()` from `src/time.ts`.
- Produces in `src/auth.ts`:
  - `generateSalt(): string` (16 random bytes -> 32 lowercase hex chars)
  - `hashPin(pin: string, salt: string): Promise<string>` (`PBKDF2` SHA-512, `10_000` iterations, `512` bits, UTF-8 salt bytes -> 128 lowercase hex chars)
  - `verifyPin(pin: string, salt: string, expectedHash: string): Promise<boolean>` (constant-time XOR check)
  - `signSessionToken(user: { username: string; role: 'admin' | 'staff'; token_version: number }, secret: string): Promise<string>` (`exp = iat + 2_592_000`)
  - `verifySessionToken(token: string, secret: string): Promise<TokenPayload>`
  - `ensureDefaultUsersSeeded(db: D1Database): Promise<void>` (seeds `admin`/`123456` and `staff`/`1234` only when `SELECT COUNT(*) FROM users` is `0`)
  - `requireAuth` & `requireAdmin` Hono middlewares (checks signature, expiry, user existence in D1, and `payload.tv === user.token_version`)

- [ ] **Step 1: Write failing test `invoice-cloud/test/auth.test.ts`**

Test:
1. Exact Rust compatibility vector: `hashPin("123456", "1b90e03b2784cb3ce769aed861872e45") === "435fa6d6175c000396e8b7c618dbe9c87f9f32d5d6a977b34eba183f777400ef5b634c527a512e0b258fa75bf9e4073b318cb96eaef29c3685cd0b081c3de76d"`.
2. `POST /api/auth/login` auto-seeds default `admin`/`staff` on fresh D1, rejects wrong PIN with `401`, returns `{ token, user }` on valid login.
3. Role guards: `staff` receives `403` on `GET/POST/DELETE /api/auth/users`; `admin` can create & delete a staff user, cannot delete self or last admin.
4. Token revocation: after `PUT /api/auth/change-pin` (or user deletion), the old Bearer token fails `GET /api/auth/me` with `401`, while logging in with the new PIN succeeds.

- [ ] **Step 2: Run test to verify it fails**

Run: `npm --prefix invoice-cloud test -- test/auth.test.ts`
Expected: FAIL because `src/auth.ts` and `src/routes/auth.ts` do not exist yet.

- [ ] **Step 3: Implement `invoice-cloud/src/auth.ts` and `invoice-cloud/src/routes/auth.ts` and mount in `src/index.ts`**

Follow exact `src-tauri/src/auth.rs` validation & error rules (non-empty username, PIN min 4 chars, constant-time compare, `token_version = token_version + 1` on PIN change, prevent deleting own account or last admin). Mount under `/api/auth` in `src/index.ts`.

- [ ] **Step 4: Run test to verify pass**

Run: `npm --prefix invoice-cloud test`
Expected: PASS (`auth.test.ts` and `health.test.ts` green).

- [ ] **Step 5: Commit**

```bash
git add invoice-cloud/src/
git add invoice-cloud/test/auth.test.ts
git commit -m "feat(invoice-cloud): add PBKDF2-SHA512 auth, HMAC-SHA256 sessions, and user routes"
```

---

### Task 5: Implement Worker Invoices, Atomic Sequence Generator & Calculation Parity

**Files:**
- Create: `invoice-cloud/src/sequence.ts`
- Create: `invoice-cloud/src/calculator.ts`
- Create: `invoice-cloud/src/routes/invoices.ts`
- Modify: `invoice-cloud/src/index.ts`
- Test: `invoice-cloud/test/invoices.test.ts`

**Interfaces:**
- Consumes: `requireAuth`, `requireAdmin` from `src/auth.ts`; `nowWita`, `isValidIsoDate` from `src/time.ts`; `Env`, `AppError` from `src/types.ts`.
- Produces:
  - `src/sequence.ts`: `romanMonth(month: number): string`, `invoiceTypeCode(type: string): string`, `parseSeqAndYearFromInvoiceNo(no: string, type: string): { seq: number; year: number } | null`, `formatInvoiceNo(type: string, month: number, year: number, seq: number): string`, `computeNextInvoiceSequence(db: D1Database, type: string, year: number): Promise<number>`
  - `src/calculator.ts`: `computeInvoiceTotals(input)` returning exact same fields, rounding (`Math.round`), validation errors, and `status` (`unpaid` | `dp` | `paid`) as `invoice-core::calculator::compute_invoice_totals`
  - `src/routes/invoices.ts`: `GET /`, `GET /years`, `GET /next-no`, `GET /:id`, `POST /` (with `env.DB.batch` + up to 5 retries on auto-number `UNIQUE` collision, manual `409` conflict without advancing sequence), `PUT /:id` (rejects `void`, locks `invoice_no` & `invoice_type`), `PATCH /:id/status` (`admin` only), `DELETE /:id` (`admin` only).

- [ ] **Step 1: Write failing test `invoice-cloud/test/invoices.test.ts`**

Test:
1. Auto-numbering generates `INV/ABR-RM/XII/2026/001`, increments monotonically even after deleting `002` (`003`), keeps `INV/ABR-RST/...` independent (`001`), and continues past legacy `INV/KMR/XII/2026/005` -> `INV/ABR-RM/XII/2026/006` even when `invoice_sequences` row is missing.
2. Manual duplicate `invoice_no` (case-insensitive) returns `409` without advancing `invoice_sequences` (`getNextNo` stays unchanged).
3. Room (`Qty * Nights * Price`) & Resto (`Qty * Days? * Price`) calculations, discount `%`/`amount`, optional tax, DP, status `unpaid`/`dp`/`paid`, and boundary rejections (`>25` items, negative DP, check-out < check-in, missing room nights).
4. `PUT /api/invoices/:id` locks `invoice_no`/`invoice_type`, updates items cleanly, blocks editing when `void`; `PATCH /:id/status` and `DELETE /:id` return `403` for `staff` and succeed for `admin`.
5. Pagination (`page`, `pageSize`), `search` across `invoice_no`/`bill_to`, and status summary counters (`unpaid_count`, `dp_count`, `paid_count`, `void_count`).

- [ ] **Step 2: Run test to verify it fails**

Run: `npm --prefix invoice-cloud test -- test/invoices.test.ts`
Expected: FAIL because `sequence.ts`, `calculator.ts`, and `routes/invoices.ts` do not exist yet.

- [ ] **Step 3: Implement `sequence.ts`, `calculator.ts`, and `routes/invoices.ts` and mount at `/api/invoices`**

On `POST /api/invoices`: read default settings/bank fallbacks from `invoice_settings` & `invoice_bank_accounts` when omitted; generate `last_insert_rowid()`-safe `invoices` + `invoice_items` inserts + `invoice_sequences` upsert inside `env.DB.batch([...])` (using a generated `id` or querying `last_row_id` / sequential batch insert via `SELECT COALESCE(MAX(id),0)+1` or two-step atomic batch with rollback cleanup on `UNIQUE` retry). Specifically: for `invoice_items`, using explicit `INSERT INTO invoice_items (invoice_id, ...) SELECT id, ... FROM invoices WHERE invoice_no = ?1` inside the same `DB.batch()` guarantees single-roundtrip atomicity with zero orphan rows! If auto-numbering fails with `UNIQUE` on `invoices.invoice_no`, retry up to 5 times; if manual `invoice_no` fails `UNIQUE`, throw `409`.

- [ ] **Step 4: Run tests to verify pass**

Run: `npm --prefix invoice-cloud test`
Expected: PASS (`invoices.test.ts` and prior suites green).

- [ ] **Step 5: Commit**

```bash
git add invoice-cloud/src/ invoice-cloud/test/invoices.test.ts
git commit -m "feat(invoice-cloud): add atomic invoice numbering, calculation parity, and CRUD routes"
```

---

### Task 6: Implement Worker Holds, Catalog, Bank Accounts, Settings & Assets Routes

**Files:**
- Create: `invoice-cloud/src/routes/auxiliary.ts`
- Modify: `invoice-cloud/src/index.ts`
- Test: `invoice-cloud/test/auxiliary.test.ts`

**Interfaces:**
- Consumes: `requireAuth`, `requireAdmin` from `src/auth.ts`; `nowWita` from `src/time.ts`; `Env`, `AppError` from `src/types.ts`.
- Produces routes mounted in `src/index.ts`:
  - `/api/holds`: `GET /`, `POST /`, `PUT /:id`, `DELETE /:id`
  - `/api/catalog`: `GET /` (`?itemType=`), `POST /` (upsert by `(item_type, name)` or update by `id`), `DELETE /:id`
  - `/api/banks`: `GET /`, `POST /` (atomic `is_default` reset + upsert in `DB.batch`), `DELETE /:id`
  - `/api/settings`: `GET /`, `PUT /` (`admin` only; updates `businessName`, `businessAddress`, `contactNumber`, `invBankName`, `invBankAccountName`, `invBankAccountNumber`, `invPaymentNote`, `invDefaultTaxRate`, `invIssuedCity`, `invSignerName`, `invSignerTitle`, `invSignatureMode` and syncs default bank), `PUT /assets/:kind` (`admin` only; `kind` in `logo|signature`; PNG/JPEG magic bytes + decoded size `<= 512_000` bytes), `DELETE /assets/:kind` (`admin` only).

- [ ] **Step 1: Write failing test `invoice-cloud/test/auxiliary.test.ts`**

Test:
1. Holds CRUD (`staff` & `admin`).
2. Catalog item upsert (case-insensitive name update) and filter by `itemType`.
3. Bank account upsert & switching `is_default` clears `is_default` on other accounts.
4. `GET /api/settings` returns default values when empty; `PUT /api/settings` rejects `staff` (`403`) and updates `businessName`/`businessAddress`/`contactNumber` + invoice settings for `admin`.
5. `PUT /api/settings/assets/logo` rejects `> 512_000` decoded bytes (`413`), rejects fake/non-PNG/JPEG base64 (`400`), accepts valid 1x1 PNG (`200`) and embeds `data:image/png;base64,...` in `GET /api/settings`, and `DELETE /api/settings/assets/logo` clears it (`has_custom_logo === false`).

- [ ] **Step 2: Run test to verify it fails**

Run: `npm --prefix invoice-cloud test -- test/auxiliary.test.ts`
Expected: FAIL because `src/routes/auxiliary.ts` does not exist yet.

- [ ] **Step 3: Implement `invoice-cloud/src/routes/auxiliary.ts` and mount routes in `src/index.ts`**

Implement decoded-base64 magic-byte detection (`89 50 4E 47 0D 0A 1A 0A` for `image/png`, `FF D8 FF` for `image/jpeg`), strict `<= 512_000` byte cap, and clean Indonesian validation messages matching `commands.rs` / `db.rs`.

- [ ] **Step 4: Run tests to verify pass**

Run: `npm --prefix invoice-cloud test`
Expected: PASS (`auxiliary.test.ts` and all prior tests green).

- [ ] **Step 5: Commit**

```bash
git add invoice-cloud/src/ invoice-cloud/test/auxiliary.test.ts
git commit -m "feat(invoice-cloud): add holds, catalog, bank accounts, settings, and asset routes"
```

---

### Task 7: Implement Idempotent Migration Endpoint (`POST /api/migration/import`) & Deploy Guide

**Files:**
- Create: `invoice-cloud/src/routes/migration.ts`
- Modify: `invoice-cloud/src/index.ts`
- Create: `invoice-cloud/README.md`
- Test: `invoice-cloud/test/migration.test.ts`

**Interfaces:**
- Consumes: `requireAdmin` from `src/auth.ts`; `parseSeqAndYearFromInvoiceNo` from `src/sequence.ts`; `computeInvoiceTotals` from `src/calculator.ts`; asset validator helper from `src/routes/auxiliary.ts`.
- Produces: `POST /api/migration/import` (`admin` only) accepting `MigrationPayload` (`users`, `settings`, `assets`, `catalog_items`, `bank_accounts`, `sequences`, `invoices`, `holds`, optional flags `overwrite_settings?: boolean`, `overwrite_assets?: boolean`) and returning `MigrationReport` (`inserted`, `skipped`, `warnings`).

- [ ] **Step 1: Write failing test `invoice-cloud/test/migration.test.ts`**

Test:
1. Non-admin (`staff`) receives `403` on `POST /api/migration/import`.
2. Importing a full desktop bundle inserts users (preserving their PBKDF2 `pin_hash` & `salt` so they can immediately `POST /api/auth/login` with their desktop PIN!), settings, valid PNG logo, catalog items, bank accounts, invoices + items (including a legacy `INV/KMR/XII/2026/004` invoice), sequences, and holds; an oversized `> 512_000` byte signature asset in the bundle produces a warning and is skipped without failing the rest of the migration.
3. Re-running `POST /api/migration/import` a second time (after changing a cloud user's PIN and advancing a sequence) inserts `0` duplicate invoices/holds/catalog/banks, skips existing `invoice_no` (case-insensitive), keeps the higher `last_seq` in `invoice_sequences`, and does not clobber the updated cloud user PIN.

- [ ] **Step 2: Run test to verify it fails**

Run: `npm --prefix invoice-cloud test -- test/migration.test.ts`
Expected: FAIL because `src/routes/migration.ts` does not exist yet.

- [ ] **Step 3: Implement `invoice-cloud/src/routes/migration.ts`, mount at `/api/migration`, and write `invoice-cloud/README.md`**

In `migration.ts`, process each entity group idempotently per Spec §5.6.2 (`invoices` recomputed/validated or inserted atomically via `DB.batch` with `invoice_items`, skipping existing `invoice_no COLLATE NOCASE`; `invoice_sequences` updated with `MAX(last_seq, excluded.last_seq)`). In `invoice-cloud/README.md`, document exact setup & deploy steps (`npx wrangler login`, `npx wrangler d1 create anda-invoice-db`, setting `database_id` in `wrangler.jsonc`, `npx wrangler d1 migrations apply anda-invoice-db --remote`, `npx wrangler secret put JWT_SECRET`, `npx wrangler deploy`).

- [ ] **Step 4: Run full Stage 1 verification across all workspaces**

Run:
```bash
npm --prefix invoice-cloud test && \
npx --prefix invoice-cloud tsc --noEmit && \
cargo test --manifest-path invoice-core/Cargo.toml && \
cargo test --manifest-path src-tauri/Cargo.toml
```
Expected: PASS (`0` errors, `0` failed tests across Worker, TypeScript check, `invoice-core`, and `src-tauri`).

- [ ] **Step 5: Commit**

```bash
git add invoice-cloud/
git commit -m "feat(invoice-cloud): add idempotent 1-click migration endpoint and deploy guide"
```

---

## Self-Review Results (Verified Against Spec)

- **Spec Coverage:** Covers Stage 1 from Spec §2, §3, §5.1–§5.4, §5.6.2, and §6 (Stage 1). Stage 2 (`invoice-android`) and Stage 3 (`src-tauri` Cloud Mode UI & Desktop 1-Click Migration UI) will be planned in their own focused plans immediately after Stage 1 passes & deploys to `*.workers.dev`.
- **Type & Interface Consistency:** `InvoiceCloudClient` methods, `MigrationPayload`/`MigrationReport`, `CloudSettingsResponse`, `PBKDF2` parameters (`10_000` iters, UTF-8 salt, SHA-512), and WITA timestamps match identically across `invoice-core` and `invoice-cloud`.
- **Review Focus Pinned:** Every item in Review Focus has an explicit test in Tasks 4–7.
