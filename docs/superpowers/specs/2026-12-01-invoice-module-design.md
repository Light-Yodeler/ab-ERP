# Desain Fitur: Modul Invoice Kamar & Resto (FEAT-11)

Tanggal: 2026-12-01
Versi target: 1.9.0
Status: Disetujui

## 1. Tujuan & Masalah yang Diselesaikan

Menggantikan pembuatan invoice manual di Excel untuk tamu dan agen yang meminta rincian pembayaran **Kamar (Bungalows)** maupun **Restoran (Restaurant)**. Sebelumnya staf harus mengubah rumus kolom Excel secara manual setiap kali tamu mengubah DP, jumlah kamar/pax, jumlah malam/hari, atau diskon, dan nomor invoice tidak terarsip rapi.

## 2. Batasan & Non-Goals

- **Modul berdiri sendiri:** Pembuatan, penyuntingan, dan pelunasan invoice **tidak** menulis atau mengubah tabel `transactions`, `room_reservations`, rekap pajak 10%, maupun laporan Form 1 Pariwisata.
- **Luring 100%:** Tidak ada integrasi WhatsApp/email gateway atau payment gateway eksternal.
- **Diskon pada level total invoice:** Mendukung tidak ada diskon, persen (`%`), atau nominal (`Rp`), bukan diskon terpisah per baris item.
- **Kapasitas halaman:** Maksimal 25 baris item per invoice dengan penyesuaian tinggi baris otomatis agar pas 1 halaman A4 Portrait.

## 3. Pendekatan Teknis Terpilih

**Pendekatan A - Renderer SVG Kanonik di Rust (`src-tauri/src/invoice.rs`) + Ekspor PDF Vektor (`svg2pdf`)**

- Memakai ulang crate `svg2pdf`, `resvg`/`usvg`, font OFL terbundel (`certificate::load_certificate_fontdb`), serta aset logo & TTD/stempel (`cert_assets/`) tanpa menambah dependensi Cargo atau npm baru.
- Satu sumber SVG **A4 Portrait (`210 x 297 mm`, `viewBox="0 0 210 297"`)** dipakai seragam untuk pratinjau langsung di layar, tombol 1-klik **Simpan PDF**, dan cetak printer borderless.

## 4. Alur Data, Skema SQLite & Penomoran

Menambahkan 3 tabel baru di `src-tauri/src/db.rs`:
1. `invoice_sequences (invoice_type, year, last_seq)` dengan kunci primer `(invoice_type, year)`:
   - Format nomor otomatis: `INV/KMR/{BULAN_ROMAWI}/{TAHUN}/{NNN}` untuk Kamar (`room`) dan `INV/RST/{BULAN_ROMAWI}/{TAHUN}/{NNN}` untuk Resto (`restaurant`).
   - Urutan naik monoton per jenis & per tahun; nomor yang dihapus/dibatalkan tidak dipakai ulang.
   - Dapat disunting manual sebelum disimpan pertama kali (unik case-insensitive), lalu **terkunci permanen** bersama tipe invoice setelah tersimpan.
2. `invoices`:
   - Menyimpan identitas invoice, tipe (`room` | `restaurant`), `bill_to`, `bill_to_contact`, `issue_date`, `payment_due`, tanggal kontekstual (`check_in_date` & `check_out_date` untuk kamar; `event_date` untuk resto), parameter diskon, pajak opsional (`tax_enabled`, `tax_rate`), `down_payment`, total terhitung (`subtotal`, `discount_amount`, `tax_amount`, `total_amount`, `balance_due`), `status` (`unpaid` | `dp` | `paid` | `void`), `notes`, snapshot info bank/pembayaran & penandatangan (`bank_name`, `bank_account_name`, `bank_account_number`, `payment_note`, `issued_city`, `signer_name`, `signer_title`, `signature_mode`), serta jejak `created_by`, `created_at`, `updated_at`.
3. `invoice_items`:
   - Baris item dinamis per invoice (`invoice_id` FK ON DELETE CASCADE, `sort_order`, `description`, `qty`, `duration` = Nights untuk kamar / Days opsional untuk resto, `unit_price`, `line_total`).

## 5. Rumus Kalkulasi & Status Pembayaran

1. **Subtotal per baris:**
   - Kamar (`room`): `qty * duration (nights) * unit_price` (wajib > 0).
   - Resto (`restaurant`): jika `duration (days)` diisi > 0 maka `qty * duration * unit_price`, jika kosong/0 maka `qty * unit_price` (dirender sebagai `-`).
2. **Ringkasan tagihan:**
   - `subtotal = sum(line_total)`
   - `discount_amount = 0` (`none`), `round(subtotal * val / 100)` (`percent`), atau `round(val)` (`amount`)
   - `tax_base = max(0, subtotal - discount_amount)`
   - `tax_amount = round(tax_base * tax_rate / 100)` bila `tax_enabled = true`, selain itu `0`
   - `total_amount = tax_base + tax_amount`
   - `balance_due = max(0, total_amount - down_payment)`
3. **Status otomatis (invoice aktif):**
   - `balance_due == 0` -> `paid`
   - `0 < down_payment < total_amount` -> `dp`
   - `down_payment == 0` -> `unpaid`
   - `void` diatur eksplisit oleh `admin` (memblokir penyuntingan hingga diaktifkan kembali).

## 6. Tata Letak A4 Portrait & 3 Mode Tanda Tangan

- Kop kiri: Logo Anda + Nama Usaha, Alamat, dan No. HP/WhatsApp dari **Profil Usaha** (`settings`).
- Kop kanan: Judul **INVOICE**, subjudul **ROOM INVOICE** / **RESTAURANT INVOICE**, badge status (`UNPAID`, `DP`, `PAID`, `VOID`), `Invoice No.`, `Issued`, dan `Payment Due`.
- Blok info tamu: `BILL TO` di kiri; detail `Check-in / Check-out` (kamar) atau `Date` (resto) di kanan.
- Tabel item tanpa baris pengisi kosong, lalu ringkasan kanan yang hanya menampilkan baris `Discount`, `Tax / PB1`, dan `Down Payment` ketika nilainya aktif/lebih dari nol, diakhiri kotak sorotan `TOTAL DUE`.
- Blok bawah kiri menampilkan info rekening transfer (`PAYMENT INFORMATION`) dan catatan tambahan opsional; blok bawah kanan mendukung 3 mode tanda tangan (`signature_mode`):
  1. `digital`: Kota/tanggal, `Hormat kami,`, gambar TTD/stempel digital, garis tanda tangan, nama & jabatan penandatangan.
  2. `wet`: Kota/tanggal, `Hormat kami,`, ruang kosong untuk tanda tangan & stempel basah, garis, nama & jabatan.
  3. `none`: Tanpa blok `Hormat kami,`; menampilkan catatan kecil elektronik di bagian bawah halaman (*"Dokumen ini diterbitkan secara elektronik oleh {business_name} dan sah tanpa tanda tangan basah."*).

## 7. Hak Akses Peran (`staff` vs `admin`)

- **`staff` & `admin`:** Membuat invoice baru, mengedit invoice berstatus aktif (`unpaid`/`dp`/`paid`), menandai lunas cepat (`DP = Total`), menduplikasi invoice ke nomor baru, mencari/memfilter arsip, mengekspor PDF, dan mencetak.
- **Khusus `admin`:** Membatalkan (`void`) / mengaktifkan kembali invoice, menghapus invoice permanen, dan mengubah Pengaturan Default Invoice (rekening bank, catatan pembayaran, tarif pajak default, penandatangan, mode tanda tangan default, logo, dan TTD/stempel).
