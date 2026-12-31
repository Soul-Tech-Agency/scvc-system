import { formatCount, formatDate } from "@/lib/formatters";
import { reversibleRecord, type Movement } from "@/lib/records/movements";
import { formatQuantity, productUnitSymbol } from "@/lib/units";

import type { InputPurchase, InputPurchaseItem } from "../api/input-purchases";
import type { MovementPage } from "../api/stock";
import { INPUT_DELIVERY_LABELS, REMOVED_PRODUCT_LABEL } from "./labels";

export type InputReceipt = NonNullable<InputPurchase["receipts"]>[number];
export type InputClosing = NonNullable<InputPurchase["closings"]>[number];

export const UNKNOWN_UNIT_TEXT = "(unidade desconhecida)";

export function lineOf(item: Pick<InputPurchaseItem, "line">, index: number): number {
  return item.line ?? index + 1;
}

export function itemNames(items: readonly Pick<InputPurchaseItem, "line" | "product_id" | "product_name">[]): string[] {
  return items.map((item, index) => {
    const name = item.product_name ?? REMOVED_PRODUCT_LABEL;
    const repeated = items.some((other, at) => at !== index && other.product_id === item.product_id);
    return repeated ? `${name}, item ${lineOf(item, index)}` : name;
  });
}

export function quantityText(quantity: number, productUnit: string | null | undefined): string {
  const unit = productUnitSymbol(productUnit);
  return unit ? formatQuantity(quantity, unit) : `${formatCount(quantity)} ${UNKNOWN_UNIT_TEXT}`;
}

export function undoneSentence(
  verb: "Estornada" | "Estornado" | "Encerrado",
  { at, by_name: name, reason }: NonNullable<InputPurchase["undone"]>,
): string {
  return `${verb}${name ? ` por ${name}` : ""} em ${formatDate(at)}${reason ? `: ${reason}` : "."}`;
}

export function closedSentence({ closed_at: at, closed_by_name, reason }: InputClosing): string {
  return undoneSentence("Encerrado", { at, by_name: closed_by_name, reason });
}

export function deliveryLabel(delivery: string | null | undefined): string | null {
  return Object.entries(INPUT_DELIVERY_LABELS).find(([key]) => key === delivery)?.[1] ?? null;
}

export function undoneOf(receipt: InputReceipt, purchase: Pick<InputPurchase, "undone">): InputPurchase["undone"] {
  if (!receipt.undone) return purchase.undone;
  return receipt.undone.reason === null && purchase.undone
    ? { ...receipt.undone, reason: purchase.undone.reason }
    : receipt.undone;
}

function entriesOf(receipt: InputReceipt, movements: MovementPage): Movement[] {
  return movements.data.filter((movement) => movement.kind === "entry" && movement.input_receipt_id === receipt.id);
}

export function receiptEntry(receipt: InputReceipt, movements: MovementPage | undefined): Movement | null {
  if (!movements) return null;
  return entriesOf(receipt, movements).find((entry) => reversibleRecord(entry) === "input_purchase") ?? null;
}

function hasEveryEntry(movements: MovementPage): boolean {
  return movements.data.length >= movements.meta.total;
}

export function awaitsStock(receipt: InputReceipt, movements: MovementPage | undefined): boolean {
  if (!movements || receipt.undone) return false;
  return hasEveryEntry(movements) && entriesOf(receipt, movements).length === 0;
}

export function awaitsAnyReceipt(purchase: InputPurchase | undefined, movements: MovementPage | undefined): boolean {
  if (purchase?.status !== "registered" || purchase.undone || !movements || !hasEveryEntry(movements)) return false;
  return (purchase.receipts ?? []).some((receipt) => !receipt.undone && receiptEntry(receipt, movements) === null);
}
