import { AppError } from "./types";

export type InvoiceType = "room" | "restaurant";

const ROMAN_MONTHS = [
  "I",
  "II",
  "III",
  "IV",
  "V",
  "VI",
  "VII",
  "VIII",
  "IX",
  "X",
  "XI",
  "XII",
] as const;

/**
 * Returns uppercase Roman numeral for month `1..=12`, falling back to `"I"`.
 */
export function romanMonth(month: number): string {
  if (!Number.isInteger(month) || month < 1 || month > 12) {
    return "I";
  }
  return ROMAN_MONTHS[month - 1];
}

/**
 * Returns the canonical invoice type code (`"ABR-RM"` or `"ABR-RST"`).
 */
export function invoiceTypeCode(invoiceType: string): "ABR-RM" | "ABR-RST" {
  return invoiceType === "room" ? "ABR-RM" : "ABR-RST";
}

/**
 * Returns the legacy invoice type code (`"KMR"` or `"RST"`).
 */
export function legacyInvoiceTypeCode(invoiceType: string): "KMR" | "RST" {
  return invoiceType === "room" ? "KMR" : "RST";
}

/**
 * Normalizes `"room"` or `"restaurant"`/`"resto"`, rejecting unknown types with HTTP 400.
 */
export function normalizeInvoiceTypeStrict(raw: string): InvoiceType {
  const normalized = raw.trim().toLowerCase();
  if (normalized === "room") {
    return "room";
  }
  if (normalized === "restaurant" || normalized === "resto") {
    return "restaurant";
  }
  throw new AppError(400, "Tipe invoice harus 'room' atau 'restaurant'.");
}

/**
 * Parses `{ seq, year }` from canonical (`ABR-RM`/`ABR-RST`) or legacy (`KMR`/`RST`) invoice numbers.
 */
export function parseSeqAndYearFromInvoiceNo(
  invoiceNo: string,
  invoiceType: string
): { seq: number; year: number } | null {
  const expectedCode = invoiceTypeCode(invoiceType);
  const legacyCode = legacyInvoiceTypeCode(invoiceType);
  const parts = invoiceNo.trim().split("/");
  if (parts.length !== 5) {
    return null;
  }

  if (parts[0].toUpperCase() !== "INV") {
    return null;
  }
  const typeSegment = parts[1].toUpperCase();
  if (typeSegment !== expectedCode && typeSegment !== legacyCode) {
    return null;
  }

  if (!/^-?\d+$/.test(parts[3]) || !/^\d+$/.test(parts[4])) {
    return null;
  }

  const year = Number(parts[3]);
  const seq = Number(parts[4]);
  if (
    !Number.isSafeInteger(year) ||
    !Number.isSafeInteger(seq) ||
    seq < 0 ||
    seq > 4_294_967_295
  ) {
    return null;
  }

  return { seq, year };
}

/**
 * Formats an invoice number as `INV/ABR-RM/{ROMAN}/{YEAR}/{NNN}` or `INV/ABR-RST/{ROMAN}/{YEAR}/{NNN}`.
 */
export function formatInvoiceNo(
  invoiceType: string,
  month: number,
  year: number,
  seq: number
): string {
  const paddedSeq = String(seq).padStart(3, "0");
  return `INV/${invoiceTypeCode(invoiceType)}/${romanMonth(month)}/${year}/${paddedSeq}`;
}

/**
 * Computes the next monotonic sequence number for `(invoiceType, year)` by taking the max
 * of `invoice_sequences.last_seq` and any canonical or legacy invoice numbers in `invoices`.
 */
export async function computeNextInvoiceSequence(
  db: D1Database,
  invoiceType: string,
  year: number
): Promise<number> {
  const seqRow = await db
    .prepare(
      "SELECT last_seq FROM invoice_sequences WHERE invoice_type = ?1 AND year = ?2"
    )
    .bind(invoiceType, year)
    .first<{ last_seq: number }>();

  let maxSeq =
    typeof seqRow?.last_seq === "number" &&
    Number.isInteger(seqRow.last_seq) &&
    seqRow.last_seq >= 0
      ? seqRow.last_seq
      : 0;

  const pattern = `INV/%/%/${year}/%`;
  const existingRows = await db
    .prepare(
      "SELECT invoice_no FROM invoices WHERE invoice_type = ?1 AND invoice_no LIKE ?2"
    )
    .bind(invoiceType, pattern)
    .all<{ invoice_no: string }>();

  for (const row of existingRows.results) {
    const parsed = parseSeqAndYearFromInvoiceNo(row.invoice_no, invoiceType);
    if (parsed && parsed.year === year && parsed.seq > maxSeq) {
      maxSeq = parsed.seq;
    }
  }

  return maxSeq + 1;
}
