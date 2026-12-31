import { formatDate } from "@/lib/formatters";

export const FARM_BALANCE_TEXTS = {
  title: "Saldo na cerealista",
  description:
    'Grão desta fazenda que está guardado na cerealista, pelo saldo de hoje no estoque dela. Não muda o "A vender".',
  harvestsOf: "Safras na cerealista:",
  partnerRemoved: "O cadastro da fazenda na cerealista foi removido.",
  documentMismatch: "O cadastro da fazenda nesta cerealista está com outro documento.",
  total: "Total",
  partialTotal: "Total parcial",
  partialTotalNote: "Não inclui as cerealistas sem saldo à mostra.",
  negative: "Saldo abaixo de zero",
  negativeHidden: "negativo:",
  negativeNote: "A cerealista registra mais saída do que entrada de grão desta fazenda. Confira com ela.",
  noLink: "Vincule a fazenda ao cadastro dela na cerealista para ver o saldo.",
  noLinkHelp: 'Quem cria o vínculo é o dono da cerealista, em "Dados da companhia".',
  noPermission: "Você não tem permissão para ver o saldo na cerealista.",
  error: "Não foi possível carregar o saldo na cerealista.",
} as const;

export function merchantHarvestText(harvest: { name: string; starts_on: string; ends_on: string }): string {
  return `${harvest.name} (${formatDate(harvest.starts_on)} a ${formatDate(harvest.ends_on)})`;
}

export function singleHarvestText(harvest: { name: string; starts_on: string; ends_on: string }): string {
  return `Safra na cerealista: ${merchantHarvestText(harvest)}`;
}

export function noMatchingHarvestText(merchant: string): string {
  return `Sem safra correspondente em ${merchant}.`;
}

export function noAccessText(merchant: string): string {
  return `Para ver o saldo em ${merchant}, peça acesso ao dono.`;
}
