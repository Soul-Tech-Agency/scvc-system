import { formatDate, formatMoney } from "@/lib/formatters";

import type { AdvanceReversal, ContractAdvance } from "../api/contract-advances";
import type { Contract } from "../api/contracts";
import type { Transaction } from "../api/transactions";
import { CONTRACT_HAS_DELIVERIES, kindOfContract, type ContractKind } from "./contracts";
import { memberName } from "./not-charged-texts";

export const CONTRACT_ADVANCES_OFFERED: boolean = false;

export const ADVANCE_TEXTS = {
  section: "Adiantamentos",
  none: "Nenhum adiantamento neste contrato.",
  loadError: "Não foi possível carregar os adiantamentos.",
  showReversed: "Mostrar estornados",
  deducted: "Abatido",
  returned: "Devolvido",
  balance: "Saldo a abater",
  rowBalance: "Saldo",
  linked: "Lançamento já existente",
  reversedBadge: "Estornado",
  saleToBeFixed: "Abatimento em contrato a fixar ainda não está disponível.",
  seeTitle: "Ver a conta",
  seeContract: "Ver o contrato",
  contractHasAdvance: "Tem adiantamento.",
  register: "Registrar adiantamento",
  registering: "Registrando…",
  registered: "Adiantamento registrado.",
  amount: "Valor",
  date: "Data",
  notes: "Observação",
  noPrice: "Contrato sem preço definido: confira o valor.",
  reverse: "Estornar",
  inUse: "Desfaça os abatimentos e as devoluções deste adiantamento antes.",
  reverseConfirm: "Estornar adiantamento",
  reversing: "Estornando…",
  reversed: "Adiantamento estornado.",
  alreadyReversed: "Esse adiantamento já foi estornado.",
  refresh: "Atualizar",
};

export const ADVANCE_ABOVE_TEXTS = { title: "Adiantamento acima do contrato", confirm: "Registrar assim" };

export const ADVANCE_KIND_TEXTS: Readonly<
  Record<ContractKind, { advanced: string; account: string; effect: string; leftOver: string; whoReturns: string }>
> = {
  purchase: {
    advanced: "Pago adiantado",
    account: "Pago com a conta",
    effect: "Sai da conta",
    leftOver: "Saldo do produtor",
    whoReturns: "O produtor precisa devolver este valor.",
  },
  sale: {
    advanced: "Recebido adiantado",
    account: "Recebido na conta",
    effect: "Entra na conta",
    leftOver: "Saldo do comprador",
    whoReturns: "A devolver ao comprador.",
  },
};

export function advanceBalanceText(contract: Pick<Contract, "kind" | "status" | "advance_balance">): string | null {
  const balance = contract.advance_balance ?? 0;
  if (balance <= 0) return null;
  const label =
    contract.status === "closed" ? ADVANCE_KIND_TEXTS[kindOfContract(contract.kind)].leftOver : "Adiantamento a abater";
  return `${label}: ${formatMoney(balance)}`;
}

export function contractRemovalHint(
  contract: Pick<Contract, "delivered" | "fixed" | "advance_balance" | "advances">,
): string | null {
  if (contract.delivered > 0 || contract.fixed > 0) return CONTRACT_HAS_DELIVERIES;
  const live =
    (contract.advance_balance ?? 0) > 0 || (contract.advances?.items ?? []).some((advance) => !advance.reversal);
  return live ? ADVANCE_TEXTS.contractHasAdvance : null;
}

export function hasSacksWithoutPrice(
  contract: Pick<Contract, "agreed_value" | "pricing" | "quantity" | "fixed" | "unpriced_delivered">,
): boolean {
  if (contract.agreed_value != null || contract.pricing === "fixed") return false;
  return contract.quantity === null || contract.fixed < contract.quantity || (contract.unpriced_delivered ?? 0) > 0;
}

export function registeredByText({ created_by_name, notes }: Pick<ContractAdvance, "created_by_name" | "notes">): string {
  const by = `Registrado por ${memberName(created_by_name ?? null)}`;
  return notes ? `${by} · “${notes}”` : by;
}

export function advanceReversalText({ at, by_name, reason }: AdvanceReversal): string {
  return `por ${memberName(by_name ?? null)} em ${formatDate(at)}. Motivo: ${reason}`;
}

export function advanceMovesLabel({ paid_on }: Pick<ContractAdvance, "paid_on">): string {
  return `Movimentos do adiantamento de ${formatDate(paid_on)}`;
}

export function reverseAdvanceName({ paid_on, amount }: Pick<ContractAdvance, "paid_on" | "amount">): string {
  return `Estornar o adiantamento de ${formatDate(paid_on)} de ${formatMoney(amount)}`;
}

export function reverseAdvanceTitle({ amount }: Pick<ContractAdvance, "amount">): string {
  return `Estornar o adiantamento de ${formatMoney(amount)}?`;
}

export function reverseAdvanceDescription({ paid_on, account_name }: Pick<ContractAdvance, "paid_on" | "account_name">): string {
  return `O lançamento de ${formatDate(paid_on)} sai da conta${account_name ? ` ${account_name}` : ""}. O adiantamento fica no histórico como Estornado.`;
}

export type EntryAdvance = { contract_id: string; linked: boolean };

export function advanceOfEntry(entry: Transaction & { contract_advance?: EntryAdvance | null }): EntryAdvance | null {
  return entry.contract_advance ?? null;
}

export function entryAdvanceHint({ linked }: EntryAdvance): string {
  return linked
    ? "Este lançamento é de um adiantamento. Desligue o lançamento do contrato antes."
    : "Este lançamento é de um adiantamento. Estorne o adiantamento no contrato.";
}
