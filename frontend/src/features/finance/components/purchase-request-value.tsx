"use client";

import { TextLink } from "@/components/shared/text-link";
import { useCan } from "@/lib/account/active-company-context";

import { purchaseRequestPath } from "../lib/paths";

export const PURCHASE_REQUEST_TEXTS = {
  label: "Pedido de compra",
  missing: "Pedido não encontrado",
  see: "Ver pedido",
  expense: "Esta conta é a despesa do pedido. Se ela for removida, o pedido volta para “Falta lançar”.",
  undone: (number: string) => `O pedido ${number} volta para “Falta lançar”.`,
};

export function requestExpenseNotice(number: string, totalLocked: boolean): string {
  const notice = `Esta conta é a despesa do pedido ${number}.`;
  return totalLocked ? notice : `${notice} Se você mudar o valor total, o pedido passa a mostrar o novo valor.`;
}

export function PurchaseRequestValue({ id, number }: { id: string; number: string | null }) {
  const canRead = useCan("purchase_request:read");
  if (number === null) return <>{PURCHASE_REQUEST_TEXTS.missing}</>;
  const label = `Pedido ${number}`;
  return canRead ? <TextLink href={purchaseRequestPath(id)}>{label}</TextLink> : <>{label}</>;
}
