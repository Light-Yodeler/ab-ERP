import { Hono, type Context } from "hono";
import { requireAdmin, requireAuth } from "../auth";
import {
  computeInvoiceTotals,
  DEFAULT_BANK_ACCOUNT_NAME,
  DEFAULT_BANK_ACCOUNT_NUMBER,
  DEFAULT_BANK_NAME,
  DEFAULT_ISSUED_CITY,
  DEFAULT_PAYMENT_NOTE,
  DEFAULT_SIGNATURE_MODE,
  DEFAULT_SIGNER_NAME,
  DEFAULT_SIGNER_TITLE,
  nonEmptyOpt,
  normalizeSignatureMode,
  type ComputedInvoice,
} from "../calculator";
import {
  computeNextInvoiceSequence,
  formatInvoiceNo,
  normalizeInvoiceTypeStrict,
  parseSeqAndYearFromInvoiceNo,
} from "../sequence";
import { nowWita } from "../time";
import { AppError, type AppVariables, type Env } from "../types";

interface DbInvoiceRow {
  id: number;
  invoice_no: string;
  invoice_type: string;
  bill_to: string;
  bill_to_contact: string | null;
  issue_date: string;
  payment_due: string;
  check_in_date: string | null;
  check_out_date: string | null;
  event_date: string | null;
  discount_type: string;
  discount_value: number;
  discount_amount: number;
  tax_enabled: number;
  tax_rate: number;
  tax_amount: number;
  subtotal: number;
  total_amount: number;
  down_payment: number;
  settlement_amount: number;
  balance_due: number;
  status: string;
  notes: string | null;
  bank_name: string;
  bank_account_name: string;
  bank_account_number: string;
  payment_note: string;
  issued_city: string;
  signer_name: string;
  signer_title: string;
  signature_mode: string;
  created_by: string | null;
  created_at: string | null;
  updated_at: string | null;
}

export interface InvoiceItemRow {
  id: number;
  invoice_id: number;
  sort_order: number;
  description: string;
  qty: number;
  duration: number | null;
  unit_price: number;
  line_total: number;
}

export interface InvoiceRow extends Omit<DbInvoiceRow, "tax_enabled"> {
  tax_enabled: boolean;
  items: InvoiceItemRow[];
}

interface InvoiceCountsRow {
  total_count: number;
  unpaid_count: number;
  dp_count: number;
  paid_count: number;
  void_count: number;
}

interface ResolvedInvoiceDefaults {
  bank_name: string;
  bank_account_name: string;
  bank_account_number: string;
  payment_note: string;
  issued_city: string;
  signer_name: string;
  signer_title: string;
  signature_mode: string;
}

const INVOICE_SELECT_COLUMNS = `
  id, invoice_no, invoice_type, bill_to, bill_to_contact, issue_date, payment_due,
  check_in_date, check_out_date, event_date, discount_type, discount_value, discount_amount,
  tax_enabled, tax_rate, tax_amount, subtotal, total_amount, down_payment, settlement_amount, balance_due,
  status, notes, bank_name, bank_account_name, bank_account_number, payment_note,
  issued_city, signer_name, signer_title, signature_mode,
  created_by, created_at, updated_at
`;

const MAX_AUTO_NUMBER_ATTEMPTS = 15;

const invoiceRoutes = new Hono<{ Bindings: Env; Variables: AppVariables }>();
invoiceRoutes.use("*", requireAuth);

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

function parsePositiveIntId(rawId: string): number {
  if (!/^\d+$/.test(rawId)) {
    throw new AppError(400, "ID invoice tidak valid.");
  }
  const id = Number(rawId);
  if (!Number.isSafeInteger(id) || id <= 0) {
    throw new AppError(400, "ID invoice tidak valid.");
  }
  return id;
}

function mapInvoiceRow(
  row: DbInvoiceRow,
  items: InvoiceItemRow[] = []
): InvoiceRow {
  return {
    ...row,
    tax_enabled: row.tax_enabled !== 0,
    items,
  };
}

async function fetchItemsForInvoice(
  db: D1Database,
  invoiceId: number
): Promise<InvoiceItemRow[]> {
  const result = await db
    .prepare(
      `SELECT id, invoice_id, sort_order, description, qty, duration, unit_price, line_total
       FROM invoice_items
       WHERE invoice_id = ?1
       ORDER BY sort_order ASC, id ASC`
    )
    .bind(invoiceId)
    .all<InvoiceItemRow>();
  return result.results;
}

async function getInvoiceById(db: D1Database, id: number): Promise<InvoiceRow> {
  const row = await db
    .prepare(`SELECT ${INVOICE_SELECT_COLUMNS} FROM invoices WHERE id = ?1`)
    .bind(id)
    .first<DbInvoiceRow>();

  if (!row) {
    throw new AppError(404, "Data invoice tidak ditemukan.");
  }

  const items = await fetchItemsForInvoice(db, id);
  return mapInvoiceRow(row, items);
}

async function getInvoiceByNo(
  db: D1Database,
  invoiceNo: string
): Promise<InvoiceRow> {
  const row = await db
    .prepare(
      `SELECT ${INVOICE_SELECT_COLUMNS} FROM invoices WHERE invoice_no = ?1`
    )
    .bind(invoiceNo)
    .first<DbInvoiceRow>();

  if (!row) {
    throw new AppError(500, "Gagal memuat data invoice setelah disimpan.");
  }

  const items = await fetchItemsForInvoice(db, row.id);
  return mapInvoiceRow(row, items);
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
  const combined = parts.join(" ");
  return /unique/i.test(combined) && /invoice_no/i.test(combined);
}

async function resolveDefaultsForCreate(
  db: D1Database,
  input: Record<string, unknown>,
  computedSigMode: string
): Promise<ResolvedInvoiceDefaults> {
  const [settingsResult, bankResult] = await db.batch([
    db
      .prepare(
        `SELECT key, value FROM invoice_settings
         WHERE key IN (
           'invSignatureMode', 'invBankName', 'invBankAccountName',
           'invBankAccountNumber', 'invPaymentNote', 'invIssuedCity',
           'invSignerName', 'invSignerTitle'
         )`
      ),
    db
      .prepare(
        `SELECT bank_name, account_name, account_number
         FROM invoice_bank_accounts
         ORDER BY is_default DESC, id ASC
         LIMIT 1`
      ),
  ]);

  const settingsMap = new Map<string, string>();
  for (const row of settingsResult.results as Array<{
    key: string;
    value: string;
  }>) {
    settingsMap.set(row.key, row.value);
  }

  const defaultBank = (
    bankResult.results as Array<{
      bank_name: string;
      account_name: string;
      account_number: string;
    }>
  )[0];

  const defaultSigMode =
    nonEmptyOpt(settingsMap.get("invSignatureMode")) ?? DEFAULT_SIGNATURE_MODE;
  const signatureMode = nonEmptyOpt(input.signature_mode)
    ? computedSigMode
    : normalizeSignatureMode(null, defaultSigMode);

  return {
    bank_name:
      nonEmptyOpt(input.bank_name) ??
      nonEmptyOpt(defaultBank?.bank_name) ??
      nonEmptyOpt(settingsMap.get("invBankName")) ??
      DEFAULT_BANK_NAME,
    bank_account_name:
      nonEmptyOpt(input.bank_account_name) ??
      nonEmptyOpt(defaultBank?.account_name) ??
      nonEmptyOpt(settingsMap.get("invBankAccountName")) ??
      DEFAULT_BANK_ACCOUNT_NAME,
    bank_account_number:
      nonEmptyOpt(input.bank_account_number) ??
      nonEmptyOpt(defaultBank?.account_number) ??
      nonEmptyOpt(settingsMap.get("invBankAccountNumber")) ??
      DEFAULT_BANK_ACCOUNT_NUMBER,
    payment_note:
      nonEmptyOpt(settingsMap.get("invPaymentNote")) ?? DEFAULT_PAYMENT_NOTE,
    issued_city:
      nonEmptyOpt(input.issued_city) ??
      nonEmptyOpt(settingsMap.get("invIssuedCity")) ??
      DEFAULT_ISSUED_CITY,
    signer_name:
      nonEmptyOpt(input.signer_name) ??
      nonEmptyOpt(settingsMap.get("invSignerName")) ??
      DEFAULT_SIGNER_NAME,
    signer_title:
      nonEmptyOpt(input.signer_title) ??
      nonEmptyOpt(settingsMap.get("invSignerTitle")) ??
      DEFAULT_SIGNER_TITLE,
    signature_mode: signatureMode,
  };
}

function buildCreateBatchStatements(
  db: D1Database,
  invoiceNo: string,
  computed: ComputedInvoice,
  defaults: ResolvedInvoiceDefaults,
  createdBy: string,
  timestamp: string,
  sequenceUpdate: { invoiceType: string; year: number; seq: number } | null
): D1PreparedStatement[] {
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
        computed.status,
        computed.notes,
        defaults.bank_name,
        defaults.bank_account_name,
        defaults.bank_account_number,
        defaults.payment_note,
        defaults.issued_city,
        defaults.signer_name,
        defaults.signer_title,
        defaults.signature_mode,
        createdBy,
        timestamp,
        timestamp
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

  if (sequenceUpdate) {
    statements.push(
      db
        .prepare(
          `INSERT INTO invoice_sequences (invoice_type, year, last_seq)
           VALUES (?1, ?2, ?3)
           ON CONFLICT(invoice_type, year) DO UPDATE SET last_seq = MAX(invoice_sequences.last_seq, excluded.last_seq)`
        )
        .bind(
          sequenceUpdate.invoiceType,
          sequenceUpdate.year,
          sequenceUpdate.seq
        )
    );
  }

  return statements;
}

invoiceRoutes.get("/", async (c) => {
  const rawType = c.req.query("invoiceType")?.trim() ?? "";
  const rawStatus = c.req.query("status")?.trim() ?? "";
  const rawYear = c.req.query("year")?.trim() ?? "";
  const rawSearch = c.req.query("search")?.trim() ?? "";
  const rawPage = c.req.query("page");
  const rawPageSize = c.req.query("pageSize");

  const parsedPage = rawPage ? Number.parseInt(rawPage, 10) : 1;
  const requestedPage =
    Number.isFinite(parsedPage) && parsedPage > 0 ? parsedPage : 1;
  const parsedPageSize = rawPageSize ? Number.parseInt(rawPageSize, 10) : 25;
  const pageSize =
    Number.isFinite(parsedPageSize) && parsedPageSize > 0
      ? Math.min(100, Math.max(1, parsedPageSize))
      : 25;

  const whereClauses: string[] = [];
  const params: unknown[] = [];

  if (rawType && rawType !== "all") {
    const normType = normalizeInvoiceTypeStrict(rawType);
    params.push(normType);
    whereClauses.push(`invoice_type = ?${params.length}`);
  }

  if (rawStatus && rawStatus !== "all") {
    params.push(rawStatus.toLowerCase());
    whereClauses.push(`status = ?${params.length}`);
  }

  if (rawYear && rawYear !== "all") {
    params.push(rawYear);
    whereClauses.push(`substr(issue_date, 1, 4) = ?${params.length}`);
  }

  if (rawSearch) {
    const escapedSearch = rawSearch.replace(/[\\%_]/g, "\\$&");
    params.push(`%${escapedSearch}%`);
    const idx = params.length;
    whereClauses.push(
      `(invoice_no LIKE ?${idx} ESCAPE '\\' OR bill_to LIKE ?${idx} ESCAPE '\\' OR COALESCE(bill_to_contact, '') LIKE ?${idx} ESCAPE '\\' OR COALESCE(notes, '') LIKE ?${idx} ESCAPE '\\')`
    );
  }

  const whereSql =
    whereClauses.length > 0 ? `WHERE ${whereClauses.join(" AND ")}` : "";

  const counts = await c.env.DB.prepare(
    `SELECT COUNT(*) AS total_count,
            COALESCE(SUM(CASE WHEN status = 'unpaid' THEN 1 ELSE 0 END), 0) AS unpaid_count,
            COALESCE(SUM(CASE WHEN status = 'dp' THEN 1 ELSE 0 END), 0) AS dp_count,
            COALESCE(SUM(CASE WHEN status = 'paid' THEN 1 ELSE 0 END), 0) AS paid_count,
            COALESCE(SUM(CASE WHEN status = 'void' THEN 1 ELSE 0 END), 0) AS void_count
     FROM invoices ${whereSql}`
  )
    .bind(...params)
    .first<InvoiceCountsRow>();

  const totalCount = counts?.total_count ?? 0;
  const totalPages = totalCount === 0 ? 1 : Math.ceil(totalCount / pageSize);
  const page = Math.min(requestedPage, totalPages);
  const offset = (page - 1) * pageSize;

  const limitIdx = params.length + 1;
  const offsetIdx = params.length + 2;
  const rowsResult = await c.env.DB.prepare(
    `SELECT ${INVOICE_SELECT_COLUMNS}
     FROM invoices ${whereSql}
     ORDER BY issue_date DESC, id DESC
     LIMIT ?${limitIdx} OFFSET ?${offsetIdx}`
  )
    .bind(...params, pageSize, offset)
    .all<DbInvoiceRow>();

  const rows = rowsResult.results;
  const itemsByInvoiceId = new Map<number, InvoiceItemRow[]>();

  if (rows.length > 0) {
    const placeholders = rows.map((_, i) => `?${i + 1}`).join(", ");
    const itemRows = await c.env.DB.prepare(
      `SELECT id, invoice_id, sort_order, description, qty, duration, unit_price, line_total
       FROM invoice_items
       WHERE invoice_id IN (${placeholders})
       ORDER BY invoice_id ASC, sort_order ASC, id ASC`
    )
      .bind(...rows.map((r) => r.id))
      .all<InvoiceItemRow>();

    for (const item of itemRows.results) {
      const list = itemsByInvoiceId.get(item.invoice_id);
      if (list) {
        list.push(item);
      } else {
        itemsByInvoiceId.set(item.invoice_id, [item]);
      }
    }
  }

  return c.json({
    items: rows.map((row) =>
      mapInvoiceRow(row, itemsByInvoiceId.get(row.id) ?? [])
    ),
    total_count: totalCount,
    unpaid_count: counts?.unpaid_count ?? 0,
    dp_count: counts?.dp_count ?? 0,
    paid_count: counts?.paid_count ?? 0,
    void_count: counts?.void_count ?? 0,
    page,
    page_size: pageSize,
    total_pages: totalPages,
  });
});

invoiceRoutes.get("/years", async (c) => {
  const result = await c.env.DB.prepare(
    `SELECT DISTINCT substr(issue_date, 1, 4) AS yr
     FROM invoices
     WHERE length(issue_date) >= 4
     ORDER BY yr DESC`
  ).all<{ yr: string }>();

  const years = result.results
    .map((r) => r.yr)
    .filter((y) => typeof y === "string" && y.length > 0);
  return c.json(years);
});

invoiceRoutes.get("/next-no", async (c) => {
  const rawType = c.req.query("invoiceType") ?? "";
  const normType = normalizeInvoiceTypeStrict(rawType);

  const witaToday = nowWita().slice(0, 10);
  const defaultYear = Number(witaToday.slice(0, 4));
  const defaultMonth = Number(witaToday.slice(5, 7));

  const rawYear = c.req.query("year");
  let year = defaultYear;
  if (rawYear !== undefined && rawYear.trim() !== "") {
    if (!/^\d{4}$/.test(rawYear.trim())) {
      throw new AppError(400, "Parameter tahun tidak valid.");
    }
    year = Number(rawYear.trim());
    if (year < 1900 || year > 9999) {
      throw new AppError(400, "Parameter tahun tidak valid.");
    }
  }

  const rawMonth = c.req.query("month");
  let month = defaultMonth;
  if (rawMonth !== undefined && rawMonth.trim() !== "") {
    if (!/^\d{1,2}$/.test(rawMonth.trim())) {
      throw new AppError(400, "Parameter bulan harus antara 1 dan 12.");
    }
    month = Number(rawMonth.trim());
    if (month < 1 || month > 12) {
      throw new AppError(400, "Parameter bulan harus antara 1 dan 12.");
    }
  }

  const nextSeq = await computeNextInvoiceSequence(c.env.DB, normType, year);
  return c.json({
    invoice_no: formatInvoiceNo(normType, month, year, nextSeq),
  });
});

invoiceRoutes.get("/:id", async (c) => {
  const id = parsePositiveIntId(c.req.param("id"));
  const invoice = await getInvoiceById(c.env.DB, id);
  return c.json(invoice);
});

invoiceRoutes.post("/", async (c) => {
  const user = c.get("user");
  const body = await parseJsonObject(c);
  const computed = computeInvoiceTotals(body);
  const defaults = await resolveDefaultsForCreate(
    c.env.DB,
    body,
    computed.signature_mode
  );

  const issueYear = Number(computed.issue_date.slice(0, 4));
  const issueMonth = Number(computed.issue_date.slice(5, 7));
  const manualNo = nonEmptyOpt(body.invoice_no);
  const timestamp = nowWita();

  if (manualNo) {
    const parsed = parseSeqAndYearFromInvoiceNo(
      manualNo,
      computed.invoice_type
    );
    const seqUpdate =
      parsed && parsed.year >= 1900 && parsed.year <= 9999
        ? {
            invoiceType: computed.invoice_type,
            year: parsed.year,
            seq: parsed.seq,
          }
        : null;

    try {
      await c.env.DB.batch(
        buildCreateBatchStatements(
          c.env.DB,
          manualNo,
          computed,
          defaults,
          user.username,
          timestamp,
          seqUpdate
        )
      );
    } catch (err) {
      if (isUniqueInvoiceNoError(err)) {
        throw new AppError(
          409,
          `Nomor invoice '${manualNo}' sudah digunakan. Gunakan nomor lain atau klik tombol Otomatis.`
        );
      }
      throw err;
    }

    const created = await getInvoiceByNo(c.env.DB, manualNo);
    return c.json(created, 201);
  }

  let lastTriedSeq = 0;
  for (let attempt = 0; attempt < MAX_AUTO_NUMBER_ATTEMPTS; attempt += 1) {
    const candidateSeq = await computeNextInvoiceSequence(
      c.env.DB,
      computed.invoice_type,
      issueYear
    );
    const floorSeq =
      attempt === 0 ? candidateSeq : Math.max(candidateSeq, lastTriedSeq + 1);
    const reserved = await c.env.DB.prepare(
      `INSERT INTO invoice_sequences (invoice_type, year, last_seq)
       VALUES (?1, ?2, ?3)
       ON CONFLICT(invoice_type, year) DO UPDATE
         SET last_seq = MAX(invoice_sequences.last_seq + 1, excluded.last_seq)
       RETURNING last_seq`
    )
      .bind(computed.invoice_type, issueYear, floorSeq)
      .first<{ last_seq: number }>();

    const seq = reserved?.last_seq ?? floorSeq;
    lastTriedSeq = seq;
    const autoNo = formatInvoiceNo(
      computed.invoice_type,
      issueMonth,
      issueYear,
      seq
    );

    try {
      await c.env.DB.batch(
        buildCreateBatchStatements(
          c.env.DB,
          autoNo,
          computed,
          defaults,
          user.username,
          timestamp,
          null
        )
      );
      const created = await getInvoiceByNo(c.env.DB, autoNo);
      return c.json(created, 201);
    } catch (err) {
      if (isUniqueInvoiceNoError(err)) {
        console.warn(
          JSON.stringify({
            level: "warn",
            message: "Auto-number UNIQUE collision, retrying",
            attempt: attempt + 1,
            invoiceNo: autoNo,
            invoiceType: computed.invoice_type,
          })
        );
        continue;
      }
      throw err;
    }
  }

  throw new AppError(
    409,
    "Nomor invoice bentrok saat penyimpanan bersamaan. Silakan coba lagi."
  );
});

invoiceRoutes.put("/:id", async (c) => {
  const id = parsePositiveIntId(c.req.param("id"));
  const body = await parseJsonObject(c);
  const existing = await getInvoiceById(c.env.DB, id);

  if (existing.status === "void") {
    throw new AppError(
      400,
      "Invoice berstatus VOID tidak dapat diedit. Aktifkan kembali terlebih dahulu oleh Admin."
    );
  }

  const rawType = typeof body.invoice_type === "string" ? body.invoice_type : "";
  const reqType = normalizeInvoiceTypeStrict(rawType);
  if (reqType !== existing.invoice_type) {
    throw new AppError(
      400,
      "Tipe invoice sudah terkunci setelah disimpan. Gunakan Duplikat jika ingin membuat tipe berbeda."
    );
  }

  if (body.invoice_no !== undefined && body.invoice_no !== null) {
    if (typeof body.invoice_no !== "string") {
      throw new AppError(
        400,
        `Nomor invoice '${existing.invoice_no}' sudah terkunci setelah disimpan dan tidak dapat diubah.`
      );
    }
    const trimmed = body.invoice_no.trim();
    if (
      trimmed.length === 0 ||
      trimmed.toLowerCase() !== existing.invoice_no.toLowerCase()
    ) {
      throw new AppError(
        400,
        `Nomor invoice '${existing.invoice_no}' sudah terkunci setelah disimpan dan tidak dapat diubah.`
      );
    }
  }

  const computed = computeInvoiceTotals(body);
  const signatureMode = normalizeSignatureMode(
    body.signature_mode,
    existing.signature_mode
  );
  const bankName = nonEmptyOpt(body.bank_name) ?? existing.bank_name;
  const bankAccountName =
    nonEmptyOpt(body.bank_account_name) ?? existing.bank_account_name;
  const bankAccountNumber =
    nonEmptyOpt(body.bank_account_number) ?? existing.bank_account_number;
  const issuedCity = nonEmptyOpt(body.issued_city) ?? existing.issued_city;
  const signerName = nonEmptyOpt(body.signer_name) ?? existing.signer_name;
  const signerTitle = nonEmptyOpt(body.signer_title) ?? existing.signer_title;
  const updatedAt = nowWita();

  const statements: D1PreparedStatement[] = [
    c.env.DB.prepare(
      `UPDATE invoices
       SET bill_to = ?1,
           bill_to_contact = ?2,
           issue_date = ?3,
           payment_due = ?4,
           check_in_date = ?5,
           check_out_date = ?6,
           event_date = ?7,
           discount_type = ?8,
           discount_value = ?9,
           discount_amount = ?10,
           tax_enabled = ?11,
           tax_rate = ?12,
           tax_amount = ?13,
           subtotal = ?14,
           total_amount = ?15,
           down_payment = ?16,
           settlement_amount = ?17,
           balance_due = ?18,
           status = ?19,
           notes = ?20,
           bank_name = ?21,
           bank_account_name = ?22,
           bank_account_number = ?23,
           issued_city = ?24,
           signer_name = ?25,
           signer_title = ?26,
           signature_mode = ?27,
           updated_at = ?28
       WHERE id = ?29 AND status != 'void'`
    ).bind(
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
      computed.status,
      computed.notes,
      bankName,
      bankAccountName,
      bankAccountNumber,
      issuedCity,
      signerName,
      signerTitle,
      signatureMode,
      updatedAt,
      id
    ),
    c.env.DB.prepare(
      `DELETE FROM invoice_items
       WHERE invoice_id = ?1
         AND EXISTS (SELECT 1 FROM invoices WHERE id = ?1 AND status != 'void')`
    ).bind(id),
  ];

  for (const item of computed.items) {
    statements.push(
      c.env.DB.prepare(
        `INSERT INTO invoice_items (invoice_id, sort_order, description, qty, duration, unit_price, line_total)
         SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7
         WHERE EXISTS (SELECT 1 FROM invoices WHERE id = ?1 AND status != 'void')`
      ).bind(
        id,
        item.sort_order,
        item.description,
        item.qty,
        item.duration,
        item.unit_price,
        item.line_total
      )
    );
  }

  const batchResults = await c.env.DB.batch(statements);
  if ((batchResults[0]?.meta.changes ?? 0) === 0) {
    const latest = await c.env.DB.prepare(
      "SELECT status FROM invoices WHERE id = ?1"
    )
      .bind(id)
      .first<{ status: string }>();
    if (!latest) {
      throw new AppError(404, "Data invoice tidak ditemukan.");
    }
    throw new AppError(
      400,
      "Invoice berstatus VOID tidak dapat diedit. Aktifkan kembali terlebih dahulu oleh Admin."
    );
  }
  const updated = await getInvoiceById(c.env.DB, id);
  return c.json(updated);
});

invoiceRoutes.patch("/:id/status", requireAdmin, async (c) => {
  const id = parsePositiveIntId(c.req.param("id"));
  const body = await parseJsonObject(c);
  const rawAction =
    typeof body.status === "string"
      ? body.status.trim().toLowerCase()
      : "";

  const updatedAt = nowWita();
  let updateRes: D1Result;
  if (rawAction === "void") {
    updateRes = await c.env.DB.prepare(
      "UPDATE invoices SET status = 'void', updated_at = ?1 WHERE id = ?2"
    )
      .bind(updatedAt, id)
      .run();
  } else if (rawAction === "activate" || rawAction === "active") {
    updateRes = await c.env.DB.prepare(
      `UPDATE invoices
       SET status = CASE
             WHEN total_amount > 0 AND balance_due <= 0 THEN 'paid'
             WHEN down_payment > 0 OR settlement_amount > 0 THEN 'dp'
             ELSE 'unpaid'
           END,
           updated_at = ?1
       WHERE id = ?2`
    )
      .bind(updatedAt, id)
      .run();
  } else {
    throw new AppError(
      400,
      "Aksi status invoice harus 'void' atau 'activate'."
    );
  }

  if ((updateRes.meta.changes ?? 0) === 0) {
    throw new AppError(404, "Data invoice tidak ditemukan.");
  }

  const updated = await getInvoiceById(c.env.DB, id);
  return c.json(updated);
});

invoiceRoutes.delete("/:id", requireAdmin, async (c) => {
  const id = parsePositiveIntId(c.req.param("id"));

  const batchResults = await c.env.DB.batch([
    c.env.DB.prepare("DELETE FROM invoice_items WHERE invoice_id = ?1").bind(
      id
    ),
    c.env.DB.prepare("DELETE FROM invoices WHERE id = ?1").bind(id),
  ]);

  if ((batchResults[1]?.meta.changes ?? 0) === 0) {
    throw new AppError(404, "Data invoice tidak ditemukan.");
  }

  return c.json({ ok: true });
});

export default invoiceRoutes;
