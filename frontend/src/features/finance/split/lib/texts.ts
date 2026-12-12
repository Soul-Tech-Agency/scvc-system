import { kgScText, kgText, scText } from "./split-lines";

export const SPLIT_TEXTS = {
  complete: "Contrato completo",
  overContract: "Acima do contrato",
  toFix: "A fixar",
  ticketReverted: "Ticket estornado",
  ticketRevertedLine: "Ticket estornado na balança: confira as compras deste ticket.",
  allocated: "Alocada",
  partlyAllocated: "Parcialmente alocada",
  notAllocated: "Não alocada",
  noNote: "Sem nota",
  processing: "Processando",
  addContract: "Adicionar contrato",
  addPurchaseLine: "Adicionar contrato ou lousa",
  maxSaleLines: "A venda aceita no máximo 20 contratos.",
  maxPurchaseLines: "A divisão aceita no máximo 20 linhas.",
  quantityRequired: "Informe uma quantidade maior que zero.",
  contractRequired: "Escolha o contrato.",
  lineRequired: "Escolha o contrato ou a lousa.",
  suggestionReady:
    "Sugestão pronta: enchi os contratos do mais antigo para o mais novo, um de cada vez. Confira e mude o que precisar. Nada foi salvo.",
  suggestionChanged: "Você mudou a sugestão. Nada foi salvo ainda.",
  redo: "Refazer a sugestão",
  redoTitle: "Refazer a sugestão?",
  redoText: "As linhas que você mudou serão trocadas pelas da sugestão.",
  redoConfirm: "Refazer",
  redoLocked: "Há linhas travadas: ajuste as outras à mão.",
  suggestionFailed: "Não foi possível montar a sugestão. Preencha os contratos à mão ou tente de novo.",
  retry: "Tentar de novo",
  completeOption: "Já recebeu toda a quantidade. O que for nele fica acima do contrato.",
  noRoomTarget: "Nenhum outro contrato tem espaço",
  shortcutHint: "Ctrl+Enter confirma",
  refresh: "Atualizar",
  leftOutTitle: "A parte sem contrato",
};

export function nothingToSuggest(place: "sem contrato" | "em depósito", spot = false): string {
  const choice = spot
    ? "você pode escolher um contrato completo, acima do contrato, ou «Pela lousa do dia»."
    : "você pode escolher um contrato completo, acima do contrato.";
  return `Nenhum contrato tem saldo a entregar para este ticket. O peso fica ${place}; ${choice}`;
}

export function overContractLine(number: string, grams: number): string {
  return `O contrato ${number} fica ${kgScText(grams)} acima da quantidade contratada.`;
}

export function overContractSentence(number: string, grams: number): string {
  return `${overContractLine(number, grams)} Ele passa a aparecer como «Acima do contrato».`;
}

export function moveExcessLabel(grams: number, number: string): string {
  return `Passar ${kgText(grams)} para o contrato ${number}`;
}

export function moveExcessName(grams: number, line: number, number: string): string {
  return `Passar ${kgText(grams)} da linha ${line} para o contrato ${number}`;
}

export function movedStatus(grams: number, number: string): string {
  return `${kgText(grams)} passados para o contrato ${number}.`;
}

export function removedStatus(line: number): string {
  return `Linha ${line} removida.`;
}

export function overTicketText(grams: number): string {
  return `A soma passa do peso do ticket em ${kgText(grams)}.`;
}

export function deliveryFromText(date: string): string {
  return `Entrega desde ${date}`;
}

export function remainingText(grams: number): string {
  return `Falta entregar ${scText(grams)}`;
}

export function overContractSentencesOf(details: Record<string, unknown>, fallback: string): string[] {
  const entries: unknown[] = Array.isArray(details.over_contract) ? details.over_contract : [];
  const sentences = entries.flatMap((entry) => {
    if (typeof entry !== "object" || entry === null) return [];
    const { number, excess } = entry as Record<string, unknown>;
    return typeof number === "string" && typeof excess === "number" && excess > 0 ? [overContractSentence(number, excess)] : [];
  });
  return sentences.length > 0 ? sentences : [fallback];
}
