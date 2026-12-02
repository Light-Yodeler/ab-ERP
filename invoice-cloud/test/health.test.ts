import { env, SELF } from "cloudflare:test";
import { describe, expect, it } from "vitest";
import { isValidIsoDate, nowWita } from "../src/time";

describe("health, D1 schema, and time helpers", () => {
  it("GET /api/health returns 200 with service metadata and security headers", async () => {
    const res = await SELF.fetch("https://example.com/api/health");
    expect(res.status).toBe(200);
    expect(res.headers.get("x-content-type-options")).toBe("nosniff");
    expect(res.headers.get("x-frame-options")).toBe("DENY");
    expect(res.headers.get("referrer-policy")).toBe("no-referrer");
    expect(res.headers.get("cache-control")).toBe("no-store");
    const body = (await res.json()) as {
      ok: boolean;
      service: string;
      version: string;
    };
    expect(body.ok).toBe(true);
    expect(body.service).toBe("anda-invoice-cloud");
    expect(typeof body.version).toBe("string");
    expect(body.version.length).toBeGreaterThan(0);
  });

  it("applies all tables from 0001_init.sql and 0002_login_rate_limit.sql in D1", async () => {
    const expectedTables = [
      "users",
      "login_attempts",
      "invoice_settings",
      "invoice_assets",
      "invoices",
      "invoice_items",
      "invoice_sequences",
      "invoice_holds",
      "invoice_catalog_items",
      "invoice_bank_accounts",
    ];

    const result = await env.DB.prepare(
      "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' AND name != 'd1_migrations'"
    ).all<{ name: string }>();

    const tableNames = result.results.map((r) => r.name);
    for (const table of expectedTables) {
      expect(tableNames).toContain(table);
    }

    const userCols = await env.DB.prepare("PRAGMA table_info(users)").all<{
      name: string;
    }>();
    expect(userCols.results.map((c) => c.name)).toContain("token_version");
  });

  it("returns JSON 404 for unknown routes", async () => {
    const res = await SELF.fetch("https://example.com/api/does-not-exist");
    expect(res.status).toBe(404);
    expect(res.headers.get("content-type")).toContain("application/json");
    const body = (await res.json()) as { error: string };
    expect(typeof body.error).toBe("string");
    expect(body.error.length).toBeGreaterThan(0);
  });

  it("nowWita formats UTC+8 timestamps as YYYY-MM-DD HH:MM:SS", () => {
    const current = nowWita();
    expect(current).toMatch(/^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}$/);

    // 2026-12-02 17:05:09 UTC -> 2026-12-03 01:05:09 WITA (UTC+8)
    const utcMs = Date.UTC(2026, 11, 2, 17, 5, 9);
    expect(nowWita(utcMs)).toBe("2026-12-03 01:05:09");

    expect(isValidIsoDate("2026-12-02")).toBe(true);
    expect(isValidIsoDate("2026-02-30")).toBe(false);
    expect(isValidIsoDate("02-12-2026")).toBe(false);
  });
});
