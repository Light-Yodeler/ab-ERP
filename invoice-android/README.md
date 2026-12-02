# Anda Invoice Android (`com.andabungalows.invoice`)

Aplikasi Android standalone (**Anda Invoice**) untuk membuat, mengelola, mempratinjau, dan membagikan invoice Anda Bungalows & Restaurant (`INV/ABR-RM/...` dan `INV/ABR-RST/...`). Aplikasi ini dibangun menggunakan **Tauri v2 (Rust + Android WebView)** dengan UI mobile 5 tab (`Buat`, `Hold`, `Arsip`, `Katalog`, `Pengaturan`).

## Arsitektur & Komponen

- **`invoice-core` (Rust crate bersama):** Menyediakan kalkulator subtotal/diskon/pajak/DP, generator SVG A4, renderer PDF A4 (`svg2pdf` + `resvg` + font & logo bawaan), serta `InvoiceCloudClient` (`reqwest` dengan `rustls-tls`). Hasil SVG dan PDF identik bit-per-bit dengan aplikasi desktop Anda ERP.
- **`invoice-cloud` (Cloudflare Workers + D1):** Backend REST API tempat seluruh data user, invoice, urutan nomor (`INV/ABR-RM/...` dan `INV/ABR-RST/...`), hold, katalog, rekening bank, pengaturan bisnis, dan aset logo/tanda tangan disimpan terpusat. Aplikasi menolak menyimpan invoice secara lokal ketika server tidak terjangkau agar tidak terjadi duplikasi nomor invoice.
- **`invoice-android/src-tauri` (Rust IPC & State):** Menyimpan `server_url` dan Bearer token di `CONFIG_FILE_NAME` (`state.rs`) pada `app_config_dir`, memvalidasi upload gambar (`<= 512.000` byte / 500 KB, header PNG atau JPEG) sebelum dikirim ke Worker, membersihkan token otomatis saat menerima HTTP `401`, serta merender PDF sementara ke direktori cache `shared_invoices/`.
- **`SharePdfPlugin.kt` (Plugin Android Kotlin):** Jembatan native Tauri `"share-pdf"` untuk membuka dialog **Bagikan ke WhatsApp / App** melalui `FileProvider` dan menyimpan PDF ke folder `Downloads` melalui `MediaStore.Downloads`.

## Prasyarat Toolchain Build

Build `.apk` dari macOS/Linux membutuhkan:

- Rust toolchain dengan target `aarch64-linux-android` (`rustup target add aarch64-linux-android`)
- Node.js 20+ dan npm
- Android SDK (`build-tools` 34/36, `compileSdk` 37, `minSdk` 24), Android NDK `28.2.13676358`, dan Java Runtime (JBR bawaan Android Studio atau JDK 17/21)

Install dependensi npm terlebih dahulu dari folder `invoice-android/`:

```bash
cd invoice-android
npm install
```

Set environment variable berikut sebelum menjalankan perintah build Android:

```bash
export ANDROID_HOME="$HOME/Library/Android/sdk"
export NDK_HOME="$HOME/Library/Android/sdk/ndk/28.2.13676358"
export JAVA_HOME="/Applications/Android Studio.app/Contents/jbr/Contents/Home"
```

## Cara Build APK

### 1. Build Debug APK (Siap Langsung Dipasang untuk Uji Coba)

Debug APK otomatis ditandatangani dengan sertifikat Android Debug sehingga bisa langsung dipasang di HP Android:

```bash
cd invoice-android
npx tauri android build --debug --target aarch64
```

Lokasi hasil build:
`invoice-android/src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk`

> Catatan: Pada varian `debug`, `usesCleartextTraffic` bernilai `true` sehingga Anda bisa menguji URL `http://` lokal (misalnya `http://10.0.2.2:8787` di emulator) selain `https://`.

### 2. Build Release APK (Ukuran Ringan untuk Distribusi Staf)

Release APK mengoptimalkan pustaka native `arm64-v8a` (`libanda_invoice_lib.so`) dan resource Android sehingga ukurannya jauh lebih kecil (~13 MB dibanding ~291 MB pada varian debug):

```bash
cd invoice-android
npx tauri android build --apk --target aarch64
```

Lokasi hasil build:
`invoice-android/src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release-unsigned.apk`

> Catatan: Varian `release` menghasilkan berkas `app-universal-release-unsigned.apk` (belum bertanda tangan) dan mengatur `usesCleartextTraffic` ke `false`, sehingga seluruh koneksi produksi wajib menggunakan `https://` (`https://<nama>.workers.dev`).

### 3. Signing Release APK dengan `keytool` & `apksigner` (Distribusi Tanpa Play Store)

Android menolak memasang `.apk` yang belum ditandatangani. Untuk mendistribusikan versi release ke HP staf tanpa melalui Play Store, buat keystore lokal satu kali lalu tandatangani `.apk` release:

#### a. Buat Keystore Lokal (Satu Kali)

```bash
"$JAVA_HOME/bin/keytool" -genkeypair -v \
  -keystore anda-invoice-release.jks \
  -alias anda-invoice \
  -keyalg RSA -keysize 2048 -validity 10000
```

Simpan berkas `anda-invoice-release.jks` dan password keystore di pengelola sandi internal Anda.

#### b. Tandatangani APK Release dengan `apksigner`

Gunakan `apksigner` dari Android SDK `build-tools` (misalnya versi `36.0.0`):

```bash
APKSIGNER="$ANDROID_HOME/build-tools/36.0.0/apksigner"
INPUT_APK="invoice-android/src-tauri/gen/android/app/build/outputs/apk/universal/release/app-universal-release-unsigned.apk"
OUTPUT_APK="anda-invoice-release-signed.apk"

"$APKSIGNER" sign \
  --ks anda-invoice-release.jks \
  --ks-key-alias anda-invoice \
  --out "$OUTPUT_APK" \
  "$INPUT_APK"

# Verifikasi tanda tangan APK
"$APKSIGNER" verify --print-certs "$OUTPUT_APK"
```

> **Catatan Keamanan:** Jangan pernah melakukan commit berkas keystore (`*.jks`, `*.keystore`), `keystore.properties`, `*.apk`, atau `*.aab` ke repositori Git. Seluruh pola berkas tersebut sudah diblokir di `invoice-android/.gitignore`.

## Cara Pasang APK di HP Android (Sideload)

Pilih salah satu cara berikut menggunakan `app-universal-debug.apk` (uji coba) atau `anda-invoice-release-signed.apk` (produksi):

### Opsi A: Transfer File Langsung ke HP

1. Kirim berkas `.apk` ke HP Android melalui WhatsApp (sebagai dokumen), Google Drive, atau kabel USB ke folder `Downloads`.
2. Buka berkas `.apk` dari File Manager di HP.
3. Jika diminta izin **Izinkan dari sumber ini** (*Install unknown apps*), aktifkan izin untuk aplikasi pengelola berkas atau browser yang Anda gunakan, lalu tekan **Pasang (Install)**.

### Opsi B: Pasang via Kabel USB (`adb install`)

Aktifkan **USB Debugging** di Opsi Pengembang HP, sambungkan kabel USB, lalu jalankan:

```bash
"$ANDROID_HOME/platform-tools/adb" install -r anda-invoice-release-signed.apk
```

Untuk memasang varian debug:

```bash
"$ANDROID_HOME/platform-tools/adb" install -r invoice-android/src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk
```

## Konfigurasi Awal & Login Pertama

1. Buka aplikasi **Anda Invoice** di HP.
2. Pada layar login, ketuk tombol **Atur Server**.
3. Masukkan URL Cloudflare Worker Anda, misalnya:
   `https://anda-invoice-cloud.<subdomain>.workers.dev`
4. Ketuk **Uji Koneksi** untuk memastikan endpoint `/api/health` merespons HTTP `200`, lalu ketuk **Simpan URL**.
5. Masukkan **Username** dan **PIN** Anda (`admin` atau `staff`), lalu ketuk **Masuk ke Cloud**.

Token sesi disimpan di berkas konfigurasi aplikasi (`app_config_dir`) dan dipulihkan otomatis setiap aplikasi dibuka kembali. Apabila token dicabut (pergantian PIN atau penghapusan user di server) dan API mengembalikan HTTP `401`, aplikasi langsung menghapus token lokal dan mengarahkan Anda ke layar login tanpa menghapus draf formulir di `localStorage`.

## Cara Kerja Bagikan PDF & Simpan PDF

Setelah membuka pratinjau A4 pada formulir **Buat** atau detail **Arsip**, tersedia dua aksi utama:

1. **Bagikan ke WhatsApp / App (`share_invoice_pdf` -> `SharePdfPlugin.sharePdf`)**
   - Rust merender PDF A4 lewat `invoice-core` ke direktori cache aplikasi `shared_invoices/Invoice_<NO>_<BILL_TO>.pdf` dengan nama file yang sudah disanitasi dari karakter `/` dan path traversal.
   - `SharePdfPlugin` menghasilkan content URI aman melalui `androidx.core.content.FileProvider` (`authority: com.andabungalows.invoice.fileprovider`, konfigurasi di `res/xml/file_paths.xml`).
   - Android membuka Share Sheet (`Intent.ACTION_SEND`, MIME `application/pdf`, `FLAG_GRANT_READ_URI_PERMISSION`) sehingga Anda bisa memilih WhatsApp, email, atau aplikasi lain tanpa memerlukan izin penyimpanan eksternal.

2. **Simpan PDF (`save_invoice_pdf` -> `SharePdfPlugin.savePdfToDownloads`)**
   - Pada Android 10+ (API >= 29), plugin menulis berkas langsung ke `MediaStore.Downloads` menggunakan Scoped Storage (`IS_PENDING = 1` selama penyalinan lalu `IS_PENDING = 0` setelah selesai) sehingga PDF langsung muncul di folder **Downloads** tanpa popup izin penyimpanan.
   - Pada Android 9 ke bawah (API < 29), plugin menyalin berkas ke direktori publik `DIRECTORY_DOWNLOADS` (dengan fallback ke direktori unduhan privat aplikasi bila akses tulis publik ditolak).

## Pengujian Lokal (Host)

Untuk memverifikasi kode Rust dan JS tanpa membangun APK Android:

```bash
cargo test --manifest-path invoice-core/Cargo.toml
cargo test --manifest-path invoice-android/src-tauri/Cargo.toml
node --check invoice-android/src/app.js
```

## Pemecahan Masalah Umum

- **Error `Failed to find target with hash string 'android-37'` atau Gradle gagal menemukan JDK:** Pastikan `ANDROID_HOME`, `NDK_HOME`, dan `JAVA_HOME` sudah diekspor di shell yang sama sebelum menjalankan `npx tauri android build`.
- **Gagal terhubung ke server dari build release:** Pastikan URL Worker memakai `https://` (bukan `http://`), karena `usesCleartextTraffic` dinonaktifkan pada build release.
- **Gagal upload logo atau tanda tangan:** Pastikan berkas berformat PNG atau JPEG yang valid dan berukuran maksimal `500 KB` (`512.000` byte).
- **Gagal memasang APK release (`App not installed` / `Package appears to be invalid`):** Pastikan berkas yang dipasang sudah ditandatangani dengan `apksigner`, bukan berkas `*-unsigned.apk` langsung. Jika sebelumnya sudah terpasang build debug dengan certificate berbeda, uninstall aplikasi lama terlebih dahulu sebelum memasang build yang ditandatangani dengan keystore produksi.
