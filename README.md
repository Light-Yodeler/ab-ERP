# Anda ERP

Anda ERP (v2.0.0) adalah aplikasi desktop untuk pencatatan pendapatan harian, pelaporan pajak daerah, pendataan wisatawan, pembuatan dan pengarsipan invoice tamu kamar dan restoran (mode lokal maupun sinkronisasi Cloud), serta pembuatan dan pengarsipan sertifikat training pada unit usaha Anda Bungalows dan Anda Restaurant di Lombok Tengah. Aplikasi desktop berjalan di atas Tauri v2, backend Rust, SQLite via `rusqlite` dalam mode WAL, serta antarmuka HTML5, CSS, dan JavaScript. Untuk modul Invoice, repositori ini juga menyediakan pustaka bersama `invoice-core`, backend serverless Cloudflare Workers + D1 (`invoice-cloud`), dan aplikasi pendamping Android (`invoice-android`).

---

## Fitur Utama

* Generator dan Arsip Invoice Kamar & Resto (`FEAT-11`) menyediakan pembuatan tagihan mandiri (tidak memengaruhi Buku Besar maupun Rekap Pajak) untuk unit Kamar (`Qty x Nights x Price`) dan Resto (`Qty x Price` atau `Qty x Days x Price`), dilengkapi auto-save draf & antrean **Hold**, katalog item kamar/resto dan multi-rekening bank (dengan input manual tetap fleksibel), revisi item, diskon (`%` / `Rp`), pajak opsional, dan Down Payment, penomoran otomatis monoton `INV/ABR-RM/...` dan `INV/ABR-RST/...`, status otomatis (`unpaid` / `dp` / `paid` / `void`), 3 mode tanda tangan (`digital`, basah, atau tanpa tanda tangan), tata letak A4 Portrait rapat lengkap dengan ucapan terima kasih, pratinjau SVG langsung, ekspor PDF vektor 1-klik, dan cetak printer.
* Mode Cloud Invoice & Aplikasi Android (`FEAT-11`) menghubungkan tab Invoice desktop maupun aplikasi Android `Anda Invoice` ke layanan `invoice-cloud` (Cloudflare Workers + D1) melalui `invoice_core::cloud_client::InvoiceCloudClient`, lengkap dengan migrasi data invoice lokal 1-klik yang idempoten (`migrate_local_invoices_to_cloud()`), isolasi profil usaha & aset Cloud (`<= 512.000` byte PNG/JPEG) dari modul Sertifikat/Pajak lokal, serta pengelolaan akun dan PIN Cloud terpisah, sementara modul ERP non-invoice tetap berjalan 100% lokal dan offline.
* Rekapitulasi pajak daerah bulanan menyusun kalender harian dari tanggal 1 hingga akhir bulan, menghitung pajak daerah sesuai tarif unit atau bawaan 10%, menampilkan grafik batang SVG, dan menyediakan cetak A4 landscape serta ekspor CSV.
* Pendataan Wisatawan Form 1 Dinas Pariwisata membagi periode bulan ke empat minggu, memisahkan tamu domestik dan mancanegara, menghitung okupansi malam kamar (*room-night*) dan tempat tidur (*bed-night*), serta menyediakan ekspor PDF vektor A4 Portrait.
* Generator dan Arsip Sertifikat Training (`FEAT-10`) mendukung kertas F4 Horizontal (`330 x 215 mm`, bawaan) dan A4 Horizontal (`297 x 210 mm`), katalog Departemen Hospitality (`departments`) dan Jenis Program (`program_types`) tersimpan di SQLite lengkap dengan deskripsi program serta daftar kompetensi berbahasa Inggris per departemen, penomoran otomatis atomik `NNN/ABR-{KODE}/{BULAN_ROMAWI}/{TAHUN}` (`ABR-ROT` untuk rotasi multi-divisi, `certificate_sequences`) per tahun tanpa duplikasi, normalisasi huruf kapital nama dan gelar, template kalimat bervariabel yang dapat disesuaikan, baris terbit `Issued in [kota], on [tanggal]`, font OFL dan logo transparan terbundel, input rotasi lintas divisi dengan pemeriksaan kesesuaian durasi, pratinjau SVG langsung, ekspor PDF vektor dan PNG 300 DPI, cetak printer tanpa margin, auto-save draf per akun, serta riwayat SQLite dengan peran `admin` dan `staff`.
* Buku besar data mentah mendukung tampilan ringkas 3 kolom dan rincian reservasi 13 kolom dengan paginasi SQL, penyuntingan serta penghapusan reservasi khusus admin yang tersinkron ke transaksi dan Form 1, serta ekspor `.xlsx` 13 kolom.
* Pengimpor spreadsheet berbasis `calamine` membaca berkas `.xlsx`, `.xls`, dan `.xlsm`, mendeteksi unit bisnis, memeriksa duplikat lewat hash SHA-256, menormalkan beragam format tanggal (`DD/MM/YY`, `DD/MM-YY`, `DD.MM.YYYY`, `YYYY-MM-DD`, ISO timestamp, serial Excel, dan teks bulan Indonesia atau Inggris) ke penyimpanan kanonik `YYYY-MM-DD`, membatasi mode timpa hanya bagi admin, dan mengarsipkan salinan berkas ke folder data lokal `arsip_excel/`.
* Audit Target Solver menggunakan algoritma subset-sum paralel (Rayon) untuk berkas 2 kolom lama maupun 13 kolom reservasi, menjaga agar dua transaksi pada kamar dan malam yang sama tidak terpilih bersamaan tanpa mengubah nomor kamar asli, menampilkan peringatan konflik sumber serta anomali kamar atau tanggal dengan tampilan seragam `DD/MM/YY`, dan mengekspor `.xlsx` berumus dinamis `H`/`I`/`K` berformat `dd/mm/yy` beserta sheet `Referensi & Petunjuk`.
* Autentikasi lokal memverifikasi PIN pengguna dengan PBKDF2-HMAC-SHA512 (10.000 iterasi) dan kontrol peran `admin` serta `staff`, dilengkapi backup online SQLite dan pemulihan database yang membuat cadangan `.pre_restore.bak` sebelum menimpa database aktif.

---

## Struktur Proyek

| Berkas / Direktori | Peran dalam Sistem |
|---|---|
| [src-tauri/src/db.rs](src-tauri/src/db.rs) | Koneksi SQLite WAL (`rusqlite`), skema 16 tabel (`units`, `transactions`, `settings`, `import_logs`, `users`, `room_reservations`, `training_certificates`, `departments`, `program_types`, `certificate_sequences`, `invoices`, `invoice_items`, `invoice_sequences`, `invoice_holds`, `invoice_catalog_items`, `invoice_bank_accounts`), paginasi SQL, CRUD tersinkronisasi, ekspor migrasi invoice lokal, dan backup/restore. |
| [src-tauri/src/auth.rs](src-tauri/src/auth.rs) | Hashing dan verifikasi PIN PBKDF2-HMAC-SHA512 waktu-konstan serta pengelolaan akun peran `admin` dan `staff`. |
| [src-tauri/src/certificate.rs](src-tauri/src/certificate.rs) | Renderer SVG kanonik F4/A4, konversi PDF vektor (`svg2pdf`) dan PNG 300 DPI (`resvg`/`tiny-skia`), pengelola aset PNG/JPEG, serta font OFL terbundel. |
| [src-tauri/src/invoice.rs](src-tauri/src/invoice.rs) | Adaptor Invoice Kamar & Resto desktop yang mendelegasikan kalkulasi (`compute_invoice_totals()`) dan renderer SVG/PDF A4 Portrait ke `invoice-core`. |
| [src-tauri/src/invoice_cloud_sync.rs](src-tauri/src/invoice_cloud_sync.rs) | State sesi Cloud di memori (`CloudSessionState`), pembangun ringkasan dan payload migrasi lokal terisolasi (`build_local_migration_summary()`, `build_local_migration_payload()`), validasi aset `<= 512.000` byte, dan perender data Cloud. |
| [invoice-core/](invoice-core/Cargo.toml) | Pustaka Rust bersama untuk model data Invoice (`models.rs`), kalkulasi & penomoran (`calculator.rs`), renderer SVG/PDF vektor kanonik (`renderer.rs`), dan klien HTTP `InvoiceCloudClient` (`cloud_client.rs`). |
| [invoice-cloud/](invoice-cloud/wrangler.jsonc) | Backend serverless Cloudflare Workers (Hono) + D1 (`migrations/0001_init.sql`, 9 tabel termasuk `invoice_assets`), autentikasi PBKDF2 + token HMAC-SHA256, endpoint REST Invoice/Hold/Catalog/Banks/Settings/Users, dan `/api/migration/import`. |
| [invoice-android/](invoice-android/README.md) | Aplikasi mobile Tauri v2 `Anda Invoice` untuk Android dengan 5 tab UI mobile-first, penyimpanan konfigurasi Cloud, pratinjau SVG, ekspor PDF ke Downloads, dan `SharePdfPlugin.kt`. |
| [src-tauri/src/excel_importer.rs](src-tauri/src/excel_importer.rs) | Pratinjau impor, deteksi duplikat SHA-256, parser tanggal fleksibel multi-format, dan penulisan atomik ke SQLite. |
| [src-tauri/src/tax_report.rs](src-tauri/src/tax_report.rs) | Kalkulasi rekap pajak bulanan dan statistik Form 1 Dinas Pariwisata untuk asal domestik maupun mancanegara. |
| [src-tauri/src/optimizer.rs](src-tauri/src/optimizer.rs) | Solver subset-sum paralel (Rayon), deteksi konflik malam-kamar, dan pemeriksaan anomali kamar/tanggal. |
| [src-tauri/src/excel.rs](src-tauri/src/excel.rs) | Analisis workbook 2 kolom/13 kolom (`DD/MM/YY`), ekspor bersih 13 kolom dan rekap Ledger via `umya-spreadsheet`, serta generator template unduhan. |
| [src-tauri/src/commands.rs](src-tauri/src/commands.rs) & [src-tauri/src/lib.rs](src-tauri/src/lib.rs) | Registrasi command IPC Tauri (termasuk 15 command sinkronisasi, migrasi, aset, dan akun Cloud Invoice), penjagaan sesi, dan otorisasi `admin`. |
| [src/index.html](src/index.html), [src/style.css](src/style.css), [src/app.js](src/app.js) | Antarmuka desktop 7 tab modul kerja, dialog sinkronisasi & login Cloud Invoice, dialog akun/PIN Cloud terpisah, tema terang/gelap, tata letak cetak A4 dan F4, font lokal `src/assets/fonts/`, dan pemanggilan IPC frontend. |

---

## Dokumentasi

* [CHANGELOG.md](CHANGELOG.md) mencatat riwayat rilis dan perubahan tiap versi berdasarkan Semantic Versioning.
* [docs/FEATURES.md](docs/FEATURES.md) merinci aturan kerja dan berkas terkait untuk fitur `FEAT-01` hingga `FEAT-11`.
* [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) menjelaskan arsitektur runtime, lokasi database lokal, kontrak perintah IPC, skema SQLite dan Cloudflare D1, ADR, dan prosedur pemulihan bencana.
* [invoice-android/README.md](invoice-android/README.md) menjelaskan prasyarat SDK/NDK, konfigurasi, dan cara membangun APK rilis `Anda Invoice`.

---

## Menjalankan dan Membangun

Proyek membutuhkan Rust toolchain (edition 2021) dengan Cargo serta Node.js untuk menjalankan CLI Tauri (`@tauri-apps/cli`) dan tooling `invoice-cloud`.

```bash
# Menjalankan aplikasi desktop dalam mode pengembangan
npm run dev

# Membangun bundel rilis produksi desktop
npm run build
```

Perintah build rilis desktop menulis hasil bundel ke direktori `src-tauri/target/release/bundle/`. Pada rilis `2.0.0`, bundel aplikasi macOS (`Anda ERP.app`) berukuran 17,62 MiB dan installer DMG (`Anda ERP_2.0.0_aarch64.dmg`) berukuran 8,73 MiB.

---

## Pengujian

```bash
# Memeriksa sintaks frontend JavaScript desktop & Android
node --check src/app.js && node --check invoice-android/src/app.js

# Menjalankan pengujian pustaka bersama invoice-core
cargo test --manifest-path invoice-core/Cargo.toml

# Menjalankan pengujian backend Rust aplikasi Android
cargo test --manifest-path invoice-android/src-tauri/Cargo.toml

# Menjalankan seluruh unit test dan integration test desktop Rust
cargo test --manifest-path src-tauri/Cargo.toml

# Menjalankan pengujian unit/integrasi Workers + D1 dan typecheck TypeScript
npm --prefix invoice-cloud test && npm --prefix invoice-cloud run typecheck
```

Ringkasan 84 kasus uji otomatis di seluruh workspace:
* `invoice-core` (8 kasus): [invoice-core/tests/calculator_and_render_tests.rs](invoice-core/tests/calculator_and_render_tests.rs) (3 kasus) dan [invoice-core/tests/cloud_client_tests.rs](invoice-core/tests/cloud_client_tests.rs) (5 kasus klien HTTP Cloud dan validasi URL/token).
* `invoice-android` (10 kasus): 4 unit test di [invoice-android/src-tauri/src/state.rs](invoice-android/src-tauri/src/state.rs) & [invoice-android/src-tauri/src/pdf_bridge.rs](invoice-android/src-tauri/src/pdf_bridge.rs), serta 6 kasus integrasi di [invoice-android/src-tauri/tests/commands_tests.rs](invoice-android/src-tauri/tests/commands_tests.rs).
* `invoice-cloud` (25 kasus di 5 berkas): [invoice-cloud/test/health.test.ts](invoice-cloud/test/health.test.ts) (4 kasus), [invoice-cloud/test/auth.test.ts](invoice-cloud/test/auth.test.ts) (6 kasus), [invoice-cloud/test/auxiliary.test.ts](invoice-cloud/test/auxiliary.test.ts) (6 kasus), [invoice-cloud/test/invoices.test.ts](invoice-cloud/test/invoices.test.ts) (5 kasus), dan [invoice-cloud/test/migration.test.ts](invoice-cloud/test/migration.test.ts) (4 kasus).
* `src-tauri` desktop (41 kasus): unit test [src-tauri/src/lib.rs](src-tauri/src/lib.rs) (2 kasus), [tests/certificate_tests.rs](tests/certificate_tests.rs) (9 kasus), [tests/cloud_sync_tests.rs](tests/cloud_sync_tests.rs) (7 kasus: isolasi payload migrasi, penolakan offline Mode Cloud tanpa fallback lokal, login desktop paralel tahan gagal, isolasi profil/aset `2A`, pembersihan sesi otomatis pada HTTP `401`, fallback mode lokal, dan pratinjau SVG + CRUD akun Cloud `1A`), [tests/invoice_tests.rs](tests/invoice_tests.rs) (7 kasus: penomoran `INV/ABR-RM`/`INV/ABR-RST`, kalkulasi Kamar/Resto, penyuntingan & kunci nomor, batas validasi, 3 mode TTD & PDF A4, draf nol/footer wrap, serta CRUD Hold/Katalog/Rekening Bank), [tests/erp_core_tests.rs](tests/erp_core_tests.rs) (8 kasus), [tests/optimizer_tests.rs](tests/optimizer_tests.rs) (7 kasus), serta [tests/smoke_verify.rs](tests/smoke_verify.rs) (1 kasus).

