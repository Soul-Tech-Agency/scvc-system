import { maskNcm } from "@/lib/fiscal-formats";
import { formatDecimalString } from "@/lib/number-text";
import type { QuantityUnit } from "@/lib/units";

import type { InputPurchaseDraft } from "../api/input-purchases";
import { amountText, futureDeliveryText, noteTotalText } from "./purchase-from-note";

export type SuppliesNoteItem = InputPurchaseDraft["items"][number];

export const NOTE_HAS_TICKET = "invoice_has_ticket";
export const NOTE_SALE_HAS_PURCHASE = "invoice_sale_has_purchase";

export const SALE_TRIPS_TEXTS = {
  title: "Parte desta venda já está em uma compra",
  opening:
    "Esta é a nota da venda inteira, e parte dela já está em uma compra. Se você registrar a venda inteira, essa parte conta duas vezes.",
  advice:
    "Não ligue esta nota a uma compra de entrega: ela é só uma parte da venda. Para nada entrar duas vezes, registre cada entrega que falta pela nota dela, ou registre a venda inteira só depois que as compras de entrega forem estornadas. Se uma delas já foi desfeita e a conta continua, estorne também a baixa dessa conta.",
  alsoSameAmount: "Este parceiro também tem um registro com o valor da nota ou desta compra, perto da data da nota:",
};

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
