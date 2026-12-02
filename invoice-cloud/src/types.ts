import type { ContentfulStatusCode } from "hono/utils/http-status";

export interface Env extends Cloudflare.Env {
  JWT_SECRET: string;
}

export interface AuthUser {
  id: number;
  username: string;
  full_name: string;
  role: "admin" | "staff";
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
