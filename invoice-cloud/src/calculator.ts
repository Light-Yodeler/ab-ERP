import {
  normalizeInvoiceTypeStrict,
  type InvoiceType,
} from "./sequence";
import { isValidIsoDate } from "./time";
import { AppError } from "./types";

export const DEFAULT_BANK_NAME = "Bank BRI";
export const DEFAULT_BANK_ACCOUNT_NAME = "Muhammad Syahid Rama";
export const DEFAULT_BANK_ACCOUNT_NUMBER = "0191-0109-2262-508";
export const DEFAULT_PAYMENT_NOTE =
  "Payment can be made on-site or via bank transfer to:";
export const DEFAULT_TAX_RATE = 10.0;
export const DEFAULT_SIGNER_NAME = "Agus Sumardi Wijaya";
export const DEFAULT_SIGNER_TITLE = "Manager";
export const DEFAULT_ISSUED_CITY = "Kuta";
export const DEFAULT_SIGNATURE_MODE = "digital";
export const MAX_INVOICE_ITEMS = 25;
export const MAX_SAFE_MONEY = 1_000_000_000_000_000;

function assertFiniteMoney(value: number, label: string): number {
  if (!Number.isFinite(value) || value < 0 || value > MAX_SAFE_MONEY) {
    throw new AppError(
      400,
      `${label} tidak valid atau melebihi batas nominal maksimum.`
    );
  }
  return value;
}

export type SignatureMode = "digital" | "wet" | "none";
export type DiscountType = "none" | "percent" | "amount";
export type ActiveInvoiceStatus = "unpaid" | "dp" | "paid";

export interface InvoiceItemInput {
  description: string;
  qty: number;
  duration?: number | null;
  unit_price: number;
}

export interface InvoiceInput {
  invoice_no?: string | null;
  invoice_type: string;
  bill_to: string;
  bill_to_contact?: string | null;
  issue_date: string;
  payment_due: string;
  check_in_date?: string | null;
  check_out_date?: string | null;
  event_date?: string | null;
  discount_type: string;
  discount_value: number;
  tax_enabled: boolean;
  tax_rate: number;
  down_payment: number;
  settlement_amount?: number;
  notes?: string | null;
  signature_mode?: string | null;
  signer_name?: string | null;
  signer_title?: string | null;
  issued_city?: string | null;
  bank_name?: string | null;
  bank_account_name?: string | null;
  bank_account_number?: string | null;
  items: InvoiceItemInput[];
}

export interface ComputedItem {
  sort_order: number;
  description: string;
  qty: number;
  duration: number | null;
  unit_price: number;
  line_total: number;
}

export interface ComputedInvoice {
  invoice_type: InvoiceType;
  bill_to: string;
  bill_to_contact: string | null;
  issue_date: string;
  payment_due: string;
  check_in_date: string | null;
  check_out_date: string | null;
  event_date: string | null;
  discount_type: DiscountType;
  discount_value: number;
  discount_amount: number;
  tax_enabled: boolean;
  tax_rate: number;
  tax_amount: number;
  subtotal: number;
  total_amount: number;
  down_payment: number;
  settlement_amount: number;
  balance_due: number;
  status: ActiveInvoiceStatus;
  notes: string | null;
  signature_mode: SignatureMode;
  items: ComputedItem[];
}

/**
 * Trims a string and returns `null` if empty or not a string.
 */
export function nonEmptyOpt(raw: unknown): string | null {
  if (typeof raw !== "string") {
    return null;
  }
  const trimmed = raw.trim();
  return trimmed.length > 0 ? trimmed : null;
}

function roundNonNegative(value: number): number {
  const rounded = Math.round(value);
  return rounded === 0 ? 0 : rounded;
}

/**
 * Validates and normalizes `signature_mode` (`"digital"`, `"wet"`, or `"none"`).
 */
export function normalizeSignatureMode(
  raw: unknown,
  fallback: string = DEFAULT_SIGNATURE_MODE
): SignatureMode {
  if (raw !== undefined && raw !== null && typeof raw !== "string") {
    throw new AppError(
      400,
      "Mode tanda tangan harus 'digital', 'wet', atau 'none'."
    );
  }
  const candidate = (nonEmptyOpt(raw) ?? fallback).toLowerCase();
  if (candidate === "digital" || candidate === "wet" || candidate === "none") {
    return candidate;
  }
  throw new AppError(
    400,
    "Mode tanda tangan harus 'digital', 'wet', atau 'none'."
  );
}

/**
 * Derives active invoice payment status (`"unpaid"`, `"dp"`, or `"paid"`) from totals.
 */
export function deriveActiveStatus(
  totalAmount: number,
  downPayment: number,
  settlementAmount: number,
  balanceDue: number
): ActiveInvoiceStatus {
  if (totalAmount > 0 && balanceDue <= 0) {
    return "paid";
  }
  if (downPayment > 0 || settlementAmount > 0) {
    return "dp";
  }
  return "unpaid";
}

function isPlainRecord(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

/**
 * Validates all invoice inputs, enforces boundaries, and computes line & invoice totals
 * with 1:1 parity against `invoice-core/src/calculator.rs`.
 */
export function computeInvoiceTotals(rawInput: unknown): ComputedInvoice {
  if (!isPlainRecord(rawInput)) {
    throw new AppError(400, "Data invoice harus berupa objek JSON.");
  }

  const rawType = typeof rawInput.invoice_type === "string" ? rawInput.invoice_type : "";
  const invoiceType = normalizeInvoiceTypeStrict(rawType);

  const billTo =
    typeof rawInput.bill_to === "string" ? rawInput.bill_to.trim() : "";
  if (!billTo) {
    throw new AppError(400, "Nama tamu / agen (Bill to) wajib diisi.");
  }

  const issueDate =
    typeof rawInput.issue_date === "string" ? rawInput.issue_date.trim() : "";
  if (!isValidIsoDate(issueDate)) {
    throw new AppError(400, "Tanggal terbit harus berformat YYYY-MM-DD.");
  }

  const paymentDue =
    typeof rawInput.payment_due === "string" ? rawInput.payment_due.trim() : "";
  if (!isValidIsoDate(paymentDue)) {
    throw new AppError(400, "Tanggal jatuh tempo harus berformat YYYY-MM-DD.");
  }

  let checkInDate: string | null = null;
  let checkOutDate: string | null = null;
  let eventDate: string | null = null;

  if (invoiceType === "room") {
    const ci = nonEmptyOpt(rawInput.check_in_date);
    if (!ci) {
      throw new AppError(
        400,
        "Tanggal Check-in wajib diisi untuk Invoice Kamar."
      );
    }
    const co = nonEmptyOpt(rawInput.check_out_date);
    if (!co) {
      throw new AppError(
        400,
        "Tanggal Check-out wajib diisi untuk Invoice Kamar."
      );
    }
    if (!isValidIsoDate(ci)) {
      throw new AppError(400, "Tanggal Check-in harus berformat YYYY-MM-DD.");
    }
    if (!isValidIsoDate(co)) {
      throw new AppError(400, "Tanggal Check-out harus berformat YYYY-MM-DD.");
    }
    if (co < ci) {
      throw new AppError(
        400,
        "Tanggal Check-out tidak boleh lebih awal dari Check-in."
      );
    }
    checkInDate = ci;
    checkOutDate = co;
  } else {
    const ev = nonEmptyOpt(rawInput.event_date) ?? issueDate;
    if (!isValidIsoDate(ev)) {
      throw new AppError(
        400,
        "Tanggal Order / Acara harus berformat YYYY-MM-DD."
      );
    }
    eventDate = ev;
  }

  if (!Array.isArray(rawInput.items) || rawInput.items.length === 0) {
    throw new AppError(400, "Minimal harus ada 1 baris item pada invoice.");
  }
  if (rawInput.items.length > MAX_INVOICE_ITEMS) {
    throw new AppError(
      400,
      `Maksimal ${MAX_INVOICE_ITEMS} baris item per invoice agar dokumen tetap rapi 1 halaman A4.`
    );
  }

  const computedItems: ComputedItem[] = [];
  let subtotal = 0;

  for (let idx = 0; idx < rawInput.items.length; idx += 1) {
    const item = rawInput.items[idx];
    const rowNo = idx + 1;
    if (!isPlainRecord(item)) {
      throw new AppError(400, `Data item baris #${rowNo} tidak valid.`);
    }

    const desc =
      typeof item.description === "string" ? item.description.trim() : "";
    if (!desc) {
      throw new AppError(400, `Deskripsi item baris #${rowNo} wajib diisi.`);
    }

    const qty = item.qty;
    if (typeof qty !== "number" || !Number.isFinite(qty) || qty <= 0) {
      throw new AppError(400, `Qty item baris #${rowNo} harus lebih dari 0.`);
    }

    const unitPrice = item.unit_price;
    if (
      typeof unitPrice !== "number" ||
      !Number.isFinite(unitPrice) ||
      unitPrice < 0
    ) {
      throw new AppError(
        400,
        `Harga item baris #${rowNo} tidak boleh negatif.`
      );
    }
    assertFiniteMoney(unitPrice, `Harga item baris #${rowNo}`);

    let normDuration: number | null = null;
    let lineTotal = 0;

    if (invoiceType === "room") {
      const n = item.duration;
      if (n === undefined || n === null) {
        throw new AppError(
          400,
          `Jumlah malam (Nights) wajib diisi pada baris #${rowNo}.`
        );
      }
      if (typeof n !== "number" || !Number.isFinite(n) || n <= 0) {
        throw new AppError(
          400,
          `Jumlah malam (Nights) baris #${rowNo} harus lebih dari 0.`
        );
      }
      normDuration = n;
      lineTotal = roundNonNegative(
        assertFiniteMoney(qty * n * unitPrice, `Total item baris #${rowNo}`)
      );
    } else {
      const d = item.duration;
      if (d !== undefined && d !== null) {
        if (typeof d !== "number" || !Number.isFinite(d) || d < 0) {
          throw new AppError(
            400,
            `Jumlah hari (Days) baris #${rowNo} tidak boleh negatif.`
          );
        }
        if (d > 0) {
          normDuration = d;
          lineTotal = roundNonNegative(
            assertFiniteMoney(qty * d * unitPrice, `Total item baris #${rowNo}`)
          );
        } else {
          normDuration = null;
          lineTotal = roundNonNegative(
            assertFiniteMoney(qty * unitPrice, `Total item baris #${rowNo}`)
          );
        }
      } else {
        normDuration = null;
        lineTotal = roundNonNegative(
          assertFiniteMoney(qty * unitPrice, `Total item baris #${rowNo}`)
        );
      }
    }

    subtotal = assertFiniteMoney(subtotal + lineTotal, "Subtotal invoice");
    computedItems.push({
      sort_order: idx,
      description: desc,
      qty,
      duration: normDuration,
      unit_price: roundNonNegative(unitPrice),
      line_total: lineTotal,
    });
  }

  const rawDiscountType =
    typeof rawInput.discount_type === "string"
      ? rawInput.discount_type.trim().toLowerCase()
      : "";
  let discountType: DiscountType;
  if (rawDiscountType === "" || rawDiscountType === "none") {
    discountType = "none";
  } else if (rawDiscountType === "percent") {
    discountType = "percent";
  } else if (rawDiscountType === "amount") {
    discountType = "amount";
  } else {
    throw new AppError(
      400,
      "Jenis diskon harus 'none', 'percent', atau 'amount'."
    );
  }

  const rawDiscountVal = rawInput.discount_value;
  if (
    typeof rawDiscountVal !== "number" ||
    !Number.isFinite(rawDiscountVal) ||
    rawDiscountVal < 0
  ) {
    throw new AppError(400, "Nilai diskon tidak boleh negatif.");
  }

  let discountValue = 0;
  let discountAmount = 0;
  if (discountType === "percent") {
    if (rawDiscountVal > 100) {
      throw new AppError(400, "Persentase diskon tidak boleh melebihi 100%.");
    }
    discountValue = rawDiscountVal;
    discountAmount = roundNonNegative((subtotal * rawDiscountVal) / 100);
  } else if (discountType === "amount") {
    const amt = roundNonNegative(rawDiscountVal);
    if (amt > subtotal) {
      throw new AppError(
        400,
        "Nominal diskon tidak boleh melebihi Subtotal."
      );
    }
    discountValue = amt;
    discountAmount = amt;
  }

  if (typeof rawInput.tax_enabled !== "boolean") {
    throw new AppError(400, "Status pajak (tax_enabled) harus berupa boolean.");
  }
  const taxEnabled = rawInput.tax_enabled;

  const taxRate = rawInput.tax_rate;
  if (
    typeof taxRate !== "number" ||
    !Number.isFinite(taxRate) ||
    taxRate < 0 ||
    taxRate > 100
  ) {
    throw new AppError(
      400,
      "Tarif pajak harus berada di antara 0% dan 100%."
    );
  }

  const taxBase = assertFiniteMoney(
    Math.max(0, subtotal - discountAmount),
    "Dasar pengenaan pajak"
  );
  const taxAmount = taxEnabled
    ? roundNonNegative(
        assertFiniteMoney((taxBase * taxRate) / 100, "Nilai pajak")
      )
    : 0;
  const totalAmount = assertFiniteMoney(taxBase + taxAmount, "Total tagihan");

  const rawDp = rawInput.down_payment;
  if (typeof rawDp !== "number" || !Number.isFinite(rawDp) || rawDp < 0) {
    throw new AppError(400, "Down Payment (DP) tidak boleh negatif.");
  }
  const downPayment = roundNonNegative(
    assertFiniteMoney(rawDp, "Down Payment (DP)")
  );
  if (downPayment > totalAmount) {
    throw new AppError(
      400,
      "Down Payment (DP) tidak boleh melebihi Total tagihan."
    );
  }

  const rawSettlement = rawInput.settlement_amount ?? 0;
  if (
    typeof rawSettlement !== "number" ||
    !Number.isFinite(rawSettlement) ||
    rawSettlement < 0
  ) {
    throw new AppError(400, "Pelunasan tidak boleh negatif.");
  }
  const settlementAmount = roundNonNegative(
    assertFiniteMoney(rawSettlement, "Pelunasan")
  );
  const paidTotal = assertFiniteMoney(
    downPayment + settlementAmount,
    "Total DP dan Pelunasan"
  );
  if (paidTotal > totalAmount) {
    throw new AppError(
      400,
      "Total DP dan Pelunasan tidak boleh melebihi Total tagihan."
    );
  }

  const balanceDue = assertFiniteMoney(
    Math.max(0, totalAmount - downPayment - settlementAmount),
    "Sisa tagihan"
  );
  const status = deriveActiveStatus(
    totalAmount,
    downPayment,
    settlementAmount,
    balanceDue
  );
  const signatureMode = normalizeSignatureMode(
    rawInput.signature_mode,
    DEFAULT_SIGNATURE_MODE
  );

  return {
    invoice_type: invoiceType,
    bill_to: billTo,
    bill_to_contact: nonEmptyOpt(rawInput.bill_to_contact),
    issue_date: issueDate,
    payment_due: paymentDue,
    check_in_date: checkInDate,
    check_out_date: checkOutDate,
    event_date: eventDate,
    discount_type: discountType,
    discount_value: discountValue,
    discount_amount: discountAmount,
    tax_enabled: taxEnabled,
    tax_rate: taxRate,
    tax_amount: taxAmount,
    subtotal,
    total_amount: totalAmount,
    down_payment: downPayment,
    settlement_amount: settlementAmount,
    balance_due: balanceDue,
    status,
    notes: nonEmptyOpt(rawInput.notes),
    signature_mode: signatureMode,
    items: computedItems,
  };
}
