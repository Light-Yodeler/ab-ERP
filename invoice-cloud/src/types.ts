import type { ContentfulStatusCode } from "hono/utils/http-status";

export interface Env extends Cloudflare.Env {
  JWT_SECRET: string;
  ALLOW_DEFAULT_SEED?: string;
}

export interface CloudUserProfile {
  id: number;
  username: string;
  full_name: string;
  role: "admin" | "staff";
  created_at: string | null;
  last_login: string | null;
}

export interface AuthUser extends CloudUserProfile {
  token_version: number;
}

export type AppVariables = {
  user: AuthUser;
};

export class AppError extends Error {
  readonly status: ContentfulStatusCode;

  constructor(status: ContentfulStatusCode, message: string) {
    super(message);
    this.name = "AppError";
    this.status = status;
  }
}
