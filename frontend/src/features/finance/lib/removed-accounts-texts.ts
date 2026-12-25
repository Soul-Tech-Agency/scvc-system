import { formatMoney } from "@/lib/formatters";

export const REMOVED_ACCOUNTS_TEXTS = {
  title: "Contas removidas",
  crumb: "Contas e caixa",
  current: "Removidas",
  description:
    "Uma conta removida não recebe baixas, transferências nem lançamentos. Restaure a conta para usá-la de novo.",
  caption: "Lista de contas removidas",
  removedOn: "Removida em",
  restore: "Restaurar",
  restoring: "Restaurando…",
  restoreDescription:
    "Ela volta para a lista de contas, com os lançamentos que já tinha, e pode ser usada de novo.",
  shareAgain: "Se outra companhia usava esta conta, compartilhe de novo.",
  nameInUseHint: "Mude o nome da outra conta e tente de novo.",
  restored: "Conta restaurada.",
  emptyTitle: "Nenhuma conta removida",
  emptyDescription: "As contas que você remover aparecem aqui, caso precise delas de novo.",
  emptyAction: "Voltar às contas",
} as const;

export function restoreAccountTitle(name: string): string {
  return `Restaurar a conta ${name}?`;
}

export function restoredBalanceText(balance: number): string {
  return `O saldo dela, ${formatMoney(balance)}, volta a contar no saldo total.`;
}
