import { formatDate } from "@/lib/formatters";
import { formatYearMonth } from "@/lib/month";
import { permissionLabel } from "@/lib/permissions";
import { isGrain } from "@/lib/product-categories";
import { harvestText } from "@/lib/records/harvests";
import { formatQuantity, productUnitSymbol } from "@/lib/units";

import type { EntryReversal, EntryReversalBlocker, EntryReversalUse } from "../api/entry-reversal";
import { OWN_STOCK_LABEL, missingStockText, ticketHref } from "./labels";

export const SEE_UNDO_LABEL = "Ver o que acontece se desfizer";
export const UNDO_ENTRY_LEAD = "Você vai desfazer só a entrada. A compra e o pagamento não são desfeitos.";
export const CALCULATING_UNDO = "Calculando o que vai acontecer…";
export const PREVIEW_FAILED = "Não foi possível calcular o que vai acontecer.";
export const ENTRY_GONE = "Este lançamento já foi desfeito ou mudou.";
export const USES_HEADING = "Saídas deste saldo depois da entrada (nada disto é desfeito)";
export const NO_USES = "Nenhuma saída deste saldo depois desta entrada.";
export const USES_HIDDEN = `Só quem tem a permissão “${permissionLabel("movement:read")}” vê onde a entrada foi usada.`;

export const USE_KIND_LABELS: Readonly<Record<EntryReversalUse["kind"], string>> = {
  purchase: "Compra",
  withdrawal: "Retirada",
  sale: "Venda",
  transfer: "Transferência",
  loss: "Perda",
  adjustment: "Ajuste",
};

export function undoEntryHref(ticketId: string): string {
  return `${ticketHref(ticketId)}/desfazer`;
}

export function entryAmount({ category, unit }: Pick<EntryReversal, "category" | "unit">, value: number): string {
  return formatQuantity(value, isGrain(category) ? "sc" : (productUnitSymbol(unit) ?? "kg"));
}

function goods({ category }: Pick<EntryReversal, "category">): string {
  return isGrain(category) ? "grão" : "produto";
}

export function partUsedText(preview: Pick<EntryReversal, "category">): string {
  return `Parte deste ${goods(preview)} já foi usada.`;
}

export function usesHint(preview: Pick<EntryReversal, "category">): string {
  return `O ${goods(preview)} não é separado por ticket: estas são as saídas do mesmo dono, produto e safra depois desta entrada.`;
}

export function entryIdentity(preview: EntryReversal): string {
  return [
    preview.own_stock ? OWN_STOCK_LABEL : preview.owner_name,
    preview.product_name,
    preview.harvest_name ? harvestText(preview.harvest_name) : null,
    `entrada de ${entryAmount(preview, preview.entry_quantity)}`,
  ]
    .filter(Boolean)
    .join(" · ");
}

export function balanceLines(preview: EntryReversal): string[] {
  const { balance_now, balance_after, entry_quantity, own_stock, owner_name } = preview;
  const leaves = `Sai a entrada: ${entryAmount(preview, -entry_quantity)}`;
  if (balance_now === null || balance_after === null) {
    return preview.used
      ? [`${partUsedText(preview)} Desfazer a entrada pode deixar o saldo negativo.`]
      : [leaves];
  }
  const owner = own_stock ? "da companhia" : owner_name ? `de ${owner_name}` : "do produtor";
  return [
    `Saldo ${owner} hoje: ${entryAmount(preview, balance_now)}`,
    leaves,
    `O saldo fica em ${entryAmount(preview, balance_after)}${balance_after < 0 ? " (negativo)" : ""}`,
  ];
}

export function purchasedText(preview: EntryReversal, uses: readonly EntryReversalUse[]): string | null {
  const { purchased_quantity } = preview;
  if (!purchased_quantity) return null;
  const bought = `${entryAmount(preview, purchased_quantity)} deste saldo já foram comprados`;
  const only = uses.find((use) => use.kind === "purchase" && use.quantity === purchased_quantity);
  return only ? `${bought} em ${formatDate(only.occurred_at)}.` : `${bought}.`;
}

export function consequenceText(preview: EntryReversal): string {
  const { balance_after, own_stock, owner_name, purchased_quantity } = preview;
  const stays =
    purchased_quantity === 0
      ? "O que já saiu continua como está."
      : "A compra e o pagamento continuam como estão.";
  if (balance_after === null || balance_after >= 0) return stays;
  const missing = entryAmount(preview, -balance_after);
  return own_stock
    ? `${stays} O estoque da companhia fica negativo em ${missing}.`
    : `${stays} ${owner_name ?? "O produtor"} fica devendo ${missing}.`;
}

export function changedText(preview: EntryReversal, before: number | null): string {
  const now = preview.balance_now;
  const numbers =
    before === null || now === null || before === now
      ? ""
      : `: era ${entryAmount(preview, before)}, agora é ${entryAmount(preview, now)}`;
  return `O saldo mudou enquanto você lia${numbers}. Confira de novo e aceite.`;
}

export function blockerText({ kind, month, harvest_name }: EntryReversalBlocker, canRegister: boolean): string {
  switch (kind) {
    case "not_posted":
      return ENTRY_GONE;
    case "closed_month":
      return `O mês ${formatYearMonth(month)} está fechado no financeiro. Antes de desfazer, o dono precisa reabrir o mês.`;
    case "closed_harvest":
      return `A ${harvestText(harvest_name ?? "desta entrada")} está fechada. Antes de desfazer, o dono precisa reabrir a safra.`;
    case "insufficient_stock":
      return `O estoque da companhia não tem mais esta quantidade e não pode ficar negativo. ${missingStockText(canRegister)}`;
    default:
      return "Esta entrada não pode ser desfeita agora.";
  }
}

export function whoCanText(codes: readonly string[]): string {
  const names = new Intl.ListFormat("pt-BR", { type: "conjunction" }).format(
    codes.map((code) => `“${permissionLabel(code)}”`),
  );
  return `Só o dono, ou quem tem as permissões ${names}, pode desfazer esta entrada. Peça a uma dessas pessoas.`;
}
