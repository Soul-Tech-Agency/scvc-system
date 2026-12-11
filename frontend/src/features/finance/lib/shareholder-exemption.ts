import type { Withdrawal } from "../api/withdrawals";

export const SHAREHOLDER_TEXTS = {
  feeFreeBadge: "Sócio · sem taxa",
  manualBadge: "Sócio · taxa manual",
  feeFreeSentence: "Retirada de sócio: a taxa de secagem e limpeza não é cobrada (política da empresa).",
  manualSentence: "Retirada de sócio com taxa definida manualmente.",
  feeFreeFeeNote: "Retirada de sócio",
  manualFeeNote: "Definida manualmente",
  noTitle: "Não há: retirada de sócio sem taxa.",
  fixFeeFree:
    "Esta retirada saiu sem taxa porque o produtor é sócio. Se houver motivo para cobrar, defina a taxa: ela gera a conta a receber e fica registrada no histórico.",
  seeHistory: "Ver histórico",
  dialogNote:
    "Retirada de sócio: saiu sem taxa pela política da empresa. Se definir uma taxa, ela é cobrada do sócio, gera uma conta a receber e a mudança fica registrada no histórico da retirada.",
  worklistTitle: "Retiradas de sócios com taxa",
  worklistText:
    "Retiradas de quem é sócio hoje que foram registradas com taxa. Nada aqui muda sozinho: para tirar a taxa, abra a retirada e defina R$ 0,00 ou use Não cobrar.",
  worklistEmptyTitle: "Nenhuma retirada de sócio com taxa",
  worklistEmptyText: "Nenhum sócio atual tem retirada registrada com taxa.",
  titleColumn: "Conta a receber",
};

export type ShareholderCase = "fee-free" | "manual";

export function shareholderCase(withdrawal: Pick<Withdrawal, "fee_exemption" | "charge">): ShareholderCase | null {
  if (withdrawal.fee_exemption !== "shareholder") return null;
  return (withdrawal.charge?.fee_per_sack ?? 0) > 0 ? "manual" : "fee-free";
}
