import type { LucideIcon } from "lucide-react";
import { ArrowLeftRight, Ban, CheckCircle2, Gift, PencilLine, Receipt } from "lucide-react";

import type { StatusBadgeVariant } from "@/components/shared/status-badge";
import { formatCount, formatMoney } from "@/lib/formatters";
import { isGrain } from "@/lib/product-categories";
import { formatQuantity, productUnitSymbol, type QuantityUnit } from "@/lib/units";

import type {
  GrainDebt,
  GrainDebtHistoryAction,
  GrainDebtHistoryEntry,
} from "../api/grain-debts";
import { REMOVED_PARTNER_LABEL, WITHOUT_HARVEST_LABEL } from "./labels";

export const GRAIN_DEBTS_PATH = "/estoque/dividas-de-grao";
export const GRAIN_DEBTS_TITLE = "Dívidas de grão";

export const GRAIN_DEBT_TEXTS = {
  description:
    "Parceiros que tiraram mais grão do que tinham. Cada dívida pode ser cobrada, deixada de cobrar ou abatida com o grão que ele tem em outra safra.",
  openTab: "Em aberto",
  historyTab: "Histórico",
  summaryHeading: "Por produto",
  summaryCaption: "Total por produto",
  openCaption: "Dívidas de grão em aberto",
  historyCaption: "Histórico das dívidas de grão",
  summaryError: "Não foi possível carregar os totais.",
  retry: "Tentar de novo",
  openBadge: "Em aberto",
  reversedBadge: "Estornado",
  shareholderBadge: "Sócio",
  charge: "Cobrar",
  chargedInGrain: "Cobrada em grão",
  residueNote: "Por enquanto a quirera é cobrada só em grão.",
  seeBalance: "Ver saldo",
  seeMovements: "Ver movimentos",
  negativeHidden: "negativo",
  owesHidden: "deve ",
  referenceHidden: "valor de referência, não lançado",
  receivable: "conta a receber",
  formerMember: "Ex-membro",
  historyNote:
    "O histórico das entregas que cobriram dívidas começa na data da liberação desta tela.",
  emptyOpenTitle: "Nenhuma dívida de grão em aberto",
  emptyOpenText:
    "Nenhum parceiro está devendo grão agora. Quando um saldo ficar abaixo de zero, ele aparece aqui.",
  seeHistory: "Ver o histórico",
  filteredText:
    "Nenhuma dívida corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
  emptyHistoryTitle: "Nenhuma decisão registrada",
  emptyHistoryText: "Quando uma dívida for cobrada, não cobrada ou abatida, ela aparece aqui.",
  actionFilter: "Ação",
  actionAll: "Todas",
  actionAllOption: "Todas as ações",
};

export const OFFSET_TEXTS = {
  action: "Abater com o saldo",
  hasBalance: "Tem saldo em outra safra",
  ownerDecides: "Tem saldo em outra safra. O dono decide se abate.",
  explain:
    "O grão do próprio parceiro sai do saldo da outra safra e paga a dívida. Nada é cobrado, o estoque da companhia não muda e dá para estornar pelo Histórico.",
  source: "Saldo de qual safra",
  quantity: "Quantidade a abater",
  confirm: "Abater",
  pending: "Abatendo...",
  undo: "Estornar",
  undoTitle: "Estornar o abatimento",
  undoDone: "Abatimento estornado. O grão voltou ao saldo da outra safra.",
};

const WAIVE_TEXTS = {
  action: "Não cobrar",
  explain:
    "O estoque da companhia assume a perda, nenhuma conta é criada e dá para estornar pelo Histórico.",
  quantity: "Quantidade a não cobrar",
  reason: "Motivo",
  reasonRequired: "Escreva o motivo para não cobrar (pelo menos 10 caracteres).",
  pending: "Registrando...",
  undo: "Estornar",
  undoTitle: "Estornar o «Não cobrado»",
  undoReasonRequired: "Escreva o motivo do estorno (pelo menos 10 caracteres).",
  undoDone: "«Não cobrado» estornado. O produto voltou ao estoque da companhia.",
};

const DONATION_TEXTS: typeof WAIVE_TEXTS = {
  ...WAIVE_TEXTS,
  action: "Registrar doação",
  explain:
    "A quirera sai do estoque da companhia como doação: não há venda nem conta a receber. Dá para estornar pelo Histórico.",
  quantity: "Quantidade doada",
  reasonRequired: "Escreva o motivo da doação (pelo menos 10 caracteres).",
  undoTitle: "Estornar a doação",
  undoDone: "Doação estornada. A quirera voltou ao estoque da companhia.",
};

export function waiveTexts({ is_residue }: { is_residue?: boolean }): typeof WAIVE_TEXTS {
  return is_residue ? DONATION_TEXTS : WAIVE_TEXTS;
}

export const CHARGE_UNDO_TEXTS = {
  undo: "Estornar",
  title: "Estornar a cobrança",
  reason: "Motivo",
  reasonRequired: "Escreva o motivo do estorno (pelo menos 10 caracteres).",
  done: "Cobrança estornada. O grão voltou ao estoque da companhia.",
  residueDone: "Cobrança estornada. A quirera voltou ao estoque da companhia.",
  settledHint: "Estorne primeiro o que baixou a conta. Se houve dinheiro, com o comprovante da devolução.",
};

export const HISTORY_ACTION_OPTIONS: readonly { value: GrainDebtHistoryAction; label: string }[] = [
  { value: "charged", label: "Cobrada" },
  { value: "waived", label: "Não cobrado ou doação" },
  { value: "paid_with_grain", label: "Quitada com grão" },
  { value: "covered", label: "Coberta" },
];

export type HistoryBadge = { label: string; variant: StatusBadgeVariant; icon: LucideIcon };

const CHARGED: HistoryBadge = { label: "Cobrada", variant: "info", icon: Receipt };
const WAIVED: HistoryBadge = { label: "Não cobrado", variant: "outline", icon: Ban };
const DONATED: HistoryBadge = { label: "Doação", variant: "outline", icon: Gift };
const PAID: HistoryBadge = { label: "Quitada com grão", variant: "success", icon: CheckCircle2 };
const FROM_PARTNER: HistoryBadge = {
  label: "Coberta por outro parceiro",
  variant: "outline",
  icon: ArrowLeftRight,
};
const MANUAL: HistoryBadge = {
  label: "Coberta por lançamento manual",
  variant: "outline",
  icon: PencilLine,
};
const SOLD: HistoryBadge = { label: "Vendida ao parceiro", variant: "outline", icon: Receipt };

export function historyBadge(
  entry: Pick<GrainDebtHistoryEntry, "action" | "source" | "is_residue">,
): HistoryBadge {
  switch (entry.action) {
    case "charged":
      return CHARGED;
    case "waived":
      return entry.is_residue ? DONATED : WAIVED;
    case "paid_with_grain":
      return PAID;
    case "covered":
      if (entry.source === "correction_from_partner") return FROM_PARTNER;
      if (entry.source === "sale") return SOLD;
      return MANUAL;
  }
}

export function partnerName(name: string | null): string {
  return name ?? REMOVED_PARTNER_LABEL;
}

export function harvestName(debt: { harvest_id: string | null; harvest_name: string | null }): string {
  if (debt.harvest_id === null) return WITHOUT_HARVEST_LABEL;
  return debt.harvest_name ?? WITHOUT_HARVEST_LABEL;
}

export function productHarvestText(debt: {
  product_name: string;
  harvest_id: string | null;
  harvest_name: string | null;
}): string {
  return `${debt.product_name} · ${harvestName(debt)}`;
}

export function debtName(debt: GrainDebt): string {
  return [partnerName(debt.owner_name), debt.product_name, harvestName(debt)].join(", ");
}

export function debtKey(debt: Pick<GrainDebt, "owner_id" | "product_id" | "harvest_id">): string {
  return `${debt.owner_id}:${debt.product_id}:${debt.harvest_id ?? ""}`;
}

export function debtUnit(debt: { unit: string; category: string }): QuantityUnit | null {
  const unit = productUnitSymbol(debt.unit);
  if (unit === "kg" && isGrain(debt.category)) return "sc";
  return unit;
}

export function sacks(grams: number): string {
  return formatQuantity(grams, "sc");
}

export function kilosAndSacks(grams: number): string {
  return `${formatQuantity(grams, "kg")} (${sacks(grams)})`;
}

export function debtLine(debt: GrainDebt): string {
  return `${partnerName(debt.owner_name)} · ${debt.product_name} · ${harvestName(debt)} · deve ${formatQuantity(debt.open_quantity, debtUnit(debt) ?? "un")}`;
}

export function openCountText(total: number): string {
  return total === 1 ? "1 dívida em aberto" : `${formatCount(total)} dívidas em aberto`;
}

export function openTabLabel(total: number | undefined): string {
  return total === undefined ? GRAIN_DEBT_TEXTS.openTab : `${GRAIN_DEBT_TEXTS.openTab} (${formatCount(total)})`;
}

export function openTabName(total: number | undefined): string {
  return total === undefined ? GRAIN_DEBT_TEXTS.openTab : `${GRAIN_DEBT_TEXTS.openTab}, ${formatCount(total)}`;
}

export function negativeTotalText(productName: string, total: number, unit: QuantityUnit): string {
  return `O total de ${productName} no sistema está negativo (${formatQuantity(total, unit)}). Falta registrar entradas (estoque anterior ao sistema ou grão vindo da fazenda): confira antes de decidir sobre as dívidas.`;
}

export function offsetDoneText(debt: GrainDebt, from: string, quantity: number): string {
  const left = debt.open_quantity - quantity;
  const rest = left === 0 ? "A dívida foi quitada." : `Ficam ${sacks(left)} em aberto.`;
  return `Abatidas ${sacks(quantity)} do saldo de ${from} na dívida de ${harvestName(debt)}. ${rest}`;
}

export function waiveLimitText(debt: GrainDebt): string {
  const unit = debtUnit(debt) ?? "un";
  const also = debt.is_residue && unit === "kg" ? ` (${sacks(debt.open_quantity)})` : "";
  return `No máximo ${formatQuantity(debt.open_quantity, unit)}${also}.`;
}

export function waivedDoneText(debt: GrainDebt, quantity: number, ownStockLeft: number | null): string {
  const amount = (value: number) => formatQuantity(value, debtUnit(debt) ?? "un");
  const left = debt.open_quantity - quantity;
  const rest = left === 0 ? "A dívida foi encerrada." : `Ficam ${amount(left)} em aberto.`;
  const who = partnerName(debt.owner_name);
  const done = debt.is_residue
    ? `Doação de ${amount(quantity)} de quirera a ${who} registrada. ${rest}`
    : `${amount(quantity)} de ${who} não serão cobrados. ${rest}`;
  if (ownStockLeft === null) return done;
  return `${done} O estoque da companhia ficou em ${amount(ownStockLeft)}: registre a entrada ou a transferência que falta.`;
}

export type PartialCharge = { left: number; unit: QuantityUnit };

export function chargedStatusText(
  ownerName: string,
  remaining: number | undefined,
  partial: PartialCharge | null = null,
): string {
  if (partial) {
    return `Dívida de ${ownerName} cobrada em parte. Ficam ${formatQuantity(partial.left, partial.unit)} em aberto.`;
  }
  const done = `Dívida de ${ownerName} cobrada.`;
  if (remaining === undefined) return done;
  const left =
    remaining === 0
      ? "Nenhuma dívida em aberto."
      : remaining === 1
        ? "Resta 1 dívida em aberto."
        : `Restam ${formatCount(remaining)} dívidas em aberto.`;
  return `${done} ${left}`;
}

export function pricePerSackText(cents: number): string {
  return `${formatMoney(cents)} / sc`;
}
