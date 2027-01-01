import { formatCalendarDate, formatMoney } from "@/lib/formatters";

import type { AttachTargetItem, ContractLabel, SettlementLabel, TitleLabel } from "../api/paths";
import type { AttachKind } from "./link";
import { shortText } from "../../lib/text-limits";

export const ATTACH_TEXTS = {
  intro: "Pedido feito na conversa com o assistente. Confira e toque em Anexar. O arquivo não passa pelo chat.",
  where: "Onde o arquivo fica",
  typeHeading: "Tipo do documento",
  files: "Arquivos",
  suggested: "Sugerido pelo assistente. Você pode trocar.",
  offsetOne: "Esta baixa é uma compensação da troca: não houve pagamento, então o tipo é Outro.",
  offsetMany: "Uma das baixas é uma compensação da troca: não houve pagamento, então o tipo é Outro.",
  offsetBadge: "Compensado na troca",
  reversedBadge: "Baixa estornada",
  chooseType: "Escolha o tipo do documento.",
  chooseFile: "Escolha pelo menos um arquivo.",
  attach: (count: number) => (count <= 1 ? "Anexar 1 arquivo" : `Anexar ${count} arquivos`),
  attachEmpty: "Anexar",
  attaching: "Anexando…",
  retryAll: (count: number) => (count === 1 ? "Tentar de novo" : `Tentar de novo os ${count}`),
  retry: "Tentar de novo",
  remove: "Remover",
  attachAnyway: "Anexar mesmo assim",
  nothingStored: "Nada foi guardado deste arquivo.",
  linkedExisting: "Esta nota já estava anexada; ligamos a mesma nota aqui.",
  notSent: (count: number) =>
    count === 1
      ? "1 arquivo não foi anexado. Toque em Tentar de novo ou remova da lista."
      : `${count} arquivos não foram anexados. Toque em Tentar de novo ou remova da lista.`,
  progress: (done: number, total: number) =>
    `${done} de ${total} ${total === 1 ? "arquivo anexado" : "arquivos anexados"}.`,
  successTitle: "Pronto. Volte à conversa e diga que terminou.",
  another: "Anexar outro arquivo",
  incompleteTitle: "Link incompleto",
  incompleteText: "Peça um novo link ao assistente.",
  strangerTitle: "Este link não é para você",
  strangerText: "Ele é de uma empresa que você não acessa. Peça um novo link ao assistente, entrando com a conta certa.",
  missingTitle: "Não encontramos onde anexar",
  missingText: "A conta, a baixa ou o contrato deste link não existe mais ou não é desta empresa. Peça um novo link ao assistente.",
  fullOne: "Este destino já tem 10 documentos.",
  fullMany: "Um dos destinos já tem 10 documentos.",
  fullTail: (single: boolean) =>
    `Remova um documento pela tela da conta para anexar outro, ou peça ao assistente um link sem ${single ? "ele" : "ela"}.`,
  reversedAsk: "Peça ao assistente um novo link sem esta baixa.",
  toSystem: "Ir para o sistema",
  loadError: "Não foi possível carregar o pedido.",
  overflow: (count: number, where: string) => `Só cabem ${count} arquivos em ${where}. Os primeiros foram adicionados.`,
  limitRow: (where: string) => `${where} já tem 10 documentos.`,
} as const;

export function forbiddenText(kind: AttachKind): string {
  const where = kind === "baixa" ? "nesta baixa" : kind === "conta" ? "nesta conta" : "neste contrato";
  return `Você não tem permissão para anexar arquivos ${where}.`;
}

export function otherCompanyText(target: string, active: string): string {
  return `Este pedido é da empresa ${target}. O anexo vai para ela, não para ${active}.`;
}

export function titleOfPage(kind: AttachKind, type: string | null): string {
  if (kind === "contrato") return "Anexar via assinada";
  return kind === "baixa" && type === "comprovante" ? "Anexar comprovante" : "Anexar documento";
}

function partner(name: string | null): string {
  return name ?? "Sem favorecido";
}

export function describeTarget(kind: AttachKind, item: AttachTargetItem): string {
  const label = item.label;
  if (!label) return "";
  if (kind === "baixa") {
    const l = label as SettlementLabel;
    return `Baixa de ${formatMoney(l.net)} de ${formatCalendarDate(l.settled_on)} · parcela ${l.installment_number} · ${shortText(l.title_description)} · ${partner(l.partner_name)}`;
  }
  if (kind === "conta") {
    const l = label as TitleLabel;
    return `${l.kind === "payable" ? "Conta a pagar" : "Conta a receber"} ${shortText(l.description)} · ${partner(l.partner_name)}`;
  }
  const l = label as ContractLabel;
  return `${l.kind === "sale" ? "Contrato de venda" : "Contrato de compra"} ${l.number} · ${partner(l.partner_name)}`;
}

export function targetsHeading(kind: AttachKind, count: number): string {
  if (count <= 1) return ATTACH_TEXTS.where;
  return `${ATTACH_TEXTS.where} (${count} ${kind === "baixa" ? "baixas" : "contas"})`;
}

export function sharedLine(kind: AttachKind, count: number): string {
  return `Cada arquivo fica ligado às ${count} ${kind === "baixa" ? "baixas" : "contas"}.`;
}

export function fullText(single: boolean): string {
  return `${single ? ATTACH_TEXTS.fullOne : ATTACH_TEXTS.fullMany} ${ATTACH_TEXTS.fullTail(single)}`;
}
