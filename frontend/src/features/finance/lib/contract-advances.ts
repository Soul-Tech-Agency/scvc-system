import type { components } from "@/lib/api/schema";
import { formatCount, formatDate, formatMoney } from "@/lib/formatters";

import type {
  AdvanceOpenTitle,
  AdvanceReversal,
  BillAdvance,
  ContractAdvance,
  ContractAdvanceMove,
  ContractAdvances,
  LinkableTransaction,
} from "../api/contract-advances";
import type { Contract } from "../api/contracts";
import type { Settlement } from "../api/settlements";
import type { Transaction } from "../api/transactions";
import { kindOfContract, type ContractKind } from "./contracts";
import { ADVANCE_USE } from "./customer-credit-texts";
import type { TitleKind } from "./labels";
import { memberName } from "./not-charged-texts";
import { shortText } from "./text-limits";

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
  seeTitle: "Ver a conta",
  seeContract: "Ver o contrato",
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
  link: "Ligar lançamento que já existe",
  linkConfirm: "Ligar ao contrato",
  linking: "Ligando…",
  linkDone: "Lançamento ligado ao contrato.",
  entries: "Lançamento",
  search: "Buscar por descrição ou valor",
  noEntries: "Nenhum lançamento para ligar. Só aparecem os digitados à mão, que ainda não estão ligados a um contrato.",
  noEntriesFound: "Nenhum lançamento encontrado.",
  entriesError: "Não foi possível carregar os lançamentos.",
  loadMore: "Carregar mais",
  loadingMore: "Carregando…",
  unlink: "Desligar do contrato",
  unlinking: "Desligando…",
  unlinked: "Lançamento desligado do contrato.",
  alreadyUnlinked: "Esse lançamento já foi desligado do contrato.",
  deduct: "Abater adiantamento",
  deductConfirm: "Abater",
  deducting: "Abatendo…",
  deductDone: "Abatido do adiantamento.",
  notNow: "Agora não",
  deductOf: "Adiantamento do contrato",
  deductBalance: "Saldo do adiantamento",
  deductAmount: "Valor a abater",
  taxAside: "Já sem o imposto retido. O imposto não muda.",
  nothingToDeduct: "Não há o que abater: o saldo ou a conta mudou.",
  deductLoadError: "Não foi possível carregar o adiantamento.",
  deductConflict: "O saldo ou a conta mudou: outra pessoa mexeu agora. Nada foi abatido. Atualize e confira.",
  deductedOnBill: "Abatido do adiantamento",
  undoDeduction: "Desfazer abatimento",
  undoingDeduction: "Desfazendo…",
  undoDeductionText:
    "A conta volta a ficar em aberto nesse valor e o saldo do adiantamento volta. O banco não muda.",
  deductionUndone: "Abatimento desfeito.",
  alreadyUndone: "Esse abatimento já foi desfeito.",
  onlyOwnerReopens: "Só o dono pode reabrir o mês.",
  undo: "Desfazer",
  billToDeduct: "Conta",
  billValue: "Valor da conta",
  billOpen: "Em aberto",
  noBill: "Sem conta ainda",
  giveBack: "Registrar devolução",
  givingBack: "Registrando…",
  givenBack: "Devolução registrada.",
  returnAmount: "Valor devolvido",
  balanceChanged: "O saldo mudou agora. Atualize e confira.",
  reverseReturn: "Estornar devolução",
  returnReversed: "Devolução estornada.",
  returnAlreadyReversed: "Essa devolução já foi estornada.",
  staysOnContract:
    "O saldo fica no contrato até ser devolvido. Não vira conta nem passa para outro contrato.",
  balanceNotRead: "Não foi possível conferir o adiantamento.",
  onlyWithBalance: "Adiantamento",
  withBalance: "Com saldo",
  stripTitle: "Contratos que precisam de você",
  seeWithBalance: "Ver contratos",
  noTotals: "Os totais não aparecem com o filtro “Adiantamento”, porque somariam também os contratos sem saldo.",
};

export const OWED_ON_BILL_TEXTS: Readonly<Record<TitleKind, { label: string; left: string }>> = {
  payable: { label: "Falta pagar nesta conta", left: "a pagar" },
  receivable: { label: "Falta receber nesta conta", left: "a receber" },
};

export const UNLINK_REASON = {
  label: "Motivo",
  required: "Escreva o motivo (pelo menos 10 caracteres).",
  help: "Obrigatório, pelo menos 10 caracteres.",
};

export const LINK_ABOVE_TEXTS = { title: "Adiantamento acima do contrato", confirm: "Ligar assim" };

export const ADVANCE_ABOVE_TEXTS = { title: "Adiantamento acima do contrato", confirm: "Registrar assim" };

export const ADVANCE_KIND_TEXTS: Readonly<
  Record<
    ContractKind,
    {
      advanced: string;
      account: string;
      effect: string;
      leftOver: string;
      whoReturns: string;
      moved: string;
      check: string;
    }
  >
> = {
  purchase: {
    advanced: "Pago adiantado",
    account: "Pago com a conta",
    effect: "Sai da conta",
    leftOver: "Saldo do produtor",
    whoReturns: "O produtor precisa devolver este valor.",
    moved: "O dinheiro já saiu da conta. Ligar não mexe no banco.",
    check: "Confira se o lançamento é deste produtor: ele não tem o nome do parceiro.",
  },
  sale: {
    advanced: "Recebido adiantado",
    account: "Recebido na conta",
    effect: "Entra na conta",
    leftOver: "Saldo do comprador",
    whoReturns: "A devolver ao comprador.",
    moved: "O dinheiro já entrou na conta. Ligar não mexe no banco.",
    check: "Confira se o lançamento é deste comprador: ele não tem o nome do parceiro.",
  },
};

export function advanceBalanceText(contract: Pick<Contract, "kind" | "status" | "advance_balance">): string | null {
  const balance = contract.advance_balance ?? 0;
  if (balance <= 0) return null;
  const label =
    contract.status === "closed" ? ADVANCE_KIND_TEXTS[kindOfContract(contract.kind)].leftOver : "Adiantamento a abater";
  return `${label}: ${formatMoney(balance)}`;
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

export function unlinkAdvanceName({ paid_on, amount }: Pick<ContractAdvance, "paid_on" | "amount">): string {
  return `${ADVANCE_TEXTS.unlink} o lançamento de ${formatDate(paid_on)} de ${formatMoney(amount)}`;
}

export function unlinkAdvanceTitle({ amount }: Pick<ContractAdvance, "amount">): string {
  return `Desligar o lançamento de ${formatMoney(amount)} deste contrato?`;
}

export function unlinkAdvanceDescription({ paid_on, account_name }: Pick<ContractAdvance, "paid_on" | "account_name">): string {
  return `O lançamento de ${formatDate(paid_on)} continua na conta${account_name ? ` ${account_name}` : ""} e pode ser ligado de novo. O banco não muda.`;
}

export function loadedEntriesText(loaded: number, total: number): string {
  if (loaded < total) return `${formatCount(loaded)} de ${formatCount(total)} lançamentos carregados`;
  return loaded === 1 ? "1 lançamento carregado" : `${formatCount(loaded)} lançamentos carregados`;
}

export function linkableOption({ id, occurred_on, amount, description, account_name, category_name }: LinkableTransaction) {
  return {
    value: id,
    label: [formatDate(occurred_on), formatMoney(amount), shortText(description)].join(" · "),
    description: [account_name, category_name].filter(Boolean).join(" · ") || undefined,
  };
}

export function chosenEntryText({ occurred_on, amount }: Pick<LinkableTransaction, "occurred_on" | "amount">): string {
  return `Lançamento escolhido: ${formatDate(occurred_on)}, ${formatMoney(amount)}`;
}

export function reverseAdvanceTitle({ amount }: Pick<ContractAdvance, "amount">): string {
  return `Estornar o adiantamento de ${formatMoney(amount)}?`;
}

export function reverseAdvanceDescription({ paid_on, account_name }: Pick<ContractAdvance, "paid_on" | "account_name">): string {
  return `O lançamento de ${formatDate(paid_on)} sai da conta${account_name ? ` ${account_name}` : ""}. O adiantamento fica no histórico como Estornado.`;
}

export type EntryAdvance = components["schemas"]["EntryAdvanceData"];

export function advanceOfEntry(entry: Pick<Transaction, "contract_advance">): EntryAdvance | null {
  return entry.contract_advance ?? null;
}

export function entryAdvanceHint({ linked }: EntryAdvance): string {
  return linked
    ? "Este lançamento é de um adiantamento. Desligue o lançamento do contrato antes."
    : "Este lançamento é de um adiantamento. Estorne o adiantamento no contrato.";
}

export function advanceToDeductText({ balance }: Pick<BillAdvance, "balance">): string {
  return `Este contrato tem ${formatMoney(balance)} de adiantamento para abater.`;
}

export function billOfAdvanceText(description: string, advance: BillAdvance | null | undefined): string {
  return advance?.contract_number ? `${description} · contrato ${advance.contract_number}` : description;
}

export function deductionText(
  { balance, items }: Pick<BillAdvance, "balance" | "items">,
  { amount, open, kind }: { amount: number; open: number; kind: TitleKind },
): string {
  const left = open - amount;
  const spare = balance - amount;
  let missing = amount;
  const taken = items.flatMap((item) => {
    const part = Math.min(missing, item.balance);
    missing -= part;
    return part > 0 ? [`de ${formatDate(item.paid_on)} (${formatMoney(part)})`] : [];
  });
  return [
    `Abater ${formatMoney(amount)} do adiantamento?`,
    left > 0 ? `Ficam ${formatMoney(left)} ${OWED_ON_BILL_TEXTS[kind].left}.` : "A conta fica quitada.",
    spare > 0 ? `Sobram ${formatMoney(spare)} de adiantamento.` : "",
    taken.length > 1
      ? `Sai do adiantamento ${new Intl.ListFormat("pt-BR", { type: "conjunction" }).format(taken)}.`
      : "",
  ]
    .filter(Boolean)
    .join(" ");
}

export function undoDeductionTitle(amount: number): string {
  return `Desfazer o abatimento de ${formatMoney(amount)}?`;
}

export function billOriginText(on: string, fixation: boolean | undefined): string {
  return `${fixation ? "Fixação" : "Carga"} de ${formatDate(on)}`;
}

export function openBillText({ load_on, fixation, due_on, open_amount }: AdvanceOpenTitle): string {
  return `${billOriginText(load_on, fixation)} · vence ${formatDate(due_on)} · falta ${formatMoney(open_amount)}`;
}

export function deductFromLoadName(
  load: { id: string; on: string },
  loads: readonly { id: string; on: string }[],
  what: "carga" | "fixação" = "carga",
): string {
  const name = `Abater adiantamento da ${what} de ${formatDate(load.on)}`;
  const sameDay = loads.filter((other) => other.on === load.on);
  if (sameDay.length < 2) return name;
  return `${name}, ${sameDay.findIndex((other) => other.id === load.id) + 1} de ${sameDay.length}`;
}

export function undoMoveName({ moved_on, amount }: Pick<ContractAdvanceMove, "moved_on" | "amount">): string {
  return `Desfazer o abatimento de ${formatDate(moved_on)} de ${formatMoney(amount)}`;
}

export function undoDeductionName(settledOn: string, amount: number): string {
  return `${ADVANCE_TEXTS.undoDeduction} de ${formatDate(settledOn)}, ${formatMoney(amount)}`;
}

export function undoneInstallmentsText(installments: number): string {
  return `Ele está em ${installments} parcelas desta conta e é desfeito inteiro.`;
}

export function otherDeductionsText(amount: number): string {
  return `Só este abatimento é desfeito. Esta conta tem mais ${formatMoney(amount)} abatidos de adiantamento, que continuam. Para desfazer tudo, desfaça cada um.`;
}

export function deductionOnBill(
  settlements: readonly Pick<Settlement, "offset_id" | "offset_purpose" | "amount">[],
  offsetId: string,
): { amount: number; installments: number; others: number } {
  const deductions = settlements.filter((each) => each.offset_purpose === ADVANCE_USE);
  const own = deductions.filter((each) => each.offset_id === offsetId);
  const amount = own.reduce((total, each) => total + each.amount, 0);
  return {
    amount,
    installments: own.length,
    others: deductions.reduce((total, each) => total + each.amount, 0) - amount,
  };
}

export function otherDeductions(
  { items }: Pick<ContractAdvances, "items">,
  { id, title_id }: Pick<ContractAdvanceMove, "id" | "title_id">,
): number {
  return items
    .flatMap((advance) => advance.moves)
    .filter((move) => move.kind === "deduction" && !move.reversal && move.title_id === title_id && move.id !== id)
    .reduce((total, move) => total + move.amount, 0);
}

export function oldestToReturn({ items }: Pick<ContractAdvances, "items">): ContractAdvance | null {
  return items.find((advance) => !advance.reversal && advance.balance > 0) ?? null;
}

export function balanceText(balance: number): string {
  return `Saldo: ${formatMoney(balance)}`;
}

export function returnLeavesText(balance: number): string {
  return `Ficam ${formatMoney(balance)} de saldo.`;
}

export function severalToReturnText({ paid_on, balance }: Pick<ContractAdvance, "paid_on" | "balance">): string {
  return `Cada devolução é de um adiantamento, começando pelo mais antigo: o de ${formatDate(paid_on)}, com ${formatMoney(balance)} de saldo.`;
}

export function reverseReturnName({ moved_on, amount }: Pick<ContractAdvanceMove, "moved_on" | "amount">): string {
  return `Estornar a devolução de ${formatDate(moved_on)} de ${formatMoney(amount)}`;
}

export function reverseReturnTitle({ amount }: Pick<ContractAdvanceMove, "amount">): string {
  return `Estornar a devolução de ${formatMoney(amount)}?`;
}

export function reverseReturnDescription({
  moved_on,
  account_name,
}: Pick<ContractAdvanceMove, "moved_on" | "account_name">): string {
  return `O lançamento de ${formatDate(moved_on)} sai da conta${account_name ? ` ${account_name}` : ""} e o saldo do adiantamento volta.`;
}

export function leftOverText(balance: number): string {
  return `Sobram ${formatMoney(balance)} de adiantamento.`;
}

export function closedWithBalanceText(count: number): string {
  return `Contratos encerrados com saldo de adiantamento: ${formatCount(count)}`;
}
