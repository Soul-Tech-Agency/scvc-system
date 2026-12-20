import { formatCount } from "@/lib/formatters";

export const SERIES_MAX = 889;
export const LAST_NUMBER_MAX = 999_999_998;
export const EXHAUSTED_NEXT_NUMBER = 1_000_000_000;

export const NUMBERING_TEXTS = {
  series: "Série",
  homologation: "Homologação",
  production: "Produção",
  lastNumber: "Número da última nota emitida nesta série",
  noNoteYet: "nenhuma nota emitida ainda nesta série",
  seriesInvalid: "Informe uma série de 0 a 889.",
  lastNumberInvalid: "Informe um número de 0 a 999.999.998.",
  productionNumberMissing:
    "Falta preencher o número da última nota emitida em produção. Preencha no Perfil fiscal antes de passar para produção.",
  close: "Fechar",
  seriesExhausted: "A série chegou ao último número. Mude a série para continuar emitindo.",
} as const;

export function nextNoteText(next: number): string {
  return `A próxima nota será a nº ${formatCount(next)}.`;
}

export function nextProductionNoteText(next: number): string {
  return `A próxima nota em produção será a nº ${formatCount(next)}.`;
}

export function nextNumberText(next: number): string {
  return `Próximo número: ${formatCount(next)}`;
}

export function seriesChangeText(previous: number): string {
  return `Ao mudar a série, informe o número da última nota emitida na nova série em cada ambiente. O contador da série ${previous} não passa para a nova.`;
}
