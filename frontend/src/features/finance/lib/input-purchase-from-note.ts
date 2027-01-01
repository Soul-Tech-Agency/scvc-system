import { maskNcm } from "@/lib/fiscal-formats";
import { formatDecimalString } from "@/lib/number-text";
import type { QuantityUnit } from "@/lib/units";

import type { InputPurchaseDraft } from "../api/input-purchases";
import { amountText, futureDeliveryText, noteTotalText } from "./purchase-from-note";

export type SuppliesNoteItem = InputPurchaseDraft["items"][number];

export const NOTE_HAS_TICKET = "invoice_has_ticket";
export const NOTE_SALE_HAS_PURCHASE = "invoice_sale_has_purchase";

const QUANTITY_KEYS: Partial<Record<QuantityUnit, keyof SuppliesNoteItem["quantities"]>> = {
  kg: "kilogram",
  L: "liter",
  un: "unit",
};

export function notedQuantity(item: SuppliesNoteItem | undefined, unit: QuantityUnit | null): number | null {
  const key = unit ? QUANTITY_KEYS[unit] : undefined;
  return item && key ? item.quantities[key] : null;
}

export function notedItemText(item: SuppliesNoteItem): string {
  const ncm = item.product === null && item.ncm ? `, NCM ${maskNcm(item.ncm)}` : "";
  return `Na nota: ${item.description}, ${amountText(item)}${ncm}.`;
}

export function notConvertedText(item: SuppliesNoteItem, unit: QuantityUnit): string | undefined {
  if (notedQuantity(item, unit) !== null) return undefined;
  const noted = `${formatDecimalString(item.quantity, { maxDecimals: 4 })} ${item.unit}`;
  return `A nota traz ${noted}. Digite a quantidade em ${unit === "un" ? "unidades" : unit}.`;
}

export function suppliesDifferenceText(note: InputPurchaseDraft["note"], total: number): string | null {
  const difference = noteTotalText(note, total);
  return difference ? `${difference} Confira frete, desconto e impostos.` : null;
}

export function suppliesFutureText(
  draft: Pick<InputPurchaseDraft, "future_delivery">,
  entersWhole: boolean,
): string | null {
  if (draft.future_delivery !== "invoice") return futureDeliveryText(draft);
  const later = "A mercadoria desta nota vem depois, em outras notas.";
  return entersWhole ? `${later} Registrada agora, ela entra inteira no estoque.` : later;
}
