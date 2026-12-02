import { applyD1Migrations, env } from "cloudflare:test";

if (env.TEST_MIGRATIONS) {
  await applyD1Migrations(env.DB, env.TEST_MIGRATIONS);
}
