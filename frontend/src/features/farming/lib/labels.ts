import { Ban, CircleCheck, CircleX, Hourglass, type LucideIcon } from "lucide-react";

import type { StatusBadgeVariant } from "@/components/shared/status-badge";
import type { components } from "@/lib/api/schema";
import { formatCount } from "@/lib/formatters";
import { formatYearMonth } from "@/lib/month";

export type ApplicationStatus = components["schemas"]["StockStatusData"];
export type FieldOperation = components["schemas"]["FieldOperationData"];
export type MachineKind = components["schemas"]["MachineKindData"];

export const APPLICATION_STATUSES = ["requested", "posted", "rejected", "reversal_requested", "canceled"] as const;

export type ApplicationListStatus = (typeof APPLICATION_STATUSES)[number];

export const APPLICATION_STATUS_LABELS: Record<ApplicationListStatus, string> = {
  requested: "Aguardando o estoque",
  posted: "Lançada no estoque",
  rejected: "Recusada pelo estoque",
  reversal_requested: "Cancelando no estoque",
  canceled: "Cancelada",
};

export const APPLICATION_STATUS_BADGES: Record<
  ApplicationListStatus,
  { variant: StatusBadgeVariant; icon: LucideIcon }
> = {
  requested: { variant: "info", icon: Hourglass },
  posted: { variant: "success", icon: CircleCheck },
  rejected: { variant: "destructive", icon: CircleX },
  reversal_requested: { variant: "info", icon: Hourglass },
  canceled: { variant: "outline", icon: Ban },
};

export function isListStatus(status: string): status is ApplicationListStatus {
  return (APPLICATION_STATUSES as readonly string[]).includes(status);
}

export function statusOf(application: { stock_status: string }): ApplicationListStatus | null {
  return isListStatus(application.stock_status) ? application.stock_status : null;
}

export function isWaitingStatus(status: string | null): boolean {
  return status === "requested" || status === "reversal_requested";
}

export const OPERATION_LABELS: Record<FieldOperation, string> = {
  planting: "Plantio",
  fertilizing: "Adubação",
  spraying: "Pulverização",
  fueling: "Abastecimento",
  other: "Outra",
};

export const OPERATIONS = ["planting", "fertilizing", "spraying", "fueling", "other"] as const satisfies readonly FieldOperation[];

export const MACHINE_KIND_LABELS: Record<MachineKind, string> = {
  tractor: "Trator",
  harvester: "Colheitadeira",
  sprayer: "Pulverizador",
  planter: "Plantadeira",
  truck: "Caminhão",
  other: "Outra",
};

export const MACHINE_KINDS = [
  "tractor",
  "harvester",
  "sprayer",
  "planter",
  "truck",
  "other",
] as const satisfies readonly MachineKind[];

export { REMOVED_FIELD_LABEL, REMOVED_HARVEST_LABEL } from "@/lib/records/plantings";
export const REMOVED_PRODUCT_LABEL = "Produto removido";

function closedMonthThenText(startedOn: string): string {
  return `O mês ${formatYearMonth(startedOn.slice(0, 7))} estava fechado. Se ainda estiver, um dono precisa reabrir o mês antes.`;
}

export function rejectionText(
  code: string,
  productName: string | null,
  startedOn: string,
  canResend: boolean,
): string {
  const product = productName ?? REMOVED_PRODUCT_LABEL;
  switch (code) {
    case "insufficient_stock":
      return `Saldo insuficiente de ${product} no estoque.`;
    case "product_not_found":
      return `O produto ${product} não está mais no estoque.`;
    case "product_is_grain":
      return "Grão não entra em aplicação.";
    case "harvest_not_found":
      return "A safra do plantio foi removida.";
    case "period_closed":
      return `${closedMonthThenText(startedOn)} Depois, ${canResend ? "lance" : "quem registra aplicações pode lançar"} de novo.`;
    case "invalid":
      return "O estoque recusou a quantidade.";
    default:
      return `O estoque recusou a aplicação. Código: ${code}`;
  }
}

export function cancelRejectionText(code: string, startedOn: string): string {
  switch (code) {
    case "movement_not_found":
      return "O estoque não encontrou as saídas desta aplicação. O cancelamento não foi feito.";
    case "period_closed":
      return closedMonthThenText(startedOn);
    case "invalid":
      return "O estoque não conseguiu devolver os produtos desta aplicação. O cancelamento não foi feito.";
    default:
      return `O estoque recusou o cancelamento. Código: ${code}`;
  }
}

export function applicationCountText(total: number): string {
  return total === 1 ? "1 aplicação" : `${formatCount(total)} aplicações`;
}

export function rejectedCountText(total: number): string {
  return total === 1
    ? "1 aplicação foi recusada pelo estoque e nada saiu dele."
    : `${formatCount(total)} aplicações foram recusadas pelo estoque e nada saiu dele.`;
}

export { seasonLabel } from "@/lib/records/harvests";

export function harvestRecordCountText(total: number): string {
  return total === 1 ? "1 carga" : `${formatCount(total)} cargas`;
}
