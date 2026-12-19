# Changelog

Format mengacu pada [Keep a Changelog](https://keepachangelog.com/id/1.0.0/) dan [Semantic Versioning](https://semver.org/lang/id/).

Kategori yang dipakai: `Added` (fitur baru), `Changed` (perilaku berubah), `Fixed` (perbaikan bug), `Removed` (fitur dihapus), `Security` (perbaikan atau celah keamanan yang diketahui).

---

## [Unreleased]

### Added
* **Fitur Cadangkan & Pulihkan Database Cloud (JSON) (`FEAT-11`)** (`invoice-cloud/src/routes/migration.ts`, `invoice-core/src/models.rs`, `invoice-core/src/cloud_client.rs`, `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`, `src/index.html`, `src/app.js`): Menambahkan endpoint admin-only `GET /api/migration/export`, method `export_cloud_backup()`, IPC `backup_invoice_cloud_dialog` dan `restore_invoice_cloud_dialog`, serta UI seksi 4 di modal **Sinkron Cloud & Migrasi** (`#dialog-inv-cloud-sync`) untuk mengunduh cadangan JSON seluruh 7 tabel data bisnis D1 tanpa kredensial `users`/`pin_hash`/`salt` dan memulihkannya secara idempoten lewat `POST /api/migration/import`.
* **Ekspor PDF Vektor Native Laporan Pendapatan (`FEAT-03`)** (`src-tauri/src/tax_report.rs`, `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`, `invoice-core/src/renderer.rs`, `src/index.html`, `src/app.js`): Menambahkan `render_tax_report_svg()`, `render_tax_report_pdf_bytes()`, serta perintah IPC `render_tax_report_svg` dan `export_tax_report_pdf` yang dihubungkan ke tombol **Simpan PDF** (`#btn-export-report-pdf`) pada modal *Cetak Formulir Resmi* (Bungalows & Restaurant) lengkap dengan opsi kolom tanda tangan.

### Changed
* **Pemisahan Kolom DP (`down_payment`) dan Pelunasan (`settlement_amount`) pada Invoice (`FEAT-11`)** (`invoice-core/src/models.rs`, `invoice-core/src/calculator.rs`, `invoice-core/src/renderer.rs`, `src-tauri/src/db.rs`, `invoice-cloud/migrations/0003_invoice_settlement.sql`, `invoice-cloud/src/calculator.ts`, `invoice-cloud/src/routes/invoices.ts`, `invoice-cloud/src/routes/migration.ts`, `src/index.html`, `src/app.js`, `invoice-android/src/index.html`, `invoice-android/src/app.js`): Memisahkan pencatatan Uang Muka (DP) dari Pelunasan penuh/akhir di SQLite, Cloudflare D1 (beserta backfill otomatis invoice lunas penuh lama), Worker API, renderer SVG/PDF (`Down Payment` + `Settlement` / `Amount Paid`), Desktop UI, dan Android UI sehingga tombol **Tandai Lunas** mengisi kolom **Pelunasan** sebesar `Total - DP` tanpa menimpa DP.

### Fixed
* **Klasifikasi Rata-Rata Lama Tinggal Form 1 (`FEAT-09`)** (`src-tauri/src/tax_report.rs`): Mengubah batas `stay_category` dari potong keras (`<= 2.0` / `<= 3.0`) menjadi pembulatan terdekat (`< 2.5` → `1-2 MALAM`, `< 3.5` → `3 MALAM`, `>= 3.5` → `> 3 MALAM`) melalui helper `classify_stay_category()` agar nilai seperti `2,24 Malam` mencentang `1-2 MALAM`, bukan `3 MALAM`.
* **Navbar Hilang Saat Fokus/Scroll di Menu Invoice & Sertifikat (`src/style.css`)**: Menambahkan `position: relative` pada `.app-main-view` agar elemen `.visually-hidden` (`position: absolute`) tetap terkurung di dalam kontainer utama, serta menambahkan `overflow: clip` (dengan fallback `overflow: hidden`) pada `html, body` dan `.app-layout` agar pemanggilan `.focus()` / `.scrollIntoView()` tidak pernah menggulir viewport akar dan mendorong `.app-header` keluar layar.
* **Perbaikan Hang / Force-Close Dialog Cetak macOS WKWebView & Orientasi Invoice (`src-tauri/src/commands.rs`, `src/index.html`, `src/style.css`, `src/app.js`)**: Mengganti panggilan `window.print()` bawaan `wry` pada macOS di `run_print_with_margins()` dengan `window.with_webview()` yang menyalin `sharedPrintInfo` (Landscape untuk laporan/sertifikat dan Portrait untuk `print_invoice`), memeriksa `attachedSheet`, mengatur `frame` pada `WKPrintingView`, dan menjaga `canSpawnSeparateThread = true`; memindahkan pencetakan laporan ke `#report-print-stage` (`body.printing-report`), menghilangkan IPC `set_window_title` re-entrant di `beforeprint`, serta memperbaiki aturan `@media print` `.print-backdrop`.
* **Scroll Containment macOS WKWebView (`src/style.css`)**: Mengunci `overflow: hidden` dan `overscroll-behavior: none` pada root `html, body` serta menambahkan `min-height: 0` dan `overscroll-behavior` containment pada `.app-main-view` dan `.modal-body` untuk mencegah layar terpotong horizontal saat *fast momentum scroll* di macOS.

---

## [2.0.0] - 2026-12-02

### Added
* **Pustaka Bersama Invoice (`invoice-core`)** (`invoice-core/Cargo.toml`, `invoice-core/src/calculator.rs`, `invoice-core/src/renderer.rs`, `invoice-core/src/models.rs`, `invoice-core/src/cloud_client.rs`): Mengekstrak kalkulator tagihan (`compute_invoice_totals()`), penomoran `INV/ABR-RM` & `INV/ABR-RST`, renderer SVG/PDF kanonik A4 Portrait (`render_invoice_svg()`, `render_invoice_pdf_bytes()`), serta klien HTTP sinkron `InvoiceCloudClient` berbasis `reqwest` (`rustls-tls`) untuk dipakai bersama oleh desktop `src-tauri` dan aplikasi Android `invoice-android`.
* **Backend Cloud Invoice Serverless (`invoice-cloud`)** (`invoice-cloud/wrangler.jsonc`, `invoice-cloud/migrations/0001_init.sql`, `invoice-cloud/src/index.ts`, `invoice-cloud/src/auth.ts`, `invoice-cloud/src/routes/`): Menambahkan layanan Cloudflare Workers (Hono) + D1 berstruktur 9 tabel (`users`, `invoice_settings`, `invoice_assets`, `invoices`, `invoice_items`, `invoice_sequences`, `invoice_holds`, `invoice_catalog_items`, `invoice_bank_accounts`), autentikasi PBKDF2-HMAC-SHA512 + token HMAC-SHA256 (`JWT_SECRET`, masa berlaku 30 hari, `token_version` untuk invalidasi saat ganti PIN), serta grup endpoint REST `/api/health`, `/api/auth`, `/api/invoices`, `/api/holds`, `/api/catalog`, `/api/banks`, `/api/settings`, dan `/api/migration/import`.
* **Aplikasi Pendamping Android (`invoice-android`)** (`invoice-android/src-tauri/src/lib.rs`, `invoice-android/src-tauri/src/state.rs`, `invoice-android/src-tauri/src/commands.rs`, `invoice-android/src-tauri/src/pdf_bridge.rs`, `invoice-android/src-tauri/gen/android/app/src/main/java/com/andabungalows/invoice/SharePdfPlugin.kt`, `invoice-android/src/`): Menambahkan aplikasi mobile Tauri v2 khusus modul Invoice Cloud dengan 5 tab navigasi mobile-first (Buat, Antrean Hold, Riwayat, Katalog & Bank, Pengaturan & Akun), pratinjau SVG kanonik, simpan PDF ke Downloads via `MediaStore`, serta tombol **Bagikan PDF** lewat Android `FileProvider` share sheet.
* **Mode Cloud Invoice Desktop & Migrasi 1-Klik (`FEAT-11`)** (`src-tauri/src/invoice_cloud_sync.rs`, `src-tauri/src/db.rs`, `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`, `src/index.html`, `src/style.css`, `src/app.js`, `tests/cloud_sync_tests.rs`):
  * Menambahkan 15 perintah IPC desktop untuk koneksi Cloud, sesi memori `CloudSessionState`, login/logout Cloud paralel tanpa memblokir modul ERP offline, pratinjau & eksekusi migrasi idempoten 1-klik (`migrate_local_invoices_to_cloud()`) khusus data invoice/akun/aset valid (`<= 512.000` byte) tanpa menyentuh `transactions`, `room_reservations`, maupun `training_certificates`.
  * Menerapkan isolasi Profil Usaha & Aset Cloud (`#inv-cfg-cloud-profile-section`, `upload_invoice_cloud_asset()`, `clear_invoice_cloud_asset()`) agar suntingan profil/logo/TTD Cloud tidak mengubah `cert_assets/` maupun pengaturan lokal `npwpd`, serta panel terpisah manajemen Akun Cloud & Ubah PIN (`#dialog-inv-cloud-users`) yang terpisah dari akun ERP lokal.
* **Fitur Hold Invoice & Perlindungan Draf Auto-Save (`FEAT-11`)** (`src-tauri/src/db.rs`, `src-tauri/src/commands.rs`, `src/index.html`, `src/app.js`, `src/style.css`): Menambahkan tabel `invoice_holds` beserta tombol **Tahan (Hold)** dan panel antrean Hold untuk melanjutkan atau menghapus tagihan tertahan, serta auto-save draf per akun ke `localStorage` (`saveInvDraftToStorage()`) lengkap dengan indikator **Belum Disimpan** dan konfirmasi keluar/reset agar input tidak hilang saat aplikasi ditutup.
* **Katalog Item Kamar/Resto & Daftar Rekening Bank di SQLite (`FEAT-11`)** (`src-tauri/src/db.rs`, `src-tauri/src/invoice.rs`, `src-tauri/src/commands.rs`, `src/index.html`, `src/app.js`): Menambahkan tabel `invoice_catalog_items` dan `invoice_bank_accounts`, modal **Katalog Item & Bank** (`#dialog-inv-catalog`), dropdown & autocomplete `<datalist>` pilihan item di bagian tagihan sambil tetap mendukung penginputan dan penyuntingan manual, serta dropdown **Rekening Bank** yang dipilih per invoice.
* **Ucapan Terima Kasih pada Dokumen Invoice A4 (`FEAT-11`)** (`invoice-core/src/renderer.rs`, `src-tauri/src/invoice.rs`): Menambahkan ucapan terima kasih bahasa Inggris (`"Thank you for staying with us..."` untuk Kamar dan `"Thank you for dining with us..."` untuk Resto) dengan aksen garis emas di bawah informasi pembayaran/TTD.

### Changed
* **Format Nomor Invoice Memakai Inisial Perusahaan `ABR` (`FEAT-11`)** (`src-tauri/src/db.rs`, `src-tauri/src/invoice.rs`, `invoice-core/src/calculator.rs`, `src/index.html`, `src/app.js`, `tests/invoice_tests.rs`): Mengubah format penomoran otomatis dari `INV/KMR/...` & `INV/RST/...` menjadi `INV/ABR-RM/{BULAN_ROMAWI}/{TAHUN}/{NNN}` dan `INV/ABR-RST/{BULAN_ROMAWI}/{TAHUN}/{NNN}` agar seragam dengan modul Sertifikat Training, sekaligus menjaga kontinuitas urutan terhadap invoice lama `INV/KMR`/`INV/RST` yang sudah tersimpan.
* **Pengetatan Jarak Kosong Tata Letak A4 Invoice (`FEAT-11`)** (`invoice-core/src/renderer.rs`, `src-tauri/src/invoice.rs`): Menyesuaikan posisi vertikal blok pembayaran dan tanda tangan (`footer_y`) agar mengikuti akhir ringkasan/catatan secara proporsional tanpa menyisakan ruang kosong berlebih pada invoice dengan sedikit item.
* **Mode Cloud Tolak Fallback Diam-Diam Saat Offline (`FEAT-11`)** (`src-tauri/src/commands.rs`, `tests/cloud_sync_tests.rs`): Saat `invCloudEnabled` bernilai aktif (`"1"`), seluruh operasi Invoice membaca dan menulis langsung ke Worker Cloud serta menolak fallback ke SQLite lokal ketika jaringan terputus, dan otomatis membersihkan sesi Cloud di memori apabila server membalas HTTP `401`.


---

## [1.9.0] - 2026-12-01

### Added
* **Modul Pembuatan & Arsip Invoice Kamar & Resto (`FEAT-11`, Mandiri)** (`src-tauri/src/invoice.rs`, `src-tauri/src/db.rs`, `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`, `src/index.html`, `src/style.css`, `src/app.js`, `tests/invoice_tests.rs`):
  * Menambahkan 3 tabel SQLite (`invoices`, `invoice_items`, `invoice_sequences`) yang berdiri sendiri (tidak memengaruhi `transactions`, `room_reservations`, maupun Rekap Pajak 10%).
  * Mendukung tipe **Invoice Kamar** (`Qty x Nights x Price`, auto-hitung malam dari Check-in/Check-out) dan **Invoice Resto** (`Qty x Price` saat `Days` kosong/`-`, atau `Qty x Days x Price` saat `Days` diisi) hingga 25 baris item dinamis per invoice.
  * Penomoran otomatis monoton per jenis dan per tahun (`INV/KMR/{BULAN_ROMAWI}/{TAHUN}/{NNN}` dan `INV/RST/{BULAN_ROMAWI}/{TAHUN}/{NNN}`) dengan kemampuan sunting manual sebelum terbit serta penguncian nomor & tipe pasca simpan.
  * Kalkulasi real-time & backend tervalidasi untuk diskon (`none`, `percent`, `amount`), pajak opsional (`tax_enabled`, tarif bawaan `10%` dihitung setelah diskon), Down Payment (`DP`), tombol cepat **Tandai Lunas**, serta status otomatis (`unpaid`, `dp`, `paid`, `void`).
  * Renderer SVG kanonik **A4 Portrait (`210 x 297 mm`)** yang sama untuk pratinjau langsung, **1-klik Simpan PDF** vektor (`svg2pdf`), dan cetak borderless, lengkap dengan 3 mode tanda tangan (`digital`, `wet`, `none`) serta dialog Pengaturan Default Invoice & Rekening Bank khusus `admin` (berbagi aset logo dan TTD/stempel dengan modul Sertifikat).
  * Hak akses operasional: baik `staff` maupun `admin` dapat membuat, mengedit invoice aktif, menduplikasi ke invoice baru, mengekspor PDF, dan mencetak; pembatalan (`void`/`activate`), hapus permanen, serta pengaturan bank/penandatangan dibatasi khusus `admin`.

### Fixed
* **Profil Usaha, Konsistensi Dialog Status & Ikon SVG UI** (`src/index.html`, `src/style.css`, `src/app.js`, `src-tauri/src/certificate.rs`, `src-tauri/src/tax_report.rs`): Menambahkan field `contactNumber` pada Profil Usaha serta sinkronisasi `businessName` lintas layar login, Form 1 Pariwisata, dan footer sertifikat, memperbaiki titik SVG ikon `info`/`warning` dialog serta ikon header/navigasi, dan mengganti dialog `alert()` dengan `appSuccess()`, `appError()`, serta `appAlert(..., 'Periksa Input', 'warning')`.

---

## [1.8.0] - 2026-11-22

### Added
* **Katalog Departemen & Jenis Program di SQLite (`departments`, `program_types`)** (`src-tauri/src/db.rs`, `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`, `src/index.html`, `src/app.js`, `src/style.css`): Menambahkan tabel database `departments` (10 departemen awal: `KIT`, `FB`, `BAR`, `FO`, `HK`, `MNT`, `SM`, `ADM`, `SEC`, `SPA`) beserta deskripsi program berbahasa Inggris (`The program covered ...`) dan daftar kompetensi berbahasa Inggris per departemen, serta `program_types` (7 jenis program: `OJT`, `INT`, `APP`, `MT`, `WS`, `REF`, `CERT`) beserta durasi bawaannya, lengkap dengan modal admin `#dialog-cert-catalog` berstatus dan konfirmasi inline aman Top Layer.
* **Panel Kriteria & Kompetensi Departemen** (`src/index.html`, `src/app.js`): Pemilihan departemen pada formulir otomatis memunculkan deskripsi program bahasa Inggris yang menyatu natural (termasuk penggabungan rotasi multi-divisi) dan daftar kompetensi berbahasa Inggris khusus departemen lengkap dengan sinkronisasi dropdown predikat dan penghitung kesesuaian total durasi rotasi.
* **Penomoran Otomatis Berkode Departemen, Rotasi (`ROT`) & Bulan Romawi** (`src-tauri/src/db.rs`, `certificate_sequences`): Penomoran otomatis berbasis transaksi SQLite dengan format `NNN/ABR-{KODE}/{BULAN_ROMAWI}/{TAHUN}` (1 departemen memakai kode departemen seperti `004/ABR-FO/XI/2025`, rotasi 2+ departemen memakai kode `ABR-ROT`, dan tanpa departemen `001/ABR/XI/2026`), menggunakan penanda `certificate_sequences(year, last_seq)` agar urutan selalu naik per tahun tanpa memakai ulang nomor yang dihapus.
* **Baris Terbit `Issued in [kota], on [tanggal]`** (`src-tauri/src/certificate.rs`, `src/index.html`, `src/app.js`): Menambahkan pengaturan dan kolom formulir `issued_city` (`certIssuedCity`, default `Kuta, Lombok`) serta merender `Issued in Kuta, Lombok, on [tanggal]` di bawah badan sertifikat tanpa bertabrakan dengan tanda tangan digital.
* **Normalisasi Nama Penerima & Gelar** (`normalize_recipient_name` di `src-tauri/src/certificate.rs`): Merapikan huruf kapital nama dari input huruf kecil atau kapstok ALL CAPS, mempertahankan gelar depan (`dr.`, `drg.`, `Dr.`, `Prof.`, `H.`, `Hj.`, `K.H.`, `TGH.`), kata pertama pasca gelar (`H. La Ode`), partikel (`bin`, `binti`, dll.), apostrof (`Ma'ruf` vs `O'Connor`), tanda hubung, serta gelar akademik/vokasi dan spesialis bertitik (`A.Md.Par.`, `S.Tr.Par.`, `S.Par.`, `S.E.`, `M.M.`, `MBA`, `Ph.D.`, `Sp.PD`).
* **Template Kalimat Sertifikat Bervariabel** (`render_body_template` di `src-tauri/src/certificate.rs`, `#cfg-cert-template`, `#cert-body-template`): Menyusun kalimat sertifikat secara dinamis dari template default `"for successfully completing the {durasi} {jenis_program} in the {departemen} at {properti}, from {mulai} to {selesai}."` (mendukung variabel `{tanggal_mulai}` / `{tanggal_selesai}`, meruntuhkan `"in the {departemen}"` saat tanpa departemen, serta meringkas rentang satu hari menjadi `on {mulai}`).

### Changed
* **Konsistensi Tanggal & Perbaikan UI Header/Tabel** (`src/index.html`, `src/style.css`, `src/app.js`): Menyeragamkan tampilan tanggal riwayat sertifikat menjadi `DD/MM/YYYY` tanpa terpotong ke dua baris (`.cert-cell-nowrap`), memperluas kolom durasi divisi agar placeholder terbaca utuh, serta merapikan subjudul bilah navigasi `.brand-subtitle` agar tidak terpotong.
* **Kunci Nomor Pasca Terbit, Validasi Blokir Durasi Divisi & Kalimat Kompetensi Utuh** (`src-tauri/src/db.rs`, `src/app.js`, `src/style.css`, `src/index.html`, `tests/certificate_tests.rs`):
  * Mengubah `formatCompetencySentence()` menjadi kalimat mandiri utuh `"The trainee demonstrated competence in ..."` dengan penanganan daftar 1, 2, dan 3+ item yang menghindari ambiguitas konjungsi internal (`", as well as "` atau pemisah `;`), serta merapikan kompetensi bawaan `KIT` (`Food plating`) dan `MNT` (`Pool & garden upkeep`).
  * Mengunci permanen `certificate_no` setelah sertifikat diterbitkan di backend (`db::update_certificate()`) maupun antarmuka (`setCertNoLocked()`) agar pengubahan dari 1 departemen ke rotasi pasca terbit tidak mengubah kode nomor resmi.
  * Menegakkan kebijakan durasi divisi (`validate_division_durations()` di backend dan `updateDivisionDurationBalance()`/`validateCertificateForm()` di frontend): penyimpanan diblokir bila total durasi per divisi melebihi periode utama, sedangkan total yang lebih singkat tetap diizinkan sebagai peringatan non-blokir.
* **Migrasi Otomatis, Audit Fixes & Pengujian Regresi `FEAT-10`** (`src-tauri/src/db.rs`, `src-tauri/src/certificate.rs`, `src/app.js`, `tests/certificate_tests.rs`): Menambahkan kolom `department_code`, `program_type_code`, `issued_city`, dan `body_template` ke tabel `training_certificates` melalui migrasi idempoten bagi database lama sekaligus memperbarui deskripsi/kompetensi bawaan tanpa menimpa suntingan pengguna, mempertahankan `sort_order` saat edit katalog, memperketat parser urutan nomor dan penjaga overflow, melindungi `staff` dari klik simpan ganda, serta memperluas test suite untuk seluruh katalog, rotasi 2-3 divisi, urutan nomor persisten, normalisasi gelar, dan template bervariabel.

## [1.7.5] - 2026-11-22

### Fixed
* Perlindungan draf formulir **Sertifikat Training (`FEAT-10`)** agar data yang belum disimpan tidak hilang saat keluar aplikasi maupun saat meninjau arsip sertifikat lain (`src/app.js`, `src/index.html`, `src/style.css`, `docs/FEATURES.md`):
  * **Auto-Save Draf Per Akun ke `localStorage`:** Setiap perubahan input formulir kini otomatis disimpan ke `anda_erp_cert_draft_<username>` secara lokal dan ikut disimpan ulang pada `pagehide`/`beforeunload`. Ketika pengguna membuka kembali tab Sertifikat Training setelah keluar aplikasi atau logout, draf yang belum disimpan dipulihkan secara otomatis (sambil tetap memakai nomor urut terbaru bila nomor sebelumnya memakai penomoran otomatis) lengkap dengan indikator **Belum Disimpan**.
  * **Pratinjau Arsip Non-Destruktif:** Klik **Pratinjau** pada tabel riwayat kini hanya menampilkan sertifikat arsip pada panel pratinjau kanan dengan spanduk informasi **Pratinjau Arsip** dan tombol **Kembali ke Form**, tanpa menimpa isi formulir yang sedang diketik di sisi kiri; tombol **Simpan PDF**, **Cetak**, dan **Unduh PNG** otomatis mengikuti arsip atau draf yang sedang tampil.
  * **Konfirmasi Pembuangan & Pengingat Ekspor:** Tombol **Baru / Reset**, **Batal Edit**, aksi **Edit** sertifikat lain saat formulir masih kotor, dan tombol **Keluar** (`logout()`) kini meminta konfirmasi terlebih dahulu melalui dialog aplikasi; ekspor/cetak langsung dari draf yang belum tersimpan turut menampilkan pengingat untuk menyimpannya ke database.


---

## [1.7.4] - 2026-11-22

### Fixed
* Penyelesaian seluruh temuan audit kode `/open-code-review-delegate` dan Karpathy Guidelines pada modul **Sertifikat Training (`FEAT-10`)**:
  * **Ukuran Kertas Cetak & Kebersihan Mode Cetak** (`src/style.css`, `src/app.js`): Menambahkan kelas `html.printing-certificate` agar aturan cetak global `285mm` pada laporan pajak tidak mengecilkan sertifikat F4 (`330 x 215 mm`) maupun A4 (`297 x 210 mm`), serta menambahkan pemulihan mode cetak cadangan (`matchMedia`, `focus`, dan sebelum `print_report`) saat `afterprint` tidak terpanggil di WKWebView macOS.
  * **Tanggal Default, State Form & Keamanan Sesi** (`src/app.js`, `src/index.html`): Menghitung `Tanggal Mulai` default secara relatif 3 bulan ke belakang dari tanggal hari ini agar valid sepanjang tahun, menambahkan `certPreviewSeq` anti-race pada pratinjau SVG, merapikan transisi state Pratinjau/Simpan/Logout, serta menghapus `novalidate` dan `src=""` kosong pada dialog pengaturan sertifikat.
  * **Integritas Database, Aset & Layout TTD Digital** (`src-tauri/src/db.rs`, `src-tauri/src/commands.rs`, `src-tauri/src/certificate.rs`, `tests/certificate_tests.rs`): Menjalankan migrasi `db::init_db` setelah pemulihan cadangan SQLite, meng-clamp `page` terhadap `total_pages` sebelum menghitung `offset` paginasi, menduplikasi ulang validasi lewat `resolve_certificate_fields()`, melepas lock DB saat I/O berkas aset dan mengembalikan `Option` saat unggahan dibatalkan, menulis aset via berkas sementara sebelum menghapus ekstensi lama, menyesuaikan posisi TTD digital agar bebas tumpang tindih pada paragraf panjang, menghapus kode mati, serta menambah regression test.


---

## [1.7.3] - 2026-11-22

### Changed
* Penyatuan frasa departemen tunggal ke baris pertama isi **Sertifikat Training (`FEAT-10`)** (`src-tauri/src/certificate.rs`, `tests/certificate_tests.rs`):
  * Saat hanya memilih satu departemen tanpa rotasi, `build_body_lines()` menggabungkan program dan departemen pada baris pertama (`for successfully completing the ... in the ... Department`) serta alamat dan tanggal pada baris kedua (`at Anda Bungalows & Restaurant, from ... to ...`), sehingga dua baris utama tampak seimbang tanpa baris tengah pendek yang terasa kosong.
  * Mode rotasi dua atau lebih departemen tetap menempatkan daftar departemen rotasi pada baris tengah terpusat tersendiri.

---

## [1.7.2] - 2026-11-21

### Changed
* Penyeragaman format tanggal lengkap dan penulisan departemen formal hotel pada modul **Sertifikat Training (`FEAT-10`)** (`src-tauri/src/certificate.rs`, `src/index.html`, `src/app.js`, `tests/certificate_tests.rs`):
  * `format_english_date_range()` kini selalu mencantumkan tahun pada tanggal awal maupun tanggal akhir (`from June 1, 2026 to November 21, 2026.`), sementara penekanan anti-pengulangan `Awarded on` saat tanggal terbit sama dengan tanggal selesai tetap dipertahankan.
  * `format_divisions_phrase()` kini menyisipkan awalan `"the ... Department"` secara otomatis tanpa duplikasi pada penempatan tunggal maupun rotasi lintas divisi (contoh: `in the Housekeeping Department (3 months) and the Food & Beverage Department (3 months)`), disertai penyesuaian pembungkusan baris teks untuk kertas F4 dan A4.

---

## [1.7.1] - 2026-11-21

### Changed
* Penyempurnaan deskripsi dan kalimat penutup pada modul **Sertifikat Training (`FEAT-10`)** (`src-tauri/src/certificate.rs`, `src-tauri/src/db.rs`, `src/index.html`, `src/style.css`, `src/app.js`, `tests/certificate_tests.rs`):
  * Menambahkan kolom `achievement_text` pada tabel `training_certificates` (dengan migrasi otomatis `ALTER TABLE` untuk database yang sudah ada) agar kalimat predikat/kompetensi peserta ikut tersimpan permanen dan dapat dicari lewat tabel riwayat.
  * Menambahkan pembuat baris **Bidang / Divisi Training** dinamis pada formulir utama yang mendukung penempatan tunggal maupun rotasi 2+ divisi beserta durasinya (contoh: `in Housekeeping (3 months) and Restaurant Waiter (3 months)`), ditambah pilihan preset predikat kompetensi berbahasa Inggris yang bebas disunting dan pembungkusan baris teks terpusat otomatis yang proporsional untuk F4 maupun A4.
  * Meringkas rentang tanggal dalam tahun yang sama menjadi `from June 1 to November 21, 2026.` serta menyembunyikan baris `Awarded on ...` secara otomatis apabila tanggal terbit sama dengan tanggal selesai agar kalimat sertifikat tidak berulang.

---

## [1.7.0] - 2026-11-21

### Added
* **Modul Sertifikat Training (`FEAT-10`)** (`src-tauri/src/certificate.rs`, `src-tauri/src/db.rs`, `src-tauri/src/commands.rs`, `src/index.html`, `src/style.css`, `src/app.js`, `tests/certificate_tests.rs`):
  * Menambahkan menu navigasi utama **Sertifikat Training** (global untuk properti `ANDA BUNGALOWS & RESTAURANT`) beserta pratinjau langsung WYSIWYG, form input cepat dengan tombol **Simpan & Tambah Berikutnya**, saran durasi otomatis bahasa Inggris, dan format tanggal cetak `Month Day, Year`.
  * Dukungan ukuran kertas bawaan **F4 / Folio Horizontal (`330 x 215 mm`)** dengan bingkai emas `#C67D24` inset `10 mm` di keempat sisi serta opsi **A4 Horizontal (`297 x 210 mm`)**, lengkap dengan 5 berkas font OFL terbundel (`Nunito Sans Condensed`, `Source Serif Pro`, `Libre Baskerville`, `Roboto`) dan logo PNG transparan bawaan.
  * Satu sumber SVG kanonik untuk ekspor **PDF vektor** (`svg2pdf`), **PNG 300 DPI** (`resvg` + `tiny-skia`), dan **cetak printer sistem tanpa margin**.
  * Penyimpanan persisten pada tabel SQLite `training_certificates` dengan penomoran otomatis berurutan `000/ABR/YYYY` yang reset tiap pergantian tahun terbit, pencarian/filter tahun/status serta paginasi SQL, kontrol peran (`staff` dapat membuat dan mengekspor/mencetak, `admin` dapat menyunting, membatalkan `revoked`, menghapus, dan mengatur logo/TTD/penandatangan default via dialog pengaturan).

---

## [1.6.5] - 2026-11-21

### Fixed
* Penyelesaian seluruh temuan audit `/open-code-review-delegate` dan penyeragaman format tanggal **`DD/MM/YY`** multi-format:
  * **Parser Tanggal Universal** (`src-tauri/src/excel_importer.rs`, `src-tauri/src/excel.rs`, `src-tauri/src/db.rs`): Menerima seluruh format umum (`DD/MM/YY`, `DD/MM-YY`, `DD.MM.YYYY`, `YYYY-MM-DD`, ISO datetime bertimestamp, nama bulan Indonesia/Inggris, serial Excel teks, serta `MM/DD/YY` saat hari > 12) dengan prioritas urutan `DD/MM/YY`. Pratinjau Optimizer kini menampilkan seluruh tanggal dalam format `DD/MM/YY`, sedangkan database menyimpannya secara kanonik sebagai `YYYY-MM-DD`.
  * **Ekspor 13 Kolom Berbasis Teks & `Total Night` Kosong** (`src-tauri/src/excel.rs`): `export_solution_to_excel()` kini mengonversi tanggal teks pada sumber menjadi serial tanggal Excel `dd/mm/yy`, mengisi `Total Night` kosong dari selisih `Check Out - Check In`, mengaktifkan rumus `H`/`I`/`K` dengan *cached result* akurat, serta menjaga seleksi indeks invalid pada cabang Legacy 2-kolom agar tidak menulis `SUM(F2:F1)`.
  * **Keamanan RBAC & Otorisasi Sesi** (`src-tauri/src/commands.rs`, `src/app.js`): `import_excel_file()` membatasi mode destruktif (`replace_period` dan `replace_all_unit`) hanya untuk Administrator; `auth_update_pin()` mewajibkan sesi aktif dan kepemilikan akun kecuali admin; `export_room_reservations_excel()` dan `download_excel_template()` menyaring pemisah jalur pada nama berkas bawaan.
  * **Sinkronisasi Tanggal Reservasi & Anomali** (`src-tauri/src/db.rs`, `src-tauri/src/optimizer.rs`): `db::update_transaction()` menggeser `check_in_date` dan `check_out_date` terkait secara atomik saat tanggal transaksi diubah; `analyze_room_issues()` menandai ketidakcocokan atau kekosongan `Total Night`; pratinjau footer `TARGET` dan gaya tabel di `src/app.js` / `src/style.css` diperjelas serta dilindungi `escapeHtml()`.

---

## [1.6.4] - 2026-11-21

### Fixed
* Perbaikan deteksi tanggal teks pada pencegahan bentrok kamar modul **Audit & Rekonsiliasi (Optimizer)** (`src-tauri/src/optimizer.rs`, `src-tauri/src/excel_importer.rs`):
  * `parse_flex_date()` kini memakai ulang parser tanggal fleksibel `excel_importer::parse_date_string` sehingga format tanggal teks campuran seperti `DD/MM-YY` (`01/10-26`, `11/10-26`), `DD.MM.YYYY`, maupun nama bulan Indonesia ikut dikenali penuh oleh detektor konflik kamar dan kendala anti-bentrok solver.
  * `item_stay_nights()` kini memprioritaskan selisih tanggal kalender `[check_in, check_out)` di atas kolom `Total Night` agar pemesanan multi-kamar yang mencatat *room-nights* tidak memicu bentrok semu pada malam berikutnya.
  * `analyze_room_issues()` kini melaporkan anomali eksplisit jika format tanggal Check-In suatu baris tetap tidak dapat dikenali alih-alih melewatinya tanpa peringatan.

---

## [1.6.3] - 2026-11-21

### Fixed
* Pencegahan bentrok jadwal kamar dan tanggal pada modul **Audit & Rekonsiliasi (Audit Target Solver)** (`solve_subset()` di `src-tauri/src/optimizer.rs`):
  * Menambahkan deteksi okupansi malam-kamar `(Room Number, Check In..Check Out)` sehingga dua transaksi pada kamar dan tanggal menginap yang tumpang tindih (termasuk notasi multi-kamar seperti `"07, 13"`) tidak dapat dipilih bersamaan, sementara check-out di hari yang sama dengan check-in baru tetap diizinkan dan nomor kamar asli tetap utuh.
  * `analyze_excel_file()` di `src-tauri/src/excel.rs` mengekspos daftar `room_conflicts` dan `room_anomalies` (mis. format kamar desimal `"5.1"` atau ketidaksesuaian `Total Kamar`), serta menjaga tanggal `Date Check in` yang berbeda dari kolom `DATE` tetap utuh saat ekspor template bersih 13 kolom.
  * Antarmuka Optimizer (`src/app.js`, `src/index.html`) kini mereset hasil solver lama saat pengguna mengganti berkas dan menampilkan kotak peringatan `#opt-conflict-warning` jika berkas sumber mengandung bentrok atau anomali kamar.

---

## [1.6.2] - 2026-11-21

### Changed
* Penyelarasan penuh modul **Audit & Rekonsiliasi (Audit Target Solver)** dan generator template 13 kolom dengan format template terbaru:
  * Tabel pratinjau Optimizer kini menampilkan ke-13 kolom (`DATE`, `NAME`, `Pax`, `Booking No`, `Nationality`, `Kamar`, `Jml Kamar`, `Check In`, `Check Out`, `Malam`, `Rate`, `Total Payment`, `Remarks`) serta nomor baris sumber dan label dinamis (`Total Payment (Kolom L)`, `50% Total Payment`).
  * Ekspor Optimizer (`export_solution_to_excel`), ekspor Ledger 13 kolom (`export_room_reservations_to_excel`), dan template unduhan Bungalows (`generate_import_template`) kini menulis tanggal serial `dd/mm/yy` serta rumus dinamis baris `H` (`=A{r}`), `I` (`=H{r}+J{r}`), dan `K` (`=IF(J{r}*G{r}>0,L{r}/J{r}/G{r},0)`) lengkap dengan cached result.
  * Deteksi header 13 kolom (`is_13_col_header`) kini menerima variasi nama kolom `Tanggal` di kolom A.

---

## [1.6.1] - 2026-11-21

### Fixed
* Sinkronisasi otomatis nilai `rate` dan validasi tanggal/nominal pada `db::update_transaction()`, `db::add_transaction()`, serta transaksi SQLite atomik pada `db::delete_period_transactions()`.
* Ekspor CSV pada rekapitulasi pajak (`exportRecapToCsv`) kini menempelkan elemen tautan sementara ke `document.body` dan membersihkan object URL setelah unduhan.
* Pelestarian format tanggal Excel (`dd/mm/yy`), cached result rumus `SUM`, dan penyertaan sheet `Referensi & Petunjuk` pada ekspor standalone 13 kolom di Optimizer serta pemformatan tanggal Check-In/Check-Out di `analyze_excel_file`.
* Perlindungan parsing `excel_importer` (batas serial tanggal valid, slicing ISO-8601 aman UTF-8, invarian fallback `check_out_date > check_in_date`, dan propagasi error hash/arsip) serta pelaporan `tax_report` (validasi tahun `1900..=2100` dan normalisasi label asal tahan huruf besar-kecil).
* Pemulihan/migrasi database (`restore_database`, `init_db_with_migration`) menggunakan SQLite Online Backup API agar aman terhadap mode WAL.
* Perbaikan UI `app.js`/`style.css`/`index.html`: sinkronisasi filter periode saat ganti unit, penghapusan awalan ganda `NIP. `, antrean dialog in-DOM, tarif pajak & nama perusahaan dinamis pada modal cetak, penyalinan teks angka Form 1 (`user-select: text`), pemindahan dependensi `objc2` khusus macOS di `Cargo.toml`, dan portabilitas suite pengujian.

### Security
* Penegakan `require_admin` pada perintah hapus massal `delete_period_transactions` dan `clean_duplicate_transactions` (serta penyembunyian tombol pembersihan duplikat untuk peran `staff` di UI), dan pengambilan ID admin langsung dari sesi `AppState` pada `auth_delete_user`.

---

## [1.6.0] - 2026-11-21

### Added
* Fitur **Edit & Hapus Rincian Reservasi (13 Kolom)** khusus Admin di tab Data Mentah (Ledger) melalui modal 13 kolom lengkap (`#modal-reservation`) dengan autocomplete daerah Indonesia & seluruh 198 negara dunia (`<datalist id="nationality-options">`) serta kalkulasi otomatis `Total Night` dan `Rate`.
* Sinkronisasi atomik dua arah antara tabel `room_reservations` dan `transactions` saat Admin mengubah atau menghapus baris reservasi/transaksi (`db::update_room_reservation()`, `db::delete_room_reservation()`, `update_transaction()`, `delete_transaction()`), sehingga Rekap Pajak 10% dan Form 1 Pariwisata tetap akurat.
* Tombol **Ekspor Excel (13 Kolom)** pada mode Rincian Reservasi (`export_room_reservations_excel`, `excel::export_room_reservations_to_excel()`) untuk mengekspor data hasil suntingan ke berkas `.xlsx` 13 kolom siap pakai beserta sheet `Referensi & Petunjuk` dan dropdown kolom `E`.

### Security
* Penegakan kontrol akses khusus Administrator (`require_admin`) pada `update_transaction`, `delete_transaction`, `update_room_reservation`, dan `delete_room_reservation` di backend Rust dan antarmuka tabel Ledger.

---

## [1.5.3] - 2026-11-21

### Added
* Daftar lengkap seluruh ~198 negara/wilayah dunia (A-Z) dan ~60 provinsi/kota utama Indonesia pada sheet `Referensi & Petunjuk` dan dropdown kolom `E` (`E2:E1000`) untuk template Excel 13 kolom bawaan aplikasi (`excel.rs`) maupun seluruh berkas template bulanan.
* Penonaktifan pemblokiran input pada validasi dropdown (`showErrorMessage = false`, `allowBlank = true`) agar operator tetap bebas mengetik nama negara/wilayah atau kota yang belum ada di dropdown.
* Penambahan `FOREIGN_OVERRIDES` pada `is_domestic_origin()` (`Papua Nugini`, `Papua New Guinea`) agar tidak bertabrakan dengan kata kunci provinsi `papua`.

---

## [1.5.2] - 2026-11-21

### Added
* Dukungan notasi awalan eksplisit (`IDN - Mataram`, `Domestik - Surabaya`, `WNI - Bali`, `INTL - Australia`, `Mancanegara - Prancis`, `WNA - Jerman`) pada `is_domestic_origin()` beserta normalisasi label asal di `normalize_origin_label()`.
* Perluasan cakupan kata kunci `DOMESTIC_KEYWORDS` mencakup 38 provinsi dan kota/kabupaten utama Indonesia pada Form 1 Dinas Pariwisata.
* Pembaruan template resmi Excel 13 kolom pada `generate_import_template()` dengan penambahan lembar kedua `Referensi & Petunjuk` dan contoh daerah asal spesifik (`Mataram`).

### Changed
* Parser header importer 13 kolom pada `excel_importer.rs` menerima variasi nama header `Nationality / Daerah Asal`, `Negara / Daerah Asal`, `Asal`, dan `Daerah Asal`.

---

## [1.5.1] - 2026-11-21

### Fixed
* Fallback perhitungan tanggal keluar pada `generate_tourism_report()` ketika `check_out_date <= check_in_date` sehingga durasi malam menginap (`total_nights`) tetap terhitung pada metrik kamar dan tempat tidur Form 1 Dinas Pariwisata.
* Pencocokan asal wisatawan domestik pada `is_domestic_origin()` menggunakan pencocokan batas kata untuk kata kunci pendek agar nama negara mancanegara seperti `Solomon Islands` tidak salah diklasifikasikan sebagai domestik.
* Query `get_available_months()` menyertakan periode bulan dari tabel `room_reservations` (`date`, `check_in_date`, dan `check_out_date`) bersama tabel `transactions`.
* Penghapusan fungsi tidak terpakai `db::record_import_log()`, pemindahan inline style statis pada `#view-tourism` ke class utilitas CSS, dan penggantian fixture path eksternal pada integration test agar mandiri.

### Security
* Penambahan perintah IPC `auth_logout` untuk mengosongkan status sesi pengguna `AppState.current_user` di backend Rust saat pengguna menekan tombol keluar dari frontend.

---

## [1.5.0] - 2026-11-21

### Added
* Modul baru **Pendataan Wisatawan (Form 1 Dinas Pariwisata Kabupaten Lombok Tengah)** pada menu **Pajak Daerah** untuk menampilkan seluruh data siap salin bagi formulir resmi bulanan (`FEAT-09`):
  * Tabel 4 minggu (`Minggu 1` s/d `Minggu 4` + `TOTAL`) mencakup Check-In/Check-Out Wisatawan Domestik & Mancanegara, Kamar `Occupied` & `Vacant` (*room-night*), dan Tempat Tidur `Check Out (Bed)` & `Occupied (Bed)` (*bed-night*).
  * Tabel peringkat 10 besar kunjungan **Mancanegara** vs **Nusantara** beserta daftar lengkap seluruh negara/daerah jika melebihi 10 entri.
  * Kalkulasi otomatis **Rata-rata Tinggal (Malam)** beserta indikator kategori `1-2 MALAM`, `3 MALAM`, dan `> 3 MALAM`, serta pengaturan kapasitas kamar (default 14) dan jenis akomodasi.
* Perintah Tauri IPC `get_tourism_report` dan fungsi agregasi `tax_report::generate_tourism_report`.

---

## [1.4.0] - 2026-11-20

### Added
* Mode tampilan toggle **Rincian Reservasi (13 Kolom)** di dalam tab Data Mentah (Ledger) untuk menampilkan seluruh kolom format unggahan terbaru (`DATE`, `NAME`, `Total Person`, `Booking Number`, `Nationality`, `Room Number`, `Total Kamar`, `Date Check In`, `Date Check Out`, `Total Night`, `Rate`, `Total Payment`, dan `Remarks`) lengkap dengan kartu ringkasan metrik (`Total Reservasi`, `Total Tamu`, `Total Malam`, `Total Payment`) serta filter periode, pencarian multi-atribut, dan paginasi SQL (`FEAT-04`).
* Perintah Tauri IPC `get_room_reservations` beserta fungsi paginasi & agregasi `db::get_paginated_room_reservations` di backend Rust.

---

## [1.3.1] - 2026-11-20

### Added
* Pemuatan dinamis seluruh akun pengguna terdaftar pada layar login (`refreshLoginUsers()`) serta indikator 8-digit dot PIN.

### Fixed
* Pemulihan database (`restore_database`) menggunakan SQLite Online Backup API yang aman terhadap mode WAL serta memvalidasi keberhasilan pembuatan salinan darurat `.pre_restore.bak`.
* Pemotongan kode unit aman UTF-8 pada nomor dokumen laporan pajak (`tax_report.rs`), guard pengecekan `imported_at` saat migrasi startup (`db.rs`), batas pembersihan baris dinamis pada ekspor Excel (`excel.rs`), dan konsistensi dialog konfirmasi in-DOM (`appConfirm`).

### Security
* Mitigasi DOM XSS melalui sanitasi `escapeHtml()` pada seluruh rendering tabel dan pratinjau di antarmuka.
* Pengaktifan Content Security Policy (CSP) pada Webview Tauri dan penghapusan inline form event handlers.
* Penegakan kontrol akses peran (`admin` vs `staff`) pada `AppState` backend Rust (`commands.rs`) dan pembatasan akses pengaturan pada antarmuka pengguna.

---

## [1.3.0] - 2026-11-07

### Added
* Tampilan pratinjau tabel hasil rekonsiliasi acak di layar aplikasi kini menampilkan seluruh kolom sesuai template 13 kolom baru (`Tanggal`, `Nama`, `Kamar`, `Check In`, `Check Out`, `Malam`, `Rate`, `Total Payment`, dan `Remarks`).
* Ekspor hasil rekonsiliasi format 13 kolom kini menghasilkan berkas `.xlsx` baru bersih terpisah yang langsung siap pakai dan 100% mengikuti struktur template 13 kolom (`FEAT-06`).

---

## [1.2.0] - 2026-11-07

### Added
* Dukungan format Excel 13 kolom reservasi kamar tamu (`Book1.xlsx` / `Rekap Tamu`) pada modul Audit Target Solver (Optimizer).
* Deteksi otomatis target 50% dari baris footer dan kalkulasi subset acak berbasis multi-start randomized greedy.
* Ekspor hasil acak 13 kolom ke Kolom O s/d AA pada lembar kerja sumber serta pembuatan lembar kerja bersih baru `Rekap Tamu (Hasil Acak)`.

### Changed
* Modul Audit Target Solver (`FEAT-06`) kini mendukung format ganda (Format 2 Kolom Legacy dan Format 13 Kolom Reservasi Kamar) secara otomatis tanpa mengubah antarmuka maupun logika solver lama.

---

## [1.1.0] - 2026-11-07

### Added
* Tabel basis data baru `room_reservations` untuk menyimpan struktur 13 kolom reservasi kamar tamu (`FEAT-05`).
* Dukungan pengenalan format tanggal teks 2-digit tahun `DD/MM-YY`, `DD/MM/YY`, `DD-MM-YY`, dan `DD.MM.YY`.
* Generator template resmi unduh Excel 13 kolom (`Rekap Tamu`) untuk unit Bungalows.

### Changed
* Modul impor Excel kini mendeteksi berkas 13 kolom reservasi kamar secara otomatis dan melakukan dual-write atomik ke tabel `transactions` dan `room_reservations`. Format 3 kolom lama tetap didukung normal ke tabel `transactions` tanpa membuat baris kosong di tabel reservasi.

---

## [1.0.1] - 2026-11-06

### Changed
* Penamaan berkas default pada dialog cetak laporan (Simpan sebagai PDF) dan ekspor CSV kini otomatis menggunakan nomor laporan resmi yang disanitasi (`FEAT-03`).
* Perintah Tauri IPC `print_report` kini menerima argumen opsional `title` untuk sinkronisasi judul native window saat mencetak.
* Penambahan perintah Tauri IPC `set_window_title` untuk mengatur judul native window secara terprogram.

### Fixed
* Memperbaiki judul dialog cetak PDF pada macOS yang sebelumnya tetap menggunakan judul aplikasi default karena WKWebView membaca judul jendela sistem (`NSWindow.title`).

---

## [1.0.0] - 2026-11-06

### Added
* Rilis perdana Anda ERP desktop berbasis Tauri v2 dan Rust.
* Modul autentikasi pengguna berbasis PIN kriptografis PBKDF2 HMAC-SHA512 (`FEAT-01`).
* Modul rekapitulasi kalender pajak bulanan dan PB1 10% Dispenda Lombok Tengah (`FEAT-02`).
* Modul cetak formulir resmi A4 landscape dengan pratinjau interaktif (`FEAT-03`).
* Modul pencatatan transaksi harian (ledger data mentah) dan paginasi SQL (`FEAT-04`).
* Modul impor berkas spreadsheet Excel via parser Calamine dan auto-arsip fisik (`FEAT-05`).
* Modul rekonsiliasi audit target subset-sum optimizer (`FEAT-06`).
* Manajemen multi-unit usaha untuk Bungalows dan Restaurant (`FEAT-07`).
* Pencadangan database online SQLite dan prosedur pemulihan bencana (`FEAT-08`).
