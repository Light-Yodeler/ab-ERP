import { Hono } from "hono";
import authRoutes from "./routes/auth";
import {
  banksRoutes,
  catalogRoutes,
  holdsRoutes,
  settingsRoutes,
} from "./routes/auxiliary";
import invoiceRoutes from "./routes/invoices";
import migrationRoutes from "./routes/migration";
import { AppError, type AppVariables, type Env } from "./types";

const SERVICE_NAME = "anda-invoice-cloud";
const SERVICE_VERSION = "1.0.0";

const app = new Hono<{ Bindings: Env; Variables: AppVariables }>();

app.use("*", async (c, next) => {
  await next();
  c.header("X-Content-Type-Options", "nosniff");
  c.header("X-Frame-Options", "DENY");
  c.header("Referrer-Policy", "no-referrer");
  c.header("Cache-Control", "no-store");
});

app.get("/api/health", async (c) => {
  await c.env.DB.prepare("SELECT 1 AS ok").first();
  return c.json({
    ok: true,
    service: SERVICE_NAME,
    version: SERVICE_VERSION,
  });
});

app.route("/api/auth", authRoutes);
app.route("/api/invoices", invoiceRoutes);
app.route("/api/holds", holdsRoutes);
app.route("/api/catalog", catalogRoutes);
app.route("/api/banks", banksRoutes);
app.route("/api/settings", settingsRoutes);
app.route("/api/migration", migrationRoutes);

app.notFound((c) => {
  return c.json({ error: "Endpoint tidak ditemukan." }, 404);
});

app.onError((err, c) => {
  if (err instanceof AppError) {
    if (err.status >= 500) {
      console.error(
        JSON.stringify({
          level: "error",
          message: err.message,
          status: err.status,
          method: c.req.method,
          path: c.req.path,
        })
      );
    }
    return c.json({ error: err.message }, err.status);
  }

  console.error(
    JSON.stringify({
      level: "error",
      message: err instanceof Error ? err.message : String(err),
      method: c.req.method,
      path: c.req.path,
    })
  );
  return c.json({ error: "Terjadi kesalahan internal server." }, 500);
});

export default app satisfies ExportedHandler<Env>;
