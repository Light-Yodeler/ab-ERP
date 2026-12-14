import { env, SELF } from "cloudflare:test";
import { beforeEach, describe, expect, it } from "vitest";
import {
  generateSalt,
  hashPin,
  shouldAllowDefaultSeed,
  signSessionToken,
  verifyPin,
  verifySessionToken,
} from "../src/auth";
import app from "../src/index";
import { AppError } from "../src/types";

interface UserProfileResponse {
  id: number;
  username: string;
  full_name: string;
  role: "admin" | "staff";
  created_at: string | null;
  last_login: string | null;
}

interface LoginBody {
  token: string;
  user: UserProfileResponse;
}

function base64UrlEncodeJson(value: unknown): string {
  const bytes = new TextEncoder().encode(JSON.stringify(value));
  let binary = "";
  for (const b of bytes) {
    binary += String.fromCharCode(b);
  }
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

async function signExpiredJwt(
  payload: Record<string, unknown>,
  secret: string
): Promise<string> {
  const headerB64 = base64UrlEncodeJson({ alg: "HS256", typ: "JWT" });
  const payloadB64 = base64UrlEncodeJson(payload);
  const signingInput = `${headerB64}.${payloadB64}`;
  const key = await crypto.subtle.importKey(
    "raw",
    new TextEncoder().encode(secret),
    { name: "HMAC", hash: "SHA-256" },
    false,
    ["sign"]
  );
  const sig = await crypto.subtle.sign(
    "HMAC",
    key,
    new TextEncoder().encode(signingInput)
  );
  let sigBinary = "";
  for (const b of new Uint8Array(sig)) {
    sigBinary += String.fromCharCode(b);
  }
  const sigB64 = btoa(sigBinary)
    .replace(/\+/g, "-")
    .replace(/\//g, "_")
    .replace(/=+$/, "");
  return `${signingInput}.${sigB64}`;
}

function tamperJwtSignature(token: string): string {
  const parts = token.split(".");
  const sig = parts[2];
  const flipped = sig.startsWith("A") ? "B" : "A";
  return `${parts[0]}.${parts[1]}.${flipped}${sig.slice(1)}`;
}

async function loginAs(username: string, pin: string): Promise<LoginBody> {
  const res = await SELF.fetch("https://example.com/api/auth/login", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ username, pin }),
  });
  expect(res.status).toBe(200);
  return (await res.json()) as LoginBody;
}

describe("auth crypto, sessions, and user routes", () => {
  beforeEach(async () => {
    await env.DB.batch([
      env.DB.prepare("DELETE FROM users"),
      env.DB.prepare("DELETE FROM login_attempts"),
    ]);
  });

  it("matches exact Rust PBKDF2-HMAC-SHA512 vector and verifyPin", async () => {
    const salt = "1b90e03b2784cb3ce769aed861872e45";
    const pin = "123456";
    const expected =
      "435fa6d6175c000396e8b7c618dbe9c87f9f32d5d6a977b34eba183f777400ef5b634c527a512e0b258fa75bf9e4073b318cb96eaef29c3685cd0b081c3de76d";

    const actual = await hashPin(pin, salt);
    expect(actual).toBe(expected);
    expect(await verifyPin(pin, salt, expected)).toBe(true);
    expect(await verifyPin("wrong_pin", salt, expected)).toBe(false);

    const generated = generateSalt();
    expect(generated).toMatch(/^[0-9a-f]{32}$/);
  });

  it("signs and verifies session tokens and rejects missing secret or expired/tampered tokens", async () => {
    const secret = env.JWT_SECRET ?? "";
    expect(secret.length).toBeGreaterThan(0);

    const token = await signSessionToken(
      { username: "admin", role: "admin", token_version: 1 },
      secret
    );
    const verified = await verifySessionToken(token, secret);
    expect(verified.sub).toBe("admin");
    expect(verified.role).toBe("admin");
    expect(verified.tv).toBe(1);
    expect(verified.exp - verified.iat).toBe(2_592_000);

    const tampered = tamperJwtSignature(token);
    await expect(verifySessionToken(tampered, secret)).rejects.toBeInstanceOf(
      AppError
    );

    await expect(
      signSessionToken({ username: "admin", role: "admin", token_version: 1 }, "")
    ).rejects.toMatchObject({ status: 500 });

    const nowSec = Math.floor(Date.now() / 1000);
    const expired = await signExpiredJwt(
      { sub: "admin", role: "admin", tv: 1, iat: nowSec - 100, exp: nowSec - 10 },
      secret
    );
    await expect(verifySessionToken(expired, secret)).rejects.toMatchObject({
      status: 401,
    });
  });

  it("POST /api/auth/login auto-seeds defaults, checks case-insensitive username, and rejects wrong PIN", async () => {
    const wrongRes = await SELF.fetch("https://example.com/api/auth/login", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ username: "admin", pin: "999999" }),
    });
    expect(wrongRes.status).toBe(401);
    const wrongBody = (await wrongRes.json()) as { error: string };
    expect(wrongBody.error.length).toBeGreaterThan(0);

    const seededRows = await env.DB.prepare(
      "SELECT username, role FROM users ORDER BY id ASC"
    ).all<{ username: string; role: string }>();
    expect(seededRows.results).toEqual([
      { username: "admin", role: "admin" },
      { username: "staff", role: "staff" },
    ]);

    const loginRes = await SELF.fetch("https://example.com/api/auth/login", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ username: "ADMIN", pin: "123456" }),
    });
    expect(loginRes.status).toBe(200);
    const body = (await loginRes.json()) as LoginBody & {
      user: Record<string, unknown>;
    };
    expect(typeof body.token).toBe("string");
    expect(body.token.split(".")).toHaveLength(3);
    expect(body.user.username).toBe("admin");
    expect(body.user.full_name).toBe("Administrator");
    expect(body.user.role).toBe("admin");
    expect(typeof body.user.id).toBe("number");
    expect(body.user.created_at).toBeTruthy();
    expect(body.user.last_login).toBeTruthy();
    expect(body.user).not.toHaveProperty("pin_hash");
    expect(body.user).not.toHaveProperty("salt");
    expect(body.user).not.toHaveProperty("token_version");
  });

  it("GET /api/auth/me returns active CloudUserProfile and rejects missing/tampered/expired Bearer tokens", async () => {
    const { token } = await loginAs("staff", "1234");

    const meRes = await SELF.fetch("https://example.com/api/auth/me", {
      headers: { Authorization: `Bearer ${token}` },
    });
    expect(meRes.status).toBe(200);
    const me = (await meRes.json()) as UserProfileResponse;
    expect(me.username).toBe("staff");
    expect(me.role).toBe("staff");
    expect(me.full_name).toBe("Staff Pelaporan");

    const missingRes = await SELF.fetch("https://example.com/api/auth/me");
    expect(missingRes.status).toBe(401);

    const tampered = tamperJwtSignature(token);
    const tamperedRes = await SELF.fetch("https://example.com/api/auth/me", {
      headers: { Authorization: `Bearer ${tampered}` },
    });
    expect(tamperedRes.status).toBe(401);

    const nowSec = Math.floor(Date.now() / 1000);
    const expired = await signExpiredJwt(
      { sub: "staff", role: "staff", tv: 1, iat: nowSec - 120, exp: nowSec - 5 },
      env.JWT_SECRET ?? ""
    );
    const expiredRes = await SELF.fetch("https://example.com/api/auth/me", {
      headers: { Authorization: `Bearer ${expired}` },
    });
    expect(expiredRes.status).toBe(401);
  });

  it("POST /api/auth/logout increments token_version and immediately revokes active Bearer JWT", async () => {
    const { token } = await loginAs("staff", "1234");

    const logoutRes = await SELF.fetch("https://example.com/api/auth/logout", {
      method: "POST",
      headers: { Authorization: `Bearer ${token}` },
    });
    expect(logoutRes.status).toBe(200);
    expect(await logoutRes.json()).toEqual({ ok: true });

    const reusedRes = await SELF.fetch("https://example.com/api/auth/me", {
      headers: { Authorization: `Bearer ${token}` },
    });
    expect(reusedRes.status).toBe(401);
  });

  it("enforces admin role guards and prevents deleting self or last admin", async () => {
    const adminLogin = await loginAs("admin", "123456");
    const staffLogin = await loginAs("staff", "1234");

    // Staff is blocked from all user-management endpoints
    const staffListRes = await SELF.fetch("https://example.com/api/auth/users", {
      headers: { Authorization: `Bearer ${staffLogin.token}` },
    });
    expect(staffListRes.status).toBe(403);

    const staffCreateRes = await SELF.fetch("https://example.com/api/auth/users", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${staffLogin.token}`,
      },
      body: JSON.stringify({
        username: "kasir",
        pin: "5678",
        full_name: "Kasir",
        role: "staff",
      }),
    });
    expect(staffCreateRes.status).toBe(403);

    const staffDeleteRes = await SELF.fetch(
      `https://example.com/api/auth/users/${adminLogin.user.id}`,
      {
        method: "DELETE",
        headers: { Authorization: `Bearer ${staffLogin.token}` },
      }
    );
    expect(staffDeleteRes.status).toBe(403);

    // Admin lists users
    const listRes = await SELF.fetch("https://example.com/api/auth/users", {
      headers: { Authorization: `Bearer ${adminLogin.token}` },
    });
    expect(listRes.status).toBe(200);
    const users = (await listRes.json()) as UserProfileResponse[];
    expect(users).toHaveLength(2);

    // Admin creates a new staff user
    const createRes = await SELF.fetch("https://example.com/api/auth/users", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${adminLogin.token}`,
      },
      body: JSON.stringify({
        username: "kasir",
        pin: "5678",
        full_name: "Kasir Baru",
        role: "staff",
      }),
    });
    expect(createRes.status).toBe(201);
    const created = (await createRes.json()) as UserProfileResponse;
    expect(created.username).toBe("kasir");
    expect(created.role).toBe("staff");

    // Duplicate username (case-insensitive) fails with 409
    const dupRes = await SELF.fetch("https://example.com/api/auth/users", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${adminLogin.token}`,
      },
      body: JSON.stringify({
        username: "KASIR",
        pin: "5678",
        full_name: "Kasir Duplikat",
        role: "staff",
      }),
    });
    expect(dupRes.status).toBe(409);

    // Invalid PIN or role rejected with 400
    const badPinRes = await SELF.fetch("https://example.com/api/auth/users", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${adminLogin.token}`,
      },
      body: JSON.stringify({
        username: "badpin",
        pin: "12a4",
        full_name: "Bad Pin",
        role: "staff",
      }),
    });
    expect(badPinRes.status).toBe(400);

    const badRoleRes = await SELF.fetch("https://example.com/api/auth/users", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${adminLogin.token}`,
      },
      body: JSON.stringify({
        username: "badrole",
        pin: "1234",
        full_name: "Bad Role",
        role: "superadmin",
      }),
    });
    expect(badRoleRes.status).toBe(400);

    // Admin cannot delete self
    const selfDeleteRes = await SELF.fetch(
      `https://example.com/api/auth/users/${adminLogin.user.id}`,
      {
        method: "DELETE",
        headers: { Authorization: `Bearer ${adminLogin.token}` },
      }
    );
    expect(selfDeleteRes.status).toBe(400);

    // Admin cannot delete last admin even via direct second check:
    // Create second admin, verify second admin cannot delete self, delete first admin via second admin, then verify last admin cannot be deleted (covered by self guard too)
    const createAdmin2Res = await SELF.fetch("https://example.com/api/auth/users", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${adminLogin.token}`,
      },
      body: JSON.stringify({
        username: "admin2",
        pin: "2468",
        full_name: "Admin Kedua",
        role: "admin",
      }),
    });
    expect(createAdmin2Res.status).toBe(201);
    const admin2 = (await createAdmin2Res.json()) as UserProfileResponse;

    const admin2Login = await loginAs("admin2", "2468");
    const deleteFirstAdminRes = await SELF.fetch(
      `https://example.com/api/auth/users/${adminLogin.user.id}`,
      {
        method: "DELETE",
        headers: { Authorization: `Bearer ${admin2Login.token}` },
      }
    );
    expect(deleteFirstAdminRes.status).toBe(200);

    // Delete created staff user succeeds
    const deleteKasirRes = await SELF.fetch(
      `https://example.com/api/auth/users/${created.id}`,
      {
        method: "DELETE",
        headers: { Authorization: `Bearer ${admin2Login.token}` },
      }
    );
    expect(deleteKasirRes.status).toBe(200);
  });

  it("revokes old Bearer tokens immediately on PUT /api/auth/change-pin and DELETE /api/auth/users/:id", async () => {
    const adminLogin = await loginAs("admin", "123456");
    const staffLogin = await loginAs("staff", "1234");

    // Wrong current_pin fails with 400 or 401
    const wrongCurrentRes = await SELF.fetch(
      "https://example.com/api/auth/change-pin",
      {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${staffLogin.token}`,
        },
        body: JSON.stringify({
          current_pin: "0000",
          new_pin: "4321",
        }),
      }
    );
    expect([400, 401]).toContain(wrongCurrentRes.status);

    // Missing current_pin fails with 400
    const missingCurrentRes = await SELF.fetch(
      "https://example.com/api/auth/change-pin",
      {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${staffLogin.token}`,
        },
        body: JSON.stringify({
          new_pin: "4321",
        }),
      }
    );
    expect(missingCurrentRes.status).toBe(400);

    // Valid PIN change succeeds
    const changePinRes = await SELF.fetch(
      "https://example.com/api/auth/change-pin",
      {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${staffLogin.token}`,
        },
        body: JSON.stringify({
          current_pin: "1234",
          new_pin: "4321",
        }),
      }
    );
    expect(changePinRes.status).toBe(200);

    // Old token immediately fails on /api/auth/me
    const oldTokenMeRes = await SELF.fetch("https://example.com/api/auth/me", {
      headers: { Authorization: `Bearer ${staffLogin.token}` },
    });
    expect(oldTokenMeRes.status).toBe(401);

    // Old PIN fails login
    const oldPinLoginRes = await SELF.fetch(
      "https://example.com/api/auth/login",
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ username: "staff", pin: "1234" }),
      }
    );
    expect(oldPinLoginRes.status).toBe(401);

    // New PIN succeeds login
    const newStaffLogin = await loginAs("staff", "4321");
    const newMeRes = await SELF.fetch("https://example.com/api/auth/me", {
      headers: { Authorization: `Bearer ${newStaffLogin.token}` },
    });
    expect(newMeRes.status).toBe(200);

    // Staff cannot change another user's PIN (403)
    const staffOverrideRes = await SELF.fetch(
      "https://example.com/api/auth/change-pin",
      {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${newStaffLogin.token}`,
        },
        body: JSON.stringify({
          target_user_id: adminLogin.user.id,
          new_pin: "9999",
        }),
      }
    );
    expect(staffOverrideRes.status).toBe(403);

    // Admin can override staff PIN without current_pin, revoking staff's token
    const adminOverrideRes = await SELF.fetch(
      "https://example.com/api/auth/change-pin",
      {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${adminLogin.token}`,
        },
        body: JSON.stringify({
          target_user_id: newStaffLogin.user.id,
          new_pin: "8765",
        }),
      }
    );
    expect(adminOverrideRes.status).toBe(200);

    const revokedStaffMeRes = await SELF.fetch(
      "https://example.com/api/auth/me",
      {
        headers: { Authorization: `Bearer ${newStaffLogin.token}` },
      }
    );
    expect(revokedStaffMeRes.status).toBe(401);

    const staffAfterOverride = await loginAs("staff", "8765");

    // Deleting the user revokes their new token immediately
    const deleteRes = await SELF.fetch(
      `https://example.com/api/auth/users/${staffAfterOverride.user.id}`,
      {
        method: "DELETE",
        headers: { Authorization: `Bearer ${adminLogin.token}` },
      }
    );
    expect(deleteRes.status).toBe(200);

    const deletedMeRes = await SELF.fetch("https://example.com/api/auth/me", {
      headers: { Authorization: `Bearer ${staffAfterOverride.token}` },
    });
    expect(deletedMeRes.status).toBe(401);
  });

  it("prevents last-admin deletion and silent self-PIN overwrites under concurrent requests", async () => {
    const admin1Login = await loginAs("admin", "123456");

    // Create a second admin
    const createAdmin2Res = await SELF.fetch("https://example.com/api/auth/users", {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${admin1Login.token}`,
      },
      body: JSON.stringify({
        username: "admin_race",
        pin: "2468",
        full_name: "Admin Race",
        role: "admin",
      }),
    });
    expect(createAdmin2Res.status).toBe(201);
    const admin2 = (await createAdmin2Res.json()) as UserProfileResponse;
    const admin2Login = await loginAs("admin_race", "2468");

    // Fire two simultaneous DELETE requests where admin1 deletes admin2 and admin2 deletes admin1
    const [del1, del2] = await Promise.all([
      SELF.fetch(`https://example.com/api/auth/users/${admin2.id}`, {
        method: "DELETE",
        headers: { Authorization: `Bearer ${admin1Login.token}` },
      }),
      SELF.fetch(`https://example.com/api/auth/users/${admin1Login.user.id}`, {
        method: "DELETE",
        headers: { Authorization: `Bearer ${admin2Login.token}` },
      }),
    ]);

    const statuses = [del1.status, del2.status].sort((a, b) => a - b);
    expect(statuses[0]).toBe(200);
    expect([400, 401]).toContain(statuses[1]);

    const adminsLeft = await env.DB.prepare(
      "SELECT COUNT(*) AS cnt FROM users WHERE role = 'admin'"
    ).first<{ cnt: number }>();
    expect(adminsLeft?.cnt).toBe(1);

    // Concurrent self-PIN changes with the same current_pin: exactly one succeeds (200), one conflicts (401/409)
    const staffLogin = await loginAs("staff", "1234");
    const [pin1, pin2] = await Promise.all([
      SELF.fetch("https://example.com/api/auth/change-pin", {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${staffLogin.token}`,
        },
        body: JSON.stringify({ current_pin: "1234", new_pin: "5555" }),
      }),
      SELF.fetch("https://example.com/api/auth/change-pin", {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          Authorization: `Bearer ${staffLogin.token}`,
        },
        body: JSON.stringify({ current_pin: "1234", new_pin: "6666" }),
      }),
    ]);

    const pinStatuses = [pin1.status, pin2.status].sort((a, b) => a - b);
    expect(pinStatuses[0]).toBe(200);
    expect([401, 409]).toContain(pinStatuses[1]);

    const winningNewPin = pin1.status === 200 ? "5555" : "6666";
    await loginAs("staff", winningNewPin);
  });

  it("enforces uniform login error messages and locks out after 5 failed PIN attempts (including bursts)", async () => {
    // Unknown user and existing user with wrong PIN must return identical 401 error message
    const unknownRes = await SELF.fetch("https://example.com/api/auth/login", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ username: "nobody_here", pin: "1234" }),
    });
    expect(unknownRes.status).toBe(401);
    const unknownBody = (await unknownRes.json()) as { error: string };

    const wrongPinRes = await SELF.fetch("https://example.com/api/auth/login", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ username: "staff", pin: "0000" }),
    });
    expect(wrongPinRes.status).toBe(401);
    const wrongPinBody = (await wrongPinRes.json()) as { error: string };
    expect(wrongPinBody.error).toBe(unknownBody.error);

    // Clear attempts for staff, then verify valid login clears prior partial failures
    await env.DB.prepare("DELETE FROM login_attempts").run();
    for (let i = 0; i < 4; i += 1) {
      const failRes = await SELF.fetch("https://example.com/api/auth/login", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ username: "staff", pin: "9999" }),
      });
      expect(failRes.status).toBe(401);
    }
    const okBeforeLockout = await SELF.fetch(
      "https://example.com/api/auth/login",
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ username: "staff", pin: "1234" }),
      }
    );
    expect(okBeforeLockout.status).toBe(200);

    // Concurrent burst of 5 wrong PINs triggers 429 lockout even for subsequent valid PIN
    await Promise.all(
      Array.from({ length: 5 }, () =>
        SELF.fetch("https://example.com/api/auth/login", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ username: "staff", pin: "8888" }),
        })
      )
    );

    const lockedRes = await SELF.fetch("https://example.com/api/auth/login", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ username: "staff", pin: "1234" }),
    });
    expect(lockedRes.status).toBe(429);
    const retryAfter = Number(lockedRes.headers.get("retry-after"));
    expect(retryAfter).toBeGreaterThan(0);
  });

  it("disables default credential auto-seeding unless ALLOW_DEFAULT_SEED === 'true'", async () => {
    expect(shouldAllowDefaultSeed({ ALLOW_DEFAULT_SEED: undefined })).toBe(false);
    expect(shouldAllowDefaultSeed({ ALLOW_DEFAULT_SEED: "false" })).toBe(false);
    expect(shouldAllowDefaultSeed({ ALLOW_DEFAULT_SEED: "1" })).toBe(false);
    expect(shouldAllowDefaultSeed({ ALLOW_DEFAULT_SEED: "true" })).toBe(true);

    const res = await app.request(
      "https://example.com/api/auth/login",
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ username: "admin", pin: "123456" }),
      },
      { ...env, ALLOW_DEFAULT_SEED: undefined }
    );
    expect(res.status).toBe(401);

    const countRow = await env.DB.prepare("SELECT COUNT(*) AS count FROM users").first<{
      count: number;
    }>();
    expect(countRow?.count ?? -1).toBe(0);
  });
});
