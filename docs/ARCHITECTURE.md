# Arsitektur, API, dan Model Data: Anda ERP

## 1. Gambaran Sistem

```mermaid
flowchart LR
    A["Desktop (Tauri Webview)"] -->|"IPC Commands (JSON)"| B["src-tauri & Modul Bisnis Lokal"]
    B -->|"rusqlite (WAL Mode)"| D[("SQLite Lokal (16 Tabel)")]
    B -->|"calamine & umya"| E["File Excel (.xlsx) & Arsip Fisik"]
    B -->|"invoice-core"| C["Kalkulator & Renderer SVG/PDF"]
    B -->|"InvoiceCloudClient (HTTPS)"| W["invoice-cloud (Cloudflare Workers + Hono)"]
    M["invoice-android (Anda Invoice)"] -->|"invoice-core + HTTPS"| W
    W -->|"D1 SQLite (9 Tabel)"| D1[("Cloudflare D1")]
```

Aplikasi desktop menggunakan arsitektur Tauri v2 (`src-tauri` + frontend HTML5, CSS, Vanilla JS). Seluruh modul inti ERP (Pajak Daerah, Form 1 Dinas Pariwisata, Buku Besar, Impor Excel, Audit Target Solver, dan Sertifikat Training) beroperasi 100% lokal di atas basis data SQLite (`rusqlite`, mode WAL).

Untuk modul Invoice (`FEAT-11`), logika perhitungan, penomoran, rendering SVG/PDF A4 Portrait, dan klien HTTP `InvoiceCloudClient` berada pada pustaka bersama `invoice-core/`. Saat pengaturan lokal `invCloudEnabled` bernilai `"0"` (bawaan), tab Invoice desktop membaca dan menulis ke SQLite lokal. Saat `invCloudEnabled` bernilai `"1"` (Mode Cloud), perintah Invoice desktop dan aplikasi pendamping Android (`invoice-android/`) berkomunikasi lewat HTTPS ke backend serverless `invoice-cloud/` (Cloudflare Workers + D1). Dalam Mode Cloud, token sesi Bearer disimpan hanya di memori `AppState.cloud_session` pada desktop (`CONFIG_FILE_NAME` pada Android), seluruh kegagalan jaringan ditolak langsung tanpa fallback ke SQLite lokal, dan respons HTTP `401` otomatis membersihkan sesi Cloud.

---

## 2. Konfigurasi Lingkungan & Penyimpanan

Aplikasi menggunakan direktori data lokal terstandarisasi dan binding layanan Cloud berikut:

| Parameter | Jalur / Nilai Default | Kegunaan |
| :--- | :--- | :--- |
| **Lokasi Database Desktop** | `com.andabungalows.erp/laporan_bapenda.sqlite` | Berkas database SQLite utama (16 tabel) |
| **Direktori Arsip** | `com.andabungalows.erp/arsip_excel/` | Salinan fisik berkas spreadsheet yang diimpor |
| **Aset Sertifikat & Invoice Lokal** | `com.andabungalows.erp/cert_assets/` | Gambar PNG/JPEG kustom untuk logo dan tanda tangan digital lokal |
| **Mode SQLite** | `PRAGMA journal_mode=WAL` | Menjamin konkurensi baca-tulis tinggi dan crash-safe |
| **Skema Synchronous** | `PRAGMA synchronous=NORMAL` | Keseimbangan integritas ACID dan kecepatan tulis disk |
| **Konfigurasi Cloud Desktop** | Kunci `invCloudEnabled`, `invCloudUrl` di tabel `settings` | Mengaktifkan Mode Cloud Invoice (`"0"` / `"1"`) dan menyimpan URL Worker |
| **Sesi Cloud Desktop** | `AppState.cloud_session` (memori RAM) | Menyimpan Bearer token sementara, profil `CloudUserProfile`, dan cache `CloudSettingsResponse` |
| **Konfigurasi Cloud Android** | `<app_config_dir>/cloud_config.json` <!-- living-docs-ignore --> | Menyimpan `server_url` dan Bearer token di penyimpanan privat aplikasi Android |
| **Binding & Secret Worker** | `DB` (D1 `anda-invoice-db`), `JWT_SECRET` (Wrangler secret) | Database D1 9 tabel dan kunci penandatangan token HMAC-SHA256 pada `invoice-cloud/` |

---

## 3. Kontrak Tauri IPC Commands

Seluruh pemanggilan dari antarmuka pengguna dilakukan melalui pembungkus `invoke(command, args)`:

| Perintah IPC | Parameter Masukan | Tipe Balikan | Kegunaan |
| :--- | :--- | :--- | :--- |
| `auth_login` | `{ username, pin }` | `UserProfile` | Memvalidasi PIN dan mengembalikan profil pengguna |
| `auth_logout` | `{}` | `()` | Mengosongkan sesi pengguna aktif pada `AppState` backend |
| `auth_list_users` | `{}` | `Vec<UserRow>` | Mengambil daftar akun pengguna terdaftar |
| `auth_create_user` | `{ username, fullName, role, pin }` | `i64` | Membuat akun pengguna baru |
| `auth_delete_user` | `{ targetUserId, currentUserId? }` | `()` | Menghapus akun pengguna selain admin yang sedang login (khusus Admin dari `AppState`) |
| `get_available_months` | `{ unit? }` | `Vec<String>` | Mengambil daftar periode bulan yang memiliki transaksi atau data reservasi kamar |
| `get_tax_recap` | `{ unit, month }` | `TaxRecapReport` | Mengambil data rekapitulasi kalender harian bulanan |
| `get_tourism_report` | `{ unit, month, roomCapacity? }` | `TourismFormReport` | Menghasilkan statistik Form 1 Dinas Pariwisata (4 minggu, occupied/vacant, negara/daerah asal, rata-rata lama tinggal) |
| `export_tourism_report_pdf` | `{ unit, month, roomCapacity?, accommodationType? }` | `String` | Mengekspor laporan Form 1 Pendataan Wisatawan PDF vektor A4 Portrait via dialog simpan berkas |
| `print_report` | `{ title? }` | `()` | Membuka dialog pencetakan sistem A4 Landscape macOS secara aman dan menyinkronkan judul |
| `render_tax_report_svg` | `{ unit, month, includeSignatures }` | `String` | Menghasilkan SVG kanonik A4 Landscape laporan pendapatan & pajak Bapenda |
| `export_tax_report_pdf` | `{ unit, month, includeSignatures }` | `String` | Mengekspor laporan pendapatan PDF vektor A4 Landscape via dialog simpan berkas |
| `set_window_title` | `{ title }` | `()` | Mengubah judul jendela sistem macOS / desktop |
| `get_transactions` | `{ unit, month?, search?, page?, pageSize? }` | `TransactionPage` | Mengambil transaksi dengan paginasi dan filter pencarian |
| `get_room_reservations` | `{ unit?, month?, search?, page?, pageSize? }` | `PaginatedRoomReservations` | Mengambil data rincian reservasi kamar 13 kolom dengan paginasi, filter pencarian, dan ringkasan metrik |
| `add_transaction` | `{ unit, date, amount, description? }` | `i64` | Menyimpan transaksi manual baru |
| `update_transaction` | `{ id, unit, date, amount, description? }` | `()` | Memperbarui transaksi yang sudah ada (khusus Admin) dan menyinkronkan reservasi terkait beserta nilai `rate` |
| `delete_transaction` | `{ id }` | `()` | Menghapus baris transaksi tertentu beserta reservasi terkait (khusus Admin) |
| `update_room_reservation` | `{ payload }` | `()` | Memperbarui rincian reservasi 13 kolom secara atomik dan menyinkronkan transaksi terkait (khusus Admin) |
| `delete_room_reservation` | `{ id }` | `()` | Menghapus rincian reservasi 13 kolom beserta transaksi terkait secara atomik (khusus Admin) |
| `export_room_reservations_excel` | `{ unit?, month? }` | `String` | Mengekspor data reservasi 13 kolom aktif ke berkas `.xlsx` siap impor |
| `get_origin_reference_list` | `{}` | `OriginReferenceList` | Mengambil daftar referensi 60 daerah Indonesia dan ~198 negara dunia untuk autocomplete UI |
| `delete_period_transactions` | `{ unit, startDate, endDate }` | `usize` | Menghapus transaksi dan reservasi dalam rentang tanggal secara atomik (khusus Admin) |
| `clean_duplicate_transactions` | `{ unit? }` | `usize` | Menghapus transaksi bernominal dan tanggal ganda (khusus Admin) |
| `preview_import_file` | `{ filePath, targetUnit }` | `ImportPreview` | Memvalidasi dan melihat sampel data sebelum diimpor |
| `import_excel_file` | `{ filePath, options }` | `ImportResult` | Mengimpor data Excel ke basis data dan menyimpan arsip |
| `download_excel_template` | `{ unit? }` | `String` | Menghasilkan berkas template Excel kosong siap pakai |
| `get_import_logs` | `{ unit? }` | `Vec<ImportLogRow>` | Mengambil riwayat impor berkas fisik |
| `analyze_excel` | `{ filePath }` | `ExcelAnalysis` | Membaca struktur berkas Excel untuk solver audit target |
| `solve_subset` | `{ items, options }` | `SolverResult` | Menjalankan algoritma optimasi subset sum |
| `export_excel` | `{ sourcePath, destinationPath, items, selectedIndices }` | `String` | Menulis solusi kombinasi baris ke kolom E dan F file Excel |
| `get_settings` | `{}` | `SettingsRow` | Mengambil pengaturan profil usaha dan tarif pajak |
| `update_settings` | `{ settings }` | `()` | Memperbarui profil usaha dan tarif pajak |
| `get_storage_info` | `{}` | `StorageInfo` | Mengambil statistik ukuran basis data dan arsip berkas |
| `backup_database_dialog` | `{}` | `String` | Membuka dialog penyimpanan salinan cadangan `.sqlite` |
| `restore_database_dialog` | `{}` | `String` | Memulihkan basis data dari berkas cadangan pengguna (Admin), otomatis mengosongkan sesi lokal & Cloud |
| `get_units` | `{}` | `Vec<UnitRow>` | Mengambil daftar unit usaha aktif |
| `add_unit` | `{ code, name, defaultNpwpd?, defaultAddress? }` | `i64` | Menambah unit usaha baru |
| `update_unit` | `{ id, name, defaultNpwpd?, defaultAddress?, isActive }` | `()` | Memperbarui data unit usaha |
| `get_certificates` | `{ year?, status?, search?, page?, pageSize? }` | `PaginatedCertificates` | Mengambil riwayat sertifikat training dengan filter tahun, status, pencarian, dan paginasi |
| `get_certificate_years` | `{}` | `Vec<String>` | Mengambil daftar tahun terbit sertifikat unik menurun |
| `get_next_certificate_no` | `{ year?, month?, departmentCode? }` | `String` | Menghasilkan pratinjau nomor urut `NNN/ABR-{DEPT}/{ROMAWI}/{TAHUN}` berikutnya |
| `create_certificate` | `{ payload }` | `TrainingCertificateRow` | Memvalidasi, mengalokasikan nomor urut atomik bila otomatis, dan menyimpan sertifikat baru |
| `update_certificate` | `{ id, payload }` | `TrainingCertificateRow` | Memperbarui data sertifikat tersimpan dengan `certificate_no` terkunci pasca terbit dan validasi durasi divisi (khusus Admin) |
| `set_certificate_status` | `{ id, status }` | `TrainingCertificateRow` | Mengubah status sertifikat `active` atau `revoked` (khusus Admin) |
| `delete_certificate` | `{ id }` | `()` | Menghapus permanen rekaman sertifikat (khusus Admin) |
| `preview_certificate_svg` | `{ payload }` | `String` | Menghasilkan dokumen SVG kanonik F4/A4 untuk pratinjau langsung |
| `export_certificate_pdf` | `{ payload }` | `String` | Mengekspor sertifikat PDF vektor presisi milimeter lewat dialog simpan berkas |
| `export_certificate_png` | `{ payload }` | `String` | Mengekspor gambar PNG resolusi 300 DPI lewat dialog simpan berkas |
| `get_certificate_settings` | `{}` | `CertificateSettingsPayload` | Mengambil pengaturan penandatangan bawaan, kota terbit, template kalimat, kertas, dan URI aset |
| `update_certificate_settings` | `{ signerName, signerTitle, programName, paperSize, showSignature, issuedCity?, bodyTemplate? }` | `CertificateSettingsPayload` | Menyimpan pengaturan default sertifikat (khusus Admin) |
| `upload_certificate_asset` | `{ kind }` | `CertificateSettingsPayload` | Memvalidasi magic byte/ukuran dan mengunggah aset PNG/JPEG `logo` atau `signature` (khusus Admin) |
| `clear_certificate_asset` | `{ kind }` | `CertificateSettingsPayload` | Menghapus aset kustom dan kembali ke logo bawaan / tanda tangan basah (khusus Admin) |
| `print_certificate` | `{ title? }` | `()` | Membuka dialog pencetakan sistem landscape tanpa margin (borderless) untuk sertifikat |
| `get_departments` | `{}` | `Vec<DepartmentRow>` | Mengambil daftar departemen hospitality beserta deskripsi program dan daftar kompetensinya |
| `save_department` | `{ payload }` | `DepartmentRow` | Menambah atau memperbarui data departemen hospitality (khusus Admin) |
| `delete_department` | `{ id }` | `()` | Menghapus departemen hospitality dari database (khusus Admin) |
| `get_program_types` | `{}` | `Vec<ProgramTypeRow>` | Mengambil daftar jenis program pelatihan beserta durasi standarnya |
| `save_program_type` | `{ payload }` | `ProgramTypeRow` | Menambah atau memperbarui jenis program sertifikat (khusus Admin) |
| `delete_program_type` | `{ id }` | `()` | Menghapus jenis program sertifikat dari database (khusus Admin) |
| `get_invoices` | `{ invoiceType?, status?, year?, search?, page?, pageSize? }` | `PaginatedInvoices` | Mengambil riwayat invoice kamar/resto beserta rincian item, ringkasan status, filter, dan paginasi |
| `get_invoice_detail` | `{ id }` | `InvoiceRow` | Mengambil detail 1 invoice beserta daftar itemnya |
| `get_invoice_years` | `{}` | `Vec<String>` | Mengambil daftar tahun terbit invoice unik menurun |
| `get_next_invoice_no` | `{ invoiceType, year?, month? }` | `String` | Menghasilkan pratinjau nomor urut `INV/{ABR-RM|ABR-RST}/{ROMAWI}/{TAHUN}/{NNN}` berikutnya |
| `create_invoice` | `{ payload }` | `InvoiceRow` | Memvalidasi hitungan, mengunci snapshot rekening/pengaturan, dan menyimpan invoice beserta item atomik |
| `update_invoice` | `{ id, payload }` | `InvoiceRow` | Memperbarui invoice aktif (item, Qty, Nights/Days, diskon, pajak, DP, mode TTD) dengan nomor & tipe terkunci |
| `set_invoice_status` | `{ id, status }` | `InvoiceRow` | Membatalkan (`void`) atau mengaktifkan kembali (`activate`) invoice (khusus Admin) |
| `delete_invoice` | `{ id }` | `()` | Menghapus permanen rekaman invoice beserta item terkait (khusus Admin) |
| `preview_invoice_svg` | `{ payload }` | `String` | Menghasilkan dokumen SVG kanonik A4 Portrait (`210 x 297 mm`) untuk pratinjau langsung |
| `export_invoice_pdf` | `{ payload }` | `String` | Mengekspor invoice PDF vektor A4 Portrait lewat dialog simpan berkas |
| `print_invoice` | `{ title? }` | `()` | Membuka dialog pencetakan sistem A4 Portrait tanpa margin untuk invoice |
| `get_invoice_settings` | `{}` | `InvoiceSettingsPayload` | Mengambil pengaturan rekening bank default, instruksi pembayaran, tarif pajak bawaan, penandatangan, mode TTD, dan URI aset |
| `update_invoice_settings` | `{ bankName, bankAccountName, bankAccountNumber, paymentNote, defaultTaxRate, issuedCity, signerName, signerTitle, signatureMode }` | `InvoiceSettingsPayload` | Memperbarui pengaturan default invoice & rekening bank (khusus Admin) |
| `get_invoice_holds` | `{}` | `Vec<InvoiceHoldRow>` | Mengambil daftar invoice yang ditahan (Hold) dari database lokal |
| `save_invoice_hold` | `{ payload }` | `InvoiceHoldRow` | Menyimpan atau memperbarui draf invoice yang ditahan (Hold) |
| `delete_invoice_hold` | `{ id }` | `()` | Menghapus satu rekaman Hold invoice setelah dilanjutkan atau dibatalkan |
| `get_invoice_catalog_items` | `{ itemType? }` | `Vec<InvoiceCatalogItemRow>` | Mengambil daftar item kamar & resto tersimpan untuk pemilih item |
| `save_invoice_catalog_item` | `{ payload }` | `InvoiceCatalogItemRow` | Menambah atau mengubah item kamar/resto dalam katalog invoice |
| `delete_invoice_catalog_item` | `{ id }` | `()` | Menghapus item dari katalog invoice |
| `get_invoice_bank_accounts` | `{}` | `Vec<InvoiceBankAccountRow>` | Mengambil daftar rekening bank pembayaran yang tersimpan |
| `save_invoice_bank_account` | `{ payload }` | `InvoiceBankAccountRow` | Menambah atau memperbarui rekening bank pembayaran invoice |
| `delete_invoice_bank_account` | `{ id }` | `()` | Menghapus rekening bank pembayaran dari daftar tersimpan |
| `get_invoice_cloud_status` | `{}` | `InvoiceCloudStatus` | Membaca status aktivasi Mode Cloud, URL Worker, status koneksi, dan profil pengguna Cloud |
| `configure_invoice_cloud` | `{ cloudEnabled, cloudUrl }` | `InvoiceCloudStatus` | Mengaktifkan/menonaktifkan Mode Cloud Invoice dan menyimpan URL Worker (khusus Admin) |
| `test_invoice_cloud_connection` | `{ cloudUrl }` | `CloudHealthResponse` | Memeriksa kesehatan endpoint `/api/health` server Cloud sebelum aktivasi atau migrasi |
| `invoice_cloud_login` | `{ username, pin }` | `InvoiceCloudStatus` | Mengautentikasi akun Cloud ke `/api/auth/login` dan menyimpan token hanya di memori |
| `invoice_cloud_logout` | `{}` | `InvoiceCloudStatus` | Menghapus token dan cache sesi Cloud di memori tanpa keluar dari ERP lokal |
| `get_local_invoice_migration_summary` | `{}` | `LocalMigrationSummary` | Menghitung jumlah data invoice lokal dan memeriksa batas ukuran aset <= 512.000 byte (khusus Admin) |
| `migrate_local_invoices_to_cloud` | `{ cloudUrl, username, pin, overwriteSettings, overwriteAssets }` | `MigrationReport` | Mengekspor data invoice lokal, akun, pengaturan, dan aset valid secara idempoten ke `/api/migration/import` (khusus Admin) |
| `backup_invoice_cloud_dialog` | `{}` | `Option<String>` | Mengunduh cadangan JSON seluruh data bisnis Cloud dari `/api/migration/export` tanpa kredensial pengguna ke disk lokal (khusus Admin) |
| `restore_invoice_cloud_dialog` | `{ overwriteSettings, overwriteAssets }` | `Option<MigrationReport>` | Memvalidasi berkas cadangan JSON, mengosongkan `users`, lalu memulihkan secara idempoten ke `/api/migration/import` (khusus Admin) |
| `get_invoice_cloud_settings` | `{}` | `CloudSettingsResponse` | Mengambil profil usaha Cloud, pengaturan default invoice, dan data URI aset logo/TTD dari D1 |
| `update_invoice_cloud_settings` | `{ payload }` | `CloudSettingsResponse` | Memperbarui profil usaha dan default invoice di D1 secara terpisah dari modul lokal (khusus Admin) |
| `upload_invoice_cloud_asset` | `{ kind }` | `Option<CloudSettingsResponse>` | Memilih gambar PNG/JPEG <= 512.000 byte dan mengunggah aset `logo` atau `signature` ke D1 (khusus Admin) |
| `clear_invoice_cloud_asset` | `{ kind }` | `CloudSettingsResponse` | Menghapus aset `logo` atau `signature` di D1 tanpa menyentuh `cert_assets/` lokal (khusus Admin) |
| `invoice_cloud_list_users` | `{}` | `Vec<CloudUserProfile>` | Mengambil daftar akun pengguna Cloud dari D1 (khusus Admin) |
| `invoice_cloud_create_user` | `{ payload }` | `CloudUserProfile` | Membuat akun pengguna baru langsung pada backend Cloud (khusus Admin) |
| `invoice_cloud_delete_user` | `{ id }` | `()` | Menghapus akun pengguna Cloud selain sesi aktif (khusus Admin) |
| `invoice_cloud_change_pin` | `{ targetUserId?, currentPin?, newPin }` | `()` | Mengubah PIN akun Cloud dan menaikkan `token_version` di D1 (terpisah dari PIN ERP lokal) |

### Kontrak REST API `invoice-cloud` (Cloudflare Workers + Hono)

| Kelompok Endpoint | Rute Utama | Autentikasi / Peran | Kegunaan |
| :--- | :--- | :--- | :--- |
| **Kesehatan** | `GET /api/health` | Publik | Memeriksa koneksi `DB` D1 dan mengembalikan versi layanan `anda-invoice-cloud` |
| **Autentikasi & Akun** | `POST /api/auth/login`, `POST /api/auth/logout`, `GET /api/auth/me`, `PUT /api/auth/change-pin`, `GET/POST /api/auth/users`, `DELETE /api/auth/users/:id` | Token Bearer HMAC-SHA256 (`users` CRUD khusus `admin`; auto-seed butuh `ALLOW_DEFAULT_SEED="true"`) | Login PBKDF2-HMAC-SHA512, revokasi token server-side (`/logout` menaikkan `token_version`), validasi `token_version`, ganti PIN, dan kelola akun Cloud |
| **Invoice** | `GET/POST /api/invoices`, `GET /api/invoices/years`, `GET /api/invoices/next-no`, `GET/PUT/DELETE /api/invoices/:id`, `PATCH /api/invoices/:id/status` | Bearer (`PATCH status` & `DELETE` khusus `admin`) | CRUD invoice Kamar/Resto, batas nominal finit `<= 1e15`, pencarian `LIKE ... ESCAPE '\'`, filter/paginasi, dan penomoran atomik `invoice_sequences` |
| **Hold, Katalog & Bank** | `GET/POST/PUT/DELETE /api/holds`, `GET/POST/DELETE /api/catalog`, `GET/POST/DELETE /api/banks` | Bearer (`POST`/`DELETE /api/banks` khusus `admin`) | Antrean Hold, katalog item Kamar/Resto, dan daftar rekening bank |
| **Pengaturan & Aset** | `GET/PUT /api/settings`, `PUT/DELETE /api/settings/assets/:kind` | Bearer (`PUT`/`DELETE` khusus `admin`) | Profil usaha & default invoice Cloud, serta aset base64 PNG/JPEG <= 512.000 byte di `invoice_assets` |
| **Migrasi & Backup** | `GET /api/migration/export`, `POST /api/migration/import` | Bearer + `admin` | Ekspor snapshot backup JSON (tanpa kredensial `users`) dan impor batch idempoten dari desktop ke D1 (batas body 10 MB, batas entri per seksi, validasi `payload_json` hold <= 65.536 byte) |

---

## 4. Model Data Basis Data Lokal (SQLite)

### Tabel `units`
Menyimpan identitas unit usaha bisnis.
```sql
CREATE TABLE IF NOT EXISTS units (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    code TEXT NOT NULL UNIQUE COLLATE NOCASE,
    name TEXT NOT NULL,
    default_npwpd TEXT,
    default_address TEXT,
    is_active INTEGER NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);
```

### Tabel `transactions`
Menyimpan data mentah catatan pendapatan harian.
```sql
CREATE TABLE IF NOT EXISTS transactions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    unit TEXT NOT NULL COLLATE NOCASE,
    date TEXT NOT NULL,
    amount REAL NOT NULL,
    description TEXT,
    category TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime')),
    FOREIGN KEY(unit) REFERENCES units(code)
);
CREATE INDEX IF NOT EXISTS idx_transactions_lookup ON transactions(unit, date);
```

### Tabel `import_logs`
Menyimpan jejak audit riwayat berkas spreadsheet yang diimpor.
```sql
CREATE TABLE IF NOT EXISTS import_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    unit TEXT NOT NULL,
    file_name TEXT NOT NULL,
    file_hash TEXT,
    records_count INTEGER NOT NULL,
    total_amount REAL NOT NULL,
    period TEXT NOT NULL,
    stored_path TEXT NOT NULL,
    imported_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime'))
);
```

### Tabel `settings`
Menyimpan parameter konfigurasi profil wajib pajak dan tarif.
```sql
CREATE TABLE IF NOT EXISTS settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
```

### Tabel `users`
Menyimpan kredensial autentikasi pengguna aplikasi.
```sql
CREATE TABLE IF NOT EXISTS users (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    username TEXT NOT NULL UNIQUE COLLATE NOCASE,
    full_name TEXT NOT NULL,
    role TEXT NOT NULL DEFAULT 'staff',
    salt TEXT NOT NULL,
    pin_hash TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now', 'localtime')),
    last_login TEXT
);
```

### Tabel `login_attempts`
Menyimpan penghitung kegagalan dan batas kunci (*lockout*) percobaan login PIN per pengguna (maksimal 5 percobaan gagal per 900 detik, kunci 900 detik).
```sql
CREATE TABLE IF NOT EXISTS login_attempts (
    scope_key TEXT PRIMARY KEY,
    failed_count INTEGER NOT NULL DEFAULT 0,
    first_failed_at INTEGER NOT NULL,
    locked_until INTEGER NOT NULL DEFAULT 0
);
```

### Tabel `room_reservations`
Menyimpan 13 atribut data terstruktur reservasi kamar tamu untuk modul operasional masa depan.
```sql
CREATE TABLE IF NOT EXISTS room_reservations (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    unit TEXT NOT NULL DEFAULT 'Bungalows',
    transaction_id INTEGER REFERENCES transactions(id) ON DELETE CASCADE,
    date TEXT NOT NULL,
    guest_name TEXT NOT NULL,
    total_person INTEGER,
    booking_number TEXT,
    nationality TEXT,
    room_number TEXT,
    total_rooms INTEGER NOT NULL DEFAULT 1,
    check_in_date TEXT NOT NULL,
    check_out_date TEXT NOT NULL,
    total_nights INTEGER,
    rate REAL,
    total_payment REAL NOT NULL,
    remarks TEXT,
    source_file TEXT,
    created_at DATETIME DEFAULT (datetime('now', 'localtime'))
);
CREATE INDEX IF NOT EXISTS idx_room_res_date ON room_reservations(date);
CREATE INDEX IF NOT EXISTS idx_room_res_checkin ON room_reservations(check_in_date);
CREATE INDEX IF NOT EXISTS idx_room_res_unit_date ON room_reservations(unit, date);
CREATE INDEX IF NOT EXISTS idx_room_res_trans_id ON room_reservations(transaction_id);
```

### Tabel `training_certificates`
Menyimpan riwayat sertifikat training peserta, nomor unik tahunan, kode departemen dan jenis program, kota terbit, snapshot template kalimat, status, dan ukuran kertas.
```sql
CREATE TABLE IF NOT EXISTS training_certificates (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    certificate_no TEXT NOT NULL UNIQUE COLLATE NOCASE,
    recipient_name TEXT NOT NULL,
    duration_text TEXT NOT NULL,
    program_name TEXT NOT NULL DEFAULT 'hospitality training program',
    start_date TEXT NOT NULL,
    end_date TEXT NOT NULL,
    issued_date TEXT NOT NULL,
    department TEXT,
    institution TEXT,
    achievement_text TEXT,
    notes TEXT,
    signer_name TEXT NOT NULL DEFAULT 'Agus Sumardi Wijaya',
    signer_title TEXT NOT NULL DEFAULT 'General Manager',
    paper_size TEXT NOT NULL DEFAULT 'F4' CHECK(paper_size IN ('F4', 'A4')),
    status TEXT NOT NULL DEFAULT 'active' CHECK(status IN ('active', 'revoked')),
    department_code TEXT,
    program_type_code TEXT,
    issued_city TEXT,
    body_template TEXT,
    created_by TEXT,
    created_at DATETIME DEFAULT (datetime('now', 'localtime')),
    updated_at DATETIME DEFAULT (datetime('now', 'localtime'))
);
CREATE INDEX IF NOT EXISTS idx_cert_issued_date ON training_certificates(issued_date);
CREATE INDEX IF NOT EXISTS idx_cert_status ON training_certificates(status);
CREATE INDEX IF NOT EXISTS idx_cert_recipient ON training_certificates(recipient_name);
```

### Tabel `departments`
Menyimpan katalog departemen hospitality yang dapat ditambah, diubah, atau dihapus, lengkap dengan deskripsi program dan daftar kompetensi per departemen.
```sql
CREATE TABLE IF NOT EXISTS departments (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    code TEXT NOT NULL UNIQUE COLLATE NOCASE,
    name TEXT NOT NULL,
    program_description TEXT NOT NULL DEFAULT '',
    competencies TEXT NOT NULL DEFAULT '',
    is_active INTEGER NOT NULL DEFAULT 1,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at DATETIME DEFAULT (datetime('now', 'localtime'))
);
```

### Tabel `program_types`
Menyimpan daftar jenis program sertifikat (mis. OJT, Internship, Workshop) beserta durasi standar dan keterangannya.
```sql
CREATE TABLE IF NOT EXISTS program_types (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    code TEXT NOT NULL UNIQUE COLLATE NOCASE,
    name TEXT NOT NULL,
    default_duration_months INTEGER NOT NULL DEFAULT 3,
    description TEXT NOT NULL DEFAULT '',
    is_active INTEGER NOT NULL DEFAULT 1,
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at DATETIME DEFAULT (datetime('now', 'localtime'))
);
```

### Tabel `certificate_sequences`
Menyimpan batas urutan tertinggi nomor sertifikat per tahun (`last_seq`) secara persisten di SQLite agar penomoran otomatis selalu monoton naik dan tidak pernah menduplikasi atau memakai ulang nomor yang telah terbit.
```sql
CREATE TABLE IF NOT EXISTS certificate_sequences (
    year INTEGER PRIMARY KEY,
    last_seq INTEGER NOT NULL DEFAULT 0
);
```

### Tabel `invoices`, `invoice_items`, dan `invoice_sequences`
Menyimpan dokumen invoice Kamar (`room`) dan Resto (`restaurant`) secara mandiri beserta rincian item tagihan dan urutan nomor tahunan per jenis tanpa memengaruhi tabel `transactions` maupun `room_reservations`.
```sql
CREATE TABLE IF NOT EXISTS invoices (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    invoice_no TEXT NOT NULL UNIQUE COLLATE NOCASE,
    invoice_type TEXT NOT NULL CHECK(invoice_type IN ('room', 'restaurant')),
    bill_to TEXT NOT NULL,
    bill_to_contact TEXT,
    issue_date TEXT NOT NULL,
    payment_due TEXT NOT NULL,
    check_in_date TEXT,
    check_out_date TEXT,
    event_date TEXT,
    discount_type TEXT NOT NULL DEFAULT 'none' CHECK(discount_type IN ('none', 'percent', 'amount')),
    discount_value REAL NOT NULL DEFAULT 0,
    discount_amount REAL NOT NULL DEFAULT 0,
    tax_enabled INTEGER NOT NULL DEFAULT 0,
    tax_rate REAL NOT NULL DEFAULT 10.0,
    tax_amount REAL NOT NULL DEFAULT 0,
    subtotal REAL NOT NULL DEFAULT 0,
    total_amount REAL NOT NULL DEFAULT 0,
    down_payment REAL NOT NULL DEFAULT 0,
    settlement_amount REAL NOT NULL DEFAULT 0,
    balance_due REAL NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'unpaid' CHECK(status IN ('unpaid', 'dp', 'paid', 'void')),
    notes TEXT,
    bank_name TEXT NOT NULL DEFAULT 'Bank BRI',
    bank_account_name TEXT NOT NULL DEFAULT 'Muhammad Syahid Rama',
    bank_account_number TEXT NOT NULL DEFAULT '0191-0109-2262-508',
    payment_note TEXT NOT NULL DEFAULT '',
    issued_city TEXT NOT NULL DEFAULT 'Kuta',
    signer_name TEXT NOT NULL DEFAULT 'Agus Sumardi Wijaya',
    signer_title TEXT NOT NULL DEFAULT 'Manager',
    signature_mode TEXT NOT NULL DEFAULT 'digital' CHECK(signature_mode IN ('digital', 'wet', 'none')),
    created_by TEXT,
    created_at DATETIME DEFAULT (datetime('now', 'localtime')),
    updated_at DATETIME DEFAULT (datetime('now', 'localtime'))
);

CREATE TABLE IF NOT EXISTS invoice_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    invoice_id INTEGER NOT NULL REFERENCES invoices(id) ON DELETE CASCADE,
    sort_order INTEGER NOT NULL DEFAULT 0,
    description TEXT NOT NULL,
    qty REAL NOT NULL DEFAULT 1,
    duration REAL,
    unit_price REAL NOT NULL DEFAULT 0,
    line_total REAL NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS invoice_sequences (
    invoice_type TEXT NOT NULL,
    year INTEGER NOT NULL,
    last_seq INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (invoice_type, year)
);

CREATE TABLE IF NOT EXISTS invoice_holds (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    invoice_type TEXT NOT NULL CHECK(invoice_type IN ('room', 'restaurant')),
    bill_to TEXT NOT NULL DEFAULT '',
    total_amount REAL NOT NULL DEFAULT 0,
    payload_json TEXT NOT NULL,
    created_by TEXT,
    updated_at DATETIME DEFAULT (datetime('now', 'localtime'))
);

CREATE TABLE IF NOT EXISTS invoice_catalog_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    item_type TEXT NOT NULL CHECK(item_type IN ('room', 'restaurant')),
    name TEXT NOT NULL,
    unit_price REAL NOT NULL DEFAULT 0,
    created_at DATETIME DEFAULT (datetime('now', 'localtime')),
    updated_at DATETIME DEFAULT (datetime('now', 'localtime')),
    UNIQUE(item_type, name COLLATE NOCASE)
);

CREATE TABLE IF NOT EXISTS invoice_bank_accounts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    bank_name TEXT NOT NULL,
    account_name TEXT NOT NULL,
    account_number TEXT NOT NULL,
    is_default INTEGER NOT NULL DEFAULT 0,
    created_at DATETIME DEFAULT (datetime('now', 'localtime')),
    updated_at DATETIME DEFAULT (datetime('now', 'localtime')),
    UNIQUE(bank_name COLLATE NOCASE, account_number COLLATE NOCASE)
);
```

### Skema Cloud Cloudflare D1 (`invoice-cloud/migrations/0001_init.sql`, `0002_login_rate_limit.sql`, & `0003_invoice_settlement.sql`, 10 Tabel)
Database D1 hanya menyimpan data terkait modul Invoice dan akun Cloud (tidak menyimpan `transactions`, `room_reservations`, `import_logs`, maupun `training_certificates`). Selain tabel `users` (dengan kolom `token_version` untuk invalidasi token saat ganti PIN), `invoice_settings`, `invoices` (memisahkan `down_payment` dan `settlement_amount`), `invoice_items`, `invoice_sequences`, `invoice_holds`, `invoice_catalog_items`, dan `invoice_bank_accounts` yang strukturnya selaras dengan SQLite lokal, D1 menambahkan tabel `invoice_assets` dan `login_attempts`:
```sql
CREATE TABLE IF NOT EXISTS invoice_assets (
    asset_key TEXT PRIMARY KEY CHECK(asset_key IN ('logo', 'signature')),
    mime_type TEXT NOT NULL,
    data_base64 TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (datetime('now', '+8 hours'))
);

CREATE TABLE IF NOT EXISTS login_attempts (
    scope_key TEXT PRIMARY KEY,
    failed_count INTEGER NOT NULL DEFAULT 0,
    first_failed_at INTEGER NOT NULL,
    locked_until INTEGER NOT NULL DEFAULT 0
);
```

---

## 5. Architectural Decision Records (ADR)

### ADR-01: Pemilihan SQLite C-Native (Mode WAL) Menggantikan In-Memory SQL.js
* **Konteks:** Aplikasi lama berbasis Electron menggunakan `sql.js` <!-- living-docs-ignore --> (WebAssembly/RAM) yang menyimpan seluruh database di memori dan berisiko kehilangan data ketika aplikasi ditutup paksa atau listrik padam.
* **Keputusan:** Menggunakan `rusqlite` terkompilasi langsung ke biner native Rust dengan mode Write-Ahead Logging (`WAL`).
* **Konsekuensi & Trade-off:**
  * Keuntungan: Menjamin ketahanan ACID penuh, pemulihan instan saat crash, mendukung backup online tanpa *lock* pembacaan, dan memangkas penggunaan RAM hingga di bawah 35 MB.
  * Kompromi: Memerlukan kompilator C saat membangun biner aplikasi dari kode sumber.

### ADR-02: Sinkronisasi Judul Jendela, Operasi Cetak Native macOS & Ekspor PDF Vektor
* **Konteks:** Pada macOS WKWebView (Tauri runtime wry), `window.print()` bawaan menyalin tidak terisolasi ke `NSPrintInfo.sharedPrintInfo()`, meninggalkan `frame` `WKPrintingView` bernilai nol (`CGRectZero`), tidak menjaga *guard* terhadap sheet modal yang sedang terbuka, dan mengambil nama PDF bawaan dari `NSWindow.title`. Selain itu, dialog cetak HTML kompleks dengan `overflow-y: auto` dan `beforeprint` IPC dapat memicu beban layout WebKit atau antrean cetak macet.
* **Keputusan:**
  1. Memisahkan aksi **Simpan PDF** (`export_tax_report_pdf` berbasis Rust `svg2pdf` tanpa WKWebView Print Panel) dan **Cetak ke Printer** (`render_tax_report_svg` ke `#report-print-stage` / `printing-report` sebelum `print_report`).
  2. Menangani operasi cetak macOS langsung di `run_print_with_margins()` lewat `window.with_webview()` dengan guard autentikasi, guard konkurensi (`PRINT_IN_FLIGHT`), batas `autoreleasepool` + `objc2::exception::catch`, pengecekan `respondsToSelector:`, pengecekan `attachedSheet` & `NSPrintOperation.currentOperation`, penyalinan `sharedPrintInfo` (orientasi Landscape/Portrait per jenis dokumen, margin, `setHorizontalPagination: Fit`), inisialisasi `view.setFrame(bounds)`, dan mempertahankan `canSpawnSeparateThread = true`. Selain itu membatasi input `solve_subset` maksimal `MAX_SOLVER_ITEMS = 5_000`.
* **Konsekuensi & Trade-off:**
  * Keuntungan: Simpan PDF berlangsung instan (`< 100ms`), dialog cetak macOS tidak macet/hang pada *repeating click*, orientasi `print_invoice` benar-benar Portrait, serta penamaan berkas PDF/CSV tetap bersih otomatis.
  * Kompromi: Pemeliharaan blok `objc2` FFI di `src-tauri/src/commands.rs` khusus target macOS dan penyediaan fungsi `render_tax_report_svg()` di Rust.


### ADR-03: Dual-Write Atomik untuk Ingesti Berkas Reservasi 13 Kolom
* **Konteks:** Diperlukan dukungan format rekap tamu kamar 13 kolom (`Book1.xlsx`) untuk fondasi fitur masa depan tanpa mengubah indikator dan fitur lama (pajak 10%, kalender 31 hari, buku besar mentah, dan format 3 kolom).
* **Keputusan:** Mengimplementasikan pola dual-write atomik di dalam satu transaksi SQLite (`tx`). Berkas 13 kolom memasukkan agregasi pendapatan ke `transactions` sekaligus mencatat rincian 13 atribut ke `room_reservations`. Berkas 3 kolom hanya mengisi `transactions` tanpa membuat baris kosong di tabel reservasi.
* **Konsekuensi & Trade-off:**
  * Keuntungan: Menjamin nol regresi pada seluruh query rekapitulasi pajak dan pembukuan yang ada, sekaligus menyiapkan data terstruktur siap pakai untuk fitur mendatang.
  * Kompromi: Menggandakan jumlah baris yang ditulis saat mengimpor berkas 13 kolom, namun karena SQLite berjalan lokal via mode WAL dan rusqlite, dampak latensi tetap berada di bawah 5 milidetik untuk ribuan baris.

### ADR-04: Format Ganda pada Modul Optimizer Audit Target
* **Konteks:** Berkas input solver acak sebelumnya hanya mendukung berkas 2 kolom dengan penulisan ke kolom E & F. Pada berkas 13 kolom reservasi kamar (`Book1.xlsx`), kolom E & F sudah terisi data `Nationality` dan `Room Number`.
* **Keputusan:** Mendeteksi format berkas secara dinamis. Jika berkas 2 kolom, tetap menulis ke kolom E & F (menjamin kompatibilitas mundur). Jika berkas 13 kolom, tabel pratinjau antarmuka menampilkan 13 kolom lengkap dan ekspor menghasilkan berkas `.xlsx` baru bersih terpisah yang langsung siap pakai dengan struktur template 13 kolom.
* **Konsekuensi & Trade-off:**
  * Keuntungan: Data reservasi 13 kolom tersaji lengkap di antarmuka, berkas ekspor bersih dan mandiri tanpa perlu menimpa berkas sumber, serta langsung kompatibel dengan modul impor.
  * Kompromi: Memerlukan dialog penyimpanan berkas baru (`pick_save_file`) saat pengguna mengekspor hasil format 13 kolom.

### ADR-05: Arsitektur Single-Source-of-Truth SVG dengan Font Terbundel untuk Sertifikat
* **Konteks:** Modul Sertifikat Training (`FEAT-10`) menuntut kesamaan tipografi, warna emas `#C67D24`, logo PNG transparan, dan koordinat milimeter kertas F4 (`330 x 215 mm`) maupun A4 (`297 x 210 mm`) di seluruh jalur keluaran (pratinjau UI, PDF vektor, PNG resolusi tinggi, dan pencetakan sistem) secara luring. Mengandalkan tangkapan layar HTML DOM atau font sistem macOS berisiko menghasilkan pergeseran spasi dan font fallback.
* **Keputusan:** Backend Rust menyusun satu berkas SVG kanonik dalam satuan `mm` via `render_certificate_svg()` dengan logo PNG bawaan dan 5 berkas TTF statis tersemat ke biner (`include_bytes!`) serta disajikan lewat `@font-face` lokal di `src/assets/fonts/`. SVG yang sama diubah menjadi PDF vektor oleh `svg2pdf` (pada skala `96 DPI` ke ukuran halaman milimeter eksak) dan menjadi PNG `300 DPI` oleh `resvg` + `tiny-skia`.
* **Konsekuensi & Trade-off:**
  * Keuntungan: Nol perbedaan tata letak antara pratinjau langsung, PDF cetak, PNG unduhan, dan dialog print sistem; tetap bekerja penuh tanpa internet dan sesuai dengan kebijakan CSP Tauri `default-src 'self'`.
  * Kompromi: Membundel 5 berkas TTF statis dan logo PNG menambah ukuran biner rilis sekitar beberapa ratus kilobyte, namun menjamin presisi cetak permanen lintas versi sistem operasi.

### ADR-06: Sinkronisasi Cloud Khusus Invoice (`invoice-core` + Workers/D1), Penolakan Offline & Isolasi Profil/Akun
* **Konteks:** Modul Invoice perlu diakses bersama antara Desktop Anda ERP dan aplikasi pendamping Android `Anda Invoice` tanpa mengorbankan sifat 100% offline modul ERP lain (Pajak Daerah, Form 1, Ledger, Optimizer, Sertifikat) dan tanpa menimbulkan konflik urutan nomor `INV/ABR-RM`/`INV/ABR-RST` akibat penulisan offline ganda.
* **Keputusan:**
  1. Mengekstrak kalkulasi, penomoran, rendering SVG/PDF A4, dan klien HTTP `InvoiceCloudClient` ke crate bersama `invoice-core/` yang dipakai oleh desktop `src-tauri/` dan aplikasi Android `invoice-android/`.
  2. Menempatkan backend REST di `invoice-cloud/` (Cloudflare Workers + D1, 9 tabel) dengan penomoran atomik sisi server dan aset gambar inline base64 (`invoice_assets`, batas `512.000` byte) tanpa membutuhkan R2.
  3. Saat `invCloudEnabled == "1"` di desktop, seluruh perintah Invoice langsung memanggil Worker dan menolak kegagalan jaringan secara eksplisit tanpa fallback diam-diam ke SQLite lokal; token sesi hanya disimpan di memori `AppState.cloud_session` dan dibersihkan otomatis pada respons `401`.
  4. Memisahkan manajemen Profil Usaha & Aset Cloud di D1 dari `cert_assets/`/`npwpd` lokal, serta memisahkan akun/PIN Cloud dari tabel `users` lokal setelah migrasi awal 1-klik.
* **Konsekuensi & Trade-off:**
  * Keuntungan: Nol konflik penomoran invoice lintas perangkat, modul ERP non-invoice tetap berjalan penuh saat internet mati, migrasi data lokal awal ke Cloud aman dijalankan berulang secara idempoten, dan hasil render PDF identik antara Desktop dan Android.
  * Kompromi: Dalam Mode Cloud, pembuatan/pembaruan invoice di desktop memerlukan koneksi ke Worker Cloudflare; pengguna tetap dapat beralih kembali ke Mode Lokal (`invCloudEnabled = "0"`) kapan saja dari dialog Sinkron Cloud.
---

## 6. Prosedur Operasional & Pemulihan Bencana (Runbook)

### Pencadangan Rutin
1. Buka ikon Pengaturan (roda gigi) di bilah navigasi kanan atas.
2. Buka tab Basis Data & Arsip.
3. Tekan tombol **Cadangkan Database Sekarang**.
4. Pilih lokasi direktori tujuan pada komputer atau media penyimpanan eksternal. File `.sqlite` hasil cadangan berisi seluruh transaksi, unit, pengguna, dan pengaturan dalam kondisi konsisten.

### Pemulihan Data & Batas Input Lokal
1. Buka menu Pengaturan -> Basis Data & Arsip.
2. Tekan tombol **Pulihkan Database**.
3. Pilih berkas salinan `.sqlite` yang valid. Backend memvalidasi file cadangan dalam mode *read-only* (`PRAGMA quick_check`, menolak `TRIGGER`/`VIEW` maupun tabel di luar skema 17 tabel resmi, serta memvalidasi `invCloudUrl`/`invCloudEnabled`).
4. Sistem otomatis membuat salinan darurat berkas aktif dengan akhiran `.pre_restore.bak` sebelum menimpa data lama, kemudian mengosongkan sesi lokal & Cloud sehingga pengguna wajib masuk kembali.
5. Pembacaan `.xlsx`/`.xlsm`/`.xls` pada importer dan optimizer menerapkan inspeksi header ZIP pra-dekompresi (batas file 25 MB, entri 64 MB, total dekompresi 128 MB, rasio kompresi 200x, maks 50.000 baris x 200 kolom) serta menolak nilai numerik non-finit (`Infinity`/`NaN`).
