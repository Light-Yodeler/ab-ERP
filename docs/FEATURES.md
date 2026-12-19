# Katalog Fitur: Anda ERP

Daftar seluruh fitur aplikasi beserta kegunaan, aturan kerja, berkas yang mengimplementasikan, dan pengaturan yang memengaruhinya. Setiap fitur memiliki ID tetap `FEAT-NN` yang tidak pernah diubah.

---

## Modul 1: Autentikasi Pengguna

### FEAT-01: Autentikasi PIN Kriptografis
* **Kegunaan:** Mengamankan akses aplikasi desktop dengan keypad PIN numerik cepat tanpa memerlukan koneksi internet.
* **Pemicu:** Pengguna memilih akun pada layar login (`admin` atau `staff`) dan menekan PIN lalu menekan tombol Masuk ke Sistem.
* **Aturan Kerja:**
  1. PIN minimal 4 digit dan maksimal 8 digit numerik.
  2. Verifikasi menggunakan algoritma PBKDF2 HMAC-SHA512 dengan 10.000 iterasi dan salt acak hex 32 karakter.
  3. Verifikasi dilakukan dengan pembandingan waktu konstan (*constant-time comparison*) untuk mencegah serangan *timing attack*.
  4. Pengguna dengan peran `admin` memiliki akses penuh termasuk manajemen akun dan pengaturan basis data. Pengguna dengan peran `staff` dibatasi pada operasional harian.
* **Berkas Terkait:**
  * Backend: `src-tauri/src/auth.rs` (`verify_pin()`, `hash_pin()`), `src-tauri/src/commands.rs` (`auth_login()`, `auth_logout()`)
  * Frontend: `src/app.js` (`submitLogin()`, `logout()`, `handlePinInput()`)
* **Pengaturan:** Tabel `users` pada basis data lokal SQLite.

---

## Modul 2: Rekapitulasi Pajak Daerah

### FEAT-02: Rekapitulasi Kalender Pajak Bulanan & PB1 10%
* **Kegunaan:** Menghitung total omset kotor, pajak daerah terutang 10%, dan pendapatan bersih selama 1 s/d 31 hari kalender untuk pelaporan Bapenda.
* **Pemicu:** Pengguna membuka tab Rekapitulasi Pajak atau memilih periode bulan tertentu.
* **Aturan Kerja:**
  1. Mengumpulkan transaksi harian pada unit aktif untuk periode bulan `YYYY-MM`.
  2. Memetakan omset per hari kalender (1 s/d 28, 29, 30, atau 31 tergantung jumlah hari pada bulan tersebut).
  3. Menghitung tarif pajak terutang tepat 10% (`total_revenue * 0.10`).
  4. Menghitung pendapatan bersih (`total_revenue - tax_due`).
  5. Menghasilkan nomor dokumen unik berformat `No: ANDA-<UNIT>/<TAHUN>-<BULAN>/<HASH>`.
* **Berkas Terkait:**
  * Backend: `src-tauri/src/tax_report.rs` (`generate_tax_recap()`)
  * Frontend: `src/app.js` (`loadRecapData()`, `renderRecapTable()`, `renderRecapChart()`)
* **Pengaturan:** Tabel `settings` (`tax_rate`, default 0.10).

### FEAT-03: Cetak Formulir Resmi A4 Landscape & Ekspor PDF / CSV Laporan
* **Kegunaan:** Menyediakan formulir cetak resmi standar Bapenda siap tanda tangan serta ekspor berkas PDF vektor dan CSV dengan penamaan nomor dokumen otomatis.
* **Pemicu:** Pengguna menekan tombol Cetak Formulir Resmi pada tab rekapitulasi.
* **Aturan Kerja:**
  1. Membuka modal pratinjau A4 landscape yang memuat kop surat usaha (`businessName`, `businessAddress`, `contactNumber`, dan `npwpd` dari Profil Usaha), nomor dokumen, tabel 31 hari, grafik batang omset, ringkasan setoran pajak, dan kolom tanda tangan pimpinan/petugas.
  2. Tombol **Simpan PDF** (`#btn-export-report-pdf`) mengekspor formulir langsung ke PDF vektor A4 Landscape melalui Rust (`render_tax_report_svg()` -> `svg2pdf`) tanpa melalui panel cetak WebKit, dilengkapi opsi **Sertakan Kolom Tanda Tangan** (`#chk-toggle-signatures`).
  3. Tombol **Cetak ke Printer** (`#btn-trigger-print`) merender SVG kanonik ke `#report-print-stage` (`body.printing-report`), menyinkronkan judul jendela sistem (`NSWindow.title`) ke nomor laporan tersanitasi, lalu membuka dialog pencetakan native macOS dengan salinan `NSPrintInfo`, *guard* `attachedSheet`, inisialisasi `frame` `WKPrintingView`, serta `canSpawnSeparateThread = true`.
  4. Karakter yang tidak diizinkan sistem berkas seperti garis miring (`/`) dan titik dua (`:`) otomatis diubah menjadi tanda hubung (`-`) atau garis bawah (`_`).
  5. Saat pengguna menekan Ekspor CSV, berkas diunduh dengan nama `<nomor_laporan>.csv`.
  6. Saat modal atau dialog cetak ditutup, mode cetak dan judul jendela otomatis dibersihkan kembali ke judul bawaan aplikasi.
* **Berkas Terkait:**
  * Backend: `src-tauri/src/tax_report.rs` (`render_tax_report_svg()`, `export_tax_report_pdf()`), `src-tauri/src/commands.rs` (`render_tax_report_svg()`, `export_tax_report_pdf()`, `print_report()`, `set_window_title()`)
  * Frontend: `src/index.html`, `src/style.css`, `src/app.js` (`openPrintReportModal()`, `cleanupReportPrintMode()`, `getCleanReportFileName()`, `exportRecapToCsv()`)
* **Pengaturan:** Opsi sertakan tanda tangan (`chk-toggle-signatures`).

---

## Modul 3: Buku Besar Data Mentah (Ledger)

### FEAT-04: Ledger Transaksi, Rincian Reservasi 13 Kolom & Paginasi SQL
* **Kegunaan:** Mengelola data transaksi mentah harian maupun melihat rincian tamu reservasi kamar format 13 kolom lengkap dengan pencarian, metrik ringkasan, dan pagination berbasis database.
* **Pemicu:** Pengguna membuka tab Data Mentah (Ledger), memilih mode tampilan (`Ringkas (3 Kolom)` atau `Rincian Reservasi (13 Kolom)`), atau melakukan pencarian/filter.
* **Aturan Kerja:**
  1. Mengambil data transaksi atau rincian reservasi kamar dengan filter unit, filter bulan, dan query pencarian multi-atribut (nama tamu, nomor kamar, kode booking, negara, remarks/OTA, tanggal).
  2. Paginasi SQL menggunakan `LIMIT` dan `OFFSET` dengan opsi 25, 50, atau 100 baris per halaman.
  3. Pada mode Rincian Reservasi (13 Kolom), menampilkan 4 kartu metrik ringkasan (`Total Reservasi`, `Total Tamu (Pax)`, `Total Malam`, `Total Payment`) serta seluruh 13 kolom (`DATE`, `NAME`, `Total Person`, `Booking Number`, `Nationality`, `Room Number`, `Total Kamar`, `Date Check In`, `Date Check Out`, `Total Night`, `Rate`, `Total Payment`, `Remarks`).
  4. Menyediakan fungsi tambah, ubah, dan hapus transaksi serta tombol pembersihan transaksi duplikat pada mode Ringkas (3 Kolom), serta fungsi edit/hapus rincian reservasi 13 kolom khusus Admin (disinkronkan atomik dengan tabel `transactions`, Rekap Pajak 10%, dan Form 1 Pariwisata) dan ekspor `.xlsx` 13 kolom pada mode Rincian Reservasi (`FEAT-04`).
* **Berkas Terkait:**
  * Backend: `src-tauri/src/db.rs` (`get_transactions()`, `get_paginated_room_reservations()`, `add_transaction()`, `update_transaction()`, `delete_transaction()`, `update_room_reservation()`, `delete_room_reservation()`), `src-tauri/src/excel.rs` (`export_room_reservations_to_excel()`), `src-tauri/src/commands.rs` (`get_room_reservations()`, `update_room_reservation()`, `delete_room_reservation()`, `export_room_reservations_excel()`, `get_origin_reference_list()`)
  * Frontend: `src/app.js` (`loadLedgerData()`, `updateLedgerModeUI()`, `openReservationModal()`, `saveReservation()`, `loadOriginDatalist()`)
* **Pengaturan:** Indeks komposit `idx_transactions_lookup` dan `idx_room_res_unit_date` pada SQLite.

---

## Modul 4: Pengimpor Spreadsheet Excel

### FEAT-05: Impor Spreadsheet Excel & Auto-Arsip Fisik
* **Kegunaan:** Membaca berkas spreadsheet Excel harian tanpa dependensi Microsoft Office, memvalidasi kolom, dan mengarsipkan salinan berkas fisik.
* **Pemicu:** Pengguna memilih berkas spreadsheet `.xlsx` atau `.xls` pada tab Unggah & Impor Excel.
* **Aturan Kerja:**
  1. Parser Calamine membaca lembar kerja pertama, mendeteksi secara otomatis apakah berkas bertipe 13 kolom reservasi kamar tamu (`DATE`, `NAME`, `Total Payment`, dll.) atau 3 kolom pendapatan ringkas (`Tanggal`, `Total`, `Keterangan`).
  2. Normalisasi tanggal menerima beragam format (`DD/MM/YY`, `DD/MM-YY`, `DD.MM.YYYY`, ISO-8601 + waktu, serial Excel, maupun teks bulan Indonesia/Inggris), menampilkan format seragam `DD/MM/YY` pada pratinjau Optimizer/ekspor Excel, dan menyimpan kanonik `YYYY-MM-DD` di database.
  3. Pada berkas 13 kolom reservasi, sistem melakukan dual-write atomik ke tabel `transactions` (omset harian) dan tabel `room_reservations` (detail 13 atribut tamu dan kamar). Berkas 3 kolom ringkas hanya mengisi tabel `transactions` tanpa membuat baris kosong di tabel reservasi.
  4. Parser mengabaikan baris ringkasan footer (`TOTAL` / `JUMLAH`) dan kebal terhadap eror formula Excel (`#DIV/0!`).
  5. Melakukan hashing SHA-256 berkas sumber untuk mendeteksi berkas duplikat yang pernah diimpor.
  6. Opsi penanganan data mencakup Timpa Periode / Timpa Unit (*Replace*, khusus Admin) atau Lewati Duplikat (*Append Skip*).
  7. Salinan fisik berkas disimpan secara otomatis ke direktori arsip lokal (`arsip_excel/`).
* **Berkas Terkait:**
  * Backend: `src-tauri/src/excel_importer.rs` (`import_excel()`, `preview_excel_import()`)
  * Frontend: `src/app.js` (`handleFileValidationAndPreview()`)
* **Pengaturan:** Direktori penyimpanan arsip pada `app_data_dir/arsip_excel`.

---

## Modul 5: Audit Target Solver (Optimizer)

### FEAT-06: Subset-Sum Optimizer & In-Place Write
* **Kegunaan:** Menemukan kombinasi baris transaksi harian agar totalnya mendekati nilai target pelaporan tertentu (misalnya baris 80 target nominal) dalam waktu sub-milidetik.
* **Pemicu:** Pengguna mengunggah berkas Excel target pada tab Audit Target Solver dan menekan tombol Jalankan Solver.
* **Aturan Kerja:**
  1. Mendeteksi secara otomatis struktur lembar kerja: format 2 kolom lama (`Tanggal`, `Total`) atau format 13 kolom reservasi kamar (`DATE`, `NAME`, `Total Payment`).
  2. Mendeteksi target secara dinamis dari baris footer (contoh: baris formula `=TOTAL / 2` pada baris 79) atau default 50% dari total omset.
  3. Menjalankan algoritma kombinatorial *Multi-Start Randomized Greedy + 2-Opt Local Search* secara paralel via Rayon.
  4. Memastikan selisih total subset terhadap target berada dalam ambang toleransi kecil.
  5. Tombol Buat Variasi Baru menghasilkan variasi kombinasi transaksi berbeda dengan nilai selisih yang setara.
  6. Pada format 2 kolom lama, hasil acak ditulis ke kolom E & F file Excel beserta formula `=SUM(F2:F...)`.
  7. Pada format 13 kolom, tabel pratinjau antarmuka menampilkan seluruh 13 kolom lengkap (`DATE`, `NAME`, `Pax`, `Booking No`, `Nationality`, `Kamar`, `Jml Kamar`, `Check In`, `Check Out`, `Malam`, `Rate`, `Total Payment`, `Remarks`), dan tombol ekspor menghasilkan berkas `.xlsx` baru bersih terpisah yang langsung siap pakai dengan rumus dinamis `H`/`I`/`K`, format tanggal `dd/mm/yy`, serta lembar `Referensi & Petunjuk` dan dropdown kolom `E`.
  8. Solver memvalidasi jadwal kamar `(Room Number, Check In..Check Out)` sebagai kendala keras anti-bentrok agar dua tamu tidak pernah menempati kamar yang sama pada malam yang sama, serta menampilkan peringatan pada antarmuka jika berkas sumber mengandung bentrok kamar atau anomali data kamar (tanpa mengubah nomor kamar asli).
* **Berkas Terkait:**
  * Backend: `src-tauri/src/optimizer.rs` (`solve_subset()`, `analyze_room_issues()`), `src-tauri/src/excel.rs` (`analyze_excel_file()`, `export_solution_to_excel()`)
  * Frontend: `src/app.js` (`runOptimizerSolver()`, `exportOptimizerExcel()`)
* **Pengaturan:** Parameter `tolerance` (default 100.0) dan `max_iterations` (default 50.000).

---

## Modul 6: Multi-Unit Usaha & Manajemen Sistem

### FEAT-07: Manajemen Multi-Unit Usaha
* **Kegunaan:** Memisahkan pembukuan dan pelaporan pajak antara unit Bungalows dan Restaurant.
* **Pemicu:** Pengguna memilih switcher unit di header aplikasi atau mengelola unit di modal pengaturan.
* **Aturan Kerja:**
  1. Setiap transaksi terikat pada `unit` tertentu.
  2. Seluruh filter rekapitulasi, buku besar, dan impor berkas terisolasi sesuai unit aktif.
  3. Kode unit otomatis disingkat (contoh: `BGW` untuk Bungalows, `RST` untuk Restaurant) pada nomor dokumen resmi.
* **Berkas Terkait:**
  * Backend: `src-tauri/src/db.rs` (`get_units()`, `add_unit()`, `update_unit()`)
  * Frontend: `src/app.js` (`initNav()`, `loadActiveView()`)
* **Pengaturan:** Tabel `units` pada SQLite.

### FEAT-08: Backup Online SQLite & Pemulihan Bencana
* **Kegunaan:** Menjamin keamanan data operasional dengan fasilitas pencadangan hot-backup tanpa menghentikan aplikasi.
* **Pemicu:** Pengguna menekan tombol Cadangkan Database Sekarang atau Pulihkan Database dari modal pengaturan.
* **Aturan Kerja:**
  1. Pencadangan menggunakan SQLite Online Backup API (`rusqlite::backup`), menghasilkan berkas `.sqlite` mandiri yang konsisten.
  2. Sebelum memulihkan data dari berkas cadangan, aplikasi membuat salinan darurat otomatis `.pre_restore.bak` dari database aktif.
  3. Setelah pemulihan selesai, aplikasi memuat ulang seluruh data memori dan menyegarkan tampilan modul aktif.
* **Berkas Terkait:**
  * Backend: `src-tauri/src/db.rs` (`backup_database()`, `restore_database()`)
  * Frontend: `src/app.js` (`initSettingsModal()`)
* **Pengaturan:** Lokasi penyimpanan database SQLite lokal di folder data aplikasi pengguna.

---

## Modul 7: Pendataan Wisatawan Dinas Pariwisata

### FEAT-09: Rekap Bulanan Pendataan Wisatawan (Form 1 Dinas Pariwisata)
* **Kegunaan:** Menyediakan seluruh angka siap salin untuk mengisi formulir resmi **Pendataan Wisatawan Per Bulan (Form 1: Dinas Pariwisata Kabupaten Lombok Tengah)** secara otomatis dari data reservasi 13 kolom.
* **Pemicu:** Pengguna memilih menu **Pajak Daerah → Pendataan Wisatawan (Form 1)**, lalu memilih periode bulan, kapasitas kamar, dan jenis akomodasi.
* **Aturan Kerja:**
  1. Memecah periode bulan ke dalam 4 baris mingguan (`Minggu 1 (1-7)`, `Minggu 2 (8-14)`, `Minggu 3 (15-21)`, `Minggu 4 (22-akhir bulan)`).
  2. Mengklasifikasikan tamu **Domestik (Nusantara)** vs **Mancanegara** berdasarkan kolom `nationality` (mendukung kota/38 provinsi Indonesia, notasi eksplisit `IDN - Kota` / `INTL - Negara`, serta seluruh ~198 negara/wilayah dunia termasuk `Papua Nugini` dan input negara kustom tak terdaftar) serta menghitung jumlah tamu Check-In dan Check-Out per minggu.
  3. Menghitung `Occupied` dan `Vacant` kamar dalam satuan *room-night* serta `Check Out (Bed)` dan `Occupied (Bed)` tempat tidur dalam satuan *bed-night* berdasarkan rentang hari menginap aktif (`check_in_date <= tanggal < check_out_date`).
  4. Mengagregasi kunjungan wisatawan per negara/daerah asal yang diurutkan dari jumlah tamu terbanyak (menampilkan 10 baris sesuai blanko cetak beserta daftar lengkap bila melebihi 10 asal).
  5. Menghitung rata-rata lama tinggal (malam) beserta kategori indikator berbasis pembulatan terdekat (`< 2,5` → `1-2 MALAM`, `2,5-3,49` → `3 MALAM`, `>= 3,5` → `> 3 MALAM`).
  6. Menyediakan ekspor PDF vektor A4 Portrait (`210 x 297 mm`) langsung melalui tombol **Simpan PDF** (`#btn-export-tourism-pdf`) dengan isi identitas akomodasi, 4 kartu ringkasan, tabel mingguan, Top 10 negara/daerah asal, indikator lama tinggal, dan blok tanda tangan pengelola.
* **Berkas Terkait:**
  * Backend: `src-tauri/src/tax_report.rs` (`generate_tourism_report()`, `render_tourism_report_svg()`, `export_tourism_report_pdf()`, `is_domestic_origin()`, `normalize_origin_label()`), `src-tauri/src/excel.rs` (`generate_import_template()`), `src-tauri/src/commands.rs` (`get_tourism_report()`, `export_tourism_report_pdf()`)
  * Frontend: `src/app.js` (`initTourismModule()`, `loadTourismData()`), `src/index.html` (`#view-tourism`)
* **Pengaturan:** Jumlah kamar (`anda_erp_room_capacity`, default `14`) dan jenis akomodasi (`anda_erp_acc_type`, default `Hotel Non Bintang`).

---

## Modul 8: Sertifikat Pelatihan Properti

### FEAT-10: Generator & Arsip Sertifikat Training (`ANDA BUNGALOWS & RESTAURANT`)
* **Kegunaan:** Menerbitkan, menyimpan, mengelola, dan mengekspor sertifikat penyelesaian program *training* secara konsisten sesuai desain Canva properti tanpa aplikasi desain eksternal.
* **Pemicu:** Pengguna memilih menu langsung **Sertifikat Training** pada bilah navigasi utama (tersedia global untuk seluruh properti).
* **Aturan Kerja:**
  1. Mendukung pilihan ukuran kertas **F4 / Folio Horizontal (`330 x 215 mm`, bawaan)** dan **A4 Horizontal (`297 x 210 mm`)** dengan bingkai emas `#C67D24` berjarak `10 mm` di keempat sisi serta tipografi terbundel luring (`Nunito Sans Condensed`, `Source Serif Pro`, `Libre Baskerville`, `Roboto`).
  2. Mengelola katalog **Departemen Hospitality** (10 data awal: `KIT`, `FB`, `BAR`, `FO`, `HK`, `MNT`, `SM`, `ADM`, `SEC`, `SPA`) beserta deskripsi program dan daftar kompetensi khusus di tabel `departments`, serta katalog **Jenis Program** (`OJT`, `INT`, `APP`, `MT`, `WS`, `REF`, `CERT`) beserta durasi standar di tabel `program_types` langsung dari database SQLite.
  3. Menomori sertifikat secara otomatis dan atomik lewat tabel `certificate_sequences` dengan format `NNN/ABR-{KODE_DEPT}/{BULAN_ROMAWI}/{TAHUN}` (1 departemen memakai kode departemen seperti `004/ABR-FO/XI/2025`, rotasi 2+ departemen memakai kode `ROT` seperti `005/ABR-ROT/XI/2025`, dan tanpa departemen memakai `001/ABR/XI/2026`), naik monoton per tahun tanpa memakai ulang nomor yang dihapus, tetap dapat disunting manual sebelum diterbitkan, dijamin unik (*case-insensitive*), dan **terkunci permanen setelah diterbitkan** (`update_certificate()` dan UI `#cert-no` read-only menolak perubahan nomor meskipun departemen diubah menjadi rotasi).
  4. Menormalkan kapitalisasi nama penerima beserta gelar depan maupun belakang (`normalize_recipient_name`, mis. `dr.`, `Dr.`, `Prof.`, `H.`, `Hj.`, `K.H.`, `A.Md.Par.`, `S.Tr.Par.`, `S.E.`, `M.M.`, `MBA`, `Sp.PD`), partikel (`bin`, `binti`, kata pertama setelah gelar seperti `H. La Ode`), apostrof (`Ma'ruf`, `O'Connor`), dan tanda hubung.
  5. Menyusun kalimat inti dari template bervariabel (`body_template` / `certBodyTemplate`: `{durasi}`, `{jenis_program}`, `{departemen}`, `{properti}`, `{mulai}` / `{tanggal_mulai}`, `{selesai}` / `{tanggal_selesai}`), meruntuhkan frasa `"in the {departemen}"` saat tanpa departemen, meringkas span satu hari menjadi `"on {mulai}"`, menampilkan baris `"Issued in [kota], on [tanggal]"` (`issued_city`), menampilkan seluruh tanggal tabel/formulir dalam format `DD/MM/YYYY`, **memblokir penyimpanan** (di UI maupun `resolve_certificate_fields()`) bila total durasi divisi melebihi periode utama serta memberi peringatan non-blokir bila lebih singkat, serta menyediakan deskripsi program (`The program covered ...`) dan kalimat kompetensi utuh (`"The trainee demonstrated competence in ..."`) dengan pemisah anti-ambigu (`as well as` / titik koma) untuk 1, 2, dan 3+ item.
  6. Menggunakan satu sumber SVG kanonik untuk **pratinjau langsung di layar**, **ekspor PDF vektor** (`svg2pdf`), **unduhan PNG 300 DPI** (`resvg` + `tiny-skia`), serta **dialog cetak sistem borderless**.
  7. Melindungi draf yang belum disimpan melalui penyimpan otomatis `localStorage` per akun (`anda_erp_cert_draft_<username>`), indikator **Belum Disimpan**, konfirmasi saat reset/ganti edit/keluar, serta **pratinjau arsip non-destruktif** yang menampilkan rekaman riwayat di panel pratinjau tanpa menimpa isi formulir yang sedang dikerjakan.
  8. Kontrol akses berbasis peran: `admin` dan `staff` dapat membuat sertifikat baru, memantau riwayat, mencari/memfilter berdasarkan tahun atau status, mencetak, dan mengekspor PDF/PNG; hanya `admin` yang dapat menyunting data tersimpan, membatalkan/mengaktifkan status (`active` / `revoked`), menghapus rekaman, mengelola katalog departemen & jenis program, mengganti logo PNG / tanda tangan digital, serta mengubah pengaturan default (`certIssuedCity`, `certBodyTemplate`, penandatangan, dan ukuran kertas).
* **Berkas Terkait:**
  * Backend: `src-tauri/src/certificate.rs` (`render_certificate_svg()`, `render_body_template()`, `format_issued_line()`, `normalize_recipient_name()`, `render_certificate_pdf_bytes()`, `render_certificate_png_bytes()`, `validate_and_save_asset()`), `src-tauri/src/db.rs` (`create_certificate()`, `update_certificate()`, `get_paginated_certificates()`, `get_next_certificate_number()`, `get_departments()`, `save_department()`, `delete_department()`, `get_program_types()`, `save_program_type()`, `delete_program_type()`), `src-tauri/src/commands.rs` (`create_certificate()`, `preview_certificate_svg()`, `export_certificate_pdf()`, `export_certificate_png()`, `print_certificate()`, `get_departments()`, `save_department()`, `delete_department()`, `get_program_types()`, `save_program_type()`, `delete_program_type()`)
  * Frontend: `src/app.js` (`initCertificatesModule()`, `initCertCatalogDialog()`, `renderDeptCriteriaPanel()`, `submitCertificateForm()`, `saveCertDraftToStorage()`, `enterArchivePreviewMode()`, `exportCertificateFormat()`, `printCertificateDocument()`), `src/index.html` (`#view-certificates`, `#dialog-cert-settings`, `#dialog-cert-catalog`), `src/style.css`, `src/assets/fonts/`
* **Pengaturan:** Kunci `businessName` (Profil Usaha untuk judul properti dan variabel `{properti}`), `certSignerName` (bawaan `Agus Sumardi Wijaya`), `certSignerTitle` (bawaan `General Manager`), `certProgramName` (bawaan `hospitality training program`), `certPaperSize` (`F4`), `certIssuedCity` (bawaan `Kuta, Lombok`), `certBodyTemplate`, `certShowSignature` (`0`), `certLogoFile`, dan `certSignatureFile` pada tabel `settings` serta folder `cert_assets/`.

---

## Modul 9: Invoice Tamu Kamar & Restoran (Mandiri, Mode Cloud & Aplikasi Android)

### FEAT-11: Pembuatan & Arsip Invoice Kamar & Resto (Lokal & Cloud Sync)
* **Kegunaan:** Menggantikan pembuatan invoice Excel manual untuk tamu dan agen pada unit **Kamar (Bungalows)** maupun **Resto (Restaurant)** dengan perhitungan otomatis, revisi fleksibel, penomoran tahunan rapi, pratinjau langsung A4 Portrait, ekspor PDF 1-klik, cetak printer, serta sinkronisasi multi-perangkat antara Desktop Anda ERP dan aplikasi pendamping Android `Anda Invoice` melalui Cloudflare Workers + D1.
* **Pemicu:** Pengguna memilih menu langsung **Invoice** pada bilah navigasi atas desktop (lalu memilih tipe **Invoice Kamar** atau **Invoice Resto**), membuka modal **Sinkron Cloud & Migrasi** (`admin`), atau membuka aplikasi mobile `invoice-android` yang terhubung ke URL Worker Cloudflare.
* **Aturan Kerja:**
  1. **Berdiri sendiri:** Seluruh transaksi pembuatan, pembaruan, pembatalan, dan penghapusan invoice pada SQLite lokal hanya menulis ke tabel `invoices`, `invoice_items`, `invoice_sequences`, `invoice_holds`, `invoice_catalog_items`, dan `invoice_bank_accounts` serta tidak mengubah `transactions`, `room_reservations`, maupun `tax_report`. Modul non-invoice (Rekap Pajak, Form 1, Ledger, Impor Excel, Optimizer, Sertifikat Training) tetap beroperasi 100% lokal dan offline.
  2. **Auto-Save draf & fitur Tahan (Hold):** Setiap perubahan formulir invoice baru atau editan yang belum disimpan otomatis tersimpan sementara per akun di `localStorage` (`saveInvDraftToStorage()`) dan dipulihkan saat modul dibuka kembali setelah keluar atau menutup aplikasi. Tombol **Tahan (Hold)** menyimpan antrean draf ke tabel `invoice_holds` (SQLite lokal atau D1 saat Mode Cloud aktif) agar staf dapat melayani beberapa tamu bergantian dan melanjutkan kapan saja.
  3. **Penomoran otomatis monoton & penguncian pasca simpan:** Penomoran otomatis memakai format `INV/ABR-RM/{BULAN_ROMAWI}/{TAHUN}/{NNN}` untuk Kamar dan `INV/ABR-RST/{BULAN_ROMAWI}/{TAHUN}/{NNN}` untuk Resto (seragam dengan inisial perusahaan `ABR` pada modul sertifikat, sambil tetap menjaga kontinuitas urutan terhadap nomor lama `INV/KMR`/`INV/RST` yang sudah tersimpan) lewat tabel `invoice_sequences(invoice_type, year, last_seq)` tanpa memakai ulang nomor yang telah terbit/dihapus; nomor dapat disunting manual sebelum disimpan pertama kali, dijamin unik (*case-insensitive*), dan bersama tipe invoice terkunci setelah tersimpan (gunakan **Duplikat ke Baru** untuk membuat salinan bernomor baru).
  4. **Katalog Item & Rekening Bank + input manual tetap fleksibel:** Pengguna dapat menyimpan daftar item kamar/resto ke `invoice_catalog_items` serta daftar rekening bank ke `invoice_bank_accounts` melalui dialog `#dialog-inv-catalog` (atau tab Katalog & Bank di Android), memilih item dari dropdown/autocomplete maupun mengetik dan menyunting nama serta harga item secara manual.
  5. **Kalkulasi item dinamis (maks. 25 baris), diskon, pajak opsional, DP, & Pelunasan:** Kamar menghitung `Qty x Nights x Price` (durasi malam terhitung otomatis dari Check-in ke Check-out dan tetap dapat disesuaikan per baris); Resto menghitung `Qty x Price` bila `Days` kosong/`-` atau `Qty x Days x Price` bila `Days` diisi (`> 0`). Diskon total mendukung tidak ada diskon, persen (`%`), atau nominal (`Rp`). Pajak/PB1 bersifat opsional per invoice (`tax_enabled`, tarif bawaan `10%`) yang dihitung dari `(Subtotal - Discount) x Tax%`, dengan kolom pembayaran terpisah untuk `down_payment` (DP) dan `settlement_amount` (Pelunasan; divalidasi `DP + Pelunasan <= Total`). Perhitungan inti dibagi lewat `invoice-core` (`compute_invoice_totals()`) dan disinkronkan oleh `invoice-cloud`.
  6. **Status pembayaran otomatis & tombol cepat Tandai Lunas:** Untuk invoice aktif, status dihitung otomatis menjadi `unpaid` (`DP = 0` dan `Pelunasan = 0`), `dp` (`0 < DP + Pelunasan < Total`), atau `paid` (`Total Due = 0`). Tombol **Tandai Lunas** mengisi kolom `Pelunasan` sebesar sisa tagihan (`Total - DP`) tanpa menimpa nominal DP yang sudah dibayar, sementara renderer PDF/SVG menampilkan `Down Payment` dan `Settlement` (atau `Amount Paid` saat lunas langsung tanpa DP).
  7. **Renderer SVG Kanonik A4 Portrait, jarak proporsional & ucapan terima kasih:** Satu sumber SVG (`210 x 297 mm`) di `invoice-core/src/renderer.rs` (`render_invoice_svg()`, `render_invoice_pdf_bytes()`) dipakai oleh Desktop dan Android untuk pratinjau langsung, ekspor PDF vektor (`svg2pdf`), dan cetak borderless (atau simpan ke Downloads & bagikan via `SharePdfPlugin.kt` di Android), lengkap dengan penataan blok pembayaran/TTD rapat ke bawah tabel, pilihan 3 mode tanda tangan (`digital`, `wet`, `none`), ucapan terima kasih bahasa Inggris, serta watermark `VOID / DIBATALKAN` saat dibatalkan.
  8. **Mode Cloud (Cloudflare Workers + D1), penolakan offline & sesi memori:** Saat `invCloudEnabled` bernilai `"1"`, seluruh operasi CRUD Invoice, Hold, Katalog, Bank, dan Pengaturan Invoice didelegasikan langsung ke `invoice-cloud` lewat `InvoiceCloudClient` (`reqwest` `rustls-tls`) dengan token sesi Bearer HMAC-SHA256 yang hanya disimpan di memori `AppState.cloud_session` (tidak pernah ditulis ke SQLite `settings`). Saat Worker tidak terjangkau atau jaringan putus, aplikasi menolak operasi dengan pesan kesalahan berbahasa Indonesia tanpa pernah melakukan fallback diam-diam ke SQLite lokal. Pada saat login desktop (`auth_login()`), aplikasi mencoba login paralel ke Cloud bila Mode Cloud aktif; jika offline atau PIN Cloud berbeda, login desktop untuk modul ERP lokal tetap berhasil dan banner login Cloud tampil di tab Invoice. Setiap respons HTTP `401` otomatis membersihkan `cloud_session` di memori (dan menghapus token tersimpan di berkas konfigurasi runtime Android `CONFIG_FILE_NAME`).
  9. **Migrasi Data Lokal ke Cloud 1-Klik & Idempoten:** Admin dapat membuka `#dialog-inv-cloud-sync` untuk melihat ringkasan data lokal (`get_local_invoice_migration_summary()`) beserta peringatan aset gambar yang melebihi batas Cloud `512.000` byte, lalu menjalankan `migrate_local_invoices_to_cloud()` (`POST /api/migration/import`). Migrasi hanya mengekspor `users` (beserta `pin_hash` & `salt`), `invoice_settings`/`businessName`/`businessAddress`/`contactNumber`, `invoice_assets` valid (`<= 512.000` byte PNG/JPEG), `invoice_catalog_items`, `invoice_bank_accounts`, `invoice_sequences`, `invoices` + `invoice_items`, dan `invoice_holds` tanpa menyentuh `transactions`, `room_reservations`, `training_certificates`, maupun `npwpd`, serta aman dijalankan berulang secara idempoten.
  10. **Cadangkan & Pulihkan Database Cloud (JSON):** Melalui seksi 4 di `#dialog-inv-cloud-sync`, Admin dapat mengunduh snapshot cadangan JSON dari seluruh data bisnis Cloud (`GET /api/migration/export` via `backup_invoice_cloud_dialog()`: `invoices` + `invoice_items`, `invoice_holds`, `invoice_catalog_items`, `invoice_bank_accounts`, `invoice_sequences`, `invoice_settings`, dan `invoice_assets`) tanpa menyertakan tabel `users` atau hash PIN. Pemulihan (`restore_invoice_cloud_dialog()`) memvalidasi format/versi (`anda-invoice-cloud-backup` v1) serta batas 10 MB, selalu mengosongkan bagian `users`, dan memulihkan secara idempoten lewat `POST /api/migration/import` dengan opsi menimpa pengaturan atau aset secara eksplisit.
  11. **Isolasi Profil/Aset Cloud & Akun/PIN Cloud Terpisah:** Dalam Mode Cloud, `#dialog-inv-settings` menampilkan `#inv-cfg-cloud-profile-section` untuk menyunting `businessName`, `businessAddress`, `contactNumber`, dan mengunggah/menghapus `logo` atau `signature` Cloud (`<= 512.000` byte PNG/JPEG ke tabel `invoice_assets` di D1) tanpa memengaruhi `cert_assets/` maupun Profil Usaha lokal (`npwpd`, Form 1, Sertifikat). Setelah migrasi awal, akun dan PIN Cloud dikelola terpisah melalui `#dialog-inv-cloud-users` (serta tab Pengaturan & Akun di Android) lewat endpoint `/api/auth/users` dan `/api/auth/change-pin`; mengubah PIN di Cloud tidak mengubah PIN login desktop lokal.
  12. **Hak akses peran (`staff` vs `admin`):** Baik `staff` maupun `admin` dapat membuat invoice baru, menahan Hold, mengelola katalog item/bank per invoice, memilih rekening bank, mengedit invoice aktif, menduplikasi, melihat pratinjau arsip, mengekspor PDF, mencetak/membagikan, dan mengubah PIN Cloud akun sendiri; hanya `admin` yang dapat membatalkan/mengaktifkan (`void` / `activate`), menghapus permanen, mengonfigurasi Mode Cloud, menjalankan migrasi 1-klik, mengelola daftar akun Cloud, atau mengubah Pengaturan Default, Profil Usaha, dan Aset Logo/TTD Invoice.
* **Berkas Terkait:**
  * Pustaka Bersama (`invoice-core`): `invoice-core/src/models.rs`, `invoice-core/src/calculator.rs` (`compute_invoice_totals()`, `format_invoice_no()`), `invoice-core/src/renderer.rs` (`render_invoice_svg()`, `render_invoice_pdf_bytes()`, `build_invoice_settings_payload()`), `invoice-core/src/cloud_client.rs` (`InvoiceCloudClient`)
  * Cloud Backend (`invoice-cloud`): `invoice-cloud/migrations/0001_init.sql`, `invoice-cloud/migrations/0002_login_rate_limit.sql`, `invoice-cloud/migrations/0003_invoice_settlement.sql`, `invoice-cloud/src/index.ts`, `invoice-cloud/src/auth.ts`, `invoice-cloud/src/calculator.ts`, `invoice-cloud/src/sequence.ts`, `invoice-cloud/src/routes/auth.ts`, `invoice-cloud/src/routes/invoices.ts`, `invoice-cloud/src/routes/auxiliary.ts`, `invoice-cloud/src/routes/migration.ts`
  * Aplikasi Android (`invoice-android`): `invoice-android/src-tauri/src/lib.rs`, `invoice-android/src-tauri/src/state.rs` (`AndroidAppState`), `invoice-android/src-tauri/src/commands.rs`, `invoice-android/src-tauri/src/pdf_bridge.rs`, `invoice-android/src-tauri/gen/android/app/src/main/java/com/andabungalows/invoice/SharePdfPlugin.kt`, `invoice-android/src/index.html`, `invoice-android/src/style.css`, `invoice-android/src/app.js`
  * Desktop Backend (`src-tauri`): `src-tauri/src/invoice.rs`, `src-tauri/src/invoice_cloud_sync.rs` (`CloudSessionState`, `is_cloud_enabled()`, `cloud_url_from_settings()`, `validate_cloud_image_file()`, `build_local_migration_summary()`, `build_local_migration_payload()`, `build_render_data_with_cloud()`), `src-tauri/src/db.rs` (`get_next_invoice_number()`, `create_invoice()`, `update_invoice()`, `set_invoice_status()`, `delete_invoice()`, `get_paginated_invoices()`, `get_invoice_years()`, `get_invoice_holds()`, `save_invoice_hold()`, `delete_invoice_hold()`, `get_invoice_catalog_items()`, `save_invoice_catalog_item()`, `delete_invoice_catalog_item()`, `get_invoice_bank_accounts()`, `save_invoice_bank_account()`, `delete_invoice_bank_account()`, `export_all_local_invoices_with_items()`, `export_all_invoice_sequences()`, `export_all_users_with_hashes()`), `src-tauri/src/commands.rs` (command Invoice lokal + 17 command Cloud Sync, Migrasi, Backup/Restore, Aset, dan Akun Cloud)
  * Desktop Frontend (`src`): `src/app.js` (`initInvoicesModule()`, `initInvCatalogDialog()`, `initInvCloudDialogs()`, `refreshInvCloudStatus()`, `updateInvCloudHeaderUI()`, `handlePotentialCloudError()`, `loadInvoicesModuleView()`, `populateInvoiceFormFromRow()`, `saveInvDraftToStorage()`, `exportInvoicePdf()`, `printInvoiceDocument()`), `src/index.html` (`#view-invoices`, `#dialog-inv-settings`, `#dialog-inv-catalog`, `#dialog-inv-cloud-sync`, `#dialog-inv-cloud-login`, `#dialog-inv-cloud-users`, `#inv-cfg-cloud-profile-section`, `#inv-cloud-login-banner`, `#inv-holds-panel`, `#inv-print-stage`), `src/style.css`
* **Pengaturan:** Kunci SQLite lokal `invCloudEnabled` (`"0"` bawaan lokal / `"1"` Mode Cloud), `invCloudUrl` (URL HTTPS Worker `invoice-cloud`), kunci lokal/Cloud `businessName`, `businessAddress`, `contactNumber` (Profil Usaha; terpisah di D1 saat Mode Cloud aktif), `invBankName`, `invBankAccountName`, `invBankAccountNumber`, `invPaymentNote`, `invDefaultTaxRate`, `invIssuedCity`, `invSignerName`, `invSignerTitle`, `invSignatureMode`, aset lokal `certLogoFile` & `certSignatureFile` (di `cert_assets/`) atau aset Cloud `invoice_assets` (`logo` & `signature` <= `512.000` byte di D1), serta konfigurasi `PersistedCloudConfig` pada direktori konfigurasi Android (`CONFIG_FILE_NAME`).
