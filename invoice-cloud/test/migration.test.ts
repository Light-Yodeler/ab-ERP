import { env, SELF } from "cloudflare:test";
import { beforeEach, describe, expect, it } from "vitest";
import { ensureDefaultUsersSeeded, generateSalt, hashPin } from "../src/auth";

interface MigrationCounts {
  users: number;
  settings: number;
  assets: number;
  catalog_items: number;
  bank_accounts: number;
  sequences: number;
  invoices: number;
  holds: number;
}

interface MigrationReport {
  inserted: MigrationCounts;
  skipped: MigrationCounts;
  warnings: string[];
}

const VALID_1X1_PNG_BASE64 =
  "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

function bytesToBase64(bytes: Uint8Array): string {
  let binary = "";
  const chunkSize = 0x8000;
  for (let i = 0; i < bytes.length; i += chunkSize) {
    const chunk = bytes.subarray(i, Math.min(i + chunkSize, bytes.length));
    binary += String.fromCharCode(...chunk);
  }
  return btoa(binary);
}

function makeOversizedPngBase64(totalBytes = 512_001): string {
  const bytes = new Uint8Array(totalBytes);
  bytes.set([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a], 0);
  return bytesToBase64(bytes);
}

async function loginAs(username: string, pin: string) {
  const res = await SELF.fetch("https://example.com/api/auth/login", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ username, pin }),
  });
  return res;
}

async function loginToken(username: string, pin: string): Promise<string> {
  const res = await loginAs(username, pin);
  expect(res.status).toBe(200);
  const body = (await res.json()) as { token: string };
  return body.token;
}

describe("POST /api/migration/import", () => {
  beforeEach(async () => {
    await env.DB.batch([
      env.DB.prepare("DELETE FROM invoice_items"),
      env.DB.prepare("DELETE FROM invoices"),
      env.DB.prepare("DELETE FROM invoice_sequences"),
      env.DB.prepare("DELETE FROM invoice_holds"),
      env.DB.prepare("DELETE FROM invoice_catalog_items"),
      env.DB.prepare("DELETE FROM invoice_bank_accounts"),
      env.DB.prepare("DELETE FROM invoice_settings"),
      env.DB.prepare("DELETE FROM invoice_assets"),
      env.DB.prepare("DELETE FROM users"),
    ]);
  });

  it("rejects unauthenticated requests with 401 and staff users with 403", async () => {
    const unauthRes = await SELF.fetch(
      "https://example.com/api/migration/import",
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({}),
      }
    );
    expect(unauthRes.status).toBe(401);

    const staffToken = await loginToken("staff", "1234");
    const staffRes = await SELF.fetch(
      "https://example.com/api/migration/import",
      {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${staffToken}`,
        },
        body: JSON.stringify({}),
      }
    );
    expect(staffRes.status).toBe(403);
  });

  it("imports full desktop bundle, preserves PBKDF2 login & legacy/void invoices, warns on invalid/oversized assets without aborting, and is strictly idempotent on re-run", async () => {
    const adminToken = await loginToken("admin", "123456");

    const budiSalt = generateSalt();
    const budiHash = await hashPin("654321", budiSalt);

    const desktopBundle = {
      users: [
        {
          // Existing default admin user in cloud -> should be skipped without overwriting
          username: "ADMIN",
          pin_hash: "0".repeat(128),
          salt: "11111111111111111111111111111111",
          full_name: "Desktop Admin",
          role: "admin",
          created_at: "2026-01-01 08:00:00",
          last_login: null,
        },
        {
          username: "budi",
          pin_hash: budiHash,
          salt: budiSalt,
          full_name: "Budi Kasir",
          role: "staff",
          created_at: "2026-02-10 09:30:00",
          last_login: "2026-11-30 14:00:00",
        },
      ],
      settings: {
        businessName: "Anda Bungalows Kuta",
        businessAddress: "Jl. Pantai Kuta, Lombok Tengah",
        contactNumber: "+62 818-0578-3810",
        invBankName: "Bank Mandiri",
        invBankAccountName: "Anda Hospitality",
        invBankAccountNumber: "161-00-1234567-8",
        invPaymentNote: "Mohon transfer sebelum check-out.",
        invDefaultTaxRate: "11",
        invIssuedCity: "Kuta",
        invSignerName: "Agus Sumardi Wijaya",
        invSignerTitle: "Manager",
        invSignatureMode: "digital",
      },
      assets: [
        {
          asset_key: "logo",
          mime_type: "image/png",
          data_base64: VALID_1X1_PNG_BASE64,
        },
        {
          asset_key: "signature",
          mime_type: "image/png",
          data_base64: makeOversizedPngBase64(512_001),
        },
      ],
      catalog_items: [
        {
          id: null,
          item_type: "room",
          name: "Deluxe Bungalow",
          unit_price: 650_000,
        },
        {
          id: null,
          item_type: "restaurant",
          name: "Ayam Taliwang",
          unit_price: 85_000,
        },
      ],
      bank_accounts: [
        {
          id: null,
          bank_name: "Bank Mandiri",
          account_name: "Anda Hospitality",
          account_number: "161-00-1234567-8",
          is_default: true,
        },
        {
          id: null,
          bank_name: "Bank BRI",
          account_name: "Muhammad Syahid Rama",
          account_number: "0191-0109-2262-508",
          is_default: false,
        },
      ],
      sequences: [
        { invoice_type: "room", year: 2026, last_seq: 4 },
        { invoice_type: "restaurant", year: 2026, last_seq: 3 },
      ],
      invoices: [
        {
          invoice_no: "INV/KMR/XII/2026/004",
          invoice_type: "room",
          bill_to: "Mr. John Doe",
          bill_to_contact: "+62812345678",
          issue_date: "2026-12-01",
          payment_due: "2026-12-03",
          check_in_date: "2026-12-01",
          check_out_date: "2026-12-03",
          event_date: null,
          discount_type: "none",
          discount_value: 0,
          discount_amount: 0,
          tax_enabled: true,
          tax_rate: 10,
          tax_amount: 130_000,
          subtotal: 1_300_000,
          total_amount: 1_430_000,
          down_payment: 430_000,
          settlement_amount: 1_000_000,
          balance_due: 0,
          status: "paid",
          notes: "Legacy paid room invoice",
          bank_name: "Bank Mandiri",
          bank_account_name: "Anda Hospitality",
          bank_account_number: "161-00-1234567-8",
          payment_note: "Mohon transfer sebelum check-out.",
          issued_city: "Kuta",
          signer_name: "Agus Sumardi Wijaya",
          signer_title: "Manager",
          signature_mode: "digital",
          created_by: "budi",
          created_at: "2026-12-01 10:00:00",
          updated_at: "2026-12-01 10:00:00",
          items: [
            {
              description: "Deluxe Bungalow",
              qty: 1,
              duration: 2,
              unit_price: 650_000,
            },
          ],
        },
        {
          // Higher seq (005) than payload.sequences (4) -> advances room/2026 sequence to 5
          invoice_no: "INV/ABR-RM/XII/2026/005",
          invoice_type: "room",
          bill_to: "Ibu Sari",
          bill_to_contact: null,
          issue_date: "2026-12-02",
          payment_due: "2026-12-05",
          check_in_date: "2026-12-02",
          check_out_date: "2026-12-04",
          event_date: null,
          discount_type: "none",
          discount_value: 0,
          discount_amount: 0,
          tax_enabled: false,
          tax_rate: 10,
          tax_amount: 0,
          subtotal: 1_000_000,
          total_amount: 1_000_000,
          down_payment: 400_000,
          balance_due: 600_000,
          status: "dp",
          notes: null,
          bank_name: "Bank Mandiri",
          bank_account_name: "Anda Hospitality",
          bank_account_number: "161-00-1234567-8",
          payment_note: "Mohon transfer sebelum check-out.",
          issued_city: "Kuta",
          signer_name: "Agus Sumardi Wijaya",
          signer_title: "Manager",
          signature_mode: "wet",
          created_by: "admin",
          created_at: "2026-12-02 09:00:00",
          updated_at: "2026-12-02 09:00:00",
          items: [
            {
              description: "Standard Room",
              qty: 1,
              duration: 2,
              unit_price: 500_000,
            },
          ],
        },
        {
          // Void legacy restaurant invoice
          invoice_no: "INV/RST/XII/2026/002",
          invoice_type: "restaurant",
          bill_to: "Meja 4",
          bill_to_contact: null,
          issue_date: "2026-12-01",
          payment_due: "2026-12-01",
          check_in_date: null,
          check_out_date: null,
          event_date: "2026-12-01",
          discount_type: "none",
          discount_value: 0,
          discount_amount: 0,
          tax_enabled: false,
          tax_rate: 10,
          tax_amount: 0,
          subtotal: 170_000,
          total_amount: 170_000,
          down_payment: 0,
          balance_due: 170_000,
          status: "void",
          notes: "Salah input pesanan",
          bank_name: "Bank Mandiri",
          bank_account_name: "Anda Hospitality",
          bank_account_number: "161-00-1234567-8",
          payment_note: "Mohon transfer sebelum check-out.",
          issued_city: "Kuta",
          signer_name: "Agus Sumardi Wijaya",
          signer_title: "Manager",
          signature_mode: "none",
          created_by: "budi",
          created_at: "2026-12-01 12:00:00",
          updated_at: "2026-12-01 12:30:00",
          items: [
            {
              description: "Ayam Taliwang",
              qty: 2,
              duration: null,
              unit_price: 85_000,
            },
          ],
        },
      ],
      holds: [
        {
          invoice_type: "room",
          bill_to: "Draf Tamu Hold",
          total_amount: 650_000,
          payload_json: JSON.stringify({
            bill_to: "Draf Tamu Hold",
            items: [{ description: "Deluxe Bungalow", qty: 1, duration: 1, unit_price: 650_000 }],
          }),
          created_by: "budi",
          updated_at: "2026-12-02 08:15:00",
        },
      ],
      overwrite_settings: false,
      overwrite_assets: false,
    };

    // 1. Run first import
    const importRes1 = await SELF.fetch(
      "https://example.com/api/migration/import",
      {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify(desktopBundle),
      }
    );
    expect(importRes1.status).toBe(200);
    const report1 = (await importRes1.json()) as MigrationReport;

    expect(report1.inserted).toEqual({
      users: 1,
      settings: 12,
      assets: 1,
      catalog_items: 2,
      bank_accounts: 2,
      sequences: 2,
      invoices: 3,
      holds: 1,
    });
    expect(report1.skipped).toEqual({
      users: 1,
      settings: 0,
      assets: 1,
      catalog_items: 0,
      bank_accounts: 0,
      sequences: 0,
      invoices: 0,
      holds: 0,
    });
    expect(report1.warnings.length).toBe(1);
    expect(report1.warnings[0]).toMatch(/signature/i);

    // Imported user `budi` can immediately login with desktop PIN!
    const budiLoginRes = await loginAs("budi", "654321");
    expect(budiLoginRes.status).toBe(200);
    const budiLoginBody = (await budiLoginRes.json()) as {
      token: string;
      user: { username: string; full_name: string; role: string };
    };
    expect(budiLoginBody.user.username).toBe("budi");
    expect(budiLoginBody.user.full_name).toBe("Budi Kasir");
    expect(budiLoginBody.user.role).toBe("staff");

    // Admin PIN in cloud was NOT clobbered by desktop ADMIN entry
    expect((await loginAs("admin", "123456")).status).toBe(200);

    // Verify settings & logo asset
    const settingsRes = await SELF.fetch("https://example.com/api/settings", {
      headers: { Authorization: `Bearer ${adminToken}` },
    });
    expect(settingsRes.status).toBe(200);
    const settingsBody = (await settingsRes.json()) as {
      business_name: string;
      bank_name: string;
      default_tax_rate: number;
      has_custom_logo: boolean;
      has_custom_signature: boolean;
      logo_data_uri: string;
      signature_data_uri: string | null;
    };
    expect(settingsBody.business_name).toBe("Anda Bungalows Kuta");
    expect(settingsBody.bank_name).toBe("Bank Mandiri");
    expect(settingsBody.default_tax_rate).toBe(11);
    expect(settingsBody.has_custom_logo).toBe(true);
    expect(settingsBody.logo_data_uri).toBe(
      `data:image/png;base64,${VALID_1X1_PNG_BASE64}`
    );
    expect(settingsBody.has_custom_signature).toBe(false);
    expect(settingsBody.signature_data_uri).toBeNull();

    // Verify catalog, banks, holds, invoices
    const catalogRes = await SELF.fetch("https://example.com/api/catalog", {
      headers: { Authorization: `Bearer ${adminToken}` },
    });
    expect(((await catalogRes.json()) as unknown[]).length).toBe(2);

    const banksRes = await SELF.fetch("https://example.com/api/banks", {
      headers: { Authorization: `Bearer ${adminToken}` },
    });
    const banks = (await banksRes.json()) as Array<{
      bank_name: string;
      is_default: boolean;
    }>;
    expect(banks).toHaveLength(2);
    expect(banks.filter((b) => b.is_default)).toHaveLength(1);

    const holdsRes = await SELF.fetch("https://example.com/api/holds", {
      headers: { Authorization: `Bearer ${adminToken}` },
    });
    expect(((await holdsRes.json()) as unknown[]).length).toBe(1);

    const invListRes = await SELF.fetch("https://example.com/api/invoices", {
      headers: { Authorization: `Bearer ${adminToken}` },
    });
    const invList = (await invListRes.json()) as {
      total_count: number;
      paid_count: number;
      dp_count: number;
      void_count: number;
      items: Array<{
        invoice_no: string;
        status: string;
        total_amount: number;
        down_payment: number;
        settlement_amount: number;
        created_by: string | null;
        items: Array<{ description: string; line_total: number }>;
      }>;
    };
    expect(invList.total_count).toBe(3);
    expect(invList.paid_count).toBe(1);
    expect(invList.dp_count).toBe(1);
    expect(invList.void_count).toBe(1);

    const legacyRoom = invList.items.find(
      (i) => i.invoice_no === "INV/KMR/XII/2026/004"
    );
    expect(legacyRoom).toBeDefined();
    expect(legacyRoom?.status).toBe("paid");
    expect(legacyRoom?.total_amount).toBe(1_430_000);
    expect(legacyRoom?.down_payment).toBe(430_000);
    expect(legacyRoom?.settlement_amount).toBe(1_000_000);
    expect(legacyRoom?.created_by).toBe("budi");
    expect(legacyRoom?.items).toHaveLength(1);
    expect(legacyRoom?.items[0].line_total).toBe(1_300_000);

    const voidResto = invList.items.find(
      (i) => i.invoice_no === "INV/RST/XII/2026/002"
    );
    expect(voidResto?.status).toBe("void");

    // Sequence for room/2026 advanced to 5 (from INV/ABR-RM/XII/2026/005), so next-no is 006
    const nextRoomNoRes = await SELF.fetch(
      "https://example.com/api/invoices/next-no?invoiceType=room&year=2026&month=12",
      { headers: { Authorization: `Bearer ${adminToken}` } }
    );
    expect(
      ((await nextRoomNoRes.json()) as { invoice_no: string }).invoice_no
    ).toBe("INV/ABR-RM/XII/2026/006");

    // 2. Mutate cloud state before second import:
    //    - Change `budi` PIN to "999999"
    //    - Create a new room invoice (auto-numbered 006) so room/2026 sequence advances to 6
    const changePinRes = await SELF.fetch(
      "https://example.com/api/auth/change-pin",
      {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${budiLoginBody.token}`,
        },
        body: JSON.stringify({
          current_pin: "654321",
          new_pin: "999999",
        }),
      }
    );
    expect(changePinRes.status).toBe(200);

    const createNewInvRes = await SELF.fetch(
      "https://example.com/api/invoices",
      {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify({
          invoice_no: null,
          invoice_type: "room",
          bill_to: "Cloud Guest",
          issue_date: "2026-12-03",
          payment_due: "2026-12-04",
          check_in_date: "2026-12-03",
          check_out_date: "2026-12-04",
          discount_type: "none",
          discount_value: 0,
          tax_enabled: false,
          tax_rate: 10,
          down_payment: 0,
          items: [
            {
              description: "Deluxe Bungalow",
              qty: 1,
              duration: 1,
              unit_price: 650_000,
            },
          ],
        }),
      }
    );
    expect(createNewInvRes.status).toBe(201);
    const createdCloudInv = (await createNewInvRes.json()) as {
      invoice_no: string;
    };
    expect(createdCloudInv.invoice_no).toBe("INV/ABR-RM/XII/2026/006");

    // 3. Re-run import (with different casing on an existing invoice_no too)
    const rerunBundle = {
      ...desktopBundle,
      invoices: desktopBundle.invoices.map((inv, idx) =>
        idx === 0 ? { ...inv, invoice_no: "inv/kmr/xii/2026/004" } : inv
      ),
    };

    const importRes2 = await SELF.fetch(
      "https://example.com/api/migration/import",
      {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify(rerunBundle),
      }
    );
    expect(importRes2.status).toBe(200);
    const report2 = (await importRes2.json()) as MigrationReport;

    expect(report2.inserted).toEqual({
      users: 0,
      settings: 0,
      assets: 0,
      catalog_items: 0,
      bank_accounts: 0,
      sequences: 0,
      invoices: 0,
      holds: 0,
    });
    expect(report2.skipped).toEqual({
      users: 2,
      settings: 12,
      assets: 2,
      catalog_items: 2,
      bank_accounts: 2,
      sequences: 2,
      invoices: 3,
      holds: 1,
    });
    expect(report2.warnings.length).toBe(1);

    // No duplicate invoices or holds
    const invAfterRes = await SELF.fetch("https://example.com/api/invoices", {
      headers: { Authorization: `Bearer ${adminToken}` },
    });
    expect(
      ((await invAfterRes.json()) as { total_count: number }).total_count
    ).toBe(4);

    const holdsAfterRes = await SELF.fetch("https://example.com/api/holds", {
      headers: { Authorization: `Bearer ${adminToken}` },
    });
    expect(((await holdsAfterRes.json()) as unknown[]).length).toBe(1);

    // Sequence keeps MAX(last_seq) == 6 -> next-no is 007
    const nextAfterRes = await SELF.fetch(
      "https://example.com/api/invoices/next-no?invoiceType=room&year=2026&month=12",
      { headers: { Authorization: `Bearer ${adminToken}` } }
    );
    expect(
      ((await nextAfterRes.json()) as { invoice_no: string }).invoice_no
    ).toBe("INV/ABR-RM/XII/2026/007");

    // Cloud user's newer PIN ("999999") was NOT overwritten by old desktop PIN ("654321")
    expect((await loginAs("budi", "999999")).status).toBe(200);
    expect((await loginAs("budi", "654321")).status).toBe(401);
  });

  it("emits warning and skips invalid non-image asset without aborting migration, and supports overwrite_settings/overwrite_assets flags", async () => {
    const adminToken = await loginToken("admin", "123456");

    // Seed initial settings & logo
    await env.DB.batch([
      env.DB.prepare(
        "INSERT INTO invoice_settings (key, value) VALUES ('businessName', 'Old Business')"
      ),
      env.DB.prepare(
        "INSERT INTO invoice_assets (asset_key, mime_type, data_base64, updated_at) VALUES ('logo', 'image/png', ?1, '2026-01-01 00:00:00')"
      ).bind(VALID_1X1_PNG_BASE64),
    ]);

    const res = await SELF.fetch("https://example.com/api/migration/import", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${adminToken}`,
      },
      body: JSON.stringify({
        settings: {
          businessName: "Updated Resort Name",
        },
        assets: [
          {
            asset_key: "logo",
            mime_type: "image/png",
            data_base64: VALID_1X1_PNG_BASE64,
          },
          {
            asset_key: "signature",
            mime_type: "image/png",
            data_base64: btoa("not-a-real-png"),
          },
        ],
        catalog_items: [
          {
            item_type: "restaurant",
            name: "Kopi Lombok",
            unit_price: 25_000,
          },
        ],
        overwrite_settings: true,
        overwrite_assets: true,
      }),
    });

    expect(res.status).toBe(200);
    const report = (await res.json()) as MigrationReport;
    expect(report.inserted.settings).toBe(1);
    expect(report.inserted.assets).toBe(1);
    expect(report.skipped.assets).toBe(1);
    expect(report.inserted.catalog_items).toBe(1);
    expect(report.warnings.length).toBe(1);
    expect(report.warnings[0]).toMatch(/signature/i);

    const settingsRes = await SELF.fetch("https://example.com/api/settings", {
      headers: { Authorization: `Bearer ${adminToken}` },
    });
    const settings = (await settingsRes.json()) as { business_name: string };
    expect(settings.business_name).toBe("Updated Resort Name");
  });

  it("keeps ensureDefaultUsersSeeded collision-free before/after migration and warns on malformed invoice rows without aborting", async () => {
    const adminToken = await loginToken("admin", "123456");

    const res = await SELF.fetch("https://example.com/api/migration/import", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${adminToken}`,
      },
      body: JSON.stringify({
        invoices: [
          {
            invoice_no: "INV/ABR-RM/XII/2026/009",
            invoice_type: "room",
            bill_to: "",
            issue_date: "2026-12-01",
            payment_due: "2026-12-02",
            check_in_date: "2026-12-01",
            check_out_date: "2026-12-02",
            discount_type: "none",
            discount_value: 0,
            discount_amount: 0,
            tax_enabled: false,
            tax_rate: 10,
            tax_amount: 0,
            subtotal: 0,
            total_amount: 0,
            down_payment: 0,
            balance_due: 0,
            status: "unpaid",
            bank_name: "Bank BRI",
            bank_account_name: "Anda",
            bank_account_number: "0191",
            payment_note: "",
            issued_city: "Kuta",
            signer_name: "Agus",
            signer_title: "Manager",
            signature_mode: "digital",
            items: [],
          },
        ],
        holds: [
          {
            invoice_type: "restaurant",
            bill_to: "Tamu Valid",
            total_amount: 50_000,
            payload_json: JSON.stringify({ bill_to: "Tamu Valid" }),
          },
        ],
      }),
    });

    expect(res.status).toBe(200);
    const report = (await res.json()) as MigrationReport;
    expect(report.inserted.invoices).toBe(0);
    expect(report.skipped.invoices).toBe(1);
    expect(report.inserted.holds).toBe(1);
    expect(report.warnings.length).toBe(1);

    // Calling ensureDefaultUsersSeeded after migration should never throw or overwrite
    await expect(ensureDefaultUsersSeeded(env.DB)).resolves.toBeUndefined();
    expect((await loginAs("admin", "123456")).status).toBe(200);
  });

  it("handles concurrent POST /api/migration/import calls idempotently without duplicate rows or 500 errors", async () => {
    const adminToken = await loginToken("admin", "123456");

    const bundle = {
      settings: { businessName: "Anda Concurrent Resort" },
      catalog_items: [
        { item_type: "room", name: "Race Room", unit_price: 500_000 },
        { item_type: "restaurant", name: "Race Drink", unit_price: 25_000 },
      ],
      bank_accounts: [
        {
          bank_name: "Bank BNI",
          account_name: "Anda Race",
          account_number: "999-111",
          is_default: true,
        },
      ],
      sequences: [{ invoice_type: "room", year: 2026, last_seq: 12 }],
      holds: [
        {
          invoice_type: "room",
          bill_to: "Hold Race Guest",
          total_amount: 500_000,
          payload_json: JSON.stringify({ bill_to: "Hold Race Guest", items: [] }),
        },
      ],
    };

    const [r1, r2] = await Promise.all([
      SELF.fetch("https://example.com/api/migration/import", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify(bundle),
      }),
      SELF.fetch("https://example.com/api/migration/import", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify(bundle),
      }),
    ]);

    expect(r1.status).toBe(200);
    expect(r2.status).toBe(200);
    const rep1 = (await r1.json()) as MigrationReport;
    const rep2 = (await r2.json()) as MigrationReport;

    expect(rep1.inserted.catalog_items + rep2.inserted.catalog_items).toBe(2);
    expect(rep1.inserted.bank_accounts + rep2.inserted.bank_accounts).toBe(1);
    expect(rep1.inserted.holds + rep2.inserted.holds).toBe(1);

    const holdCount = await env.DB.prepare(
      "SELECT COUNT(*) AS cnt FROM invoice_holds"
    ).first<{ cnt: number }>();
    expect(holdCount?.cnt).toBe(1);

    const catCount = await env.DB.prepare(
      "SELECT COUNT(*) AS cnt FROM invoice_catalog_items"
    ).first<{ cnt: number }>();
    expect(catCount?.cnt).toBe(2);
  });

  it("skips oversized or malformed hold payloads and rejects migration arrays exceeding section caps (413)", async () => {
    const adminToken = await loginToken("admin", "123456");

    const badHoldRes = await SELF.fetch("https://example.com/api/migration/import", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${adminToken}`,
      },
      body: JSON.stringify({
        holds: [
          {
            invoice_type: "room",
            bill_to: "Invalid JSON Hold",
            total_amount: 100_000,
            payload_json: "{not-json",
          },
          {
            invoice_type: "room",
            bill_to: "Oversized Hold",
            total_amount: 100_000,
            payload_json: JSON.stringify({ pad: "x".repeat(70_000) }),
          },
          {
            invoice_type: "room",
            bill_to: "Valid Hold",
            total_amount: 250_000,
            payload_json: JSON.stringify({ bill_to: "Valid Hold", items: [] }),
          },
        ],
      }),
    });
    expect(badHoldRes.status).toBe(200);
    const report = (await badHoldRes.json()) as MigrationReport;
    expect(report.inserted.holds).toBe(1);
    expect(report.skipped.holds).toBe(2);
    expect(report.warnings.length).toBe(2);

    const tooManyHolds = Array.from({ length: 201 }, (_, i) => ({
      invoice_type: "room",
      bill_to: `Overflow ${i}`,
      total_amount: 10_000,
      payload_json: "{}",
    }));
    const capRes = await SELF.fetch("https://example.com/api/migration/import", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${adminToken}`,
      },
      body: JSON.stringify({ holds: tooManyHolds }),
    });
    expect(capRes.status).toBe(413);

    const holdCount = await env.DB.prepare(
      "SELECT COUNT(*) AS cnt FROM invoice_holds"
    ).first<{ cnt: number }>();
    expect(holdCount?.cnt).toBe(1);
  });

  it("GET /api/migration/export requires admin, excludes users/credentials, and round-trips cleanly via POST /api/migration/import", async () => {
    const adminToken = await loginToken("admin", "123456");
    const staffToken = await loginToken("staff", "1234");

    const unauthRes = await SELF.fetch("https://example.com/api/migration/export");
    expect(unauthRes.status).toBe(401);

    const staffRes = await SELF.fetch("https://example.com/api/migration/export", {
      headers: { Authorization: `Bearer ${staffToken}` },
    });
    expect(staffRes.status).toBe(403);

    // Seed all 7 data tables via import (including settlement, void, asset, hold)
    const seedRes = await SELF.fetch("https://example.com/api/migration/import", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${adminToken}`,
      },
      body: JSON.stringify({
        overwrite_settings: true,
        overwrite_assets: true,
        settings: {
          businessName: "Anda Backup Resort",
          invDefaultTaxRate: "11",
        },
        assets: [
          {
            asset_key: "logo",
            mime_type: "image/png",
            data_base64: VALID_1X1_PNG_BASE64,
          },
        ],
        catalog_items: [
          { item_type: "room", name: "Suite Deluxe", unit_price: 750_000 },
        ],
        bank_accounts: [
          {
            bank_name: "Bank Mandiri",
            account_name: "Anda Bungalows",
            account_number: "123-456-789",
            is_default: true,
          },
        ],
        sequences: [{ invoice_type: "room", year: 2026, last_seq: 5 }],
        invoices: [
          {
            invoice_no: "INV/ABR-RM/XII/2026/004",
            invoice_type: "room",
            bill_to: "Guest Paid Partial",
            issue_date: "2026-12-05",
            payment_due: "2026-12-07",
            check_in_date: "2026-12-05",
            check_out_date: "2026-12-07",
            discount_type: "none",
            discount_value: 0,
            tax_enabled: true,
            tax_rate: 10,
            down_payment: 200_000,
            settlement_amount: 1_450_000,
            status: "paid",
            signature_mode: "digital",
            items: [
              {
                description: "Suite Deluxe",
                qty: 1,
                duration: 2,
                unit_price: 750_000,
              },
            ],
          },
          {
            invoice_no: "INV/ABR-RM/XII/2026/005",
            invoice_type: "room",
            bill_to: "Guest Void",
            issue_date: "2026-12-06",
            payment_due: "2026-12-07",
            check_in_date: "2026-12-06",
            check_out_date: "2026-12-07",
            discount_type: "none",
            discount_value: 0,
            tax_enabled: false,
            tax_rate: 10,
            down_payment: 0,
            settlement_amount: 0,
            status: "void",
            signature_mode: "none",
            items: [
              {
                description: "Cancelled Room",
                qty: 1,
                duration: 1,
                unit_price: 500_000,
              },
            ],
          },
        ],
        holds: [
          {
            invoice_type: "restaurant",
            bill_to: "Table 3 Hold",
            total_amount: 120_000,
            payload_json: JSON.stringify({ bill_to: "Table 3 Hold", items: [] }),
          },
        ],
      }),
    });
    expect(seedRes.status).toBe(200);

    const exportRes = await SELF.fetch("https://example.com/api/migration/export", {
      headers: { Authorization: `Bearer ${adminToken}` },
    });
    expect(exportRes.status).toBe(200);
    const snapshotText = await exportRes.text();
    expect(snapshotText).not.toContain("pin_hash");
    expect(snapshotText).not.toContain("salt");

    const snapshot = JSON.parse(snapshotText) as {
      format: string;
      version: number;
      exported_at: string;
      exported_by: string;
      counts: Record<string, number>;
      data: Record<string, unknown>;
    };
    expect(snapshot.format).toBe("anda-invoice-cloud-backup");
    expect(snapshot.version).toBe(1);
    expect(snapshot.exported_by).toBe("admin");
    expect("users" in snapshot.data).toBe(false);
    expect(snapshot.counts.settings).toBe(2);
    expect(snapshot.counts.assets).toBe(1);
    expect(snapshot.counts.catalog_items).toBe(1);
    expect(snapshot.counts.bank_accounts).toBe(1);
    expect(snapshot.counts.sequences).toBe(1);
    expect(snapshot.counts.invoices).toBe(2);
    expect(snapshot.counts.holds).toBe(1);

    // Wipe the 7 business data tables while keeping users intact
    await env.DB.batch([
      env.DB.prepare("DELETE FROM invoice_items"),
      env.DB.prepare("DELETE FROM invoices"),
      env.DB.prepare("DELETE FROM invoice_holds"),
      env.DB.prepare("DELETE FROM invoice_catalog_items"),
      env.DB.prepare("DELETE FROM invoice_bank_accounts"),
      env.DB.prepare("DELETE FROM invoice_sequences"),
      env.DB.prepare("DELETE FROM invoice_settings"),
      env.DB.prepare("DELETE FROM invoice_assets"),
    ]);

    // Restore from snapshot.data
    const restoreRes = await SELF.fetch("https://example.com/api/migration/import", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${adminToken}`,
      },
      body: JSON.stringify({
        ...snapshot.data,
        overwrite_settings: true,
        overwrite_assets: true,
      }),
    });
    expect(restoreRes.status).toBe(200);
    const restoreReport = (await restoreRes.json()) as MigrationReport;
    expect(restoreReport.inserted.settings).toBe(2);
    expect(restoreReport.inserted.assets).toBe(1);
    expect(restoreReport.inserted.catalog_items).toBe(1);
    expect(restoreReport.inserted.bank_accounts).toBe(1);
    expect(restoreReport.inserted.sequences).toBe(1);
    expect(restoreReport.inserted.invoices).toBe(2);
    expect(restoreReport.inserted.holds).toBe(1);
    expect(restoreReport.warnings).toEqual([]);

    // Verify invoice settlement_amount, down_payment, items, and void status survived
    const paidInv = await env.DB.prepare(
      "SELECT total_amount, down_payment, settlement_amount, status, tax_enabled FROM invoices WHERE invoice_no = 'INV/ABR-RM/XII/2026/004'"
    ).first<{
      total_amount: number;
      down_payment: number;
      settlement_amount: number;
      status: string;
      tax_enabled: number;
    }>();
    expect(paidInv?.total_amount).toBe(1_650_000);
    expect(paidInv?.down_payment).toBe(200_000);
    expect(paidInv?.settlement_amount).toBe(1_450_000);
    expect(paidInv?.status).toBe("paid");
    expect(paidInv?.tax_enabled).toBe(1);

    const voidInv = await env.DB.prepare(
      "SELECT status FROM invoices WHERE invoice_no = 'INV/ABR-RM/XII/2026/005'"
    ).first<{ status: string }>();
    expect(voidInv?.status).toBe("void");

    // Re-importing the same snapshot must be idempotent
    const secondRestoreRes = await SELF.fetch(
      "https://example.com/api/migration/import",
      {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify({
          ...snapshot.data,
          overwrite_settings: false,
          overwrite_assets: false,
        }),
      }
    );
    expect(secondRestoreRes.status).toBe(200);
    const secondReport = (await secondRestoreRes.json()) as MigrationReport;
    expect(secondReport.inserted.invoices).toBe(0);
    expect(secondReport.skipped.invoices).toBe(2);
    expect(secondReport.inserted.holds).toBe(0);
    expect(secondReport.skipped.holds).toBe(1);
    expect(secondReport.inserted.catalog_items).toBe(0);
    expect(secondReport.skipped.catalog_items).toBe(1);
    expect(secondReport.inserted.bank_accounts).toBe(0);
    expect(secondReport.skipped.bank_accounts).toBe(1);
  });
});
