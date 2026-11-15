import { formatYearMonth } from "@/lib/month";

export function competenceDate(month: string): string {
  return `${month}-01`;
}

export function monthOf(date: string): string {
  return date.slice(0, 7);
}

export function formatCompetence(date: string | null | undefined): string {
  return date ? formatYearMonth(monthOf(date)) : "";
}
