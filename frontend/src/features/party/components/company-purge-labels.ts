import { formatCount, formatDate, formatDateTime, formatTime } from "@/lib/formatters";

export const PURGE_SECTION_TITLE = "Apagar a companhia";
export const PURGE_SECTION_TEXT =
  "Os dados são reunidos num arquivo .zip para você e saem do sistema. Você tem 24 horas para desistir.";
export const CANCEL_REQUEST_LABEL = "Cancelar o pedido";
export const DELETE_DATA_LABEL = "Apagar os dados";
export const EXPORTING_LABEL = "Preparando o arquivo";
export const REMOVED_COMPANIES_TITLE = "Companhias removidas";

export function purgeDateText(purgeAt: string): string {
  return `A companhia será apagada em ${formatDate(purgeAt)} às ${formatTime(purgeAt)}.`;
}

export function requestedByText(name: string): string {
  return `Pedido por ${name}.`;
}

export function registeredToast(purgeAt: string): string {
  return `Pedido registrado. ${purgeDateText(purgeAt)}`;
}

export function scheduledBadgeText(purgeAt: string): string {
  return `Será apagada em ${formatDateTime(purgeAt)}`;
}

export function removedCountText(total: number): string {
  return `${formatCount(total)} ${total === 1 ? "companhia" : "companhias"}`;
}
