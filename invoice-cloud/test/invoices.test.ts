import { env, SELF } from "cloudflare:test";
import { beforeEach, describe, expect, it } from "vitest";

interface InvoiceItemRow {
  id: number;
  invoice_id: number;
  sort_order: number;
  description: string;
  qty: number;
  duration: number | null;
  unit_price: number;
  line_total: number;
}

interface InvoiceRow {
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
  tax_enabled: boolean;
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
  items: InvoiceItemRow[];
}

interface PaginatedInvoices {
  items: InvoiceRow[];
  total_count: number;
  unpaid_count: number;
  dp_count: number;
  paid_count: number;
  void_count: number;
  page: number;
  page_size: number;
  total_pages: number;
}

async function loginAs(username: string, pin: string): Promise<string> {
  const res = await SELF.fetch("https://example.com/api/auth/login", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ username, pin }),
  });
  expect(res.status).toBe(200);
  const body = (await res.json()) as { token: string };
  return body.token;
}

function makeRoomInput(overrides: Record<string, unknown> = {}) {
  return {
    invoice_no: null,
    invoice_type: "room",
    bill_to: "Budi Santoso",
    bill_to_contact: "+628123456789",
    issue_date: "2026-12-01",
    payment_due: "2026-12-05",
    check_in_date: "2026-12-01",
    check_out_date: "2026-12-03",
    event_date: null,
    discount_type: "none",
    discount_value: 0,
    tax_enabled: false,
    tax_rate: 10,
    down_payment: 0,
    notes: null,
    signature_mode: null,
    signer_name: null,
    signer_title: null,
    issued_city: null,
    bank_name: null,
    bank_account_name: null,
    bank_account_number: null,
    items: [
      {
        description: "Deluxe Bungalow",
        qty: 2,
        duration: 3,
        unit_price: 500_000,
      },
    ],
    ...overrides,
  };
}

function makeRestoInput(overrides: Record<string, unknown> = {}) {
  return {
    invoice_no: null,
    invoice_type: "restaurant",
    bill_to: "Siti Aminah",
    bill_to_contact: null,
    issue_date: "2026-12-02",
    payment_due: "2026-12-02",
    check_in_date: null,
    check_out_date: null,
    event_date: "2026-12-02",
    discount_type: "none",
    discount_value: 0,
    tax_enabled: false,
    tax_rate: 10,
    down_payment: 0,
    notes: null,
    signature_mode: null,
    signer_name: null,
    signer_title: null,
    issued_city: null,
    bank_name: null,
    bank_account_name: null,
    bank_account_number: null,
    items: [
      {
        description: "Nasi Goreng Spesial",
        qty: 3,
        duration: null,
        unit_price: 45_000,
      },
    ],
    ...overrides,
  };
}

describe("invoices numbering, calculation parity, and CRUD routes", () => {
  beforeEach(async () => {
    await env.DB.batch([
      env.DB.prepare("DELETE FROM invoice_items"),
      env.DB.prepare("DELETE FROM invoices"),
      env.DB.prepare("DELETE FROM invoice_sequences"),
      env.DB.prepare("DELETE FROM invoice_settings"),
      env.DB.prepare("DELETE FROM invoice_bank_accounts"),
      env.DB.prepare("DELETE FROM users"),
    ]);
  });

  it("generates monotonic auto-numbers, keeps room/restaurant independent, and continues past legacy INV/KMR rows", async () => {
    const adminToken = await loginAs("admin", "123456");
    const staffToken = await loginAs("staff", "1234");

    // Preview first room number
    const next1Res = await SELF.fetch(
      "https://example.com/api/invoices/next-no?invoiceType=room&year=2026&month=12",
      { headers: { Authorization: `Bearer ${staffToken}` } }
    );
    expect(next1Res.status).toBe(200);
    expect(await next1Res.json()).toEqual({ invoice_no: "INV/ABR-RM/XII/2026/001" });

    // Create 001 and 002 for room
    const create1Res = await SELF.fetch("https://example.com/api/invoices", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${staffToken}`,
      },
      body: JSON.stringify(makeRoomInput()),
    });
    expect(create1Res.status).toBe(201);
    const inv1 = (await create1Res.json()) as InvoiceRow;
    expect(inv1.invoice_no).toBe("INV/ABR-RM/XII/2026/001");
    expect(inv1.created_by).toBe("staff");
    expect(typeof inv1.tax_enabled).toBe("boolean");

    const create2Res = await SELF.fetch("https://example.com/api/invoices", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${staffToken}`,
      },
      body: JSON.stringify(makeRoomInput({ bill_to: "Guest 2" })),
    });
    expect(create2Res.status).toBe(201);
    const inv2 = (await create2Res.json()) as InvoiceRow;
    expect(inv2.invoice_no).toBe("INV/ABR-RM/XII/2026/002");

    // Admin deletes 002 -> next number must still be 003 (monotonic high-water)
    const del2Res = await SELF.fetch(
      `https://example.com/api/invoices/${inv2.id}`,
      {
        method: "DELETE",
        headers: { Authorization: `Bearer ${adminToken}` },
      }
    );
    expect(del2Res.status).toBe(200);

    const create3Res = await SELF.fetch("https://example.com/api/invoices", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${staffToken}`,
      },
      body: JSON.stringify(makeRoomInput({ bill_to: "Guest 3" })),
    });
    expect(create3Res.status).toBe(201);
    const inv3 = (await create3Res.json()) as InvoiceRow;
    expect(inv3.invoice_no).toBe("INV/ABR-RM/XII/2026/003");

    // Restaurant sequence is independent -> starts at 001
    const createRestoRes = await SELF.fetch("https://example.com/api/invoices", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${staffToken}`,
      },
      body: JSON.stringify(makeRestoInput()),
    });
    expect(createRestoRes.status).toBe(201);
    const resto1 = (await createRestoRes.json()) as InvoiceRow;
    expect(resto1.invoice_no).toBe("INV/ABR-RST/XII/2026/001");

    // Legacy INV/KMR/XII/2026/005 inserted directly without invoice_sequences row -> next room is 006
    await env.DB.prepare("DELETE FROM invoice_sequences WHERE invoice_type = 'room' AND year = 2026").run();
    await env.DB.prepare(
      `INSERT INTO invoices
       (invoice_no, invoice_type, bill_to, issue_date, payment_due, check_in_date, check_out_date,
        discount_type, discount_value, discount_amount, tax_enabled, tax_rate, tax_amount,
        subtotal, total_amount, down_payment, balance_due, status)
       VALUES ('INV/KMR/XII/2026/005', 'room', 'Legacy Guest', '2026-12-01', '2026-12-02', '2026-12-01', '2026-12-02',
               'none', 0, 0, 0, 10, 0, 100000, 100000, 0, 100000, 'unpaid')`
    ).run();

    const nextAfterLegacyRes = await SELF.fetch(
      "https://example.com/api/invoices/next-no?invoiceType=room&year=2026&month=12",
      { headers: { Authorization: `Bearer ${staffToken}` } }
    );
    expect(nextAfterLegacyRes.status).toBe(200);
    expect(await nextAfterLegacyRes.json()).toEqual({
      invoice_no: "INV/ABR-RM/XII/2026/006",
    });

    const createAfterLegacyRes = await SELF.fetch("https://example.com/api/invoices", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${staffToken}`,
      },
      body: JSON.stringify(makeRoomInput({ bill_to: "Post Legacy" })),
    });
    expect(createAfterLegacyRes.status).toBe(201);
    const inv6 = (await createAfterLegacyRes.json()) as InvoiceRow;
    expect(inv6.invoice_no).toBe("INV/ABR-RM/XII/2026/006");

    // Legacy INV/RST/XII/2026/004 without sequence row -> next restaurant is INV/ABR-RST/XII/2026/005
    await env.DB.prepare(
      "DELETE FROM invoice_sequences WHERE invoice_type = 'restaurant' AND year = 2026"
    ).run();
    await env.DB.prepare(
      `INSERT INTO invoices
       (invoice_no, invoice_type, bill_to, issue_date, payment_due, event_date,
        discount_type, discount_value, discount_amount, tax_enabled, tax_rate, tax_amount,
        subtotal, total_amount, down_payment, balance_due, status)
       VALUES ('INV/RST/XII/2026/004', 'restaurant', 'Legacy Resto', '2026-12-01', '2026-12-02', '2026-12-01',
               'none', 0, 0, 0, 10, 0, 50000, 50000, 0, 50000, 'unpaid')`
    ).run();

    const nextRestoAfterLegacyRes = await SELF.fetch(
      "https://example.com/api/invoices/next-no?invoiceType=restaurant&year=2026&month=12",
      { headers: { Authorization: `Bearer ${staffToken}` } }
    );
    expect(nextRestoAfterLegacyRes.status).toBe(200);
    expect(await nextRestoAfterLegacyRes.json()).toEqual({
      invoice_no: "INV/ABR-RST/XII/2026/005",
    });
  });

  it("rejects manual duplicate invoice_no (case-insensitive) with 409 without advancing invoice_sequences", async () => {
    const token = await loginAs("staff", "1234");

    // Seed invoice 001 (sequence = 1)
    const firstRes = await SELF.fetch("https://example.com/api/invoices", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${token}`,
      },
      body: JSON.stringify(
        makeRoomInput({ invoice_no: "INV/ABR-RM/XII/2026/001" })
      ),
    });
    expect(firstRes.status).toBe(201);

    const beforeNextRes = await SELF.fetch(
      "https://example.com/api/invoices/next-no?invoiceType=room&year=2026&month=12",
      { headers: { Authorization: `Bearer ${token}` } }
    );
    expect(beforeNextRes.status).toBe(200);
    expect(await beforeNextRes.json()).toEqual({
      invoice_no: "INV/ABR-RM/XII/2026/002",
    });

    // Attempt manual duplicate with different casing and higher seq format collision
    const dupRes = await SELF.fetch("https://example.com/api/invoices", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${token}`,
      },
      body: JSON.stringify(
        makeRoomInput({ invoice_no: "inv/abr-rm/xii/2026/001" })
      ),
    });
    expect(dupRes.status).toBe(409);
    const dupErr = (await dupRes.json()) as { error: string };
    expect(dupErr.error).toContain("sudah digunakan");

    // Also ensure a conflicting manual number with a higher seq (005) returns 409 without bumping sequence from 1
    await env.DB.prepare(
      `INSERT INTO invoices
       (invoice_no, invoice_type, bill_to, issue_date, payment_due, check_in_date, check_out_date,
        discount_type, discount_value, discount_amount, tax_enabled, tax_rate, tax_amount,
        subtotal, total_amount, down_payment, balance_due, status)
       VALUES ('INV/ABR-RM/XII/2026/005', 'room', 'Existing Five', '2026-12-01', '2026-12-02', '2026-12-01', '2026-12-02',
               'none', 0, 0, 0, 10, 0, 100000, 100000, 0, 100000, 'unpaid')`
    ).run();

    const dupHighRes = await SELF.fetch("https://example.com/api/invoices", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${token}`,
      },
      body: JSON.stringify(
        makeRoomInput({ invoice_no: "inv/abr-rm/xii/2026/005" })
      ),
    });
    expect(dupHighRes.status).toBe(409);

    const seqRow = await env.DB.prepare(
      "SELECT last_seq FROM invoice_sequences WHERE invoice_type = 'room' AND year = 2026"
    ).first<{ last_seq: number }>();
    expect(seqRow?.last_seq).toBe(1);

    // Delete the manual 005 fixture so next-no reflects only seq=1 -> 002
    await env.DB.prepare(
      "DELETE FROM invoices WHERE invoice_no = 'INV/ABR-RM/XII/2026/005'"
    ).run();

    const afterNextRes = await SELF.fetch(
      "https://example.com/api/invoices/next-no?invoiceType=room&year=2026&month=12",
      { headers: { Authorization: `Bearer ${token}` } }
    );
    expect(afterNextRes.status).toBe(200);
    expect(await afterNextRes.json()).toEqual({
      invoice_no: "INV/ABR-RM/XII/2026/002",
    });
  });

  it("matches invoice-core calculation parity (room, resto, discounts, tax, DP, statuses) and boundary rejections", async () => {
    const token = await loginAs("staff", "1234");

    // 1) Room with percent discount, tax enabled, partial DP -> status 'dp'
    // Line 1: 2 * 3 * 500_000 = 3_000_000
    // Line 2: 1 * 2 * 150_000 = 300_000 -> subtotal = 3_300_000
    // Discount 10% -> 330_000 -> taxBase = 2_970_000
    // Tax 10% -> 297_000 -> total = 3_267_000
    // DP 1_000_000 -> balance_due = 2_267_000, status = 'dp'
    const roomRes = await SELF.fetch("https://example.com/api/invoices", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${token}`,
      },
      body: JSON.stringify(
        makeRoomInput({
          discount_type: "percent",
          discount_value: 10,
          tax_enabled: true,
          tax_rate: 10,
          down_payment: 1_000_000,
          items: [
            { description: "Deluxe Room", qty: 2, duration: 3, unit_price: 500_000 },
            { description: "Extra Bed", qty: 1, duration: 2, unit_price: 150_000 },
          ],
        })
      ),
    });
    expect(roomRes.status).toBe(201);
    const roomInv = (await roomRes.json()) as InvoiceRow;
    expect(roomInv.subtotal).toBe(3_300_000);
    expect(roomInv.discount_amount).toBe(330_000);
    expect(roomInv.tax_enabled).toBe(true);
    expect(roomInv.tax_amount).toBe(297_000);
    expect(roomInv.total_amount).toBe(3_267_000);
    expect(roomInv.down_payment).toBe(1_000_000);
    expect(roomInv.balance_due).toBe(2_267_000);
    expect(roomInv.status).toBe("dp");
    expect(roomInv.items).toHaveLength(2);
    expect(roomInv.items[0].line_total).toBe(3_000_000);
    expect(roomInv.items[1].line_total).toBe(300_000);

    // 2) Resto with optional Days, amount discount, full DP -> status 'paid'
    // Line 1 (with Days=2): 2 * 2 * 50_000 = 200_000
    // Line 2 (without Days): 3 * 25_000 = 75_000
    // Line 3 (Days=0 -> normalized to null): 1 * 25_000 = 25_000 -> subtotal = 300_000
    // Discount amount 50_000 -> total = 250_000, DP = 250_000 -> balance_due = 0, status = 'paid'
    const restoPaidRes = await SELF.fetch("https://example.com/api/invoices", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${token}`,
      },
      body: JSON.stringify(
        makeRestoInput({
          discount_type: "amount",
          discount_value: 50_000,
          tax_enabled: false,
          down_payment: 250_000,
          items: [
            { description: "Buffet Dinner", qty: 2, duration: 2, unit_price: 50_000 },
            { description: "Fresh Juice", qty: 3, duration: null, unit_price: 25_000 },
            { description: "Mineral Water", qty: 1, duration: 0, unit_price: 25_000 },
          ],
        })
      ),
    });
    expect(restoPaidRes.status).toBe(201);
    const restoPaid = (await restoPaidRes.json()) as InvoiceRow;
    expect(restoPaid.subtotal).toBe(300_000);
    expect(restoPaid.discount_amount).toBe(50_000);
    expect(restoPaid.tax_enabled).toBe(false);
    expect(restoPaid.total_amount).toBe(250_000);
    expect(restoPaid.balance_due).toBe(0);
    expect(restoPaid.status).toBe("paid");
    expect(restoPaid.items[0].duration).toBe(2);
    expect(restoPaid.items[1].duration).toBeNull();
    expect(restoPaid.items[2].duration).toBeNull();

    // 3) Unpaid status
    const unpaidRes = await SELF.fetch("https://example.com/api/invoices", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${token}`,
      },
      body: JSON.stringify(makeRestoInput()),
    });
    expect(unpaidRes.status).toBe(201);
    expect(((await unpaidRes.json()) as InvoiceRow).status).toBe("unpaid");

    // 3b) Direct full settlement (DP stays 0) & split DP + settlement
    const directPaidRes = await SELF.fetch("https://example.com/api/invoices", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${token}`,
      },
      body: JSON.stringify(
        makeRestoInput({
          down_payment: 0,
          settlement_amount: 135_000,
        })
      ),
    });
    expect(directPaidRes.status).toBe(201);
    const directPaid = (await directPaidRes.json()) as InvoiceRow;
    expect(directPaid.down_payment).toBe(0);
    expect(directPaid.settlement_amount).toBe(135_000);
    expect(directPaid.balance_due).toBe(0);
    expect(directPaid.status).toBe("paid");

    const splitPaidRes = await SELF.fetch("https://example.com/api/invoices", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${token}`,
      },
      body: JSON.stringify(
        makeRestoInput({
          down_payment: 50_000,
          settlement_amount: 85_000,
        })
      ),
    });
    expect(splitPaidRes.status).toBe(201);
    const splitPaid = (await splitPaidRes.json()) as InvoiceRow;
    expect(splitPaid.down_payment).toBe(50_000);
    expect(splitPaid.settlement_amount).toBe(85_000);
    expect(splitPaid.balance_due).toBe(0);
    expect(splitPaid.status).toBe("paid");

    // 4) Boundary rejections
    const invalidCases: Array<[string, Record<string, unknown>]> = [
      [
        "> 25 items",
        makeRestoInput({
          items: Array.from({ length: 26 }, (_, i) => ({
            description: `Item ${i + 1}`,
            qty: 1,
            duration: null,
            unit_price: 10_000,
          })),
        }),
      ],
      ["negative DP", makeRestoInput({ down_payment: -1 })],
      ["negative settlement", makeRestoInput({ settlement_amount: -1 })],
      [
        "DP + settlement > total",
        makeRestoInput({ down_payment: 100_000, settlement_amount: 50_000 }),
      ],
      [
        "check_out < check_in",
        makeRoomInput({
          check_in_date: "2026-12-05",
          check_out_date: "2026-12-04",
        }),
      ],
      [
        "missing room nights",
        makeRoomInput({
          items: [{ description: "Room", qty: 1, duration: null, unit_price: 500_000 }],
        }),
      ],
      ["invalid issue_date", makeRestoInput({ issue_date: "2026-02-30" })],
      ["invalid payment_due", makeRestoInput({ payment_due: "not-a-date" })],
    ];

    for (const [label, payload] of invalidCases) {
      const res = await SELF.fetch("https://example.com/api/invoices", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${token}`,
        },
        body: JSON.stringify(payload),
      });
      expect(res.status, `Expected 400 for ${label}`).toBe(400);
      const body = (await res.json()) as { error: string };
      expect(body.error.length).toBeGreaterThan(0);
    }

    // Non-object JSON body returns 400 instead of 500
    const nullJsonRes = await SELF.fetch("https://example.com/api/invoices", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${token}`,
      },
      body: "null",
    });
    expect(nullJsonRes.status).toBe(400);
  });

  it("enforces update locks, void edit block, and admin-only status/delete with fallback defaults", async () => {
    const adminToken = await loginAs("admin", "123456");
    const staffToken = await loginAs("staff", "1234");

    // Configure default settings and default bank account
    await env.DB.batch([
      env.DB.prepare(
        "INSERT INTO invoice_settings (key, value) VALUES ('invIssuedCity', 'Lombok'), ('invSignerName', 'Pak Agus'), ('invPaymentNote', 'Transfer ke rekening resmi')"
      ),
      env.DB.prepare(
        "INSERT INTO invoice_bank_accounts (bank_name, account_name, account_number, is_default) VALUES ('Bank Mandiri', 'Anda Resort', '111-222-333', 1)"
      ),
    ]);

    const createRes = await SELF.fetch("https://example.com/api/invoices", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${staffToken}`,
      },
      body: JSON.stringify(makeRoomInput({ down_payment: 500_000 })),
    });
    expect(createRes.status).toBe(201);
    const created = (await createRes.json()) as InvoiceRow;
    expect(created.bank_name).toBe("Bank Mandiri");
    expect(created.issued_city).toBe("Lombok");
    expect(created.signer_name).toBe("Pak Agus");
    expect(created.payment_note).toBe("Transfer ke rekening resmi");
    expect(created.status).toBe("dp");

    // Reject changing invoice_no on PUT
    const changeNoRes = await SELF.fetch(
      `https://example.com/api/invoices/${created.id}`,
      {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${staffToken}`,
        },
        body: JSON.stringify(
          makeRoomInput({ invoice_no: "INV/ABR-RM/XII/2026/999" })
        ),
      }
    );
    expect(changeNoRes.status).toBe(400);

    // Reject changing invoice_type on PUT
    const changeTypeRes = await SELF.fetch(
      `https://example.com/api/invoices/${created.id}`,
      {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${staffToken}`,
        },
        body: JSON.stringify(
          makeRestoInput({ invoice_no: created.invoice_no })
        ),
      }
    );
    expect(changeTypeRes.status).toBe(400);

    // Valid PUT updates items cleanly
    const updateRes = await SELF.fetch(
      `https://example.com/api/invoices/${created.id}`,
      {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${staffToken}`,
        },
        body: JSON.stringify(
          makeRoomInput({
            invoice_no: created.invoice_no.toLowerCase(),
            bill_to: "Budi Updated",
            down_payment: 500_000,
            items: [
              { description: "Suite Room", qty: 1, duration: 2, unit_price: 800_000 },
              { description: "Airport Pickup", qty: 1, duration: 1, unit_price: 200_000 },
            ],
          })
        ),
      }
    );
    expect(updateRes.status).toBe(200);
    const updated = (await updateRes.json()) as InvoiceRow;
    expect(updated.bill_to).toBe("Budi Updated");
    expect(updated.total_amount).toBe(1_800_000);
    expect(updated.balance_due).toBe(1_300_000);
    expect(updated.status).toBe("dp");
    expect(updated.items).toHaveLength(2);
    expect(updated.items[0].description).toBe("Suite Room");

    // Staff cannot PATCH status or DELETE
    const staffVoidRes = await SELF.fetch(
      `https://example.com/api/invoices/${created.id}/status`,
      {
        method: "PATCH",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${staffToken}`,
        },
        body: JSON.stringify({ status: "void" }),
      }
    );
    expect(staffVoidRes.status).toBe(403);

    const staffDelRes = await SELF.fetch(
      `https://example.com/api/invoices/${created.id}`,
      {
        method: "DELETE",
        headers: { Authorization: `Bearer ${staffToken}` },
      }
    );
    expect(staffDelRes.status).toBe(403);

    // Admin voids invoice -> editing blocked
    const adminVoidRes = await SELF.fetch(
      `https://example.com/api/invoices/${created.id}/status`,
      {
        method: "PATCH",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify({ status: "void" }),
      }
    );
    expect(adminVoidRes.status).toBe(200);
    expect(((await adminVoidRes.json()) as InvoiceRow).status).toBe("void");

    const editVoidRes = await SELF.fetch(
      `https://example.com/api/invoices/${created.id}`,
      {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify(makeRoomInput({ invoice_no: created.invoice_no })),
      }
    );
    expect(editVoidRes.status).toBe(400);

    // Admin activates invoice -> restores 'dp' from total_amount/down_payment/balance_due
    const adminActivateRes = await SELF.fetch(
      `https://example.com/api/invoices/${created.id}/status`,
      {
        method: "PATCH",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify({ status: "activate" }),
      }
    );
    expect(adminActivateRes.status).toBe(200);
    const reactivated = (await adminActivateRes.json()) as InvoiceRow;
    expect(reactivated.status).toBe("dp");

    // Admin deletes invoice
    const adminDelRes = await SELF.fetch(
      `https://example.com/api/invoices/${created.id}`,
      {
        method: "DELETE",
        headers: { Authorization: `Bearer ${adminToken}` },
      }
    );
    expect(adminDelRes.status).toBe(200);

    const detailAfterDel = await SELF.fetch(
      `https://example.com/api/invoices/${created.id}`,
      { headers: { Authorization: `Bearer ${adminToken}` } }
    );
    expect(detailAfterDel.status).toBe(404);
  });

  it("supports pagination, search, filters, summary counters, and GET /api/invoices/years", async () => {
    const adminToken = await loginAs("admin", "123456");

    const create = async (payload: Record<string, unknown>) => {
      const res = await SELF.fetch("https://example.com/api/invoices", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify(payload),
      });
      expect(res.status).toBe(201);
      return (await res.json()) as InvoiceRow;
    };

    const i1 = await create(
      makeRoomInput({
        bill_to: "Alpha Travel",
        issue_date: "2025-11-10",
        payment_due: "2025-11-15",
        check_in_date: "2025-11-10",
        check_out_date: "2025-11-12",
        down_payment: 0,
      })
    ); // unpaid
    await create(
      makeRoomInput({
        bill_to: "Bravo Tours",
        issue_date: "2026-12-01",
        payment_due: "2026-12-05",
        down_payment: 100_000,
      })
    ); // dp
    await create(
      makeRestoInput({
        bill_to: "Charlie Cafe",
        issue_date: "2026-12-02",
        payment_due: "2026-12-02",
        down_payment: 135_000,
      })
    ); // paid
    const i4 = await create(
      makeRestoInput({
        bill_to: "Delta Guest",
        issue_date: "2026-12-03",
        payment_due: "2026-12-03",
      })
    ); // will be voided
    const voidRes = await SELF.fetch(
      `https://example.com/api/invoices/${i4.id}/status`,
      {
        method: "PATCH",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify({ status: "void" }),
      }
    );
    expect(voidRes.status).toBe(200);

    // Page 1, pageSize 2
    const page1Res = await SELF.fetch(
      "https://example.com/api/invoices?page=1&pageSize=2",
      { headers: { Authorization: `Bearer ${adminToken}` } }
    );
    expect(page1Res.status).toBe(200);
    const page1 = (await page1Res.json()) as PaginatedInvoices;
    expect(page1.total_count).toBe(4);
    expect(page1.unpaid_count).toBe(1);
    expect(page1.dp_count).toBe(1);
    expect(page1.paid_count).toBe(1);
    expect(page1.void_count).toBe(1);
    expect(page1.page).toBe(1);
    expect(page1.page_size).toBe(2);
    expect(page1.total_pages).toBe(2);
    expect(page1.items).toHaveLength(2);
    expect(page1.items[0].bill_to).toBe("Delta Guest"); // issue_date DESC

    // Search by bill_to
    const searchBillRes = await SELF.fetch(
      "https://example.com/api/invoices?search=Bravo",
      { headers: { Authorization: `Bearer ${adminToken}` } }
    );
    expect(searchBillRes.status).toBe(200);
    const searchBill = (await searchBillRes.json()) as PaginatedInvoices;
    expect(searchBill.total_count).toBe(1);
    expect(searchBill.items[0].bill_to).toBe("Bravo Tours");

    // Search by invoice_no
    const searchNoRes = await SELF.fetch(
      `https://example.com/api/invoices?search=${encodeURIComponent(i1.invoice_no)}`,
      { headers: { Authorization: `Bearer ${adminToken}` } }
    );
    expect(searchNoRes.status).toBe(200);
    const searchNo = (await searchNoRes.json()) as PaginatedInvoices;
    expect(searchNo.total_count).toBe(1);
    expect(searchNo.items[0].id).toBe(i1.id);

    // Search escapes SQLite LIKE wildcards (% and _)
    const searchWildcardRes = await SELF.fetch(
      "https://example.com/api/invoices?search=%25",
      { headers: { Authorization: `Bearer ${adminToken}` } }
    );
    expect(searchWildcardRes.status).toBe(200);
    const searchWildcard = (await searchWildcardRes.json()) as PaginatedInvoices;
    expect(searchWildcard.total_count).toBe(0);

    // Filter by invoiceType, status, year
    const filteredRes = await SELF.fetch(
      "https://example.com/api/invoices?invoiceType=restaurant&status=paid&year=2026",
      { headers: { Authorization: `Bearer ${adminToken}` } }
    );
    expect(filteredRes.status).toBe(200);
    const filtered = (await filteredRes.json()) as PaginatedInvoices;
    expect(filtered.total_count).toBe(1);
    expect(filtered.items[0].bill_to).toBe("Charlie Cafe");

    // GET /api/invoices/years (must not be swallowed by /:id)
    const yearsRes = await SELF.fetch(
      "https://example.com/api/invoices/years",
      { headers: { Authorization: `Bearer ${adminToken}` } }
    );
    expect(yearsRes.status).toBe(200);
    expect(await yearsRes.json()).toEqual(["2026", "2025"]);
  });

  it("allocates unique sequential numbers across 10 concurrent auto-numbered POSTs and guards edit-vs-void/delete races", async () => {
    const adminToken = await loginAs("admin", "123456");

    // 10 simultaneous auto-numbered invoices must all succeed with 10 distinct sequential numbers
    const responses = await Promise.all(
      Array.from({ length: 10 }, (_, idx) =>
        SELF.fetch("https://example.com/api/invoices", {
          method: "POST",
          headers: {
            "Content-Type": "application/json",
            Authorization: `Bearer ${adminToken}`,
          },
          body: JSON.stringify(
            makeRoomInput({
              bill_to: `Concurrent Guest ${idx + 1}`,
              issue_date: "2026-12-01",
              payment_due: "2026-12-02",
            })
          ),
        })
      )
    );

    for (const res of responses) {
      expect(res.status).toBe(201);
    }

    const createdRows = await Promise.all(
      responses.map((r) => r.json() as Promise<InvoiceRow>)
    );
    const numbers = createdRows.map((r) => r.invoice_no);
    expect(new Set(numbers).size).toBe(10);

    // Concurrent PUT edit vs PATCH void on target invoice: VOID must hold if VOID committed before/after
    const target = createdRows[0];
    const [editRes, voidRes] = await Promise.all([
      SELF.fetch(`https://example.com/api/invoices/${target.id}`, {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify(
          makeRoomInput({
            bill_to: "Edited During Void Race",
            issue_date: "2026-12-01",
            payment_due: "2026-12-02",
          })
        ),
      }),
      SELF.fetch(`https://example.com/api/invoices/${target.id}/status`, {
        method: "PATCH",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify({ status: "void" }),
      }),
    ]);

    expect(voidRes.status).toBe(200);
    expect([200, 400]).toContain(editRes.status);

    // Concurrent DELETE must succeed once (200) and return 404 once
    const [del1, del2] = await Promise.all([
      SELF.fetch(`https://example.com/api/invoices/${target.id}`, {
        method: "DELETE",
        headers: { Authorization: `Bearer ${adminToken}` },
      }),
      SELF.fetch(`https://example.com/api/invoices/${target.id}`, {
        method: "DELETE",
        headers: { Authorization: `Bearer ${adminToken}` },
      }),
    ]);
    expect([del1.status, del2.status].sort((a, b) => a - b)).toEqual([200, 404]);
  });

  it("rejects numeric overflow or out-of-range monetary totals without persisting Infinity", async () => {
    const staffToken = await loginAs("staff", "1234");

    const overflowRes = await SELF.fetch("https://example.com/api/invoices", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${staffToken}`,
      },
      body: JSON.stringify(
        makeRoomInput({
          items: [
            {
              description: "Overflow Suite",
              qty: 1e200,
              duration: 1e200,
              unit_price: 1e200,
            },
          ],
        })
      ),
    });
    expect(overflowRes.status).toBe(400);

    const overCapRes = await SELF.fetch("https://example.com/api/invoices", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${staffToken}`,
      },
      body: JSON.stringify(
        makeRoomInput({
          items: [
            {
              description: "Excess Price",
              qty: 1,
              duration: 1,
              unit_price: 1e16,
            },
          ],
        })
      ),
    });
    expect(overCapRes.status).toBe(400);

    const countRow = await env.DB.prepare("SELECT COUNT(*) AS cnt FROM invoices").first<{
      cnt: number;
    }>();
    expect(countRow?.cnt).toBe(0);
  });
});
