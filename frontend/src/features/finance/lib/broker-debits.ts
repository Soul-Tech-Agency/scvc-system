import { formatCalendarDate, formatCount, formatDate, formatMoney } from "@/lib/formatters";

import type { BrokerDebit, BrokerDebitEvent } from "../api/broker-debits";
import { REMOVED_PARTNER_LABEL } from "./labels";
import { memberName } from "./not-charged-texts";

export const BROKER_DEBIT_TEXTS = {
  title: "Devoluções de corretor",
  description: "Comissão já paga de uma entrega desfeita. Só vale se você confirmar.",
  caption: "Lista de devoluções de corretor",
  link: "Devoluções",
  see: "Ver",
  broker: "Corretor",
  status: "Situação",
  waiting: "Para decidir",
  delivery: "Entrega",
  giveBack: "Devolução",
  commission: "Comissão",
  paid: "Já estava paga",
  noneTitle: "Nenhuma devolução para decidir",
  noneText: "Aparece quando uma entrega é desfeita depois de a comissão ser paga.",
  filteredText:
    "Nenhuma devolução corresponde aos filtros escolhidos. Confira o que você escolheu ou limpe os filtros.",
  toCheck: "A conferir",
  seeBill: "Ver a conta a receber",
  open: "Em aberto",
  removedBroker: "O corretor foi removido: só dá para recusar.",
  askDecline: "Para recusar uma devolução, peça a um dono.",
  askBoth: "Para confirmar ou recusar uma devolução, peça a um dono.",
  confirm: "Confirmar",
  confirmTitle: "Confirmar a devolução?",
  confirmAfter: "Depois de confirmar, só um dono pode desistir, com “Não cobrar” na conta.",
  confirmSubmit: "Confirmar devolução",
  confirming: "Confirmando…",
  confirmed: "Devolução confirmada.",
  due: "Vencimento",
  decline: "Recusar",
  declineTitle: "Recusar a devolução?",
  declineAfter: "Nada é cobrado, e a comissão continua paga. Esta ação não pode ser desfeita.",
  declining: "Recusando…",
  declined: "Devolução recusada.",
  reason: "Motivo",
  reasonHelper: "Obrigatório, pelo menos 10 caracteres.",
  history: "Histórico",
  historyTitle: "Histórico da devolução",
  historyDescription: "Do mais antigo ao mais novo.",
  system: "Sistema",
};

export const BROKER_DEBIT_FILTERS = [
  { value: "confirmed", label: "Confirmadas" },
  { value: "to_check", label: "A conferir" },
  { value: "declined", label: "Recusadas" },
  { value: "canceled", label: "Canceladas" },
  { value: "todas", label: "Todas" },
] as const;

export function brokerDebitCountText(count: number): string {
  return count === 1 ? "1 devolução" : `${formatCount(count)} devoluções`;
}

export function waitingDebitsText(count: number): string {
  return `${brokerDebitCountText(count)} de corretor para decidir.`;
}

export function debitsToCheckText(count: number): string {
  return `${brokerDebitCountText(count)} de corretor a conferir.`;
}

export function brokerOf(debit: Pick<BrokerDebit, "broker_name">): string {
  return debit.broker_name ?? REMOVED_PARTNER_LABEL;
}

export function undoneText({ undone_on, undone_reason }: Pick<BrokerDebit, "undone_on" | "undone_reason">): string {
  const on = formatCalendarDate(undone_on);
  switch (undone_reason) {
    case "ticket_reversed":
      return `Desfeita em ${on}: o ticket foi estornado.`;
    case "sale_canceled":
      return `Desfeita em ${on}: a venda foi cancelada.`;
    case "allocation_ended":
      return `Saiu deste contrato em ${on}.`;
    case "fixation_released":
      return `Sem preço desde ${on}: a fixação foi removida.`;
    case "not_charged":
      return `Não cobrada em ${on}: o dono usou “Não cobrar”.`;
    default:
      return `Desfeita em ${on}.`;
  }
}

function causeText(kind: string, cause: string | null): string {
  const reduced = kind === "reduced";
  if (cause === "payment_undone") {
    return reduced ? ": parte do pagamento ao corretor foi estornada" : ": o pagamento ao corretor foi estornado";
  }
  if (cause === "load_back") return reduced ? ": a entrega voltou valendo menos" : ": a entrega voltou";
  return "";
}

export function isToCheck(debit: Pick<BrokerDebit, "status" | "last_change">): boolean {
  return debit.status === "confirmed" && debit.last_change?.kind === "to_check";
}

function toCheckText({ amount, last_change, title_amount, title_open_amount }: BrokerDebit): string {
  const now = ` Hoje a devolução seria de ${formatMoney(amount)}, e a conta é de ${formatMoney(title_amount)}.`;
  if (last_change?.cause === "payment_undone") {
    return `O pagamento ao corretor foi estornado, mas a conta desta devolução já tem baixa. Confira: para acertar, estorne a baixa dela.${now}`;
  }
  if (last_change?.cause !== "load_back") return `Confira esta devolução.${now}`;
  return title_amount === title_open_amount
    ? `A entrega voltou, e a conta desta devolução vence em mês fechado. Acerte esta conta com a da comissão num encontro de contas.${now}`
    : `A entrega voltou depois que o corretor devolveu. Confira.${now}`;
}

export function changeText(debit: BrokerDebit): string | null {
  if (isToCheck(debit)) return toCheckText(debit);
  const change = debit.last_change;
  if (change?.kind === "canceled") return `Saiu sozinha${causeText("canceled", change.cause)}.`;
  if (change?.kind !== "reduced") return null;
  return `Diminuiu de ${formatMoney(change.amount_before)} para ${formatMoney(change.amount_after)}${causeText("reduced", change.cause)}.`;
}

export function declinedText(
  debit: Pick<BrokerDebit, "decided_at" | "decided_by_name" | "decline_reason">,
): string {
  const by = `Por ${memberName(debit.decided_by_name)} em ${formatDate(debit.decided_at)}`;
  return debit.decline_reason ? `${by}: ${debit.decline_reason}` : `${by}.`;
}

const EVENT_WORDS: Readonly<Record<string, string>> = {
  proposed: "Entrega desfeita",
  reduced: "Diminuiu",
  canceled: "Saiu sozinha",
  to_check: "A conferir",
  confirmed: "Confirmada",
  declined: "Recusada",
};

export function eventText({ kind, cause }: Pick<BrokerDebitEvent, "kind" | "cause">): string {
  return `${EVENT_WORDS[kind] ?? "Mudou"}${causeText(kind, cause)}`;
}

export function eventAmountText({
  kind,
  amount_before,
  amount_after,
}: Pick<BrokerDebitEvent, "kind" | "amount_before" | "amount_after">): string {
  const after = formatMoney(amount_after);
  return kind === "proposed" || amount_before === amount_after ? after : `De ${formatMoney(amount_before)} para ${after}`;
}

export function eventPerson({ kind, by_name }: Pick<BrokerDebitEvent, "kind" | "by_name">): string {
  return by_name === null && kind !== "confirmed" && kind !== "declined" ? BROKER_DEBIT_TEXTS.system : memberName(by_name);
}
