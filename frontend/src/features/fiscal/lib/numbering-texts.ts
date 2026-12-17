import { formatCount } from "@/lib/formatters";

export const SERIES_MAX = 889;
export const LAST_NUMBER_MAX = 999_999_998;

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
  askOwnerToFillProfile: "Peça a um dono da companhia para preencher o perfil fiscal.",
  openProfile: "Abrir o perfil fiscal",
  openRules: "Abrir as regras fiscais",
  close: "Fechar",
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

export function nfeDataPendingLines(message: string): string[] {
  return message
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line.length > 0);
}

export function pointsToProfile(line: string): boolean {
  return line.includes("Perfil fiscal");
}

export function pointsToRules(line: string): boolean {
  return line.includes("Regras fiscais");
}
