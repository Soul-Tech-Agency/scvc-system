import type { SettlementDocumentInfo, TitleDocumentInfo, TitleIndicators } from "../api/types";

function record(value: unknown): Record<string, unknown> {
  return typeof value === "object" && value !== null ? (value as Record<string, unknown>) : {};
}

function flag(value: unknown): boolean {
  return value === true;
}

function count(value: unknown): number | null {
  return typeof value === "number" ? value : null;
}

export const NO_INDICATORS: TitleIndicators = {
  missing_receipt: false,
  missing_invoice: false,
  receipt_mismatch: false,
};

/** The document fields of a title are not in schema.ts yet: read them defensively. */
export function documentInfoOf(title: unknown): TitleDocumentInfo {
  const source = record(title);
  const indicators = record(source.indicators);
  return {
    indicators: {
      missing_receipt: flag(indicators.missing_receipt),
      missing_invoice: flag(indicators.missing_invoice),
      receipt_mismatch: flag(indicators.receipt_mismatch),
    },
    documents_count: count(source.documents_count),
    documents_restricted: flag(source.documents_restricted),
    payroll: flag(source.payroll),
  };
}

export function settlementInfoOf(settlement: unknown): SettlementDocumentInfo {
  const source = record(settlement);
  return { documents_count: count(source.documents_count), receipt_missing: flag(source.receipt_missing) };
}

export function missingReceiptCount(settlements: readonly unknown[]): number | null {
  const withInfo = settlements.filter((settlement) => "receipt_missing" in record(settlement));
  if (withInfo.length === 0) return null;
  return withInfo.filter((settlement) => settlementInfoOf(settlement).receipt_missing).length;
}
