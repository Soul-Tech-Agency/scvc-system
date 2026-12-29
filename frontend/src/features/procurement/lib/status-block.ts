import { formatCalendarDate, formatDateTimeText, formatMoney } from "@/lib/formatters";

import type { PurchaseRequest } from "../api/purchase-requests";
import { lowestLine } from "./labels";

export type BlockVariant = "default" | "info" | "warning" | "success";
export type StatusBlock = { variant: BlockVariant; title: string; lines: string[] };

export const NO_APPROVER = "Aprovador não encontrado";
export const APPROVAL_OFF_LINE =
  "A companhia não exige mais aprovação para esta compra. Quem aprova ainda pode decidir; ou desfaça a escolha e marque a compra direto.";

type Context = { approvalRequired: boolean | undefined; approvalFrom?: number | null; canSeePrices: boolean; canUndoChoice: boolean };

const BLIND_TEXT: Record<string, string> = {
  waiting: "O pedido espera o comprador consultar as lojas.",
  quoting: "O comprador está consultando as lojas.",
  awaiting_approval: "A compra espera a decisão de quem aprova.",
  approved: "A compra foi aprovada e vai ser feita.",
  rejected: "A compra não foi aprovada. O comprador vai escolher outra loja.",
};

const BLIND_TITLE: Record<string, string> = {
  waiting: "Aguardando",
  quoting: "Em cotação",
  awaiting_approval: "Aguardando aprovação",
  approved: "Aprovado",
  rejected: "Não aprovado",
};

function canceledBlock(request: PurchaseRequest): StatusBlock {
  const cancellation = request.cancellation;
  return {
    variant: "default",
    title: "Cancelado",
    lines: [
      cancellation
        ? `Motivo: ${cancellation.reason}. Cancelado em ${formatDateTimeText(cancellation.canceled_at)}.`
        : "",
      "As cotações ficam guardadas abaixo.",
    ].filter(Boolean),
  };
}

function approvedByLine(request: PurchaseRequest): string | null {
  const approval = request.approval;
  if (!approval || approval.decision !== "approved") return null;
  return `Aprovado por ${approval.decided_by_name ?? NO_APPROVER} em ${formatDateTimeText(approval.decided_at)}.`;
}

export function approvalFromLine(approvalFrom: number): string {
  return `A compra de ${formatMoney(approvalFrom)} ou mais espera a aprovação.`;
}

export function statusBlock(
  request: PurchaseRequest,
  { approvalRequired, approvalFrom = null, canSeePrices, canUndoChoice }: Context,
): StatusBlock {
  const fromLines = approvalFrom === null ? [] : [approvalFromLine(approvalFrom)];
  const quotes = request.quotes ?? [];
  const choice = request.choice;
  const approval = request.approval;
  const boughtBy = request.bought ? `Comprado por ${request.bought.bought_by}.` : "";

  if (request.status === "canceled") return canceledBlock(request);
  if (!canSeePrices) {
    if (request.status === "bought") {
      return {
        variant: "success",
        title: `Comprado em ${formatCalendarDate(request.bought?.bought_on)}`,
        lines: [boughtBy].filter(Boolean),
      };
    }
    const variant: BlockVariant =
      request.status === "quoting"
        ? "info"
        : request.status === "approved"
          ? "success"
          : request.status === "waiting"
            ? "default"
            : "warning";
    return {
      variant,
      title: BLIND_TITLE[request.status] ?? request.status,
      lines: [BLIND_TEXT[request.status] ?? ""].filter(Boolean),
    };
  }

  switch (request.status) {
    case "waiting":
      return {
        variant: "default",
        title: "Aguardando",
        lines: [
          approvalRequired
            ? "Ainda não há cotações. Registre o preço de cada loja consultada, ou escolha a loja direto se ela não precisa de cotação."
            : "Ainda não há cotações. Registre o preço de cada loja consultada, ou marque a compra direto se ela não precisa de cotação.",
          ...fromLines,
        ],
      };
    case "quoting": {
      if (quotes.length === 1) {
        return {
          variant: "info",
          title: "Em cotação",
          lines: [
            "1 loja consultada.",
            approvalRequired
              ? "Escolha essa loja, ou registre outras cotações."
              : "Marque a compra nessa loja, ou registre outras cotações.",
            ...fromLines,
          ],
        };
      }
      return {
        variant: "info",
        title: "Em cotação",
        lines: [
          `${quotes.length} lojas consultadas. ${lowestLine(quotes)}`,
          approvalRequired
            ? "Compare e escolha a loja que vai para a aprovação."
            : "Compare e marque a compra na loja escolhida.",
          ...fromLines,
        ],
      };
    }
    case "awaiting_approval":
      return {
        variant: "warning",
        title: `Aguardando aprovação: ${choice?.store_name ?? ""}, ${formatMoney(choice?.amount)}`,
        lines: [
          choice?.chosen_by_name
            ? `Escolhida por ${choice.chosen_by_name} em ${formatDateTimeText(choice.chosen_at)}.`
            : `Escolhida em ${formatDateTimeText(choice?.chosen_at)}.`,
          choice?.quote_id === null ? "Compra sem cotação." : choice?.reason ? `Motivo da escolha: ${choice.reason}.` : "",
          canUndoChoice ? "Para mudar a loja, use “Desfazer escolha” em “Mais ações”." : "",
          approvalRequired === false ? APPROVAL_OFF_LINE : "",
        ].filter(Boolean),
      };
    case "approved":
      return {
        variant: "success",
        title: `Aprovado: ${approval?.store_name ?? ""}, ${formatMoney(approval?.amount)}`,
        lines: [approvedByLine(request) ?? "", approval?.note ? `Observação: ${approval.note}.` : ""].filter(Boolean),
      };
    case "rejected":
      return {
        variant: "warning",
        title: `Não aprovado: ${approval?.store_name ?? ""}, ${formatMoney(approval?.amount)}`,
        lines: [
          approval ? `${approval.decided_by_name ?? NO_APPROVER} em ${formatDateTimeText(approval.decided_at)}.` : "",
          approval?.note ? `Observação: ${approval.note}.` : "",
          quotes.length > 0 ? "Escolha outra loja ou corrija as cotações." : "Escolha outra loja, ou registre cotações.",
        ].filter(Boolean),
      };
    case "bought":
      return {
        variant: "success",
        title: `Comprado: ${choice?.store_name ?? ""}, ${formatMoney(choice?.amount)}, em ${formatCalendarDate(request.bought?.bought_on)}${choice?.quote_id === null ? " · sem cotação" : ""}`,
        lines: [boughtBy, choice?.reason ? `Motivo da escolha: ${choice.reason}.` : "", approvedByLine(request) ?? ""].filter(
          Boolean,
        ),
      };
    default:
      return { variant: "default", title: request.status, lines: [] };
  }
}

export function lockedLine(status: string): string | null {
  if (status === "awaiting_approval" || status === "approved") {
    return "A loja já foi escolhida. Para mudar uma cotação, desfaça a escolha.";
  }
  if (status === "bought") return "O pedido foi comprado. Para mudar uma cotação, desfaça a compra.";
  if (status === "canceled") return "O pedido está cancelado. As cotações ficam como estavam.";
  return null;
}
