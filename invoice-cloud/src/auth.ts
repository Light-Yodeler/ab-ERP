import type { MiddlewareHandler } from "hono";
import { nowWita } from "./time";
import { AppError, type AppVariables, type Env } from "./types";

const PBKDF2_ITERATIONS = 10_000;
const PBKDF2_BITS = 512;
const SESSION_TTL_SECONDS = 2_592_000; // 30 days

const textEncoder = new TextEncoder();
const textDecoder = new TextDecoder();

export interface TokenPayload {
  sub: string;
  role: "admin" | "staff";
  tv: number;
  iat: number;
  exp: number;
}

interface UserAuthRow {
  id: number;
  username: string;
  full_name: string;
  role: "admin" | "staff";
  token_version: number;
  created_at: string | null;
  last_login: string | null;
}

function bytesToHex(bytes: Uint8Array): string {
  let out = "";
  for (const byte of bytes) {
    out += byte.toString(16).padStart(2, "0");
  }
  return out;
}

function base64UrlEncode(bytes: Uint8Array): string {
  let binary = "";
  for (const byte of bytes) {
    binary += String.fromCharCode(byte);
  }
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function base64UrlDecode(input: string): Uint8Array {
  if (!/^[A-Za-z0-9_-]+$/.test(input)) {
    throw new AppError(401, "Token autentikasi tidak valid.");
  }
  const padded = input + "=".repeat((4 - (input.length % 4)) % 4);
  const base64 = padded.replace(/-/g, "+").replace(/_/g, "/");
  let binary: string;
  try {
    binary = atob(base64);
  } catch {
    throw new AppError(401, "Token autentikasi tidak valid.");
  }
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) {
    bytes[i] = binary.charCodeAt(i);
  }
  if (base64UrlEncode(bytes) !== input) {
    throw new AppError(401, "Token autentikasi tidak valid.");
  }
  return bytes;
}

function requireJwtSecret(secret: string | undefined): string {
  if (typeof secret !== "string" || secret.trim().length === 0) {
    console.error(
      JSON.stringify({
        level: "error",
        message: "Missing or empty JWT_SECRET binding",
      })
    );
    throw new AppError(500, "Konfigurasi JWT_SECRET server belum diatur.");
  }
  return secret;
}

async function importHmacKey(
  secret: string,
  usages: ("sign" | "verify")[]
): Promise<CryptoKey> {
  return crypto.subtle.importKey(
    "raw",
    textEncoder.encode(secret),
    { name: "HMAC", hash: "SHA-256" },
    false,
    usages
  );
}

/**
 * Generates a 16-byte random salt encoded as 32 lowercase hex characters.
 */
export function generateSalt(): string {
  const bytes = new Uint8Array(16);
  crypto.getRandomValues(bytes);
  return bytesToHex(bytes);
}

/**
 * Hashes a PIN using PBKDF2-HMAC-SHA512 (10,000 iterations, 64-byte output, UTF-8 salt)
 * matching `src-tauri/src/auth.rs`.
 */
export async function hashPin(pin: string, salt: string): Promise<string> {
  const keyMaterial = await crypto.subtle.importKey(
    "raw",
    textEncoder.encode(pin),
    "PBKDF2",
    false,
    ["deriveBits"]
  );
  const derivedBits = await crypto.subtle.deriveBits(
    {
      name: "PBKDF2",
      hash: "SHA-512",
      salt: textEncoder.encode(salt),
      iterations: PBKDF2_ITERATIONS,
    },
    keyMaterial,
    PBKDF2_BITS
  );
  return bytesToHex(new Uint8Array(derivedBits));
}

/**
 * Verifies a PIN against a stored salt and hex hash in constant time.
 */
export async function verifyPin(
  pin: string,
  salt: string,
  expectedHash: string
): Promise<boolean> {
  const computed = await hashPin(pin, salt);
  const [computedDigest, expectedDigest] = await Promise.all([
    crypto.subtle.digest("SHA-256", textEncoder.encode(computed)),
    crypto.subtle.digest("SHA-256", textEncoder.encode(expectedHash)),
  ]);
  return crypto.subtle.timingSafeEqual(computedDigest, expectedDigest);
}

/**
 * Signs an HMAC-SHA256 JWT session token valid for 30 days.
 */
export async function signSessionToken(
  user: { username: string; role: "admin" | "staff"; token_version: number },
  secret: string
): Promise<string> {
  const validatedSecret = requireJwtSecret(secret);
  const iat = Math.floor(Date.now() / 1000);
  const exp = iat + SESSION_TTL_SECONDS;
  const headerSegment = base64UrlEncode(
    textEncoder.encode(JSON.stringify({ alg: "HS256", typ: "JWT" }))
  );
  const payload: TokenPayload = {
    sub: user.username,
    role: user.role,
    tv: user.token_version,
    iat,
    exp,
  };
  const payloadSegment = base64UrlEncode(
    textEncoder.encode(JSON.stringify(payload))
  );
  const signingInput = `${headerSegment}.${payloadSegment}`;
  const key = await importHmacKey(validatedSecret, ["sign"]);
  const signature = await crypto.subtle.sign(
    "HMAC",
    key,
    textEncoder.encode(signingInput)
  );
  return `${signingInput}.${base64UrlEncode(new Uint8Array(signature))}`;
}

/**
 * Verifies an HMAC-SHA256 session token's signature, schema, and expiration.
 */
export async function verifySessionToken(
  token: string,
  secret: string
): Promise<TokenPayload> {
  const validatedSecret = requireJwtSecret(secret);
  const parts = token.split(".");
  if (parts.length !== 3 || parts.some((p) => p.length === 0)) {
    throw new AppError(401, "Token autentikasi tidak valid.");
  }

  const [headerSegment, payloadSegment, signatureSegment] = parts;
  const headerBytes = base64UrlDecode(headerSegment);
  let header: { alg?: unknown; typ?: unknown };
  try {
    header = JSON.parse(textDecoder.decode(headerBytes)) as {
      alg?: unknown;
      typ?: unknown;
    };
  } catch {
    throw new AppError(401, "Token autentikasi tidak valid.");
  }

  if (header.alg !== "HS256" || header.typ !== "JWT") {
    throw new AppError(401, "Token autentikasi tidak valid.");
  }

  const signatureBytes = base64UrlDecode(signatureSegment);
  const signingInputBytes = textEncoder.encode(
    `${headerSegment}.${payloadSegment}`
  );
  const key = await importHmacKey(validatedSecret, ["verify"]);
  const signatureValid = await crypto.subtle.verify(
    "HMAC",
    key,
    signatureBytes,
    signingInputBytes
  );
  if (!signatureValid) {
    throw new AppError(401, "Token autentikasi tidak valid.");
  }

  const payloadBytes = base64UrlDecode(payloadSegment);
  let parsed: Partial<TokenPayload>;
  try {
    parsed = JSON.parse(textDecoder.decode(payloadBytes)) as Partial<TokenPayload>;
  } catch {
    throw new AppError(401, "Token autentikasi tidak valid.");
  }

  if (
    typeof parsed.sub !== "string" ||
    parsed.sub.length === 0 ||
    (parsed.role !== "admin" && parsed.role !== "staff") ||
    typeof parsed.tv !== "number" ||
    !Number.isInteger(parsed.tv) ||
    typeof parsed.iat !== "number" ||
    !Number.isFinite(parsed.iat) ||
    typeof parsed.exp !== "number" ||
    !Number.isFinite(parsed.exp)
  ) {
    throw new AppError(401, "Token autentikasi tidak valid.");
  }

  const nowSec = Math.floor(Date.now() / 1000);
  if (parsed.exp <= nowSec) {
    throw new AppError(401, "Sesi telah berakhir. Silakan masuk kembali.");
  }

  return parsed as TokenPayload;
}

/**
 * Default credential seeding is opt-in (`ALLOW_DEFAULT_SEED === "true"`) so production
 * deployments stay fail-closed unless an operator explicitly enables initial bootstrapping.
 */
export function shouldAllowDefaultSeed(
  env: Pick<Env, "ALLOW_DEFAULT_SEED">
): boolean {
  return env.ALLOW_DEFAULT_SEED === "true";
}

/**
 * Seeds default `admin` (PIN 123456) and `staff` (PIN 1234) accounts when `users` is empty.
 */
export async function ensureDefaultUsersSeeded(db: D1Database): Promise<void> {
  const countRow = await db
    .prepare("SELECT COUNT(*) AS count FROM users")
    .first<{ count: number }>();

  if ((countRow?.count ?? 0) > 0) {
    return;
  }

  const adminSalt = generateSalt();
  const staffSalt = generateSalt();
  const [adminHash, staffHash] = await Promise.all([
    hashPin("123456", adminSalt),
    hashPin("1234", staffSalt),
  ]);
  const createdAt = nowWita();

  await db.batch([
    db
      .prepare(
        "INSERT OR IGNORE INTO users (username, pin_hash, salt, full_name, role, token_version, created_at) VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6)"
      )
      .bind("admin", adminHash, adminSalt, "Administrator", "admin", createdAt),
    db
      .prepare(
        "INSERT OR IGNORE INTO users (username, pin_hash, salt, full_name, role, token_version, created_at) VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6)"
      )
      .bind("staff", staffHash, staffSalt, "Staff Pelaporan", "staff", createdAt),
  ]);
}

/**
 * Authenticates Bearer JWT tokens and verifies live `token_version` against D1.
 */
export const requireAuth: MiddlewareHandler<{
  Bindings: Env;
  Variables: AppVariables;
}> = async (c, next) => {
  const authHeader = c.req.header("Authorization");
  const match = authHeader?.match(/^Bearer\s+(.+)$/i);
  const token = match?.[1]?.trim();
  if (!token) {
    throw new AppError(401, "Token autentikasi diperlukan.");
  }

  const payload = await verifySessionToken(token, c.env.JWT_SECRET);
  const userRow = await c.env.DB.prepare(
    "SELECT id, username, full_name, role, token_version, created_at, last_login FROM users WHERE username = ?1"
  )
    .bind(payload.sub)
    .first<UserAuthRow>();

  if (!userRow) {
    throw new AppError(401, "Sesi tidak valid atau pengguna sudah dihapus.");
  }

  if (userRow.token_version !== payload.tv || userRow.role !== payload.role) {
    throw new AppError(401, "Sesi telah dicabut. Silakan masuk kembali.");
  }

  c.set("user", userRow);
  await next();
};

/**
 * Ensures the authenticated user has the `admin` role.
 */
export const requireAdmin: MiddlewareHandler<{
  Bindings: Env;
  Variables: AppVariables;
}> = async (c, next) => {
  const user = c.get("user");
  if (!user) {
    throw new AppError(401, "Token autentikasi diperlukan.");
  }
  if (user.role !== "admin") {
    throw new AppError(403, "Akses ditolak. Hanya admin yang diizinkan.");
  }
  await next();
};
