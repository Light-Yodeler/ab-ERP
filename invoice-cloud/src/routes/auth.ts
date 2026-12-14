import { Hono, type Context } from "hono";
import {
  ensureDefaultUsersSeeded,
  generateSalt,
  hashPin,
  requireAdmin,
  requireAuth,
  shouldAllowDefaultSeed,
  signSessionToken,
  verifyPin,
} from "../auth";
import { nowWita } from "../time";
import {
  AppError,
  type AppVariables,
  type AuthUser,
  type CloudUserProfile,
  type Env,
} from "../types";

interface LoginRow {
  id: number;
  username: string;
  pin_hash: string;
  salt: string;
  full_name: string;
  role: "admin" | "staff";
  token_version: number;
  created_at: string | null;
  last_login: string | null;
}

const LOGIN_WINDOW_SECONDS = 900;
const LOGIN_LOCKOUT_SECONDS = 900;
const MAX_USER_FAILED_ATTEMPTS = 5;
const MAX_IP_FAILED_ATTEMPTS = 20;
const DUMMY_SALT = "00000000000000000000000000000000";
const DUMMY_HASH = "0".repeat(128);
const INVALID_CREDENTIALS_MSG = "Username atau PIN yang Anda masukkan salah.";

interface LoginScope {
  key: string;
  max: number;
}

const authRoutes = new Hono<{ Bindings: Env; Variables: AppVariables }>();

function getLoginScopes(c: Context, username: string): LoginScope[] {
  const scopes: LoginScope[] = [
    { key: `user:${username.toLowerCase()}`, max: MAX_USER_FAILED_ATTEMPTS },
  ];
  const cfIp = c.req.header("CF-Connecting-IP")?.trim();
  const xffFirst = c.req
    .header("X-Forwarded-For")
    ?.split(",")[0]
    ?.trim();
  const clientIp = cfIp || xffFirst;
  if (clientIp && clientIp.length <= 128) {
    scopes.push({ key: `ip:${clientIp}`, max: MAX_IP_FAILED_ATTEMPTS });
  }
  return scopes;
}

async function checkLoginLockout(
  c: Context,
  db: D1Database,
  scopes: LoginScope[],
  nowSec: number
): Promise<void> {
  if (scopes.length === 0) return;
  const placeholders = scopes.map((_, idx) => `?${idx + 1}`).join(", ");
  const rows = await db
    .prepare(
      `SELECT scope_key, locked_until FROM login_attempts WHERE scope_key IN (${placeholders})`
    )
    .bind(...scopes.map((s) => s.key))
    .all<{ scope_key: string; locked_until: number }>();

  let maxLockedUntil = 0;
  for (const r of rows.results) {
    if (r.locked_until > maxLockedUntil) {
      maxLockedUntil = r.locked_until;
    }
  }
  if (maxLockedUntil > nowSec) {
    const remaining = Math.max(1, maxLockedUntil - nowSec);
    c.header("Retry-After", String(remaining));
    throw new AppError(
      429,
      "Terlalu banyak percobaan login gagal. Coba lagi dalam beberapa menit."
    );
  }
}

async function recordLoginFailure(
  db: D1Database,
  scopes: LoginScope[],
  nowSec: number
): Promise<void> {
  if (scopes.length === 0) return;
  const stmts = scopes.map((scope) =>
    db
      .prepare(
        `INSERT INTO login_attempts (scope_key, failed_count, first_failed_at, locked_until)
         VALUES (?1, 1, ?2, 0)
         ON CONFLICT(scope_key) DO UPDATE SET
           failed_count = CASE
             WHEN (?2 - login_attempts.first_failed_at) > ?3 THEN 1
             ELSE login_attempts.failed_count + 1
           END,
           first_failed_at = CASE
             WHEN (?2 - login_attempts.first_failed_at) > ?3 THEN ?2
             ELSE login_attempts.first_failed_at
           END,
           locked_until = CASE
             WHEN (
               CASE
                 WHEN (?2 - login_attempts.first_failed_at) > ?3 THEN 1
                 ELSE login_attempts.failed_count + 1
               END
             ) >= ?4 THEN ?2 + ?5
             ELSE login_attempts.locked_until
           END`
      )
      .bind(
        scope.key,
        nowSec,
        LOGIN_WINDOW_SECONDS,
        scope.max,
        LOGIN_LOCKOUT_SECONDS
      )
  );
  await db.batch(stmts);
}

async function clearUserLoginFailures(
  db: D1Database,
  username: string
): Promise<void> {
  await db
    .prepare("DELETE FROM login_attempts WHERE scope_key = ?1")
    .bind(`user:${username.toLowerCase()}`)
    .run();
}

async function parseJsonBody<T>(c: Context): Promise<T> {
  try {
    return (await c.req.json()) as T;
  } catch {
    throw new AppError(400, "Format JSON request tidak valid.");
  }
}

function validatePin(pin: unknown, label: string): string {
  if (typeof pin !== "string" || !/^\d{4,8}$/.test(pin)) {
    throw new AppError(400, `${label} harus berupa 4 hingga 8 digit angka.`);
  }
  return pin;
}

function toUserProfile(user: AuthUser | LoginRow): CloudUserProfile {
  return {
    id: user.id,
    username: user.username,
    full_name: user.full_name,
    role: user.role,
    created_at: user.created_at,
    last_login: user.last_login,
  };
}

authRoutes.post("/login", async (c) => {
  const body = await parseJsonBody<{ username?: unknown; pin?: unknown }>(c);
  const username =
    typeof body.username === "string" ? body.username.trim() : "";
  const pin = typeof body.pin === "string" ? body.pin : "";

  if (!username) {
    throw new AppError(400, "Username harus diisi.");
  }
  if (!pin) {
    throw new AppError(400, "PIN harus diisi.");
  }

  const nowSec = Math.floor(Date.now() / 1000);
  const scopes = getLoginScopes(c, username);
  await checkLoginLockout(c, c.env.DB, scopes, nowSec);

  if (shouldAllowDefaultSeed(c.env)) {
    await ensureDefaultUsersSeeded(c.env.DB);
  }

  const row = await c.env.DB.prepare(
    "SELECT id, username, pin_hash, salt, full_name, role, token_version, created_at, last_login FROM users WHERE username = ?1"
  )
    .bind(username)
    .first<LoginRow>();

  if (!row) {
    await verifyPin(pin, DUMMY_SALT, DUMMY_HASH);
    await recordLoginFailure(c.env.DB, scopes, nowSec);
    throw new AppError(401, INVALID_CREDENTIALS_MSG);
  }

  const valid = await verifyPin(pin, row.salt, row.pin_hash);
  if (!valid) {
    await recordLoginFailure(c.env.DB, scopes, nowSec);
    throw new AppError(401, INVALID_CREDENTIALS_MSG);
  }

  const loginTime = nowWita();
  const loginUpdateRes = await c.env.DB.prepare(
    "UPDATE users SET last_login = ?1 WHERE id = ?2"
  )
    .bind(loginTime, row.id)
    .run();

  if ((loginUpdateRes.meta.changes ?? 0) === 0) {
    throw new AppError(401, INVALID_CREDENTIALS_MSG);
  }

  await clearUserLoginFailures(c.env.DB, row.username);

  const token = await signSessionToken(
    {
      username: row.username,
      role: row.role,
      token_version: row.token_version,
    },
    c.env.JWT_SECRET
  );

  return c.json({
    token,
    user: {
      ...toUserProfile(row),
      last_login: loginTime,
    },
  });
});

authRoutes.get("/me", requireAuth, (c) => {
  return c.json(toUserProfile(c.get("user")));
});

authRoutes.post("/logout", requireAuth, async (c) => {
  const caller = c.get("user");
  await c.env.DB.prepare(
    "UPDATE users SET token_version = token_version + 1 WHERE id = ?1"
  )
    .bind(caller.id)
    .run();
  return c.json({ ok: true });
});

authRoutes.put("/change-pin", requireAuth, async (c) => {
  const caller = c.get("user");
  const body = await parseJsonBody<{
    target_user_id?: unknown;
    current_pin?: unknown;
    new_pin?: unknown;
  }>(c);

  const newPin = validatePin(body.new_pin, "PIN baru");

  let targetId = caller.id;
  if (body.target_user_id !== undefined && body.target_user_id !== null) {
    if (
      typeof body.target_user_id !== "number" ||
      !Number.isInteger(body.target_user_id) ||
      body.target_user_id <= 0
    ) {
      throw new AppError(400, "ID pengguna tujuan tidak valid.");
    }
    targetId = body.target_user_id;
  }

  if (targetId !== caller.id && caller.role !== "admin") {
    throw new AppError(
      403,
      "Akses ditolak: Anda hanya dapat mengubah PIN akun Anda sendiri."
    );
  }

  const isAdminOverride = caller.role === "admin" && targetId !== caller.id;
  let expectedTokenVersion: number | null = null;

  if (!isAdminOverride) {
    const targetRow = await c.env.DB.prepare(
      "SELECT pin_hash, salt, token_version FROM users WHERE id = ?1"
    )
      .bind(targetId)
      .first<{ pin_hash: string; salt: string; token_version: number }>();

    if (!targetRow) {
      throw new AppError(404, "Pengguna tidak ditemukan.");
    }

    if (typeof body.current_pin !== "string" || body.current_pin.length === 0) {
      throw new AppError(400, "PIN lama harus diisi.");
    }

    const matches = await verifyPin(
      body.current_pin,
      targetRow.salt,
      targetRow.pin_hash
    );
    if (!matches) {
      throw new AppError(401, "PIN lama Anda tidak sesuai.");
    }
    expectedTokenVersion = targetRow.token_version;
  }

  const newSalt = generateSalt();
  const newHash = await hashPin(newPin, newSalt);

  if (expectedTokenVersion !== null) {
    const updateRes = await c.env.DB.prepare(
      "UPDATE users SET pin_hash = ?1, salt = ?2, token_version = token_version + 1 WHERE id = ?3 AND token_version = ?4"
    )
      .bind(newHash, newSalt, targetId, expectedTokenVersion)
      .run();

    if ((updateRes.meta.changes ?? 0) === 0) {
      throw new AppError(
        409,
        "PIN atau sesi pengguna telah berubah secara bersamaan. Silakan masuk kembali dan coba lagi."
      );
    }
  } else {
    const updateRes = await c.env.DB.prepare(
      "UPDATE users SET pin_hash = ?1, salt = ?2, token_version = token_version + 1 WHERE id = ?3"
    )
      .bind(newHash, newSalt, targetId)
      .run();

    if ((updateRes.meta.changes ?? 0) === 0) {
      throw new AppError(404, "Pengguna tidak ditemukan.");
    }
  }

  return c.json({ ok: true });
});

authRoutes.get("/users", requireAuth, requireAdmin, async (c) => {
  const result = await c.env.DB.prepare(
    "SELECT id, username, full_name, role, created_at, last_login FROM users ORDER BY id ASC"
  ).all<CloudUserProfile>();

  return c.json(result.results);
});

authRoutes.post("/users", requireAuth, requireAdmin, async (c) => {
  const body = await parseJsonBody<{
    username?: unknown;
    pin?: unknown;
    full_name?: unknown;
    role?: unknown;
  }>(c);

  const username =
    typeof body.username === "string" ? body.username.trim() : "";
  const fullName =
    typeof body.full_name === "string" ? body.full_name.trim() : "";
  const role = body.role;

  if (!username) {
    throw new AppError(400, "Username harus diisi.");
  }
  if (!fullName) {
    throw new AppError(400, "Nama lengkap harus diisi.");
  }
  if (role !== "admin" && role !== "staff") {
    throw new AppError(400, "Peran tidak valid. Harus 'admin' atau 'staff'.");
  }
  const pin = validatePin(body.pin, "PIN");

  const salt = generateSalt();
  const pinHash = await hashPin(pin, salt);
  const createdAt = nowWita();

  let created: CloudUserProfile | null;
  try {
    created = await c.env.DB.prepare(
      "INSERT INTO users (username, pin_hash, salt, full_name, role, token_version, created_at) VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6) RETURNING id, username, full_name, role, created_at, last_login"
    )
      .bind(username, pinHash, salt, fullName, role, createdAt)
      .first<CloudUserProfile>();
  } catch (err) {
    const message = err instanceof Error ? err.message : String(err);
    if (message.includes("UNIQUE")) {
      throw new AppError(409, "Username sudah digunakan.");
    }
    throw err;
  }

  if (!created) {
    throw new AppError(500, "Gagal menyimpan pengguna baru.");
  }

  return c.json(created, 201);
});

authRoutes.delete("/users/:id", requireAuth, requireAdmin, async (c) => {
  const caller = c.get("user");
  const rawId = c.req.param("id");
  if (!/^\d+$/.test(rawId)) {
    throw new AppError(400, "ID pengguna tidak valid.");
  }
  const targetId = Number(rawId);
  if (!Number.isSafeInteger(targetId) || targetId <= 0) {
    throw new AppError(400, "ID pengguna tidak valid.");
  }

  if (targetId === caller.id) {
    throw new AppError(
      400,
      "Anda tidak dapat menghapus akun Anda sendiri saat sedang masuk."
    );
  }

  const delRes = await c.env.DB.prepare(
    `DELETE FROM users
     WHERE id = ?1
       AND (
         role != 'admin'
         OR (SELECT COUNT(*) FROM users WHERE role = 'admin') > 1
       )`
  )
    .bind(targetId)
    .run();

  if ((delRes.meta.changes ?? 0) === 0) {
    const stillExists = await c.env.DB.prepare(
      "SELECT id FROM users WHERE id = ?1"
    )
      .bind(targetId)
      .first<{ id: number }>();
    if (stillExists) {
      throw new AppError(
        400,
        "Tidak dapat menghapus admin terakhir pada sistem."
      );
    }
    throw new AppError(404, "Pengguna tidak ditemukan.");
  }

  return c.json({ ok: true });
});

export default authRoutes;
