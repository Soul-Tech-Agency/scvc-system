function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

export function serverTimeOf(body: unknown): string | null {
  if (!isRecord(body) || !isRecord(body.meta)) return null;
  const time = body.meta.server_time;
  if (typeof time !== "string" || Number.isNaN(Date.parse(time))) return null;
  return time;
}

export function minutesBetween(from: string, to: string): number {
  return Math.floor((Date.parse(to) - Date.parse(from)) / 60_000);
}
