import { Hono, type Context } from "hono";
import { requireAdmin, requireAuth } from "../auth";
import {
  computeInvoiceTotals,
  DEFAULT_BANK_ACCOUNT_NAME,
  DEFAULT_BANK_ACCOUNT_NUMBER,
  DEFAULT_BANK_NAME,
  DEFAULT_ISSUED_CITY,
  DEFAULT_PAYMENT_NOTE,
  DEFAULT_SIGNER_NAME,
  DEFAULT_SIGNER_TITLE,
  nonEmptyOpt,
} from "../calculator";
import {
  normalizeInvoiceTypeStrict,
  parseSeqAndYearFromInvoiceNo,
} from "../sequence";
import { nowWita } from "../time";
import { AppError, type AppVariables, type Env } from "../types";
import {
  MAX_HOLD_PAYLOAD_BYTES,
  validateAndNormalizeImageAsset,
  validateAssetKind,
} from "./auxiliary";

export interface MigrationCounts {
  users: number;
  settings: number;
  assets: number;
  catalog_items: number;
  bank_accounts: number;
  sequences: number;
  invoices: number;
  holds: number;
}

export interface MigrationReport {
  inserted: MigrationCounts;
  skipped: MigrationCounts;
  warnings: string[];
}

const BATCH_CHUNK_SIZE = 50;
const MAX_MIGRATION_BODY_BYTES = 10 * 1024 * 1024;
const MAX_MIGRATION_USERS = 200;
const MAX_MIGRATION_SETTINGS = 200;
const MAX_MIGRATION_ASSETS = 10;
const MAX_MIGRATION_CATALOG_ITEMS = 1_000;
const MAX_MIGRATION_BANK_ACCOUNTS = 200;
const MAX_MIGRATION_SEQUENCES = 200;
const MAX_MIGRATION_INVOICES = 2_000;
const MAX_MIGRATION_HOLDS = 200;
const utf8Encoder = new TextEncoder();

function emptyCounts(): MigrationCounts {
  return {
    users: 0,
    settings: 0,
    assets: 0,
    catalog_items: 0,
    bank_accounts: 0,
    sequences: 0,
    invoices: 0,
    holds: 0,
  };
}

function isPlainRecord(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

async function parseJsonObject(c: Context): Promise<Record<string, unknown>> {
  const rawLength = c.req.header("Content-Length");
  if (rawLength !== undefined) {
    const parsedLength = Number(rawLength);
    if (Number.isFinite(parsedLength) && parsedLength > MAX_MIGRATION_BODY_BYTES) {
      throw new AppError(
        413,
        "Ukuran payload migrasi melebihi batas maksimum 10 MB."
      );
    }
  }

  let rawText: string;
  try {
    rawText = await c.req.text();
  } catch {
    throw new AppError(400, "Format JSON payload migrasi tidak valid.");
  }
  if (utf8Encoder.encode(rawText).byteLength > MAX_MIGRATION_BODY_BYTES) {
    throw new AppError(
      413,
      "Ukuran payload migrasi melebihi batas maksimum 10 MB."
    );
  }

  let parsed: unknown;
  try {
    parsed = JSON.parse(rawText);
  } catch {
    throw new AppError(400, "Format JSON payload migrasi tidak valid.");
  }
  if (!isPlainRecord(parsed)) {
    throw new AppError(400, "Format JSON payload migrasi tidak valid.");
  }
  return parsed;
}

function assertSectionBounds(body: Record<string, unknown>): void {
  const arrayLimits: Array<[string, number]> = [
    ["users", MAX_MIGRATION_USERS],
    ["assets", MAX_MIGRATION_ASSETS],
    ["catalog_items", MAX_MIGRATION_CATALOG_ITEMS],
    ["bank_accounts", MAX_MIGRATION_BANK_ACCOUNTS],
    ["sequences", MAX_MIGRATION_SEQUENCES],
    ["invoices", MAX_MIGRATION_INVOICES],
    ["holds", MAX_MIGRATION_HOLDS],
  ];
  for (const [key, max] of arrayLimits) {
    const val = body[key];
    if (Array.isArray(val) && val.length > max) {
      throw new AppError(
        413,
        `Jumlah entri '${key}' (${val.length}) melebihi batas maksimum ${max} per migrasi.`
      );
    }
  }
  if (
    isPlainRecord(body.settings) &&
    Object.keys(body.settings).length > MAX_MIGRATION_SETTINGS
  ) {
    throw new AppError(
      413,
      `Jumlah pengaturan ('settings') melebihi batas maksimum ${MAX_MIGRATION_SETTINGS} per migrasi.`
    );
  }
}

async function executeInBatches(
  db: D1Database,
  statements: D1PreparedStatement[]
): Promise<D1Result[]> {
  const results: D1Result[] = [];
  for (let i = 0; i < statements.length; i += BATCH_CHUNK_SIZE) {
    const chunk = statements.slice(i, i + BATCH_CHUNK_SIZE);
    const batchResults = await db.batch(chunk);
    results.push(...batchResults);
  }
  return results;
}

function addWarning(
  report: MigrationReport,
  entity: string,
  message: string
): void {
  report.warnings.push(message);
  console.warn(
    JSON.stringify({
      level: "warn",
      scope: "migration",
      entity,
      message,
    })
  );
}

function isUniqueInvoiceNoError(err: unknown): boolean {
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

async function importUsers(
  db: D1Database,
  rawUsers: unknown,
  overwriteUsers: boolean,
  now: string,
  report: MigrationReport
): Promise<void> {
  if (!Array.isArray(rawUsers) || rawUsers.length === 0) {
    return;
  }

  for (const raw of rawUsers) {
    if (!isPlainRecord(raw)) {
      addWarning(report, "users", "Baris pengguna tidak valid dan dilewati.");
      report.skipped.users += 1;
      continue;
    }

    const username =
      typeof raw.username === "string" ? raw.username.trim() : "";
    const role = typeof raw.role === "string" ? raw.role.trim() : "";
    const pinHash =
      typeof raw.pin_hash === "string" ? raw.pin_hash.trim().toLowerCase() : "";
    const salt = typeof raw.salt === "string" ? raw.salt.trim() : "";
    const fullName =
      typeof raw.full_name === "string" && raw.full_name.trim().length > 0
        ? raw.full_name.trim()
        : username;

    if (
      !username ||
      (role !== "admin" && role !== "staff") ||
      !/^[0-9a-f]{128}$/.test(pinHash) ||
      !salt
    ) {
      addWarning(
        report,
        "users",
        `Pengguna '${username || "(kosong)"}' dilewati karena data role/hash/salt tidak valid.`
      );
      report.skipped.users += 1;
      continue;
    }

    const createdAt = nonEmptyOpt(raw.created_at) ?? now;
    const lastLogin = nonEmptyOpt(raw.last_login);

    if (overwriteUsers) {
      await db
        .prepare(
          `INSERT INTO users (username, pin_hash, salt, full_name, role, token_version, created_at, last_login)
           VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?7)
           ON CONFLICT(username) DO UPDATE SET
             pin_hash = excluded.pin_hash,
             salt = excluded.salt,
             full_name = excluded.full_name,
             role = excluded.role,
             token_version = users.token_version + 1`
        )
        .bind(username, pinHash, salt, fullName, role, createdAt, lastLogin)
        .run();
      report.inserted.users += 1;
    } else {
      const insertRes = await db
        .prepare(
          `INSERT OR IGNORE INTO users (username, pin_hash, salt, full_name, role, token_version, created_at, last_login)
           VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?7)`
        )
        .bind(username, pinHash, salt, fullName, role, createdAt, lastLogin)
        .run();
      if ((insertRes.meta.changes ?? 0) > 0) {
        report.inserted.users += 1;
      } else {
        report.skipped.users += 1;
      }
    }
  }
}

async function importSettings(
  db: D1Database,
  rawSettings: unknown,
  overwriteSettings: boolean,
  report: MigrationReport
): Promise<void> {
  if (!isPlainRecord(rawSettings)) {
    return;
  }

  const entries = Object.entries(rawSettings);
  if (entries.length === 0) {
    return;
  }

  const statements: D1PreparedStatement[] = [];
  for (const [rawKey, rawValue] of entries) {
    const key = rawKey.trim();
    if (!key || typeof rawValue !== "string") {
      addWarning(
        report,
        "settings",
        `Pengaturan '${rawKey}' dilewati karena kunci/nilai tidak valid.`
      );
      report.skipped.settings += 1;
      continue;
    }

    if (overwriteSettings) {
      statements.push(
        db
          .prepare(
            `INSERT INTO invoice_settings (key, value)
             VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value`
          )
          .bind(key, rawValue)
      );
    } else {
      statements.push(
        db
          .prepare(
            `INSERT OR IGNORE INTO invoice_settings (key, value)
             VALUES (?1, ?2)`
          )
          .bind(key, rawValue)
      );
    }
  }

  const results = await executeInBatches(db, statements);
  for (const res of results) {
    if ((res.meta.changes ?? 0) > 0) {
      report.inserted.settings += 1;
    } else {
      report.skipped.settings += 1;
    }
  }
}

async function importAssets(
  db: D1Database,
  rawAssets: unknown,
  overwriteAssets: boolean,
  now: string,
  report: MigrationReport
): Promise<void> {
  if (!Array.isArray(rawAssets) || rawAssets.length === 0) {
    return;
  }

  for (const raw of rawAssets) {
    if (!isPlainRecord(raw)) {
      addWarning(report, "assets", "Entri aset tidak valid dan dilewati.");
      report.skipped.assets += 1;
      continue;
    }

    const rawKind = typeof raw.asset_key === "string" ? raw.asset_key : "";
    let validated;
    try {
      const kind = validateAssetKind(rawKind);
      validated = validateAndNormalizeImageAsset(
        kind,
        raw.mime_type,
        raw.data_base64
      );
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      addWarning(
        report,
        "assets",
        `Aset '${rawKind || "(tidak dikenal)"}' dilewati: ${msg}`
      );
      report.skipped.assets += 1;
      continue;
    }

    if (overwriteAssets) {
      await db
        .prepare(
          `INSERT INTO invoice_assets (asset_key, mime_type, data_base64, updated_at)
           VALUES (?1, ?2, ?3, ?4)
           ON CONFLICT(asset_key) DO UPDATE SET
             mime_type = excluded.mime_type,
             data_base64 = excluded.data_base64,
             updated_at = excluded.updated_at`
        )
        .bind(
          validated.asset_key,
          validated.mime_type,
          validated.data_base64,
          now
        )
        .run();
      report.inserted.assets += 1;
    } else {
      const insertRes = await db
        .prepare(
          `INSERT OR IGNORE INTO invoice_assets (asset_key, mime_type, data_base64, updated_at)
           VALUES (?1, ?2, ?3, ?4)`
        )
        .bind(
          validated.asset_key,
          validated.mime_type,
          validated.data_base64,
          now
        )
        .run();
      if ((insertRes.meta.changes ?? 0) > 0) {
        report.inserted.assets += 1;
      } else {
        report.skipped.assets += 1;
      }
    }
  }
}

async function importCatalogItems(
  db: D1Database,
  rawItems: unknown,
  now: string,
  report: MigrationReport
): Promise<void> {
  if (!Array.isArray(rawItems) || rawItems.length === 0) {
    return;
  }

  const statements: D1PreparedStatement[] = [];
  for (const raw of rawItems) {
    if (!isPlainRecord(raw)) {
      addWarning(
        report,
        "catalog_items",
        "Entri katalog tidak valid dan dilewati."
      );
      report.skipped.catalog_items += 1;
      continue;
    }

    let itemType: string;
    try {
      const rawType = typeof raw.item_type === "string" ? raw.item_type : "";
      itemType = normalizeInvoiceTypeStrict(rawType);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      addWarning(report, "catalog_items", `Item katalog dilewati: ${msg}`);
      report.skipped.catalog_items += 1;
      continue;
    }

    const name = typeof raw.name === "string" ? raw.name.trim() : "";
    const unitPrice = raw.unit_price;
    if (
      !name ||
      typeof unitPrice !== "number" ||
      !Number.isFinite(unitPrice) ||
      unitPrice < 0
    ) {
      addWarning(
        report,
        "catalog_items",
        `Item katalog '${name || "(kosong)"}' dilewati karena nama/harga tidak valid.`
      );
      report.skipped.catalog_items += 1;
      continue;
    }

    statements.push(
      db
        .prepare(
          `INSERT OR IGNORE INTO invoice_catalog_items (item_type, name, unit_price, created_at, updated_at)
           VALUES (?1, ?2, ?3, ?4, ?4)`
        )
        .bind(itemType, name, Math.round(unitPrice), now)
    );
  }

  const results = await executeInBatches(db, statements);
  for (const res of results) {
    if ((res.meta.changes ?? 0) > 0) {
      report.inserted.catalog_items += 1;
    } else {
      report.skipped.catalog_items += 1;
    }
  }
}

async function importBankAccounts(
  db: D1Database,
  rawBanks: unknown,
  now: string,
  report: MigrationReport
): Promise<void> {
  if (!Array.isArray(rawBanks) || rawBanks.length === 0) {
    return;
  }

  const statements: D1PreparedStatement[] = [];
  for (const raw of rawBanks) {
    if (!isPlainRecord(raw)) {
      addWarning(
        report,
        "bank_accounts",
        "Entri rekening bank tidak valid dan dilewati."
      );
      report.skipped.bank_accounts += 1;
      continue;
    }

    const bankName =
      typeof raw.bank_name === "string" ? raw.bank_name.trim() : "";
    const accountName =
      typeof raw.account_name === "string" ? raw.account_name.trim() : "";
    const accountNumber =
      typeof raw.account_number === "string" ? raw.account_number.trim() : "";

    if (!bankName || !accountName || !accountNumber) {
      addWarning(
        report,
        "bank_accounts",
        "Entri rekening bank dilewati karena nama bank/atas nama/nomor rekening kosong."
      );
      report.skipped.bank_accounts += 1;
      continue;
    }

    const wantDefault = raw.is_default === true ? 1 : 0;
    statements.push(
      db
        .prepare(
          `INSERT OR IGNORE INTO invoice_bank_accounts (bank_name, account_name, account_number, is_default, created_at, updated_at)
           VALUES (
             ?1,
             ?2,
             ?3,
             CASE WHEN ?4 = 1 AND NOT EXISTS (SELECT 1 FROM invoice_bank_accounts WHERE is_default != 0) THEN 1 ELSE 0 END,
             ?5,
             ?5
           )`
        )
        .bind(bankName, accountName, accountNumber, wantDefault, now)
    );
  }

  const results = await executeInBatches(db, statements);
  for (const res of results) {
    if ((res.meta.changes ?? 0) > 0) {
      report.inserted.bank_accounts += 1;
    } else {
      report.skipped.bank_accounts += 1;
    }
  }
}

async function importSequences(
  db: D1Database,
  rawSequences: unknown,
  report: MigrationReport
): Promise<void> {
  if (!Array.isArray(rawSequences) || rawSequences.length === 0) {
    return;
  }

  const statements: D1PreparedStatement[] = [];
  for (const raw of rawSequences) {
    if (!isPlainRecord(raw)) {
      addWarning(
        report,
        "sequences",
        "Entri nomor urut (sequence) tidak valid dan dilewati."
      );
      report.skipped.sequences += 1;
      continue;
    }

    let invoiceType: string;
    try {
      const rawType =
        typeof raw.invoice_type === "string" ? raw.invoice_type : "";
      invoiceType = normalizeInvoiceTypeStrict(rawType);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      addWarning(report, "sequences", `Sequence dilewati: ${msg}`);
      report.skipped.sequences += 1;
      continue;
    }

    const year = raw.year;
    const lastSeq = raw.last_seq;
    if (
      typeof year !== "number" ||
      !Number.isInteger(year) ||
      year < 1900 ||
      year > 9999 ||
      typeof lastSeq !== "number" ||
      !Number.isInteger(lastSeq) ||
      lastSeq < 0
    ) {
      addWarning(
        report,
        "sequences",
        `Sequence ${invoiceType} dilewati karena tahun/nomor urut tidak valid.`
      );
      report.skipped.sequences += 1;
      continue;
    }

    statements.push(
      db
        .prepare(
          `INSERT INTO invoice_sequences (invoice_type, year, last_seq)
           VALUES (?1, ?2, ?3)
           ON CONFLICT(invoice_type, year) DO UPDATE
             SET last_seq = excluded.last_seq
             WHERE invoice_sequences.last_seq < excluded.last_seq`
        )
        .bind(invoiceType, year, lastSeq)
    );
  }

  const results = await executeInBatches(db, statements);
  for (const res of results) {
    if ((res.meta.changes ?? 0) > 0) {
      report.inserted.sequences += 1;
    } else {
      report.skipped.sequences += 1;
    }
  }
}

async function importInvoices(
  db: D1Database,
  rawInvoices: unknown,
  callerUsername: string,
  now: string,
  report: MigrationReport
): Promise<void> {
  if (!Array.isArray(rawInvoices) || rawInvoices.length === 0) {
    return;
  }

  const existingResult = await db
    .prepare("SELECT invoice_no FROM invoices")
    .all<{ invoice_no: string }>();
  const existingInvoices = new Set(
    existingResult.results.map((r) => r.invoice_no.toLowerCase())
  );

  for (const raw of rawInvoices) {
    if (!isPlainRecord(raw)) {
      addWarning(report, "invoices", "Entri invoice tidak valid dan dilewati.");
      report.skipped.invoices += 1;
      continue;
    }

    const invoiceNo =
      typeof raw.invoice_no === "string" ? raw.invoice_no.trim() : "";
    if (!invoiceNo) {
      addWarning(
        report,
        "invoices",
        "Invoice tanpa nomor invoice dilewati."
      );
      report.skipped.invoices += 1;
      continue;
    }

    const lowerNo = invoiceNo.toLowerCase();
    if (existingInvoices.has(lowerNo)) {
      report.skipped.invoices += 1;
      continue;
    }

    let computed;
    try {
      computed = computeInvoiceTotals(raw);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      addWarning(
        report,
        "invoices",
        `Invoice '${invoiceNo}' dilewati: ${msg}`
      );
      report.skipped.invoices += 1;
      continue;
    }

    const rawStatus =
      typeof raw.status === "string" ? raw.status.trim().toLowerCase() : "";
    const finalStatus = rawStatus === "void" ? "void" : computed.status;

    const bankName = nonEmptyOpt(raw.bank_name) ?? DEFAULT_BANK_NAME;
    const bankAccountName =
      nonEmptyOpt(raw.bank_account_name) ?? DEFAULT_BANK_ACCOUNT_NAME;
    const bankAccountNumber =
      nonEmptyOpt(raw.bank_account_number) ?? DEFAULT_BANK_ACCOUNT_NUMBER;
    const paymentNote =
      typeof raw.payment_note === "string"
        ? raw.payment_note.trim()
        : DEFAULT_PAYMENT_NOTE;
    const issuedCity = nonEmptyOpt(raw.issued_city) ?? DEFAULT_ISSUED_CITY;
    const signerName = nonEmptyOpt(raw.signer_name) ?? DEFAULT_SIGNER_NAME;
    const signerTitle = nonEmptyOpt(raw.signer_title) ?? DEFAULT_SIGNER_TITLE;
    const createdBy = nonEmptyOpt(raw.created_by) ?? callerUsername;
    const createdAt = nonEmptyOpt(raw.created_at) ?? now;
    const updatedAt = nonEmptyOpt(raw.updated_at) ?? createdAt;

    const statements: D1PreparedStatement[] = [
      db
        .prepare(
          `INSERT INTO invoices
           (invoice_no, invoice_type, bill_to, bill_to_contact, issue_date, payment_due,
            check_in_date, check_out_date, event_date, discount_type, discount_value, discount_amount,
            tax_enabled, tax_rate, tax_amount, subtotal, total_amount, down_payment, settlement_amount, balance_due,
            status, notes, bank_name, bank_account_name, bank_account_number, payment_note,
            issued_city, signer_name, signer_title, signature_mode, created_by, created_at, updated_at)
           VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33)`
        )
        .bind(
          invoiceNo,
          computed.invoice_type,
          computed.bill_to,
          computed.bill_to_contact,
          computed.issue_date,
          computed.payment_due,
          computed.check_in_date,
          computed.check_out_date,
          computed.event_date,
          computed.discount_type,
          computed.discount_value,
          computed.discount_amount,
          computed.tax_enabled ? 1 : 0,
          computed.tax_rate,
          computed.tax_amount,
          computed.subtotal,
          computed.total_amount,
          computed.down_payment,
          computed.settlement_amount,
          computed.balance_due,
          finalStatus,
          computed.notes,
          bankName,
          bankAccountName,
          bankAccountNumber,
          paymentNote,
          issuedCity,
          signerName,
          signerTitle,
          computed.signature_mode,
          createdBy,
          createdAt,
          updatedAt
        ),
    ];

    for (const item of computed.items) {
      statements.push(
        db
          .prepare(
            `INSERT INTO invoice_items (invoice_id, sort_order, description, qty, duration, unit_price, line_total)
             SELECT id, ?1, ?2, ?3, ?4, ?5, ?6 FROM invoices WHERE invoice_no = ?7`
          )
          .bind(
            item.sort_order,
            item.description,
            item.qty,
            item.duration,
            item.unit_price,
            item.line_total,
            invoiceNo
          )
      );
    }

    const parsedSeq = parseSeqAndYearFromInvoiceNo(
      invoiceNo,
      computed.invoice_type
    );
    if (parsedSeq && parsedSeq.year >= 1900 && parsedSeq.year <= 9999) {
      statements.push(
        db
          .prepare(
            `INSERT INTO invoice_sequences (invoice_type, year, last_seq)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(invoice_type, year) DO UPDATE SET last_seq = MAX(invoice_sequences.last_seq, excluded.last_seq)`
          )
          .bind(computed.invoice_type, parsedSeq.year, parsedSeq.seq)
      );
    }

    try {
      await db.batch(statements);
      existingInvoices.add(lowerNo);
      report.inserted.invoices += 1;
    } catch (err) {
      if (isUniqueInvoiceNoError(err)) {
        existingInvoices.add(lowerNo);
        report.skipped.invoices += 1;
        continue;
      }
      throw err;
    }
  }
}

async function importHolds(
  db: D1Database,
  rawHolds: unknown,
  callerUsername: string,
  now: string,
  report: MigrationReport
): Promise<void> {
  if (!Array.isArray(rawHolds) || rawHolds.length === 0) {
    return;
  }

  const statements: D1PreparedStatement[] = [];
  for (const raw of rawHolds) {
    if (!isPlainRecord(raw)) {
      addWarning(report, "holds", "Entri hold tidak valid dan dilewati.");
      report.skipped.holds += 1;
      continue;
    }

    let invoiceType: string;
    try {
      const rawType =
        typeof raw.invoice_type === "string" ? raw.invoice_type : "";
      invoiceType = normalizeInvoiceTypeStrict(rawType);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      addWarning(report, "holds", `Hold dilewati: ${msg}`);
      report.skipped.holds += 1;
      continue;
    }

    const payloadJson =
      typeof raw.payload_json === "string" ? raw.payload_json.trim() : "";
    if (!payloadJson) {
      addWarning(report, "holds", "Hold dengan payload_json kosong dilewati.");
      report.skipped.holds += 1;
      continue;
    }
    if (utf8Encoder.encode(payloadJson).byteLength > MAX_HOLD_PAYLOAD_BYTES) {
      addWarning(
        report,
        "holds",
        `Hold dilewati: ukuran payload_json melebihi batas ${MAX_HOLD_PAYLOAD_BYTES} byte.`
      );
      report.skipped.holds += 1;
      continue;
    }
    try {
      const parsedHoldPayload: unknown = JSON.parse(payloadJson);
      if (!isPlainRecord(parsedHoldPayload)) {
        addWarning(
          report,
          "holds",
          "Hold dilewati: payload_json harus berupa objek JSON."
        );
        report.skipped.holds += 1;
        continue;
      }
    } catch {
      addWarning(
        report,
        "holds",
        "Hold dilewati: format payload_json bukan JSON yang valid."
      );
      report.skipped.holds += 1;
      continue;
    }

    const billTo = typeof raw.bill_to === "string" ? raw.bill_to.trim() : "";
    const totalAmount =
      typeof raw.total_amount === "number" &&
      Number.isFinite(raw.total_amount) &&
      raw.total_amount >= 0
        ? Math.round(raw.total_amount)
        : 0;

    const createdBy = nonEmptyOpt(raw.created_by) ?? callerUsername;
    const updatedAt = nonEmptyOpt(raw.updated_at) ?? now;

    statements.push(
      db
        .prepare(
          `INSERT INTO invoice_holds (invoice_type, bill_to, total_amount, payload_json, created_by, updated_at)
           SELECT ?1, ?2, ?3, ?4, ?5, ?6
           WHERE NOT EXISTS (
             SELECT 1 FROM invoice_holds
             WHERE invoice_type = ?1 AND bill_to = ?2 AND total_amount = ?3 AND payload_json = ?4
           )`
        )
        .bind(invoiceType, billTo, totalAmount, payloadJson, createdBy, updatedAt)
    );
  }

  const results = await executeInBatches(db, statements);
  for (const res of results) {
    if ((res.meta.changes ?? 0) > 0) {
      report.inserted.holds += 1;
    } else {
      report.skipped.holds += 1;
    }
  }
}

const migrationRoutes = new Hono<{ Bindings: Env; Variables: AppVariables }>();
migrationRoutes.use("*", requireAuth, requireAdmin);

migrationRoutes.post("/import", async (c) => {
  const caller = c.get("user");
  const body = await parseJsonObject(c);
  assertSectionBounds(body);
  const now = nowWita();

  const overwriteUsers = body.overwrite_users === true;
  const overwriteSettings = body.overwrite_settings === true;
  const overwriteAssets = body.overwrite_assets === true;

  const report: MigrationReport = {
    inserted: emptyCounts(),
    skipped: emptyCounts(),
    warnings: [],
  };

  await importUsers(c.env.DB, body.users, overwriteUsers, now, report);
  await importSettings(c.env.DB, body.settings, overwriteSettings, report);
  await importAssets(c.env.DB, body.assets, overwriteAssets, now, report);
  await importCatalogItems(c.env.DB, body.catalog_items, now, report);
  await importBankAccounts(c.env.DB, body.bank_accounts, now, report);
  await importSequences(c.env.DB, body.sequences, report);
  await importInvoices(c.env.DB, body.invoices, caller.username, now, report);
  await importHolds(c.env.DB, body.holds, caller.username, now, report);

  return c.json(report);
});

export default migrationRoutes;
