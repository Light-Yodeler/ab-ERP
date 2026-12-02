# Desain Fitur: Modul Invoice Cloud (Cloudflare D1), Aplikasi Android Rust & Sinkronisasi Desktop

Tanggal: 2026-12-02
Versi target: 2.0.0
Status: Menunggu Persetujuan

---

## 1. Tujuan & Masalah yang Diselesaikan

Pemilik usaha **Anda Bungalows & Anda Restaurant** sering diminta manajemen membuatkan invoice kamar maupun restoran secara mendadak saat sedang berada di luar dan hanya membawa HP Android (tanpa laptop). Selain itu, staf lain juga sesekali menggantikan pembuatan invoice ketika pemilik berhalangan.

Sistem saat ini (`v1.9.0`) hanya berjalan di aplikasi desktop **Anda ERP** dengan database SQLite lokal di laptop. Jika dipindahkan ke VPS sementara milik pengguna yang tersisa beberapa bulan lagi, sistem harus dimigrasi ulang dalam waktu dekat.

Solusi yang dibutuhkan:
- Aplikasi khusus modul **Invoice** di **HP Android** yang dibangun dengan **Rust + Tauri v2** agar hasil render SVG & PDF A4 identik dengan desktop.
- Penyimpanan pusat **gratis permanen tanpa VPS** menggunakan **Cloudflare Workers + D1** pada subdomain HTTPS bawaan `*.workers.dev`.
- **Sinkronisasi dua arah (Opsi B)** antara HP Android dan tab **Invoice** di Anda ERP Desktop sehingga nomor urut (`INV/ABR-RM/{BULAN_ROMAWI}/{TAHUN}/{NNN}` & `INV/ABR-RST/{BULAN_ROMAWI}/{TAHUN}/{NNN}`) serta arsip, antrean Hold, katalog item, rekening bank, dan aset penomoran selalu satu pintu tanpa bentrok.
- **Data ERP inti lainnya tetap 100% lokal/offline** di laptop (Buku Besar, Reservasi, Rekap Pajak 10%, Form 1 Pariwisata, Audit Solver, dan Sertifikat Training).

---

## 2. Goals, Non-Goals & Anti-Goals

### Goals
1. **Backend Cloud Khusus Invoice (`invoice-cloud/`):** Layanan REST JSON API di Cloudflare Workers + D1 (SQLite cloud gratis) yang mengelola autentikasi, penomoran atomik, arsip invoice & item, antrean Hold, katalog item, rekening bank, profil/pengaturan invoice, serta aset logo & tanda tangan.
2. **Core Library Rust Bersama (`invoice-core/`):** Mengekstraksi logika murni modul invoice dari `src-tauri/src/invoice.rs` (model data, validasi, kalkulator tagihan, renderer SVG A4 Portrait, generator PDF vektor `svg2pdf`, font OFL terbundel, logo bawaan, dan HTTP client `InvoiceCloudClient`) agar dipakai bersama oleh **Anda ERP Desktop** dan **Anda Invoice Android**.
3. **Aplikasi Android Mandiri (`invoice-android/`):** Aplikasi Tauri v2 Android (`.apk`, product name `Anda Invoice`, identifier `com.andabungalows.invoice`) khusus modul Invoice dengan antarmuka ramah layar sentuh HP, pratinjau SVG A4 langsung di perangkat, auto-save draf di `localStorage`, ekspor PDF vektor, dan tombol **Bagikan PDF (WhatsApp)** melalui Android Share Sheet.
4. **Sinkronisasi Tab Invoice Desktop (Opsi B):** Menambahkan **Mode Cloud** pada tab Invoice di **Anda ERP Desktop** agar seluruh aksi CRUD invoice, Hold, katalog, rekening bank, pengaturan, dan aset membaca/menulis ke Cloudflare D1 yang sama—sambil tetap mempertahankan mode lokal v1.9.0 saat Mode Cloud belum diaktifkan.
5. **Migrasi Data Awal 1-Klik (`Lokal -> Cloud`):** Menyediakan tombol khusus `admin` di desktop untuk mengunggah data invoice lokal (invoice & item, high-water `invoice_sequences`, Hold, katalog item, rekening bank, profil usaha/pengaturan invoice, aset logo & TTD, serta akun pengguna `users`) ke Cloudflare D1 secara idempoten.

### Non-Goals
- **Bukan aplikasi iOS maupun Web/PWA:** Tidak membuat aplikasi `.ipa` iOS atau UI Web/PWA pada fase ini (pengguna memilih Android saja; desain API REST JSON tetap memungkinkan penambahan Web/PWA di masa depan tanpa mengubah backend).
- **Tidak mengonlinekan modul ERP lain:** Tabel `units`, `transactions`, `room_reservations`, `import_logs`, `training_certificates`, `departments`, `program_types`, dan `certificate_sequences` tetap 100% lokal di laptop.
- **Tidak mendukung pembuatan invoice offline total:** Pengguna mengonfirmasi koneksi internet selalu tersedia saat membuat/mengirim invoice; jika koneksi terputus saat Mode Cloud aktif, aplikasi wajib menolak simpan dengan pesan kesalahan yang jelas (bukan menyimpan lokal diam-diam yang bisa memicu bentrok nomor).
- **Tidak rilis ke Google Play Store:** Distribusi `.apk` dilakukan langsung secara internal ke HP pemilik dan staf.
- **Tidak integrasi API WhatsApp/Email berbayar:** Pengiriman PDF memanfaatkan Android Share Sheet bawaan sistem operasi.

### Anti-Goals
- Terjadinya nomor urut ganda (`UNIQUE` bentrok) atau terpecah antara HP Android dan desktop.
- Ketergantungan pada layanan gratis yang otomatis tidur (*auto-pause* seperti Supabase 7-day inactivity) atau VPS berbayar sementara.
- Kebocoran data pendapatan, pajak daerah, maupun reservasi ke server publik.
- Tata letak atau font PDF di Android berbeda dengan PDF yang dihasilkan di desktop.
- Duplikasi atau hilangnya data invoice lama ketika tombol migrasi 1-klik ditekan lebih dari sekali.

---

## 3. Batasan Teknis & Keamanan (Constraints)

1. **Infrastruktur Gratis Permanen (`*.workers.dev`):**
   - Menggunakan Cloudflare Workers + D1 Free Tier (`workers.dev` HTTPS otomatis, tanpa kartu kredit, tanpa *auto-pause*).
   - Penyimpanan logo dan tanda tangan digital disimpan di tabel D1 `invoice_assets` sebagai base64 PNG/JPEG (dibatasi maksimal **500 KB per berkas** saat unggah/migrasi ke cloud) sehingga **tidak membutuhkan Cloudflare R2** (yang memerlukan aktivasi kartu kredit).
   - Catatan migrasi dari aset lokal: `invoice.rs`/`certificate.rs` lokal mengizinkan berkas hingga 5 MB; sebelum dikirim ke cloud saat unggah atau migrasi 1-klik, klien memeriksa batas 500 KB (dan memberi pesan instruksi perkecil gambar bila melebihi batas, agar baris D1 tetap ringan dan cepat).
2. **Toolchain Android Lokal (Sudah Terverifikasi):**
   - Tersedia di Mac pengembang: Java, Android SDK (`~/Library/Android/sdk`), `platforms/android-34` & `android-36`, `build-tools/34.0.0` & `36.0.0`, NDK `28.2.13676358`, serta target Rust `aarch64-linux-android`, `armv7-linux-androideabi`, dan `x86_64-linux-android`.
   - HTTP client Rust pada `invoice-core` wajib memakai `reqwest` dengan backend TLS **`rustls-tls`** (`default-features = false`) — **dilarang** memakai `native-tls`/OpenSSL agar cross-compile ke Android tidak gagal mencari library C sistem.
3. **Autentikasi, Otorisasi & Keamanan API:**
   - **Kompatibilitas Hash PIN 1:1:** Cloudflare Worker memverifikasi dan membuat hash PIN menggunakan **PBKDF2-HMAC-SHA512, 10.000 iterasi, panjang output 64 byte (128 hex char), salt string UTF-8** (identik bit-per-bit dengan `src-tauri/src/auth.rs`, didukung native oleh `crypto.subtle` di runtime Cloudflare Workers). Dengan demikian, akun dari database lokal dapat langsung login di HP Android tanpa reset PIN.
   - **Token Sesi:** `POST /api/auth/login` mengembalikan Bearer token bertanda tangan **HMAC-SHA256** (`header.payload.signature` bergaya JWT) yang ditandatangani dengan secret `JWT_SECRET` di Worker. Payload memuat `sub` (username), `role` (`admin` | `staff`), `tv` (`token_version`), `iat`, dan `exp` (**30 hari**, *[Keputusan Desain / Default]*: durasi 30 hari agar staf di HP tidak perlu sering login ulang, namun langsung gugur bila PIN diubah atau akun dihapus).
   - **Invalidasi Token:** Tabel `users` di D1 memiliki kolom `token_version INTEGER NOT NULL DEFAULT 1`. Setiap perubahan PIN, perubahan role, atau penghapusan akun menaikkan `token_version` (atau menghapus baris user), dan middleware auth memverifikasi `token_version` token cocok dengan database.
   - **Penegakan Peran di Server:** Role selalu dibaca dari token terverifikasi + status user terkini di D1—tidak pernah memercayai payload dari klien.
     - `staff` & `admin`: login, ubah PIN sendiri, lihat/cari/filter arsip, lihat `next-no`, buat invoice, edit invoice aktif (`unpaid`/`dp`/`paid`), kelola Hold, kelola katalog item & rekening bank per transaksi/katalog, ambil pengaturan & aset.
     - Khusus `admin`: ubah status `void`/`activate`, hapus invoice permanen, kelola akun pengguna (`users`), ubah pengaturan default invoice & profil usaha, unggah/hapus aset logo & TTD, serta jalankan `POST /api/migration/import`.
   - **Isolasi Profil Usaha & Aset Invoice saat Mode Cloud Aktif:**
     - Saat migrasi 1-klik awal, profil usaha lokal (`businessName`, `businessAddress`, `contactNumber`) serta logo & TTD lokal (`cert_assets/`, divalidasi `<= 500 KB`) disalin ke D1 sebagai data awal.
     - Setelah Mode Cloud aktif, **Pengaturan Invoice** (baik di Android maupun di Desktop) mengelola sendiri `businessName`, `businessAddress`, `contactNumber`, serta unggah/hapus aset `logo` dan `signature` (`<= 500 KB`) langsung ke D1 (`invoice_settings` & `invoice_assets`) — **terpisah sepenuhnya** dari `cert_assets/` Sertifikat Training dan `Pengaturan Profil Usaha` Pajak/Form 1 (`npwpd`, dll.) di Desktop.

---

## 4. Pendekatan yang Dipertimbangkan (Approaches)

1. **Pendekatan 1 (Dipilih — Opsi B + Cloudflare Workers/D1 + Aplikasi Android Rust/Tauri v2):**
   - **Gambaran:** Satu API REST JSON di Cloudflare Workers + D1; library `invoice-core` Rust dipakai bersama oleh Anda ERP Desktop dan aplikasi Android Tauri v2 (`invoice-android`); tab Invoice Desktop dihubungkan ke API yang sama dengan migrasi 1-klik.
   - **Alasan Dipilih:** Gratis permanen tanpa *auto-pause*; D1 memakai dialek SQLite yang hampir identik dengan `db.rs`; PDF dari Android dan desktop dijamin 100% identik lewat `invoice-core` (`svg2pdf` + font OFL terbundel); seluruh data non-invoice tetap lokal di laptop; toolchain Android sudah siap.
   - **Trade-off:** Hanya berjalan di HP Android (bukan iPhone) dan pembaruan fitur di sisi klien HP memerlukan pemasangan ulang berkas `.apk`.
2. **Pendekatan 2 (Ditolak — Web/PWA di Cloudflare Workers + D1):**
   - **Gambaran:** Frontend HTML/JS disajikan dari Cloudflare Worker sebagai PWA untuk Android & iPhone.
   - **Alasan Ditolak:** Pengguna memilih aplikasi Android berbasis Rust saja agar konsisten dengan stack Rust yang sudah ada dan menghindari penulisan ulang renderer PDF vektor di JavaScript. *(Catatan: karena backend berupa REST JSON API standar, PWA dapat ditambahkan kapan saja di kemudian hari tanpa mengubah D1 atau endpoint Worker.)*
3. **Pendekatan 3 (Ditolak — Supabase / Google Sheets Apps Script / VPS / Tunnel Laptop):**
   - **Alasan Ditolak:** Supabase Free Tier melakukan *auto-pause* setelah 7 hari tanpa aktivitas; Apps Script lambat dan lemah dalam transaksi urutan konkuren; VPS pengguna segera habis masa aktifnya; Tunnel ke laptop mati saat laptop ditutup/dibawa pergi.

---

## 5. Rancangan Arsitektur & Kontrak Teknis

### 5.1 Struktur Direktori & Pembagian Paket

```text
anda-erp/
├── Cargo.toml                  # Cargo workspace (atau path dependency ke invoice-core)
├── invoice-core/               # Crate Rust murni (shared antara Desktop & Android)
│   ├── Cargo.toml              # serde, chrono, svg2pdf, resvg, base64, reqwest (rustls)
│   ├── assets/                 # cert_logo_default.png & font OFL (atau include terpusat)
│   └── src/
│       ├── lib.rs
│       ├── models.rs           # InvoiceInput, InvoiceRow, Hold, CatalogItem, BankAccount, Settings, MigrationBundle
│       ├── calculator.rs       # compute_invoice_totals(), format_idr(), format_qty(), format_invoice_no(), parser nomor
│       ├── renderer.rs         # render_invoice_svg(), render_invoice_pdf_bytes(), load_certificate_fontdb()
│       └── cloud_client.rs     # InvoiceCloudClient (blocking/async reqwest rustls + Bearer token)
├── invoice-cloud/              # Proyek Cloudflare Workers + D1 (TypeScript)
│   ├── wrangler.jsonc
│   ├── package.json
│   ├── migrations/
│   │   └── 0001_init.sql
│   ├── src/
│   │   ├── index.ts
│   │   ├── auth.ts             # PBKDF2-HMAC-SHA512 & HMAC-SHA256 token verification
│   │   ├── sequence.ts         # Generator nomor INV/ABR-RM & INV/ABR-RST + kontinuitas INV/KMR & INV/RST
│   │   ├── calculator.ts       # Validasi & hitung ulang total invoice di sisi server (anti-tampering)
│   │   └── routes/             # auth, invoices, holds, catalog, banks, settings, migration
│   └── test/                   # Automated tests (Vitest + Miniflare/Cloudflare pool)
├── invoice-android/            # Aplikasi Tauri v2 Android mandiri ("Anda Invoice")
│   ├── package.json
│   ├── src/                    # Frontend mobile-first (HTML5, CSS, vanilla JS, tanpa node framework berat)
│   │   ├── index.html
│   │   ├── style.css
│   │   └── app.js
│   └── src-tauri/
│       ├── Cargo.toml          # tauri v2 + invoice-core + tauri-plugin-share/android bridge
│       ├── tauri.conf.json     # identifier: com.andabungalows.invoice
│       ├── gen/android/        # Android project + FileProvider share sheet support
│       └── src/lib.rs          # Tauri commands tipis memanggil invoice-core (cloud + local render PDF + share)
├── src-tauri/                  # Anda ERP Desktop (memakai invoice-core + sinkronisasi Cloud opsional)
└── src/                        # UI Desktop (tambahan panel Cloud Sync & Migrasi 1-Klik di Pengaturan Invoice)
```

*[Keputusan Desain / Default]*: Aset font (`src/assets/fonts/*.ttf`) dan logo default (`src-tauri/assets/cert_logo_default.png`) di-embed ke `invoice-core` dengan `include_bytes!` (atau salinan aset di `invoice-core/assets/`) agar `invoice-android` dapat membangun `.apk` mandiri tanpa bergantung pada folder `src-tauri/` desktop saat kompilasi Android.

### 5.2 Skema Database D1 (`invoice-cloud/migrations/0001_init.sql`)

Menggunakan skema SQLite D1 yang selaras dengan `src-tauri/src/db.rs`:
1. `users`: `id`, `username UNIQUE COLLATE NOCASE`, `pin_hash`, `salt`, `full_name`, `role CHECK(role IN ('admin','staff'))`, `token_version INTEGER NOT NULL DEFAULT 1`, `created_at`, `last_login`.
   - Seed awal saat belum ada user (atau sebelum migrasi): akun default sama seperti desktop hanya jika belum ada baris di `users` (`admin` / `123456` dan `staff` / `1234`, ditandai catatan wajib diganti segera setelah deploy). *[Keputusan Desain / Default]*: ketika `POST /api/migration/import` dijalankan oleh admin, user lokal dapat di-upsert berdasarkan `username` agar PIN desktop langsung berlaku di cloud.
2. `invoice_settings`: `key TEXT PRIMARY KEY`, `value TEXT NOT NULL` — menyimpan `businessName`, `businessAddress`, `contactNumber`, `invBankName`, `invBankAccountName`, `invBankAccountNumber`, `invPaymentNote`, `invDefaultTaxRate`, `invIssuedCity`, `invSignerName`, `invSignerTitle`, `invSignatureMode`.
3. `invoice_assets`: `asset_key TEXT PRIMARY KEY CHECK(asset_key IN ('logo','signature'))`, `mime_type TEXT NOT NULL`, `data_base64 TEXT NOT NULL`, `updated_at TEXT NOT NULL`.
4. `invoices`: struktur kolom identik dengan `src-tauri/src/db.rs` (`id`, `invoice_no UNIQUE COLLATE NOCASE`, `invoice_type CHECK(invoice_type IN ('room','restaurant'))`, `bill_to`, `bill_to_contact`, `issue_date`, `payment_due`, `check_in_date`, `check_out_date`, `event_date`, `discount_type`, `discount_value`, `discount_amount`, `tax_enabled`, `tax_rate`, `tax_amount`, `subtotal`, `total_amount`, `down_payment`, `balance_due`, `status`, `notes`, `bank_name`, `bank_account_name`, `bank_account_number`, `payment_note`, `issued_city`, `signer_name`, `signer_title`, `signature_mode`, `created_by`, `created_at`, `updated_at`) beserta index `idx_inv_issue_date`, `idx_inv_type`, `idx_inv_status`, `idx_inv_bill_to`.
   - **Timestamp:** Di D1 selalu disimpan dalam waktu **WITA (`UTC+8`)** dengan format `YYYY-MM-DD HH:MM:SS` agar konsisten dengan `datetime('now', 'localtime')` di Lombok Tengah. *[Keputusan Desain / Default]*
5. `invoice_items`: `id`, `invoice_id REFERENCES invoices(id) ON DELETE CASCADE`, `sort_order`, `description`, `qty`, `duration`, `unit_price`, `line_total`.
6. `invoice_sequences`: `invoice_type TEXT NOT NULL`, `year INTEGER NOT NULL`, `last_seq INTEGER NOT NULL DEFAULT 0`, `PRIMARY KEY (invoice_type, year)`.
7. `invoice_holds`: `id`, `invoice_type`, `bill_to`, `total_amount`, `payload_json`, `created_by`, `updated_at`.
8. `invoice_catalog_items`: `id`, `item_type CHECK(item_type IN ('room','restaurant'))`, `name`, `unit_price`, `created_at`, `updated_at`, `UNIQUE(item_type, name COLLATE NOCASE)`.
9. `invoice_bank_accounts`: `id`, `bank_name`, `account_name`, `account_number`, `is_default`, `created_at`, `updated_at`, `UNIQUE(bank_name COLLATE NOCASE, account_number COLLATE NOCASE)`.

### 5.3 Penomoran Otomatis Atomik & Anti-Bentrok di D1

- Format otomatis baru:
  - Kamar (`room`): `INV/ABR-RM/{BULAN_ROMAWI}/{TAHUN}/{NNN}`
  - Resto (`restaurant`): `INV/ABR-RST/{BULAN_ROMAWI}/{TAHUN}/{NNN}`
- Kompatibilitas nomor lama: parser sequence membaca kode baru (`ABR-RM` / `ABR-RST`) maupun kode lama (`KMR` / `RST`) agar high-water mark melanjutkan nomor tertinggi tanpa mengulang urutan yang sudah ada.
- **Anti-bentrok saat simpan bersamaan (HP + Laptop):**
  - Jika `invoice_no` dikosongkan (mode otomatis), Worker membaca `MAX(last_seq, max_parsed_seq)` untuk `(invoice_type, issue_year)` lalu mengeksekusi penulisan `invoices`, `invoice_items`, dan `INSERT ... ON CONFLICT DO UPDATE SET last_seq = MAX(...)` secara atomik dalam `env.DB.batch([...])`.
  - Karena Cloudflare Workers bersifat single-threaded per isolate namun dua request dapat tiba hampir bersamaan di POP yang berbeda, jika `batch()` gagal karena `UNIQUE constraint failed: invoices.invoice_no` saat mode otomatis, Worker otomatis melakukan **retry hingga 5 kali** dengan membaca ulang `MAX(last_seq)` terbaru sebelum mengembalikan nomor urut berikutnya.
  - Jika user mengisi `invoice_no` secara manual dan bentrok dengan nomor yang sudah ada, Worker langsung mengembalikan `409 Conflict` tanpa retry.
- **Validasi ulang di Server:** Worker tetap menjalankan ulang perhitungan item (`Qty * Nights * Price` / `Qty * Days? * Price`), diskon, pajak, DP, batas 25 item, serta status (`unpaid`/`dp`/`paid`) sebelum menyimpan ke D1 (selaras 1:1 dengan `invoice-core::compute_invoice_totals`).

### 5.4 Kontrak REST API (`invoice-cloud`)

Semua endpoint (kecuali `GET /api/health` dan `POST /api/auth/login`) mewajibkan header `Authorization: Bearer <token>`. Format error seragam: `{ "error": "pesan bahasa Indonesia" }` dengan HTTP status tepat (`400`, `401`, `403`, `404`, `409`, `413`, `500`).

| Endpoint | Peran | Fungsi |
|---|---|---|
| `GET /api/health` | Publik | Cek kesehatan Worker & koneksi D1 (`{ ok: true, service: "anda-invoice-cloud", version }`) |
| `POST /api/auth/login` | Publik | Verifikasi `username` + `pin` (PBKDF2), kembalikan `{ token, user }` |
| `GET /api/auth/me` | Login | Kembalikan profil user aktif (`UserProfile`) |
| `PUT /api/auth/change-pin` | Login | Ubah PIN akun sendiri (atau akun lain bila `admin`); menaikkan `token_version` |
| `GET/POST/DELETE /api/auth/users` | `admin` | Kelola daftar akun staf & admin |
| `GET /api/invoices` | Login | Daftar terpaginasi (`invoiceType`, `status`, `year`, `search`, `page`, `pageSize`) + counter status |
| `GET /api/invoices/:id` | Login | Detail 1 invoice beserta `items` |
| `GET /api/invoices/years` | Login | Daftar tahun terbit unik menurun |
| `GET /api/invoices/next-no` | Login | Pratinjau nomor urut berikutnya (`invoiceType`, `year?`, `month?`) |
| `POST /api/invoices` | Login | Buat invoice baru (nomor otomatis/manual, atomik, kalkulasi ulang server) |
| `PUT /api/invoices/:id` | Login | Update invoice aktif (tolak jika `void`; kunci `invoice_no` & `invoice_type`) |
| `PATCH /api/invoices/:id/status` | `admin` | Set `void` atau `activate` |
| `DELETE /api/invoices/:id` | `admin` | Hapus permanen invoice & item |
| `GET /api/holds` | Login | Daftar antrean Hold |
| `POST /api/holds` / `PUT /api/holds/:id` | Login | Simpan atau perbarui Hold |
| `DELETE /api/holds/:id` | Login | Hapus Hold |
| `GET /api/catalog` | Login | Daftar item katalog kamar/resto |
| `POST /api/catalog` / `DELETE /api/catalog/:id` | Login | Tambah/ubah (upsert) atau hapus item katalog |
| `GET /api/banks` | Login | Daftar rekening bank tersimpan |
| `POST /api/banks` / `DELETE /api/banks/:id` | Login | Tambah/ubah/set-default atau hapus rekening bank |
| `GET /api/settings` | Login | Ambil `InvoiceSettingsPayload` lengkap (termasuk `businessName`, `businessAddress`, `contactNumber`, `logo_data_uri`, `signature_data_uri`) |
| `PUT /api/settings` | `admin` | Simpan pengaturan default invoice & profil usaha |
| `PUT/DELETE /api/settings/assets/:kind` | `admin` | Unggah (base64 PNG/JPEG maks. 500 KB) atau hapus aset `logo` / `signature` |
| `POST /api/migration/import` | `admin` | Impor idempoten paket migrasi awal dari desktop (lihat §5.6) |

### 5.5 Aplikasi Android (`invoice-android/`)

1. **Tampilan & Navigasi Mobile-First:**
   - Dibangun dengan HTML5/CSS/JS ringan tanpa bundler eksternal (konsisten dengan stack desktop) dan touch target minimal `44x44 px`.
   - **Header ringkas:** Nama usaha, badge koneksi (`Cloud Online`), nama pengguna & peran (`admin`/`staff`), tombol **Logout**.
   - **Navigasi Bawah (Bottom Bar) 5 Tab:**
     1. **Buat** — Formulir buat/edit invoice (pemilih tipe `Kamar` / `Resto`, nomor invoice + tombol `Otomatis`, tanggal terbit & jatuh tempo, Check-in/Check-out atau Event Date, bill to + kontak, pemilih item dari katalog + input manual + tambah/edit/hapus baris hingga 25 item, diskon, toggle Pajak/PB1, DP + tombol `Lunas`, pemilih rekening bank, mode TTD, tombol `Tahan (Hold)`, `Simpan`, dan `Pratinjau & PDF`).
     2. **Hold** — Daftar antrean Hold (`Lanjutkan`, `Hapus`).
     3. **Arsip** — Pencarian, filter tipe/status/tahun, daftar kartu ringkas per invoice, dan modal/sheet detail aksi (`Lihat SVG`, `Bagikan PDF`, `Simpan PDF`, `Edit`, `Duplikat ke Baru`, serta khusus admin: `Batalkan/Aktifkan`, `Hapus`).
     4. **Katalog** — Kelola item Kamar/Resto & daftar Rekening Bank (tambah, sunting, jadikan default, hapus).
     5. **Pengaturan** — Informasi akun & ganti PIN (semua peran); khusus `admin`: edit Profil Usaha, Pengaturan Default Invoice, unggah/hapus Logo & TTD, serta kelola akun pengguna & URL endpoint Worker.
2. **Pratinjau SVG, Simpan PDF & Bagikan ke WhatsApp:**
   - Pratinjau SVG A4 Portrait dirender **langsung di perangkat oleh `invoice-core` (Rust)** menggunakan data formulir/arsip + cache `logo_data_uri`/`signature_data_uri` dari `GET /api/settings`—sehingga responsif saat mengetik dan hemat kuota internet.
   - **Simpan PDF:** Memanggil `invoice_core::render_invoice_pdf_bytes()` dan menulis berkas `Invoice_{no}_{tamu}.pdf` ke folder **Downloads** Android (atau via dialog/MediaStore Android yang diizinkan tanpa izin storage lama).
   - **Bagikan PDF (WhatsApp / Share Sheet):** Menulis PDF ke cache privat aplikasi (`app_cache_dir/shared_invoices/`) lalu memanggil intent Android `ACTION_SEND` (`application/pdf`) via `FileProvider` agar pengguna langsung memilih WhatsApp/aplikasi tujuan dari Share Sheet Android.
3. **Konfigurasi Server Worker:**
   - URL produksi Worker (`https://<worker>.workers.dev`) disematkan sebagai default di konfigurasi aplikasi, dengan opsi ubah URL pada layar login/pengaturan bila suatu saat dipindahkan ke domain atau akun Cloudflare baru.

### 5.6 Sinkronisasi Desktop & Migrasi 1-Klik (`src-tauri/` + `src/`)

1. **Mode Kerja Tab Invoice di Anda ERP Desktop:**
   - Disimpan di tabel `settings` lokal: `invCloudEnabled` (`"0"` | `"1"`) dan `invCloudUrl` (`https://...workers.dev`). Token sesi cloud disimpan di memori proses `AppState.cloud_session` (tidak disimpan sebagai teks biasa di SQLite). *[Keputusan Desain / Default]*: saat login ke Anda ERP Desktop dan `invCloudEnabled = "1"`, backend Rust otomatis mencoba `POST /api/auth/login` ke Cloudflare memakai `username` dan `pin` yang baru saja diketik; jika offline atau PIN cloud berbeda, desktop tetap membuka seluruh modul lokal (Buku Besar, Pajak, Form 1, Solver, Sertifikat) dan menampilkan banner + tombol **Login Cloud Invoice** di tab Invoice.
   - Saat `invCloudEnabled = "1"`, seluruh command IPC modul Invoice di `src-tauri/src/commands.rs` mendelegasikan operasi data ke `InvoiceCloudClient`, sedangkan `preview_invoice_svg`, `export_invoice_pdf`, dan `print_invoice` tetap merender secara lokal lewat `invoice-core` menggunakan data & aset dari cloud.
   - **Pengaturan Profil Usaha & Aset Invoice di Mode Cloud:** Saat Mode Cloud aktif, dialog Pengaturan Invoice Desktop menampilkan field profil usaha khusus Cloud (`businessName`, `businessAddress`, `contactNumber`) serta tombol unggah/hapus Logo & TTD Cloud (`<= 500 KB`) yang langsung terhubung ke `PUT /api/settings` & `PUT/DELETE /api/settings/assets/:kind` (bukan `upload_certificate_asset`/`clear_certificate_asset`).
   - **Pengelolaan Akun & PIN Cloud Terpisah dari Akun Lokal Desktop:** Setelah migrasi 1-klik awal menyalin daftar akun lokal ke D1, manajemen akun dan perubahan PIN Cloud dikelola **terpisah** melalui panel **Akun Cloud** (di Pengaturan Android serta sub-panel Akun Cloud di dialog Pengaturan Invoice/Cloud Desktop khusus `admin`, plus ganti PIN sendiri bagi user aktif). Menu `Pengaturan -> Daftar Akun Pengguna` di Desktop tetap khusus mengelola akun login lokal untuk modul ERP offline.
2. **Migrasi Data Awal 1-Klik (`Lokal -> Cloud`):**
   - Tersedia di dialog **Pengaturan Default Invoice** (khusus `admin`) dengan tombol **Migrasi Data Lokal ke Cloud** + pratinjau ringkasan jumlah data lokal (`X invoice, Y hold, Z item katalog, W rekening, N akun`).
   - Backend desktop mengumpulkan paket JSON dari SQLite lokal + berkas aset dari `cert_assets/` (validasi ukuran aset <= 500 KB per file) lalu mengirimkannya ke `POST /api/migration/import`.
   - **Aturan Idempotensi di `POST /api/migration/import`:**
     - `users`: cocokkan berdasarkan `username` (insert jika belum ada; opsi default tidak menimpa PIN user cloud yang lebih baru kecuali dipilih).
     - `invoice_settings`: upsert nilai dari lokal bila kunci belum terisi di cloud (atau mode *overwrite settings* eksplisit saat migrasi awal).
     - `invoice_assets`: unggah `logo`/`signature` kustom jika ada dan belum ada di cloud (atau sesuai flag overwrite).
     - `invoice_catalog_items`: upsert berdasarkan `(item_type, name COLLATE NOCASE)`.
     - `invoice_bank_accounts`: upsert berdasarkan `(bank_name COLLATE NOCASE, account_number COLLATE NOCASE)`.
     - `invoices` + `invoice_items`: cek `invoice_no COLLATE NOCASE`; jika **sudah ada** di D1 -> **lewati (skip)** tanpa duplikasi; jika belum ada -> insert beserta itemnya.
     - `invoice_sequences`: upsert `ON CONFLICT DO UPDATE SET last_seq = MAX(invoice_sequences.last_seq, excluded.last_seq)`.
     - `invoice_holds`: dedup sederhana berdasarkan `(invoice_type, bill_to, total_amount, payload_json)` atau hindari duplikat berulang bila sudah pernah dimigrasi.
   - Respons migrasi mengembalikan laporan rinci (`inserted`, `skipped`, `warnings`) yang ditampilkan di dialog hasil desktop. Setelah migrasi sukses, dialog menawarkan untuk langsung mengaktifkan **Mode Cloud**.

---

## 6. Tahapan Implementasi

Proyek dipecah menjadi 3 tahap berurutan agar masing-masing tahap dapat diverifikasi secara mandiri:
1. **Tahap 1 — `invoice-core` + `invoice-cloud`:**
   - Ekstrak `invoice-core` dari `src-tauri/src/invoice.rs`; pastikan `cargo test --manifest-path src-tauri/Cargo.toml` (34 test desktop) dan `npm run build` tetap lulus tanpa perubahan perilaku.
   - Bangun `invoice-cloud` (Cloudflare Workers + D1 migrations + seluruh endpoint + test otomatis lokal via Miniflare/Wrangler) beserta panduan singkat deploy pertama ke akun Cloudflare pengguna.
2. **Tahap 2 — `invoice-android` (Aplikasi Android Rust/Tauri v2):**
   - Bangun proyek Tauri v2 Android yang memakai `invoice-core`, UI mobile-first 5 tab, Share Sheet PDF ke WhatsApp, dan hasilkan `.apk` rilis yang teruji pada emulator/perangkat Android.
3. **Tahap 3 — Sinkronisasi Tab Invoice Desktop + Migrasi 1-Klik:**
   - Hubungkan tab Invoice Anda ERP Desktop ke `InvoiceCloudClient` saat Mode Cloud aktif, implementasikan Migrasi 1-Klik, perbarui Living Docs (`README.md`, `docs/FEATURES.md`, `docs/ARCHITECTURE.md`, `CHANGELOG.md`), jalankan verifikasi penuh, dan rebuild macOS `.app`.

---

## 7. Yang Diserahkan ke Builder (What's Left to the Builder)

- Pemilihan library routing TypeScript di dalam Cloudflare Worker (`hono` atau router ringan bawaan) dan framework test Worker (`vitest` + `@cloudflare/vitest-pool-workers`).
- Detail implementasi bridge Android `FileProvider` + `ACTION_SEND` (plugin Tauri Android / Kotlin helper di `gen/android/`) serta mekanisme penyimpanan PDF ke folder Downloads yang patuh terhadap Scoped Storage Android 13–15 (`android-34`/`36`).
- Penataan struktur Cargo workspace (root `Cargo.toml` vs `path = "../invoice-core"`) agar `cargo test` desktop, `npm run build` macOS, dan `tauri android build` sama-sama berjalan mulus.
- Detail tata letak CSS mobile, komponen modal/sheet sentuh, dan mekanisme cache aset logo/TTD di memori aplikasi Android & desktop.
