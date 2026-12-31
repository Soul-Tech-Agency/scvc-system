import { useActiveCompany } from "@/lib/account/active-company-context";
import { formatCalendarDate, formatDate, formatMoney } from "@/lib/formatters";

import type { CompanyWithdrawal, CompanyWithdrawalTotals } from "../api/company-withdrawals";
import { sacksText } from "./commercial";

export const COMPANY_WITHDRAWAL_STATUSES = ["waiting", "answered", "sold", "undone"] as const;
export type CompanyWithdrawalStatus = (typeof COMPANY_WITHDRAWAL_STATUSES)[number];

export const COMPANY_WITHDRAWAL_STATUS_TEXTS: Readonly<Record<CompanyWithdrawalStatus, string>> = {
  waiting: "Sem motivo",
  answered: "Com motivo",
  sold: "Virou venda",
  undone: "Desfeita",
};

export const WITHDRAWAL_PURPOSES = ["own_use", "donation", "sample", "other"] as const;
export type WithdrawalPurpose = (typeof WITHDRAWAL_PURPOSES)[number];

const PURPOSE_TEXTS: Readonly<Record<WithdrawalPurpose, string>> = {
  own_use: "Uso próprio",
  donation: "Doação",
  sample: "Amostra",
  other: "Outro",
};

export const PURPOSE_OPTIONS = WITHDRAWAL_PURPOSES.map((value) => ({ value, label: PURPOSE_TEXTS[value] }));

export function purposeText(purpose: string): string {
  return PURPOSE_OPTIONS.find((option) => option.value === purpose)?.label ?? purpose;
}

export const COMPANY_WITHDRAWAL_TEXTS = {
  title: "Retiradas da companhia",
  description: "O grão da companhia que saiu sem venda. Ele não gera conta a receber.",
  costHelp:
    "O custo é o preço médio que a companhia pagou por este produto na safra. É só para consulta: não entra no resultado.",
  caption: "Lista de retiradas da companhia",
  link: "Ver retiradas da companhia",
  seeOne: "Ver retirada da companhia",
  emptyTitle: "Nenhuma retirada da companhia",
  emptyText:
    "Aqui aparece o grão da companhia que saiu sem venda: uso próprio, doação ou amostra. Escolha um período maior para ver mais.",
  changePeriod: "Mudar o período",
  filteredText:
    "Nenhuma retirada da companhia corresponde ao período e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
  noWaiting: "Nenhuma retirada da companhia está sem motivo no período e nos filtros escolhidos.",
  totalScope: "As desfeitas e as que viraram venda não entram no total.",
  noCost: "sem compras com preço",
  purpose: "Para quê",
  reason: "Motivo",
  recipient: "Quem recebeu",
  clearRecipient: "Limpar quem recebeu",
  recipientGone: "Este parceiro não foi encontrado. Escolha outro ou deixe em branco.",
  answer: "Responder",
  correct: "Corrigir resposta",
  save: "Salvar",
  saving: "Salvando…",
  saved: "Resposta salva.",
};

const FARM_TEXTS: typeof COMPANY_WITHDRAWAL_TEXTS = {
  ...COMPANY_WITHDRAWAL_TEXTS,
  title: "Retiradas da fazenda",
  description: "O grão da fazenda que saiu sem venda. Ele não gera conta a receber.",
  caption: "Lista de retiradas da fazenda",
  link: "Ver retiradas da fazenda",
  seeOne: "Ver retirada da fazenda",
  emptyTitle: "Nenhuma retirada da fazenda",
  emptyText:
    "Aqui aparece o grão da fazenda que saiu sem venda: uso próprio, doação ou amostra. Escolha um período maior para ver mais.",
  filteredText:
    "Nenhuma retirada da fazenda corresponde ao período e aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
  noWaiting: "Nenhuma retirada da fazenda está sem motivo no período e nos filtros escolhidos.",
};

export function useCompanyWithdrawalTexts() {
  return useActiveCompany()?.company.kind === "farm" ? FARM_TEXTS : COMPANY_WITHDRAWAL_TEXTS;
}

export function countsCost(status: string): boolean {
  return status !== "sold" && status !== "undone";
}

export function companyWithdrawalText(
  withdrawal: Pick<CompanyWithdrawal, "quantity" | "product_name" | "withdrawn_on">,
): string {
  const product = withdrawal.product_name ? ` de ${withdrawal.product_name}` : "";
  return `${sacksText(withdrawal.quantity)}${product}, saída de ${formatCalendarDate(withdrawal.withdrawn_on)}`;
}

export function answeredText({
  answered_at: at,
  answered_by_name: name,
}: Pick<CompanyWithdrawal, "answered_at" | "answered_by_name">): string | null {
  return at === null ? null : `Respondida ${name ? `por ${name} ` : ""}em ${formatDate(at)}`;
}

export function companyWithdrawalsTotalText(totals: CompanyWithdrawalTotals, showsCost: boolean): string {
  const quantity = `Total: ${sacksText(totals.quantity)}`;
  if (!showsCost || totals.quantity === 0) return quantity;
  if (totals.cost === null) return `${quantity} · ${COMPANY_WITHDRAWAL_TEXTS.noCost}`;
  const without = totals.quantity_without_cost;
  return `${quantity} · ${formatMoney(totals.cost)}${without > 0 ? ` (${sacksText(without)} ${COMPANY_WITHDRAWAL_TEXTS.noCost})` : ""}`;
}
