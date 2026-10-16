import { periodRange } from "@/lib/period";

export function monthOf(date: string): { from: string; to: string } {
  const { start, end } = periodRange({ preset: "mes", from: null, to: null }, date);
  return { from: start ?? date, to: end ?? date };
}

export function monthPeriodQuery(date: string, today: string): string {
  const month = monthOf(date);
  if (month.from === monthOf(today).from) return "";
  return `periodo=personalizado&de=${month.from}&ate=${month.to}`;
}
