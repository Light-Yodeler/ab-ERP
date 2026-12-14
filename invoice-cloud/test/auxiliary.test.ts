import { env, SELF } from "cloudflare:test";
import { beforeEach, describe, expect, it } from "vitest";

interface HoldRow {
  id: number;
  invoice_type: string;
  bill_to: string;
  total_amount: number;
  payload_json: string;
  created_by: string | null;
  updated_at: string | null;
}

interface CatalogItemRow {
  id: number;
  item_type: string;
  name: string;
  unit_price: number;
  updated_at: string | null;
}

interface BankAccountRow {
  id: number;
  bank_name: string;
  account_name: string;
  account_number: string;
  is_default: boolean;
  updated_at: string | null;
}

interface CloudSettingsResponse {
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

// Minimal valid 1x1 transparent PNG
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

function makeFakeJpegBase64(totalBytes = 32): string {
  const bytes = new Uint8Array(totalBytes);
  bytes[0] = 0xff;
  bytes[1] = 0xd8;
  bytes[2] = 0xff;
  bytes[3] = 0xe0;
  return bytesToBase64(bytes);
}

function makeOversizedPngBase64(totalBytes = 512_001): string {
  const bytes = new Uint8Array(totalBytes);
  bytes.set([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a], 0);
  return bytesToBase64(bytes);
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

describe("auxiliary routes: holds, catalog, banks, settings & assets", () => {
  beforeEach(async () => {
    await env.DB.batch([
      env.DB.prepare("DELETE FROM invoice_holds"),
      env.DB.prepare("DELETE FROM invoice_catalog_items"),
      env.DB.prepare("DELETE FROM invoice_bank_accounts"),
      env.DB.prepare("DELETE FROM invoice_settings"),
      env.DB.prepare("DELETE FROM invoice_assets"),
      env.DB.prepare("DELETE FROM users"),
    ]);
  });

  it("requires authentication on auxiliary routes", async () => {
    for (const path of [
      "/api/holds",
      "/api/catalog",
      "/api/banks",
      "/api/settings",
    ]) {
      const res = await SELF.fetch(`https://example.com${path}`);
      expect(res.status).toBe(401);
    }
  });

  it("supports holds CRUD for staff and admin", async () => {
    const staffToken = await loginAs("staff", "1234");
    const adminToken = await loginAs("admin", "123456");

    const emptyRes = await SELF.fetch("https://example.com/api/holds", {
      headers: { Authorization: `Bearer ${staffToken}` },
    });
    expect(emptyRes.status).toBe(200);
    expect(await emptyRes.json()).toEqual([]);

    const createRes = await SELF.fetch("https://example.com/api/holds", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${staffToken}`,
      },
      body: JSON.stringify({
        id: null,
        invoice_type: "room",
        bill_to: "  Made Wijaya  ",
        total_amount: 1_250_000.4,
        payload_json: JSON.stringify({ bill_to: "Made Wijaya", items: [] }),
      }),
    });
    expect(createRes.status).toBe(201);
    const created = (await createRes.json()) as HoldRow;
    expect(created.id).toBeGreaterThan(0);
    expect(created.invoice_type).toBe("room");
    expect(created.bill_to).toBe("Made Wijaya");
    expect(created.total_amount).toBe(1_250_000);
    expect(created.created_by).toBe("staff");
    expect(created.updated_at).toMatch(/^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}$/);

    const listRes = await SELF.fetch("https://example.com/api/holds", {
      headers: { Authorization: `Bearer ${adminToken}` },
    });
    expect(listRes.status).toBe(200);
    const holds = (await listRes.json()) as HoldRow[];
    expect(holds).toHaveLength(1);
    expect(holds[0].id).toBe(created.id);

    const updateRes = await SELF.fetch(
      `https://example.com/api/holds/${created.id}`,
      {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify({
          id: created.id,
          invoice_type: "restaurant",
          bill_to: "Made Wijaya Updated",
          total_amount: 350_000,
          payload_json: JSON.stringify({ bill_to: "Made Wijaya Updated" }),
        }),
      }
    );
    expect(updateRes.status).toBe(200);
    const updated = (await updateRes.json()) as HoldRow;
    expect(updated.id).toBe(created.id);
    expect(updated.invoice_type).toBe("restaurant");
    expect(updated.bill_to).toBe("Made Wijaya Updated");
    expect(updated.total_amount).toBe(350_000);

    const missingPutRes = await SELF.fetch(
      "https://example.com/api/holds/999999",
      {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${staffToken}`,
        },
        body: JSON.stringify({
          invoice_type: "room",
          bill_to: "Missing",
          total_amount: 0,
          payload_json: "{}",
        }),
      }
    );
    expect(missingPutRes.status).toBe(404);

    const delRes = await SELF.fetch(
      `https://example.com/api/holds/${created.id}`,
      {
        method: "DELETE",
        headers: { Authorization: `Bearer ${staffToken}` },
      }
    );
    expect(delRes.status).toBe(200);

    const delAgainRes = await SELF.fetch(
      `https://example.com/api/holds/${created.id}`,
      {
        method: "DELETE",
        headers: { Authorization: `Bearer ${staffToken}` },
      }
    );
    expect(delAgainRes.status).toBe(404);
  });

  it("supports catalog CRUD, case-insensitive upsert, id update, and itemType filtering", async () => {
    const staffToken = await loginAs("staff", "1234");

    const createRoomRes = await SELF.fetch("https://example.com/api/catalog", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${staffToken}`,
      },
      body: JSON.stringify({
        id: null,
        item_type: "room",
        name: "Deluxe Bungalow",
        unit_price: 650_000,
      }),
    });
    expect(createRoomRes.status).toBe(201);
    const roomItem = (await createRoomRes.json()) as CatalogItemRow;
    expect(roomItem.item_type).toBe("room");
    expect(roomItem.name).toBe("Deluxe Bungalow");
    expect(roomItem.unit_price).toBe(650_000);

    const createRestoRes = await SELF.fetch("https://example.com/api/catalog", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${staffToken}`,
      },
      body: JSON.stringify({
        id: null,
        item_type: "restaurant",
        name: "Nasi Campur Bali",
        unit_price: 55_000,
      }),
    });
    expect(createRestoRes.status).toBe(201);
    const restoItem = (await createRestoRes.json()) as CatalogItemRow;

    // Upsert same (item_type, name) case-insensitively without id
    const upsertRes = await SELF.fetch("https://example.com/api/catalog", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${staffToken}`,
      },
      body: JSON.stringify({
        id: null,
        item_type: "room",
        name: "deluxe bungalow",
        unit_price: 700_000,
      }),
    });
    expect([200, 201]).toContain(upsertRes.status);
    const upserted = (await upsertRes.json()) as CatalogItemRow;
    expect(upserted.id).toBe(roomItem.id);
    expect(upserted.name).toBe("deluxe bungalow");
    expect(upserted.unit_price).toBe(700_000);

    // Filter by itemType
    const roomListRes = await SELF.fetch(
      "https://example.com/api/catalog?itemType=room",
      { headers: { Authorization: `Bearer ${staffToken}` } }
    );
    expect(roomListRes.status).toBe(200);
    const roomItems = (await roomListRes.json()) as CatalogItemRow[];
    expect(roomItems).toHaveLength(1);
    expect(roomItems[0].id).toBe(roomItem.id);

    const restoListRes = await SELF.fetch(
      "https://example.com/api/catalog?itemType=restaurant",
      { headers: { Authorization: `Bearer ${staffToken}` } }
    );
    expect(restoListRes.status).toBe(200);
    const restoItems = (await restoListRes.json()) as CatalogItemRow[];
    expect(restoItems).toHaveLength(1);
    expect(restoItems[0].id).toBe(restoItem.id);

    // Update by id
    const updateByIdRes = await SELF.fetch("https://example.com/api/catalog", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${staffToken}`,
      },
      body: JSON.stringify({
        id: roomItem.id,
        item_type: "room",
        name: "Deluxe Bungalow AC",
        unit_price: 750_000,
      }),
    });
    expect(updateByIdRes.status).toBe(200);
    const updatedById = (await updateByIdRes.json()) as CatalogItemRow;
    expect(updatedById.id).toBe(roomItem.id);
    expect(updatedById.name).toBe("Deluxe Bungalow AC");
    expect(updatedById.unit_price).toBe(750_000);

    // Delete
    const delRes = await SELF.fetch(
      `https://example.com/api/catalog/${restoItem.id}`,
      {
        method: "DELETE",
        headers: { Authorization: `Bearer ${staffToken}` },
      }
    );
    expect(delRes.status).toBe(200);

    const allRes = await SELF.fetch("https://example.com/api/catalog", {
      headers: { Authorization: `Bearer ${staffToken}` },
    });
    expect(allRes.status).toBe(200);
    const remaining = (await allRes.json()) as CatalogItemRow[];
    expect(remaining).toHaveLength(1);
  });

  it("supports bank accounts CRUD, boolean is_default serialization, and atomic default switching, restricted to admin for mutations", async () => {
    const staffToken = await loginAs("staff", "1234");
    const adminToken = await loginAs("admin", "123456");

    // First bank automatically becomes default even if is_default=false (Admin only)
    const staffCreateRes = await SELF.fetch("https://example.com/api/banks", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${staffToken}`,
      },
      body: JSON.stringify({
        id: null,
        bank_name: "Bank Staff Illegal",
        account_name: "Unauthorized",
        account_number: "999-000",
        is_default: true,
      }),
    });
    expect(staffCreateRes.status).toBe(403);

    const bank1Res = await SELF.fetch("https://example.com/api/banks", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${adminToken}`,
      },
      body: JSON.stringify({
        id: null,
        bank_name: "Bank BRI",
        account_name: "Anda Bungalows",
        account_number: "0191-0001",
        is_default: false,
      }),
    });
    expect(bank1Res.status).toBe(201);
    const bank1 = (await bank1Res.json()) as BankAccountRow;
    expect(bank1.is_default).toBe(true);
    expect(typeof bank1.is_default).toBe("boolean");

    // Second bank with is_default=true clears is_default on first bank atomically
    const bank2Res = await SELF.fetch("https://example.com/api/banks", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${adminToken}`,
      },
      body: JSON.stringify({
        id: null,
        bank_name: "Bank Mandiri",
        account_name: "Anda Restaurant",
        account_number: "161-00-9999",
        is_default: true,
      }),
    });
    expect(bank2Res.status).toBe(201);
    const bank2 = (await bank2Res.json()) as BankAccountRow;
    expect(bank2.is_default).toBe(true);

    // Staff can still read bank accounts list
    const listRes = await SELF.fetch("https://example.com/api/banks", {
      headers: { Authorization: `Bearer ${staffToken}` },
    });
    expect(listRes.status).toBe(200);
    const banks = (await listRes.json()) as BankAccountRow[];
    expect(banks).toHaveLength(2);
    expect(banks[0].id).toBe(bank2.id);
    expect(banks[0].is_default).toBe(true);
    expect(banks[1].id).toBe(bank1.id);
    expect(banks[1].is_default).toBe(false);

    // Upsert existing bank case-insensitively without id
    const upsertRes = await SELF.fetch("https://example.com/api/banks", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${adminToken}`,
      },
      body: JSON.stringify({
        id: null,
        bank_name: "bank mandiri",
        account_name: "CV Anda Hospitality",
        account_number: "161-00-9999",
        is_default: true,
      }),
    });
    expect([200, 201]).toContain(upsertRes.status);
    const upsertedBank2 = (await upsertRes.json()) as BankAccountRow;
    expect(upsertedBank2.id).toBe(bank2.id);
    expect(upsertedBank2.account_name).toBe("CV Anda Hospitality");

    // Staff cannot delete bank accounts or alter settings bank fields
    const staffDelRes = await SELF.fetch(
      `https://example.com/api/banks/${bank2.id}`,
      {
        method: "DELETE",
        headers: { Authorization: `Bearer ${staffToken}` },
      }
    );
    expect(staffDelRes.status).toBe(403);

    const settingsAfterStaffAttempt = (await (
      await SELF.fetch("https://example.com/api/settings", {
        headers: { Authorization: `Bearer ${staffToken}` },
      })
    ).json()) as CloudSettingsResponse;
    expect(settingsAfterStaffAttempt.bank_name).toBe("bank mandiri");
    expect(settingsAfterStaffAttempt.bank_account_name).toBe("CV Anda Hospitality");
    expect(settingsAfterStaffAttempt.bank_account_number).toBe("161-00-9999");

    // Deleting default bank promotes remaining bank (Admin only)
    const delRes = await SELF.fetch(
      `https://example.com/api/banks/${bank2.id}`,
      {
        method: "DELETE",
        headers: { Authorization: `Bearer ${adminToken}` },
      }
    );
    expect(delRes.status).toBe(200);

    const afterDelRes = await SELF.fetch("https://example.com/api/banks", {
      headers: { Authorization: `Bearer ${staffToken}` },
    });
    expect(afterDelRes.status).toBe(200);
    const afterDel = (await afterDelRes.json()) as BankAccountRow[];
    expect(afterDel).toHaveLength(1);
    expect(afterDel[0].id).toBe(bank1.id);
    expect(afterDel[0].is_default).toBe(true);
  });

  it("returns default settings, guards PUT /api/settings to admin, updates fields and syncs default bank", async () => {
    const staffToken = await loginAs("staff", "1234");
    const adminToken = await loginAs("admin", "123456");

    const defaultRes = await SELF.fetch("https://example.com/api/settings", {
      headers: { Authorization: `Bearer ${staffToken}` },
    });
    expect(defaultRes.status).toBe(200);
    const defaults = (await defaultRes.json()) as CloudSettingsResponse;
    expect(defaults.business_name).toBe("ANDA BUNGALOWS & RESTAURANT");
    expect(defaults.business_address).toContain("Lombok Tengah");
    expect(defaults.contact_number).toContain("+62818");
    expect(defaults.bank_name).toBe("Bank BRI");
    expect(defaults.default_tax_rate).toBe(10);
    expect(defaults.issued_city).toBe("Kuta");
    expect(defaults.signature_mode).toBe("digital");
    expect(defaults.has_custom_logo).toBe(false);
    expect(defaults.has_custom_signature).toBe(false);
    expect(defaults.logo_data_uri).toBe("");
    expect(defaults.signature_data_uri).toBeNull();

    const payload = {
      business_name: "Anda Resort & Dining",
      business_address: "Jl. Pantai Kuta No. 88, Lombok",
      contact_number: "+62 818-0000-1111",
      bank_name: "Bank BCA",
      bank_account_name: "PT Anda Sejahtera",
      bank_account_number: "888-123-4567",
      payment_note: "Transfer sebelum check-out.",
      default_tax_rate: 11,
      issued_city: "Praya",
      signer_name: "Made Supervisor",
      signer_title: "General Manager",
      signature_mode: "wet",
    };

    const staffPutRes = await SELF.fetch("https://example.com/api/settings", {
      method: "PUT",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${staffToken}`,
      },
      body: JSON.stringify(payload),
    });
    expect(staffPutRes.status).toBe(403);

    const adminPutRes = await SELF.fetch("https://example.com/api/settings", {
      method: "PUT",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${adminToken}`,
      },
      body: JSON.stringify(payload),
    });
    expect(adminPutRes.status).toBe(200);
    const updated = (await adminPutRes.json()) as CloudSettingsResponse;
    expect(updated.business_name).toBe("Anda Resort & Dining");
    expect(updated.business_address).toBe("Jl. Pantai Kuta No. 88, Lombok");
    expect(updated.contact_number).toBe("+62 818-0000-1111");
    expect(updated.bank_name).toBe("Bank BCA");
    expect(updated.bank_account_name).toBe("PT Anda Sejahtera");
    expect(updated.bank_account_number).toBe("888-123-4567");
    expect(updated.payment_note).toBe("Transfer sebelum check-out.");
    expect(updated.default_tax_rate).toBe(11);
    expect(updated.issued_city).toBe("Praya");
    expect(updated.signer_name).toBe("Made Supervisor");
    expect(updated.signer_title).toBe("General Manager");
    expect(updated.signature_mode).toBe("wet");

    // Verify default bank synced to /api/banks
    const banksRes = await SELF.fetch("https://example.com/api/banks", {
      headers: { Authorization: `Bearer ${adminToken}` },
    });
    expect(banksRes.status).toBe(200);
    const banks = (await banksRes.json()) as BankAccountRow[];
    expect(banks).toHaveLength(1);
    expect(banks[0].bank_name).toBe("Bank BCA");
    expect(banks[0].account_name).toBe("PT Anda Sejahtera");
    expect(banks[0].account_number).toBe("888-123-4567");
    expect(banks[0].is_default).toBe(true);
  });

  it("enforces admin role, asset kind, 512KB limit, and PNG/JPEG magic bytes on /api/settings/assets/:kind", async () => {
    const staffToken = await loginAs("staff", "1234");
    const adminToken = await loginAs("admin", "123456");

    // Staff forbidden
    const staffUploadRes = await SELF.fetch(
      "https://example.com/api/settings/assets/logo",
      {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${staffToken}`,
        },
        body: JSON.stringify({
          mime_type: "image/png",
          data_base64: VALID_1X1_PNG_BASE64,
        }),
      }
    );
    expect(staffUploadRes.status).toBe(403);

    // Invalid kind -> 400
    const badKindRes = await SELF.fetch(
      "https://example.com/api/settings/assets/foo",
      {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify({
          mime_type: "image/png",
          data_base64: VALID_1X1_PNG_BASE64,
        }),
      }
    );
    expect(badKindRes.status).toBe(400);

    // Oversized (> 512_000 bytes) -> 413
    const oversizedRes = await SELF.fetch(
      "https://example.com/api/settings/assets/logo",
      {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify({
          mime_type: "image/png",
          data_base64: makeOversizedPngBase64(512_001),
        }),
      }
    );
    expect(oversizedRes.status).toBe(413);

    // Disguised text claiming image/png -> 400
    const fakeTextRes = await SELF.fetch(
      "https://example.com/api/settings/assets/logo",
      {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify({
          mime_type: "image/png",
          data_base64: btoa("<svg xmlns='http://www.w3.org/2000/svg'></svg>"),
        }),
      }
    );
    expect(fakeTextRes.status).toBe(400);

    // Corrupted base64 -> 400
    const badBase64Res = await SELF.fetch(
      "https://example.com/api/settings/assets/logo",
      {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify({
          mime_type: "image/png",
          data_base64: "!!!not-valid-base64!!!",
        }),
      }
    );
    expect(badBase64Res.status).toBe(400);

    // MIME mismatch (JPEG magic bytes claiming image/png) -> 400
    const mismatchRes = await SELF.fetch(
      "https://example.com/api/settings/assets/logo",
      {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify({
          mime_type: "image/png",
          data_base64: makeFakeJpegBase64(),
        }),
      }
    );
    expect(mismatchRes.status).toBe(400);

    // Valid 1x1 PNG logo -> 200
    const validPngRes = await SELF.fetch(
      "https://example.com/api/settings/assets/logo",
      {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify({
          mime_type: "image/png",
          data_base64: VALID_1X1_PNG_BASE64,
        }),
      }
    );
    expect(validPngRes.status).toBe(200);
    const withLogo = (await validPngRes.json()) as CloudSettingsResponse;
    expect(withLogo.has_custom_logo).toBe(true);
    expect(withLogo.logo_data_uri).toBe(
      `data:image/png;base64,${VALID_1X1_PNG_BASE64}`
    );

    // Valid JPEG signature -> 200
    const jpegBase64 = makeFakeJpegBase64();
    const validJpegRes = await SELF.fetch(
      "https://example.com/api/settings/assets/signature",
      {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify({
          mime_type: "image/jpeg",
          data_base64: jpegBase64,
        }),
      }
    );
    expect(validJpegRes.status).toBe(200);
    const withSig = (await validJpegRes.json()) as CloudSettingsResponse;
    expect(withSig.has_custom_signature).toBe(true);
    expect(withSig.signature_data_uri).toBe(
      `data:image/jpeg;base64,${jpegBase64}`
    );

    // Verify GET /api/settings reflects both uploaded assets
    const getSettingsRes = await SELF.fetch("https://example.com/api/settings", {
      headers: { Authorization: `Bearer ${staffToken}` },
    });
    expect(getSettingsRes.status).toBe(200);
    const fetched = (await getSettingsRes.json()) as CloudSettingsResponse;
    expect(fetched.has_custom_logo).toBe(true);
    expect(fetched.logo_data_uri).toBe(
      `data:image/png;base64,${VALID_1X1_PNG_BASE64}`
    );
    expect(fetched.has_custom_signature).toBe(true);
    expect(fetched.signature_data_uri).toBe(
      `data:image/jpeg;base64,${jpegBase64}`
    );

    // Staff cannot delete assets -> 403; invalid kind -> 400
    const staffDelRes = await SELF.fetch(
      "https://example.com/api/settings/assets/logo",
      {
        method: "DELETE",
        headers: { Authorization: `Bearer ${staffToken}` },
      }
    );
    expect(staffDelRes.status).toBe(403);

    const badKindDelRes = await SELF.fetch(
      "https://example.com/api/settings/assets/foo",
      {
        method: "DELETE",
        headers: { Authorization: `Bearer ${adminToken}` },
      }
    );
    expect(badKindDelRes.status).toBe(400);

    // Exact 512_000 bytes PNG boundary -> 200
    const exactMaxRes = await SELF.fetch(
      "https://example.com/api/settings/assets/logo",
      {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify({
          mime_type: "image/png",
          data_base64: makeOversizedPngBase64(512_000),
        }),
      }
    );
    expect(exactMaxRes.status).toBe(200);

    // Delete logo -> clears it
    const delLogoRes = await SELF.fetch(
      "https://example.com/api/settings/assets/logo",
      {
        method: "DELETE",
        headers: { Authorization: `Bearer ${adminToken}` },
      }
    );
    expect(delLogoRes.status).toBe(200);
    const afterDelLogo = (await delLogoRes.json()) as CloudSettingsResponse;
    expect(afterDelLogo.has_custom_logo).toBe(false);
    expect(afterDelLogo.logo_data_uri).toBe("");
    expect(afterDelLogo.has_custom_signature).toBe(true);

    // Delete signature -> clears it
    const delSigRes = await SELF.fetch(
      "https://example.com/api/settings/assets/signature",
      {
        method: "DELETE",
        headers: { Authorization: `Bearer ${adminToken}` },
      }
    );
    expect(delSigRes.status).toBe(200);
    const afterDelSig = (await delSigRes.json()) as CloudSettingsResponse;
    expect(afterDelSig.has_custom_signature).toBe(false);
    expect(afterDelSig.signature_data_uri).toBeNull();
  });

  it("handles concurrent catalog and bank upserts atomically without 500 errors", async () => {
    const staffToken = await loginAs("staff", "1234");
    const [c1, c2] = await Promise.all([
      SELF.fetch("https://example.com/api/catalog", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${staffToken}`,
        },
        body: JSON.stringify({
          id: null,
          item_type: "room",
          name: "Concurrent Suite",
          unit_price: 900_000,
        }),
      }),
      SELF.fetch("https://example.com/api/catalog", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${staffToken}`,
        },
        body: JSON.stringify({
          id: null,
          item_type: "room",
          name: "concurrent suite",
          unit_price: 950_000,
        }),
      }),
    ]);
    expect([200, 201]).toContain(c1.status);
    expect([200, 201]).toContain(c2.status);

    const listCat = await SELF.fetch("https://example.com/api/catalog?itemType=room", {
      headers: { Authorization: `Bearer ${staffToken}` },
    });
    expect(listCat.status).toBe(200);
    const catRows = (await listCat.json()) as CatalogItemRow[];
    expect(catRows).toHaveLength(1);

    const adminToken = await loginAs("admin", "123456");

    const [b1, b2] = await Promise.all([
      SELF.fetch("https://example.com/api/banks", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify({
          id: null,
          bank_name: "Bank Mandiri",
          account_name: "Anda Bungalows",
          account_number: "145-00-112233",
          is_default: true,
        }),
      }),
      SELF.fetch("https://example.com/api/banks", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify({
          id: null,
          bank_name: "bank mandiri",
          account_name: "Anda Bungalows PT",
          account_number: "145-00-112233",
          is_default: false,
        }),
      }),
    ]);
    expect([200, 201]).toContain(b1.status);
    expect([200, 201]).toContain(b2.status);

    const listBanks = await SELF.fetch("https://example.com/api/banks", {
      headers: { Authorization: `Bearer ${staffToken}` },
    });
    expect(listBanks.status).toBe(200);
    const bankRows = (await listBanks.json()) as BankAccountRow[];
    expect(bankRows).toHaveLength(1);
    expect(bankRows[0].is_default).toBe(true);
  });

  it("maintains exactly one default bank across concurrent PUT /api/settings and DELETE/POST /api/banks", async () => {
    const adminToken = await loginAs("admin", "123456");

    // Concurrent PUT /api/settings with empty invoice_bank_accounts
    const settingsPayload = {
      business_name: "Anda Bungalows",
      business_address: "Jl. Pariwisata Pantai Kuta",
      contact_number: "+62818",
      bank_name: "Bank BRI",
      bank_account_name: "Anda Bungalows",
      bank_account_number: "0191-01",
      payment_note: "Transfer",
      default_tax_rate: 10,
      issued_city: "Kuta",
      signer_name: "Agus",
      signer_title: "Manager",
      signature_mode: "digital",
    };

    const [s1, s2] = await Promise.all([
      SELF.fetch("https://example.com/api/settings", {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify(settingsPayload),
      }),
      SELF.fetch("https://example.com/api/settings", {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify(settingsPayload),
      }),
    ]);
    expect(s1.status).toBe(200);
    expect(s2.status).toBe(200);

    const banksAfterSettings = (await (
      await SELF.fetch("https://example.com/api/banks", {
        headers: { Authorization: `Bearer ${adminToken}` },
      })
    ).json()) as BankAccountRow[];
    expect(banksAfterSettings).toHaveLength(1);
    expect(banksAfterSettings[0].is_default).toBe(true);

    // Concurrent DELETE default bank + POST new bank
    const [delRes, createRes] = await Promise.all([
      SELF.fetch(`https://example.com/api/banks/${banksAfterSettings[0].id}`, {
        method: "DELETE",
        headers: { Authorization: `Bearer ${adminToken}` },
      }),
      SELF.fetch("https://example.com/api/banks", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminToken}`,
        },
        body: JSON.stringify({
          id: null,
          bank_name: "Bank BCA",
          account_name: "Anda Resto",
          account_number: "777-888",
          is_default: false,
        }),
      }),
    ]);
    expect(delRes.status).toBe(200);
    expect(createRes.status).toBe(201);

    const remainingBanks = (await (
      await SELF.fetch("https://example.com/api/banks", {
        headers: { Authorization: `Bearer ${adminToken}` },
      })
    ).json()) as BankAccountRow[];
    expect(remainingBanks.filter((b) => b.is_default)).toHaveLength(1);
  });

  it("rejects malformed or >64KB payload_json on POST /api/holds", async () => {
    const staffToken = await loginAs("staff", "1234");

    const badJsonRes = await SELF.fetch("https://example.com/api/holds", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${staffToken}`,
      },
      body: JSON.stringify({
        id: null,
        invoice_type: "room",
        bill_to: "Invalid JSON Hold",
        total_amount: 100_000,
        payload_json: "{not-valid-json",
      }),
    });
    expect(badJsonRes.status).toBe(400);

    const hugePayload = JSON.stringify({ note: "x".repeat(70_000) });
    const hugeRes = await SELF.fetch("https://example.com/api/holds", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${staffToken}`,
      },
      body: JSON.stringify({
        id: null,
        invoice_type: "room",
        bill_to: "Oversized Hold",
        total_amount: 100_000,
        payload_json: hugePayload,
      }),
    });
    expect(hugeRes.status).toBe(413);
  });
});
