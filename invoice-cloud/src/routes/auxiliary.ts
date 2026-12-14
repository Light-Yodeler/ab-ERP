import { Hono, type Context } from "hono";
import { requireAdmin, requireAuth } from "../auth";
import {
  DEFAULT_BANK_ACCOUNT_NAME,
  DEFAULT_BANK_ACCOUNT_NUMBER,
  DEFAULT_BANK_NAME,
  DEFAULT_ISSUED_CITY,
  DEFAULT_PAYMENT_NOTE,
  DEFAULT_SIGNATURE_MODE,
  DEFAULT_SIGNER_NAME,
  DEFAULT_SIGNER_TITLE,
  DEFAULT_TAX_RATE,
  normalizeSignatureMode,
} from "../calculator";
import { normalizeInvoiceTypeStrict } from "../sequence";
import { nowWita } from "../time";
import { AppError, type AppVariables, type Env } from "../types";

export const DEFAULT_BUSINESS_NAME = "ANDA BUNGALOWS & RESTAURANT";
export const DEFAULT_BUSINESS_ADDRESS =
  "Jalan Pariwisata Pantai Kuta, Kecamatan Pujut, Lombok Tengah, NTB";
export const DEFAULT_CONTACT_NUMBER = "HP/WhatsApp: +62818-0578-3810";
export const MAX_ASSET_BYTES = 512_000;
export const MAX_HOLD_PAYLOAD_BYTES = 65_536;

const MAX_ASSET_BASE64_LEN = Math.ceil(MAX_ASSET_BYTES / 3) * 4 + 4;
const PNG_MAGIC = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
const JPEG_MAGIC = [0xff, 0xd8, 0xff];

export interface InvoiceHoldRow {
  id: number;
  invoice_type: string;
  bill_to: string;
  total_amount: number;
  payload_json: string;
  created_by: string | null;
  updated_at: string | null;
}

export interface InvoiceCatalogItemRow {
  id: number;
  item_type: string;
  name: string;
  unit_price: number;
  updated_at: string | null;
}

interface DbBankAccountRow {
  id: number;
  bank_name: string;
  account_name: string;
  account_number: string;
  is_default: number;
  updated_at: string | null;
}

export interface InvoiceBankAccountRow {
  id: number;
  bank_name: string;
  account_name: string;
  account_number: string;
  is_default: boolean;
  updated_at: string | null;
}

export interface CloudSettingsResponse {
  business_name: string;
  business_address: string;
  contact_number: string;
  bank_name: string;
  bank_account_name: string;
  bank_account_number: string;
  payment_note: string;
  default_tax_rate: number;
  issued_city: string;
  signer_name: string;
  signer_title: string;
  signature_mode: string;
  has_custom_logo: boolean;
  has_custom_signature: boolean;
  logo_data_uri: string;
  signature_data_uri: string | null;
}

export interface ValidatedImageAsset {
  asset_key: "logo" | "signature";
  mime_type: "image/png" | "image/jpeg";
  data_base64: string;
  byte_length: number;
}

async function parseJsonObject(c: Context): Promise<Record<string, unknown>> {
  let parsed: unknown;
  try {
    parsed = await c.req.json();
  } catch {
    throw new AppError(400, "Format JSON request tidak valid.");
  }
  if (parsed === null || typeof parsed !== "object" || Array.isArray(parsed)) {
    throw new AppError(400, "Format JSON request tidak valid.");
  }
  return parsed as Record<string, unknown>;
}

function parsePositiveIntId(rawId: string, errorMessage: string): number {
  if (!/^\d+$/.test(rawId)) {
    throw new AppError(400, errorMessage);
  }
  const id = Number(rawId);
  if (!Number.isSafeInteger(id) || id <= 0) {
    throw new AppError(400, errorMessage);
  }
  return id;
}

function parseOptionalIdField(
  rawId: unknown,
  errorMessage: string
): number | null {
  if (rawId === undefined || rawId === null) {
    return null;
  }
  if (typeof rawId !== "number" || !Number.isSafeInteger(rawId) || rawId <= 0) {
    throw new AppError(400, errorMessage);
  }
  return rawId;
}

function isUniqueError(err: unknown): boolean {
  const parts: string[] = [];
  if (err instanceof Error) {
    parts.push(err.message);
    if (err.cause instanceof Error) {
      parts.push(err.cause.message);
    } else if (err.cause !== undefined) {
      parts.push(String(err.cause));
    }
  } else {
    parts.push(String(err));
  }
  return /unique/i.test(parts.join(" "));
}

function mapBankRow(row: DbBankAccountRow): InvoiceBankAccountRow {
  return {
    id: row.id,
    bank_name: row.bank_name,
    account_name: row.account_name,
    account_number: row.account_number,
    is_default: row.is_default !== 0,
    updated_at: row.updated_at,
  };
}

function buildSettingsUpsertStatements(
  db: D1Database,
  entries: Array<[string, string]>
): D1PreparedStatement[] {
  return entries.map(([key, value]) =>
    db
      .prepare(
        `INSERT INTO invoice_settings (key, value)
         VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value`
      )
      .bind(key, value)
  );
}

function hasMagicPrefix(bytes: Uint8Array, prefix: number[]): boolean {
  if (bytes.length < prefix.length) {
    return false;
  }
  for (let i = 0; i < prefix.length; i += 1) {
    if (bytes[i] !== prefix[i]) {
      return false;
    }
  }
  return true;
}

/**
 * Validates and normalizes an asset kind parameter (`"logo"` or `"signature"`).
 */
export function validateAssetKind(rawKind: string): "logo" | "signature" {
  const clean = rawKind.trim().toLowerCase();
  if (clean === "logo" || clean === "signature") {
    return clean;
  }
  throw new AppError(400, "Jenis aset harus 'logo' atau 'signature'.");
}

/**
 * Validates base64-encoded PNG/JPEG image payloads (magic bytes + <= 512,000 byte limit).
 */
export function validateAndNormalizeImageAsset(
  rawKind: string,
  rawMimeType: unknown,
  rawDataBase64: unknown
): ValidatedImageAsset {
  const assetKey = validateAssetKind(rawKind);

  if (typeof rawDataBase64 !== "string") {
    throw new AppError(400, "Data base64 aset harus berupa teks.");
  }

  const cleanBase64 = rawDataBase64.replace(/\s+/g, "");
  if (cleanBase64.length === 0) {
    throw new AppError(400, "Data gambar aset tidak boleh kosong.");
  }

  if (cleanBase64.length > MAX_ASSET_BASE64_LEN) {
    throw new AppError(
      413,
      "Ukuran aset melebihi batas maksimum 500 KB (512.000 byte)."
    );
  }

  if (
    cleanBase64.length % 4 !== 0 ||
    !/^[A-Za-z0-9+/]+={0,2}$/.test(cleanBase64)
  ) {
    throw new AppError(400, "Format data base64 aset tidak valid.");
  }

  let binary: string;
  try {
    binary = atob(cleanBase64);
  } catch {
    throw new AppError(400, "Format data base64 aset tidak valid.");
  }

  const byteLength = binary.length;
  if (byteLength === 0) {
    throw new AppError(400, "Data gambar aset tidak boleh kosong.");
  }
  if (byteLength > MAX_ASSET_BYTES) {
    throw new AppError(
      413,
      "Ukuran aset melebihi batas maksimum 500 KB (512.000 byte)."
    );
  }

  const head = new Uint8Array(Math.min(byteLength, 8));
  for (let i = 0; i < head.length; i += 1) {
    head[i] = binary.charCodeAt(i);
  }

  let detectedMime: "image/png" | "image/jpeg" | null = null;
  if (hasMagicPrefix(head, PNG_MAGIC)) {
    detectedMime = "image/png";
  } else if (hasMagicPrefix(head, JPEG_MAGIC)) {
    detectedMime = "image/jpeg";
  }

  if (!detectedMime) {
    throw new AppError(
      400,
      "Berkas gambar tidak valid (hanya mendukung PNG atau JPEG)."
    );
  }

  if (typeof rawMimeType === "string" && rawMimeType.trim().length > 0) {
    const cleanMime = rawMimeType.trim().toLowerCase();
    const normalizedMime =
      cleanMime === "image/jpg" ? "image/jpeg" : cleanMime;
    if (normalizedMime !== "image/png" && normalizedMime !== "image/jpeg") {
      throw new AppError(
        400,
        "Tipe MIME aset harus image/png atau image/jpeg."
      );
    }
    if (normalizedMime !== detectedMime) {
      throw new AppError(
        400,
        "Tipe MIME tidak sesuai dengan isi berkas gambar."
      );
    }
  }

  return {
    asset_key: assetKey,
    mime_type: detectedMime,
    data_base64: cleanBase64,
    byte_length: byteLength,
  };
}

function settingOrDefault(
  map: Map<string, string>,
  key: string,
  fallback: string
): string {
  const val = map.get(key)?.trim();
  return val && val.length > 0 ? val : fallback;
}

/**
 * Reads `invoice_settings` and `invoice_assets` from D1 and returns `CloudSettingsResponse`.
 */
export async function buildCloudSettingsResponse(
  db: D1Database
): Promise<CloudSettingsResponse> {
  const [settingsResult, assetsResult] = await db.batch([
    db.prepare("SELECT key, value FROM invoice_settings"),
    db.prepare(
      "SELECT asset_key, mime_type, data_base64 FROM invoice_assets WHERE asset_key IN ('logo', 'signature')"
    ),
  ]);

  const settings = new Map<string, string>();
  for (const row of settingsResult.results as Array<{
    key: string;
    value: string;
  }>) {
    settings.set(row.key, row.value);
  }

  let logoDataUri = "";
  let hasCustomLogo = false;
  let signatureDataUri: string | null = null;
  let hasCustomSignature = false;

  for (const row of assetsResult.results as Array<{
    asset_key: string;
    mime_type: string;
    data_base64: string;
  }>) {
    const cleanBase64 = row.data_base64?.trim();
    if (!cleanBase64) {
      continue;
    }
    const uri = `data:${row.mime_type};base64,${cleanBase64}`;
    if (row.asset_key === "logo") {
      hasCustomLogo = true;
      logoDataUri = uri;
    } else if (row.asset_key === "signature") {
      hasCustomSignature = true;
      signatureDataUri = uri;
    }
  }

  const rawTax = settings.get("invDefaultTaxRate")?.trim();
  const parsedTax = rawTax !== undefined && rawTax !== "" ? Number(rawTax) : NaN;
  const defaultTaxRate =
    Number.isFinite(parsedTax) && parsedTax >= 0 && parsedTax <= 100
      ? parsedTax
      : DEFAULT_TAX_RATE;

  let signatureMode: string = DEFAULT_SIGNATURE_MODE;
  try {
    signatureMode = normalizeSignatureMode(
      settings.get("invSignatureMode") ?? null,
      DEFAULT_SIGNATURE_MODE
    );
  } catch {
    signatureMode = DEFAULT_SIGNATURE_MODE;
  }

  return {
    business_name: settingOrDefault(
      settings,
      "businessName",
      DEFAULT_BUSINESS_NAME
    ),
    business_address: settingOrDefault(
      settings,
      "businessAddress",
      DEFAULT_BUSINESS_ADDRESS
    ),
    contact_number: settingOrDefault(
      settings,
      "contactNumber",
      DEFAULT_CONTACT_NUMBER
    ),
    bank_name: settingOrDefault(settings, "invBankName", DEFAULT_BANK_NAME),
    bank_account_name: settingOrDefault(
      settings,
      "invBankAccountName",
      DEFAULT_BANK_ACCOUNT_NAME
    ),
    bank_account_number: settingOrDefault(
      settings,
      "invBankAccountNumber",
      DEFAULT_BANK_ACCOUNT_NUMBER
    ),
    payment_note: settingOrDefault(
      settings,
      "invPaymentNote",
      DEFAULT_PAYMENT_NOTE
    ),
    default_tax_rate: defaultTaxRate,
    issued_city: settingOrDefault(
      settings,
      "invIssuedCity",
      DEFAULT_ISSUED_CITY
    ),
    signer_name: settingOrDefault(
      settings,
      "invSignerName",
      DEFAULT_SIGNER_NAME
    ),
    signer_title: settingOrDefault(
      settings,
      "invSignerTitle",
      DEFAULT_SIGNER_TITLE
    ),
    signature_mode: signatureMode,
    has_custom_logo: hasCustomLogo,
    has_custom_signature: hasCustomSignature,
    logo_data_uri: logoDataUri,
    signature_data_uri: signatureDataUri,
  };
}

/**
 * Builds atomic SQL statements to synchronize the Settings default bank into `invoice_bank_accounts`.
 */
export function buildDefaultBankSyncStatements(
  db: D1Database,
  bankName: string,
  accountName: string,
  accountNumber: string,
  now: string = nowWita()
): D1PreparedStatement[] {
  return [
    db.prepare("UPDATE invoice_bank_accounts SET is_default = 0"),
    db
      .prepare(
        `INSERT INTO invoice_bank_accounts (bank_name, account_name, account_number, is_default, created_at, updated_at)
         VALUES (?1, ?2, ?3, 1, ?4, ?4)
         ON CONFLICT(bank_name COLLATE NOCASE, account_number COLLATE NOCASE) DO UPDATE SET
           bank_name = excluded.bank_name,
           account_name = excluded.account_name,
           account_number = excluded.account_number,
           is_default = 1,
           updated_at = excluded.updated_at`
      )
      .bind(bankName, accountName, accountNumber, now),
  ];
}

/**
 * Synchronizes the default bank fields from Settings into `invoice_bank_accounts` atomically.
 */
export async function upsertDefaultBankFromSettings(
  db: D1Database,
  bankName: string,
  accountName: string,
  accountNumber: string,
  now: string = nowWita()
): Promise<void> {
  await db.batch(
    buildDefaultBankSyncStatements(db, bankName, accountName, accountNumber, now)
  );
}

function parseHoldPayload(body: Record<string, unknown>) {
  const rawType =
    typeof body.invoice_type === "string" ? body.invoice_type : "";
  const invoiceType = normalizeInvoiceTypeStrict(rawType);

  let billTo = "";
  if (typeof body.bill_to === "string") {
    billTo = body.bill_to.trim();
  } else if (body.bill_to !== undefined && body.bill_to !== null) {
    throw new AppError(400, "Nama pelanggan (bill_to) harus berupa teks.");
  }

  const rawPayload =
    typeof body.payload_json === "string" ? body.payload_json.trim() : "";
  if (!rawPayload) {
    throw new AppError(400, "Data draf hold tidak boleh kosong.");
  }
  if (new TextEncoder().encode(rawPayload).length > MAX_HOLD_PAYLOAD_BYTES) {
    throw new AppError(413, "Ukuran data draf hold melebihi batas maksimum 64 KB.");
  }
  try {
    JSON.parse(rawPayload);
  } catch {
    throw new AppError(400, "Format JSON draf hold tidak valid.");
  }

  const rawTotal = body.total_amount;
  const totalAmount =
    typeof rawTotal === "number" && Number.isFinite(rawTotal) && rawTotal >= 0
      ? Math.round(rawTotal)
      : 0;

  return {
    invoiceType,
    billTo,
    totalAmount,
    payloadJson: rawPayload,
  };
}

export const holdsRoutes = new Hono<{
  Bindings: Env;
  Variables: AppVariables;
}>();
holdsRoutes.use("*", requireAuth);

holdsRoutes.get("/", async (c) => {
  const result = await c.env.DB.prepare(
    `SELECT id, invoice_type, bill_to, total_amount, payload_json, created_by, updated_at
     FROM invoice_holds
     ORDER BY updated_at DESC, id DESC`
  ).all<InvoiceHoldRow>();
  return c.json(result.results);
});

holdsRoutes.post("/", async (c) => {
  const body = await parseJsonObject(c);
  const { invoiceType, billTo, totalAmount, payloadJson } =
    parseHoldPayload(body);
  const now = nowWita();
  const createdBy = c.get("user").username;

  const insertResult = await c.env.DB.prepare(
    `INSERT INTO invoice_holds (invoice_type, bill_to, total_amount, payload_json, created_by, updated_at)
     VALUES (?1, ?2, ?3, ?4, ?5, ?6)`
  )
    .bind(invoiceType, billTo, totalAmount, payloadJson, createdBy, now)
    .run();

  const rowId = insertResult.meta.last_row_id;
  const row = await c.env.DB.prepare(
    `SELECT id, invoice_type, bill_to, total_amount, payload_json, created_by, updated_at
     FROM invoice_holds WHERE id = ?1`
  )
    .bind(rowId)
    .first<InvoiceHoldRow>();

  if (!row) {
    throw new AppError(500, "Gagal membaca ulang invoice hold.");
  }
  return c.json(row, 201);
});

holdsRoutes.put("/:id", async (c) => {
  const id = parsePositiveIntId(
    c.req.param("id"),
    "ID invoice hold tidak valid."
  );
  const body = await parseJsonObject(c);
  const { invoiceType, billTo, totalAmount, payloadJson } =
    parseHoldPayload(body);
  const now = nowWita();

  const updateResult = await c.env.DB.prepare(
    `UPDATE invoice_holds
     SET invoice_type = ?1, bill_to = ?2, total_amount = ?3, payload_json = ?4, updated_at = ?5
     WHERE id = ?6`
  )
    .bind(invoiceType, billTo, totalAmount, payloadJson, now, id)
    .run();

  if ((updateResult.meta.changes ?? 0) === 0) {
    throw new AppError(404, "Data invoice hold tidak ditemukan.");
  }

  const row = await c.env.DB.prepare(
    `SELECT id, invoice_type, bill_to, total_amount, payload_json, created_by, updated_at
     FROM invoice_holds WHERE id = ?1`
  )
    .bind(id)
    .first<InvoiceHoldRow>();

  if (!row) {
    throw new AppError(404, "Data invoice hold tidak ditemukan.");
  }
  return c.json(row);
});

holdsRoutes.delete("/:id", async (c) => {
  const id = parsePositiveIntId(
    c.req.param("id"),
    "ID invoice hold tidak valid."
  );
  const delResult = await c.env.DB.prepare(
    "DELETE FROM invoice_holds WHERE id = ?1"
  )
    .bind(id)
    .run();

  if ((delResult.meta.changes ?? 0) === 0) {
    throw new AppError(404, "Data invoice hold tidak ditemukan.");
  }
  return c.json({ ok: true });
});

export const catalogRoutes = new Hono<{
  Bindings: Env;
  Variables: AppVariables;
}>();
catalogRoutes.use("*", requireAuth);

catalogRoutes.get("/", async (c) => {
  const rawType = c.req.query("itemType")?.trim() ?? "";
  if (rawType.length > 0 && rawType.toLowerCase() !== "all") {
    const itemType = normalizeInvoiceTypeStrict(rawType);
    const result = await c.env.DB.prepare(
      `SELECT id, item_type, name, unit_price, updated_at
       FROM invoice_catalog_items
       WHERE item_type = ?1
       ORDER BY name ASC, id ASC`
    )
      .bind(itemType)
      .all<InvoiceCatalogItemRow>();
    return c.json(result.results);
  }

  const result = await c.env.DB.prepare(
    `SELECT id, item_type, name, unit_price, updated_at
     FROM invoice_catalog_items
     ORDER BY item_type ASC, name ASC, id ASC`
  ).all<InvoiceCatalogItemRow>();
  return c.json(result.results);
});

catalogRoutes.post("/", async (c) => {
  const body = await parseJsonObject(c);
  const id = parseOptionalIdField(body.id, "ID item katalog tidak valid.");
  const rawType = typeof body.item_type === "string" ? body.item_type : "";
  const itemType = normalizeInvoiceTypeStrict(rawType);
  const name = typeof body.name === "string" ? body.name.trim() : "";
  if (!name) {
    throw new AppError(400, "Nama item katalog tidak boleh kosong.");
  }
  if (
    typeof body.unit_price !== "number" ||
    !Number.isFinite(body.unit_price) ||
    body.unit_price < 0
  ) {
    throw new AppError(400, "Harga satuan item katalog tidak boleh negatif.");
  }
  const unitPrice = Math.round(body.unit_price);
  const now = nowWita();

  if (id !== null) {
    try {
      const updateRes = await c.env.DB.prepare(
        `UPDATE invoice_catalog_items
         SET item_type = ?1, name = ?2, unit_price = ?3, updated_at = ?4
         WHERE id = ?5`
      )
        .bind(itemType, name, unitPrice, now, id)
        .run();

      if ((updateRes.meta.changes ?? 0) === 0) {
        throw new AppError(404, "Item katalog yang akan diubah tidak ditemukan.");
      }
    } catch (err) {
      if (err instanceof AppError) {
        throw err;
      }
      if (isUniqueError(err)) {
        throw new AppError(
          409,
          `Item '${name}' untuk tipe tersebut sudah ada di katalog.`
        );
      }
      throw err;
    }

    const updated = await c.env.DB.prepare(
      `SELECT id, item_type, name, unit_price, updated_at
       FROM invoice_catalog_items WHERE id = ?1`
    )
      .bind(id)
      .first<InvoiceCatalogItemRow>();
    if (!updated) {
      throw new AppError(404, "Item katalog yang akan diubah tidak ditemukan.");
    }
    return c.json(updated);
  }

  try {
    await c.env.DB.prepare(
      `INSERT INTO invoice_catalog_items (item_type, name, unit_price, created_at, updated_at)
       VALUES (?1, ?2, ?3, ?4, ?4)
       ON CONFLICT(item_type, name COLLATE NOCASE) DO UPDATE SET
         name = excluded.name,
         unit_price = excluded.unit_price,
         updated_at = excluded.updated_at`
    )
      .bind(itemType, name, unitPrice, now)
      .run();
  } catch (err) {
    if (isUniqueError(err)) {
      throw new AppError(
        409,
        `Item '${name}' untuk tipe tersebut sudah ada di katalog.`
      );
    }
    throw err;
  }

  const saved = await c.env.DB.prepare(
    `SELECT id, item_type, name, unit_price, updated_at
     FROM invoice_catalog_items
     WHERE item_type = ?1 AND name = ?2 COLLATE NOCASE
     LIMIT 1`
  )
    .bind(itemType, name)
    .first<InvoiceCatalogItemRow>();
  if (!saved) {
    throw new AppError(500, "Gagal membaca item katalog.");
  }
  return c.json(saved, 201);
});

catalogRoutes.delete("/:id", async (c) => {
  const id = parsePositiveIntId(
    c.req.param("id"),
    "ID item katalog tidak valid."
  );
  const delRes = await c.env.DB.prepare(
    "DELETE FROM invoice_catalog_items WHERE id = ?1"
  )
    .bind(id)
    .run();

  if ((delRes.meta.changes ?? 0) === 0) {
    throw new AppError(404, "Item katalog tidak ditemukan.");
  }
  return c.json({ ok: true });
});

export const banksRoutes = new Hono<{
  Bindings: Env;
  Variables: AppVariables;
}>();
banksRoutes.use("*", requireAuth);

banksRoutes.get("/", async (c) => {
  const result = await c.env.DB.prepare(
    `SELECT id, bank_name, account_name, account_number, is_default, updated_at
     FROM invoice_bank_accounts
     ORDER BY is_default DESC, bank_name ASC, id ASC`
  ).all<DbBankAccountRow>();
  return c.json(result.results.map(mapBankRow));
});

banksRoutes.post("/", requireAdmin, async (c) => {
  const body = await parseJsonObject(c);
  const id = parseOptionalIdField(body.id, "ID rekening bank tidak valid.");
  const bankName =
    typeof body.bank_name === "string" ? body.bank_name.trim() : "";
  const accountName =
    typeof body.account_name === "string" ? body.account_name.trim() : "";
  const accountNumber =
    typeof body.account_number === "string" ? body.account_number.trim() : "";

  if (!bankName || !accountName || !accountNumber) {
    throw new AppError(
      400,
      "Nama bank, atas nama, dan nomor rekening tidak boleh kosong."
    );
  }

  let requestedDefault = false;
  if (body.is_default !== undefined && body.is_default !== null) {
    if (typeof body.is_default !== "boolean") {
      throw new AppError(400, "Nilai is_default harus berupa boolean.");
    }
    requestedDefault = body.is_default;
  }

  const now = nowWita();

  const buildActiveDefaultSettingsSyncStatements = (): D1PreparedStatement[] =>
    (
      [
        ["invBankName", "bank_name"],
        ["invBankAccountName", "account_name"],
        ["invBankAccountNumber", "account_number"],
      ] as const
    ).map(([settingKey, column]) =>
      c.env.DB.prepare(
        `INSERT INTO invoice_settings (key, value)
         SELECT ?1, ${column}
         FROM invoice_bank_accounts
         WHERE is_default != 0
         ORDER BY id ASC
         LIMIT 1
         ON CONFLICT(key) DO UPDATE SET value = excluded.value`
      ).bind(settingKey)
    );

  if (id !== null) {
    const stmts: D1PreparedStatement[] = [];
    if (requestedDefault) {
      stmts.push(
        c.env.DB.prepare(
          "UPDATE invoice_bank_accounts SET is_default = 0 WHERE EXISTS (SELECT 1 FROM invoice_bank_accounts WHERE id = ?1)"
        ).bind(id)
      );
    }
    const updateIdx = stmts.length;
    stmts.push(
      c.env.DB.prepare(
        `UPDATE invoice_bank_accounts
         SET bank_name = ?1, account_name = ?2, account_number = ?3, is_default = ?4, updated_at = ?5
         WHERE id = ?6`
      ).bind(
        bankName,
        accountName,
        accountNumber,
        requestedDefault ? 1 : 0,
        now,
        id
      )
    );
    if (!requestedDefault) {
      stmts.push(
        c.env.DB.prepare(
          `UPDATE invoice_bank_accounts
           SET is_default = 1, updated_at = ?1
           WHERE id = (
             SELECT id FROM invoice_bank_accounts
             WHERE NOT EXISTS (SELECT 1 FROM invoice_bank_accounts WHERE is_default != 0)
             ORDER BY CASE WHEN id = ?2 THEN 1 ELSE 0 END ASC, id ASC
             LIMIT 1
           )`
        ).bind(now, id)
      );
    }
    stmts.push(...buildActiveDefaultSettingsSyncStatements());

    let batchResults: D1Result[];
    try {
      batchResults = await c.env.DB.batch(stmts);
    } catch (err) {
      if (isUniqueError(err)) {
        throw new AppError(
          409,
          `Rekening ${bankName} (${accountNumber}) sudah terdaftar.`
        );
      }
      throw err;
    }

    if ((batchResults[updateIdx]?.meta.changes ?? 0) === 0) {
      throw new AppError(404, "Rekening bank yang akan diubah tidak ditemukan.");
    }

    const updated = await c.env.DB.prepare(
      `SELECT id, bank_name, account_name, account_number, is_default, updated_at
       FROM invoice_bank_accounts WHERE id = ?1`
    )
      .bind(id)
      .first<DbBankAccountRow>();
    if (!updated) {
      throw new AppError(500, "Gagal membaca rekening bank.");
    }
    return c.json(mapBankRow(updated));
  }

  const stmts: D1PreparedStatement[] = [];
  if (requestedDefault) {
    stmts.push(
      c.env.DB.prepare("UPDATE invoice_bank_accounts SET is_default = 0")
    );
    stmts.push(
      c.env.DB.prepare(
        `INSERT INTO invoice_bank_accounts (bank_name, account_name, account_number, is_default, created_at, updated_at)
         VALUES (?1, ?2, ?3, 1, ?4, ?4)
         ON CONFLICT(bank_name COLLATE NOCASE, account_number COLLATE NOCASE) DO UPDATE SET
           bank_name = excluded.bank_name,
           account_name = excluded.account_name,
           account_number = excluded.account_number,
           is_default = 1,
           updated_at = excluded.updated_at`
      ).bind(bankName, accountName, accountNumber, now)
    );
  } else {
    stmts.push(
      c.env.DB.prepare(
        `INSERT INTO invoice_bank_accounts (bank_name, account_name, account_number, is_default, created_at, updated_at)
         VALUES (
           ?1,
           ?2,
           ?3,
           CASE WHEN EXISTS (SELECT 1 FROM invoice_bank_accounts WHERE is_default != 0) THEN 0 ELSE 1 END,
           ?4,
           ?4
         )
         ON CONFLICT(bank_name COLLATE NOCASE, account_number COLLATE NOCASE) DO UPDATE SET
           bank_name = excluded.bank_name,
           account_name = excluded.account_name,
           account_number = excluded.account_number,
           is_default = CASE WHEN invoice_bank_accounts.is_default != 0 THEN 1 ELSE 0 END,
           updated_at = excluded.updated_at`
      ).bind(bankName, accountName, accountNumber, now)
    );
  }

  stmts.push(...buildActiveDefaultSettingsSyncStatements());

  try {
    await c.env.DB.batch(stmts);
  } catch (err) {
    if (isUniqueError(err)) {
      throw new AppError(
        409,
        `Rekening ${bankName} (${accountNumber}) sudah terdaftar.`
      );
    }
    throw err;
  }

  const saved = await c.env.DB.prepare(
    `SELECT id, bank_name, account_name, account_number, is_default, updated_at
     FROM invoice_bank_accounts
     WHERE bank_name = ?1 COLLATE NOCASE AND account_number = ?2 COLLATE NOCASE
     LIMIT 1`
  )
    .bind(bankName, accountNumber)
    .first<DbBankAccountRow>();

  if (!saved) {
    throw new AppError(500, "Gagal membaca rekening bank.");
  }
  return c.json(mapBankRow(saved), 201);
});

banksRoutes.delete("/:id", requireAdmin, async (c) => {
  const id = parsePositiveIntId(
    c.req.param("id"),
    "ID rekening bank tidak valid."
  );

  const delRes = await c.env.DB.prepare(
    "DELETE FROM invoice_bank_accounts WHERE id = ?1"
  )
    .bind(id)
    .run();

  if ((delRes.meta.changes ?? 0) === 0) {
    throw new AppError(404, "Rekening bank tidak ditemukan.");
  }

  const now = nowWita();
  await c.env.DB.batch([
    c.env.DB.prepare(
      `UPDATE invoice_bank_accounts
       SET is_default = 1, updated_at = ?1
       WHERE id = (
         SELECT id FROM invoice_bank_accounts
         WHERE NOT EXISTS (SELECT 1 FROM invoice_bank_accounts WHERE is_default != 0)
         ORDER BY id ASC
         LIMIT 1
       )`
    ).bind(now),
    ...(
      [
        ["invBankName", "bank_name"],
        ["invBankAccountName", "account_name"],
        ["invBankAccountNumber", "account_number"],
      ] as const
    ).map(([settingKey, column]) =>
      c.env.DB.prepare(
        `INSERT INTO invoice_settings (key, value)
         SELECT ?1, ${column}
         FROM invoice_bank_accounts
         WHERE is_default != 0
         ORDER BY id ASC
         LIMIT 1
         ON CONFLICT(key) DO UPDATE SET value = excluded.value`
      ).bind(settingKey)
    ),
  ]);

  return c.json({ ok: true });
});

export const settingsRoutes = new Hono<{
  Bindings: Env;
  Variables: AppVariables;
}>();
settingsRoutes.use("*", requireAuth);

settingsRoutes.get("/", async (c) => {
  const payload = await buildCloudSettingsResponse(c.env.DB);
  return c.json(payload);
});

settingsRoutes.put("/", requireAdmin, async (c) => {
  const body = await parseJsonObject(c);

  const businessName =
    typeof body.business_name === "string" ? body.business_name.trim() : "";
  if (!businessName) {
    throw new AppError(400, "Nama usaha tidak boleh kosong.");
  }

  const businessAddress =
    typeof body.business_address === "string" &&
    body.business_address.trim().length > 0
      ? body.business_address.trim()
      : DEFAULT_BUSINESS_ADDRESS;

  const contactNumber =
    typeof body.contact_number === "string" &&
    body.contact_number.trim().length > 0
      ? body.contact_number.trim()
      : DEFAULT_CONTACT_NUMBER;

  const bankName =
    typeof body.bank_name === "string" ? body.bank_name.trim() : "";
  const bankAccountName =
    typeof body.bank_account_name === "string"
      ? body.bank_account_name.trim()
      : "";
  const bankAccountNumber =
    typeof body.bank_account_number === "string"
      ? body.bank_account_number.trim()
      : "";
  if (!bankName || !bankAccountName || !bankAccountNumber) {
    throw new AppError(
      400,
      "Nama bank, A/N, dan nomor rekening tidak boleh kosong."
    );
  }

  const signerName =
    typeof body.signer_name === "string" ? body.signer_name.trim() : "";
  const signerTitle =
    typeof body.signer_title === "string" ? body.signer_title.trim() : "";
  if (!signerName || !signerTitle) {
    throw new AppError(
      400,
      "Nama penandatangan dan jabatan tidak boleh kosong."
    );
  }

  const defaultTaxRate = body.default_tax_rate;
  if (
    typeof defaultTaxRate !== "number" ||
    !Number.isFinite(defaultTaxRate) ||
    defaultTaxRate < 0 ||
    defaultTaxRate > 100
  ) {
    throw new AppError(400, "Tarif pajak bawaan harus antara 0% dan 100%.");
  }

  const signatureMode = normalizeSignatureMode(
    typeof body.signature_mode === "string" ? body.signature_mode : null,
    DEFAULT_SIGNATURE_MODE
  );

  const paymentNote =
    typeof body.payment_note === "string" && body.payment_note.trim().length > 0
      ? body.payment_note.trim()
      : DEFAULT_PAYMENT_NOTE;

  const issuedCity =
    typeof body.issued_city === "string" && body.issued_city.trim().length > 0
      ? body.issued_city.trim()
      : DEFAULT_ISSUED_CITY;

  const now = nowWita();
  await c.env.DB.batch([
    ...buildSettingsUpsertStatements(c.env.DB, [
      ["businessName", businessName],
      ["businessAddress", businessAddress],
      ["contactNumber", contactNumber],
      ["invBankName", bankName],
      ["invBankAccountName", bankAccountName],
      ["invBankAccountNumber", bankAccountNumber],
      ["invPaymentNote", paymentNote],
      ["invDefaultTaxRate", String(defaultTaxRate)],
      ["invIssuedCity", issuedCity],
      ["invSignerName", signerName],
      ["invSignerTitle", signerTitle],
      ["invSignatureMode", signatureMode],
    ]),
    ...buildDefaultBankSyncStatements(
      c.env.DB,
      bankName,
      bankAccountName,
      bankAccountNumber,
      now
    ),
  ]);

  const updated = await buildCloudSettingsResponse(c.env.DB);
  return c.json(updated);
});

settingsRoutes.put("/assets/:kind", requireAdmin, async (c) => {
  const kind = validateAssetKind(c.req.param("kind"));
  const body = await parseJsonObject(c);
  const asset = validateAndNormalizeImageAsset(
    kind,
    body.mime_type,
    body.data_base64
  );
  const now = nowWita();

  await c.env.DB.prepare(
    `INSERT INTO invoice_assets (asset_key, mime_type, data_base64, updated_at)
     VALUES (?1, ?2, ?3, ?4)
     ON CONFLICT(asset_key) DO UPDATE SET
       mime_type = excluded.mime_type,
       data_base64 = excluded.data_base64,
       updated_at = excluded.updated_at`
  )
    .bind(asset.asset_key, asset.mime_type, asset.data_base64, now)
    .run();

  const updated = await buildCloudSettingsResponse(c.env.DB);
  return c.json(updated);
});

settingsRoutes.delete("/assets/:kind", requireAdmin, async (c) => {
  const kind = validateAssetKind(c.req.param("kind"));
  await c.env.DB.prepare("DELETE FROM invoice_assets WHERE asset_key = ?1")
    .bind(kind)
    .run();

  const updated = await buildCloudSettingsResponse(c.env.DB);
  return c.json(updated);
});
