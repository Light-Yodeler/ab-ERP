# Anda Invoice Cloud (`anda-invoice-cloud`)

Backend REST API untuk modul Invoice Anda Bungalows & Restaurant berbasis **Cloudflare Workers + D1 (SQLite)** pada **Cloudflare Free Tier** (`*.workers.dev`, HTTPS otomatis, tanpa kartu kredit, tanpa auto-pause).

## Prasyarat

- Node.js 20+ dan npm
- Akun Cloudflare gratis ([dash.cloudflare.com](https://dash.cloudflare.com))

Install dependensi dari root repo atau di dalam folder `invoice-cloud/`:

```bash
cd invoice-cloud
npm install
```

## Pengujian Lokal & Typecheck

```bash
# Menjalankan seluruh test suite Workers + D1 lokal (Miniflare)
npm test

# Memeriksa tipe TypeScript
npm run typecheck

# Regenerasi tipe binding Cloudflare (jika wrangler.jsonc berubah)
npm run cf-typegen
```

## Langkah Deploy Pertama ke Cloudflare Free Tier

Jalankan seluruh perintah berikut dari direktori `invoice-cloud/`:

### 1. Login ke Cloudflare via Wrangler

```bash
npx wrangler login
```

Browser akan terbuka untuk otorisasi OAuth akun Cloudflare Anda.

### 2. Buat Database D1 (`anda-invoice-db`)

```bash
npx wrangler d1 create anda-invoice-db
```

Salin nilai `database_id` (UUID) yang ditampilkan di output terminal, lalu tempelkan ke `invoice-cloud/wrangler.jsonc` menggantikan `"00000000-0000-0000-0000-000000000000"`:

```jsonc
  "d1_databases": [
    {
      "binding": "DB",
      "database_name": "anda-invoice-db",
      "database_id": "<TEMPEL_DATABASE_ID_ANDA_DI_SINI>",
      "migrations_dir": "migrations"
    }
  ]
```

> Catatan: Setelah mengubah `wrangler.jsonc`, jalankan `npx wrangler types` bila Anda menambah atau mengubah binding.

### 3. Terapkan Skema Migrasi D1 ke Remote

```bash
npx wrangler d1 migrations apply anda-invoice-db --remote
```

Perintah ini menjalankan `migrations/0001_init.sql` (membuat 9 tabel: `users`, `invoice_settings`, `invoice_assets`, `invoices`, `invoice_items`, `invoice_sequences`, `invoice_holds`, `invoice_catalog_items`, `invoice_bank_accounts`).

### 4. Set Secret `JWT_SECRET`

Buat secret acak yang kuat (minimal 32 byte acak, misalnya menggunakan `openssl rand -hex 32`) lalu simpan sebagai Worker secret:

```bash
npx wrangler secret put JWT_SECRET
```

Saat diminta input, tempel string acak hasil generator Anda. **Jangan pernah menaruh `JWT_SECRET` ke dalam `wrangler.jsonc` atau Git.**

### 5. Deploy Worker

```bash
npx wrangler deploy
```

Wrangler akan menampilkan URL publik Worker Anda, misalnya:
`https://anda-invoice-cloud.<subdomain>.workers.dev`

### 6. Verifikasi Endpoint Kesehatan (`/api/health`)

```bash
curl -s https://anda-invoice-cloud.<subdomain>.workers.dev/api/health
```

Respons yang diharapkan (HTTP `200`):

```json
{"ok":true,"service":"anda-invoice-cloud","version":"1.0.0"}
```

## Catatan Keamanan Awal

- Auto-seeding akun bawaan (`admin` PIN `123456` dan `staff` PIN `1234`) pada tabel `users` yang kosong **nonaktif secara default** di produksi (*fail-closed*). Untuk *bootstrap* awal Worker baru sebelum migrasi dari desktop, aktifkan sementara variabel lingkungan `ALLOW_DEFAULT_SEED="true"`, jalankan **Migrasi Data Lokal ke Cloud** atau ubah PIN segera, lalu hapus variabel tersebut.
- Segera ubah PIN akun `admin` dan `staff` setelah deploy atau setelah menjalankan **Migrasi Data Lokal ke Cloud** (`POST /api/migration/import`).
- Seluruh sesi JWT berlaku 30 hari dan divalidasi terhadap `users.token_version` di D1 pada setiap request, sehingga pergantian PIN atau penghapusan akun langsung mencabut token lama.
