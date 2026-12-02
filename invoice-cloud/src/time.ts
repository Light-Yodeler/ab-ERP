const WITA_OFFSET_MS = 8 * 3600 * 1000;

function pad2(n: number): string {
  return n.toString().padStart(2, "0");
}

/**
 * Formats a timestamp in WITA (UTC+8) as `YYYY-MM-DD HH:MM:SS`.
 */
export function nowWita(nowMs: number = Date.now()): string {
  const d = new Date(nowMs + WITA_OFFSET_MS);
  const year = d.getUTCFullYear();
  const month = pad2(d.getUTCMonth() + 1);
  const day = pad2(d.getUTCDate());
  const hour = pad2(d.getUTCHours());
  const minute = pad2(d.getUTCMinutes());
  const second = pad2(d.getUTCSeconds());
  return `${year}-${month}-${day} ${hour}:${minute}:${second}`;
}

/**
 * Validates a strict calendar date formatted as `YYYY-MM-DD`.
 */
export function isValidIsoDate(raw: string): boolean {
  const trimmed = raw.trim();
  if (!/^\d{4}-\d{2}-\d{2}$/.test(trimmed)) {
    return false;
  }
  const [yStr, mStr, dStr] = trimmed.split("-");
  const y = Number(yStr);
  const m = Number(mStr);
  const d = Number(dStr);
  const dt = new Date(Date.UTC(y, m - 1, d));
  return (
    dt.getUTCFullYear() === y &&
    dt.getUTCMonth() === m - 1 &&
    dt.getUTCDate() === d
  );
}
